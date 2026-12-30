"""Profil local des essais Ubuntu. Interroger le processus Qt qui dessine réellement."""
import hashlib
from pathlib import Path
import platform
import re
import subprocess
import time

from measurements import digest, require

PCI = "0000:00:02.0"  # iGPU du poste de référence
SOFTWARE = re.compile(r"llvmpipe|softpipe|lavapipe|swiftshader|swrast|software rasterizer", re.I)


def platform_info(env):
    require(Path("/dev/dri").is_dir() and (env.get("WAYLAND_DISPLAY") or env.get("DISPLAY")),
            "Bureau et accès DRM requis.")
    qpa = env.get("QT_QPA_PLATFORM") or ("wayland" if env.get("WAYLAND_DISPLAY") else "xcb")
    require(qpa in ("wayland", "xcb") and env.get("QT_QUICK_BACKEND", "") in ("", "rhi"),
            "Utiliser le bureau Wayland ou X11 avec Qt Quick accéléré.")
    env.update(QT_QPA_PLATFORM=qpa, QSG_INFO="1")
    pci = Path("/sys/bus/pci/devices") / PCI
    # Ne pas conserver les identifiants EDID ni l'identifiant de démarrage bruts.
    screens = {port.name: digest(port / "edid")
               for port in sorted(Path("/sys/class/drm").glob("card*-*/"))
               if (port / "enabled").is_file() and (port / "enabled").read_text().strip() == "enabled"}
    mains = sorted(int((s / "online").read_text()) for s in Path("/sys/class/power_supply").iterdir()
                   if (s / "type").read_text().strip() == "Mains")
    return dict(kernel=platform.release(), arch=platform.machine(),
                boot=digest("/proc/sys/kernel/random/boot_id"),
                pci=PCI, vendor=(pci/"vendor").read_text().strip(), device=(pci/"device").read_text().strip(),
                driver=(pci/"driver").resolve(strict=True).name,
                screens=screens, qpa=qpa, session=env.get("XDG_SESSION_TYPE", ""),
                ac=mains, governor=Path("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor").read_text().strip())


def drm_counters(pid):
    """Compteurs du client DRM de ce processus, en nanosecondes ou cycles selon le pilote."""
    try:
        descriptors = list(Path(f"/proc/{pid}/fdinfo").iterdir())
    except FileNotFoundError:
        return {}
    values = {}
    for fd in descriptors:
        try:
            fields = dict(line.split(":", 1) for line in fd.read_text(errors="replace").splitlines() if ":" in line)
        except (FileNotFoundError, ProcessLookupError):
            continue
        if "drm-pdev" not in fields:
            continue
        for key in ("drm-engine-render", "drm-engine-rcs", "drm-cycles-rcs", "drm-cycles-render"):
            if key in fields:
                client = tuple(fields[k].strip() for k in ("drm-pdev", "drm-driver", "drm-client-id"))
                values[(*client, key)] = int(fields[key].split()[0])
    return values


def validate_device(data):
    profile = data["profile"]
    require(profile["vendor"] == "0x8086" and profile["pci"] == PCI
            and profile["driver"] in ("i915", "xe") and re.fullmatch(r"0x[0-9a-f]{4}", profile["device"])
            and profile["arch"] == "x86_64" and profile["qpa"] in ("wayland", "xcb")
            and profile["session"] in ("x11", "wayland") and profile["kernel"] and profile["governor"]
            and profile["ac"] and all(type(v) is int and v in (0, 1) for v in profile["ac"])
            and re.fullmatch(r"[a-f0-9]{64}", profile["boot"]) and profile["screens"]
            and all(re.fullmatch(r"[a-f0-9]{64}", value) and value != hashlib.sha256(b"").hexdigest()
                    for value in profile["screens"].values()),
            "Profil Intel, bureau ou alimentation non identifié.")
    counter = data["render"]
    require(counter["pci"] == PCI and counter["driver"] == profile["driver"]
            and counter["engine"] in ("drm-engine-render", "drm-engine-rcs", "drm-cycles-rcs", "drm-cycles-render")
            and isinstance(counter["client"], str) and counter["client"].isdecimal()
            and type(counter["end"]) is int and type(counter["start"]) is int
            and 0 <= counter["start"] < counter["end"] < 2**64, "Aucune activité de rendu Intel confirmée.")
    return profile


def run_native(command, env, timeout):
    """Échantillonner le compteur de rendu de Qt. Une carte disponible seule ne suffit pas."""
    profile = platform_info(env)
    first, active = {}, {}
    with subprocess.Popen(command, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True) as child:
        deadline = time.monotonic() + timeout
        try:
            while True:
                try:
                    out, err = child.communicate(timeout=1 if active else .25)
                    break
                except subprocess.TimeoutExpired:
                    if time.monotonic() > deadline:
                        raise
                for device, count in drm_counters(child.pid).items():
                    if count > first.setdefault(device, count):
                        active[device] = count
        except BaseException:
            child.kill()
            child.communicate()
            raise
    require(child.returncode == 0, err[-1500:] or "Échec de l'essai natif.")
    require(not SOFTWARE.search(err) and active and all(dev[0] == PCI for dev in active),
            "Pilote logiciel, activité DRM absente ou adaptateur différent de l'iGPU.")
    dev = max(active, key=lambda key: active[key] - first[key])
    measurement = dict(profile=profile, render=dict(pci=dev[0], driver=dev[1], client=dev[2],
                       engine=dev[3], start=first[dev], end=active[dev]))
    validate_device(measurement)
    require(platform_info(env) == profile, "Profil du poste modifié pendant le passage.")
    return subprocess.CompletedProcess(command, child.returncode, out, err), measurement
