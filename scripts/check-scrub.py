"""Glissement QtTest sur une séquence VFR. Utilise les binaires native-validation déjà compilés."""
import argparse
import csv
import hashlib
import json
import math
import os
from pathlib import Path
import re
import resource
import shutil
import subprocess
import tempfile
from measurements import SCRUB_HEADER, digest as file_digest, preview_phases
from native_profile import run_native


ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / os.environ.get("CARGO_TARGET_DIR", "target") / "release"
CLI = BIN / "genmovie-render"
STUDIO = BIN / "genmovie-maker"
MIB = 1024 * 1024
LIMIT_US = 100_000


def fixture(work, env, uhd):
    """216 images sur la grille à 25 i/s. Deux PTS sur trois et du son lié."""
    media = work / "Cadence irrégulière.mkv"
    size = "3840x2160" if uhd else "1920x1080"
    subprocess.run([
        "ffmpeg", "-nostdin", "-v", "error", "-n", "-filter_threads", "1",
        "-f", "lavfi", "-i", f"testsrc2=size={size}:rate=25:duration=8.64",
        "-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo:d=8.64",
        "-vf", r"select=not(eq(mod(n\,3)\,1))", "-fps_mode", "vfr",
        "-c:v", "libx264", "-threads", "2", "-preset", "veryfast", "-crf", "21",
        "-maxrate", "28M" if uhd else "14M", "-bufsize", "12M",
        "-g", "24", "-bf", "3", "-pix_fmt", "yuv420p", "-c:a", "pcm_s16le", media,
    ], check=True, env=env, timeout=180 if uhd else 90)
    probe = json.loads(subprocess.check_output([
        "ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries",
        "stream=width,height:frame=best_effort_timestamp_time", "-of", "json", media,
    ], env=env, timeout=60))
    video = probe["streams"][0]
    if f"{video['width']}x{video['height']}" != size:
        raise SystemExit("Dimensions de la source VFR incorrectes")
    pts = [round(float(f["best_effort_timestamp_time"]) * 1000) for f in probe["frames"]]
    if pts != [n * 40 for n in range(216) if n % 3 != 1]:
        raise SystemExit("La source ne respecte pas les horodatages VFR de la recette")

    case = json.loads((ROOT / "scripts/fixtures/cas.json").read_text())
    case.pop("expected", None)
    case["project"] = "Recherche VFR"
    case["format"]["frames"] = case["title"]["end"] = 216
    case["sources"] = [dict(case["sources"][0], path=media.name, frames=216)]
    case["clips"] = [dict(case["clips"][0], end=216)]
    spec = work / "cas.json"
    spec.write_text(json.dumps(case))
    folder = work / "Montage"
    subprocess.run([CLI, "init", "--case", spec, "--output", folder],
                   env=env, check=True, timeout=30)
    return folder


def check_original(work, env, project, frame, expected):
    # Un seul fichier de référence temporaire, hors des mesures.
    output = work / f"image-{frame}.ppm"
    subprocess.run([CLI, "frame", "--project", project, "--start", str(frame),
                    "--output", output], check=True, env=env, timeout=30)
    with output.open("rb") as stream:
        if [stream.readline().strip() for _ in range(3)] != [b"P6", b"1920 1080", b"255"]:
            raise SystemExit(f"Dimensions de référence incorrectes à l’image {frame}")
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    output.unlink()
    if digest != expected:
        raise SystemExit(f"Image {frame} après relâchement différente des pixels RVB de l’original")


def report(label, values):
    ordered = sorted(values)
    quantiles = [ordered[math.ceil(q * len(values)) - 1] for q in (0.50, 0.95, 0.99, 1)]
    print(label, f"· {len(values)} délais, ms p50/p95/p99/max",
          *(round(n / 1000, 3) for n in quantiles), flush=True)
    return quantiles[1]


def exercise(work, args):
    env = dict(os.environ, TMPDIR=str(work), XDG_CONFIG_HOME=str(work / "config"), XDG_CACHE_HOME=str(work / "cache"),
               XDG_STATE_HOME=str(work / "state"), QML_DISABLE_DISK_CACHE="1")
    if args.hardware:
        if not (env.get("DISPLAY") or env.get("WAYLAND_DISPLAY")) or not Path("/dev/dri").is_dir():
            raise SystemExit("Une session graphique et un périphérique de rendu sont requis")
    else:
        screen = work / "screen.json"
        screen.write_text(json.dumps({"screens": [{"name": "Studio", "width": 1520, "height": 1040,
                                                  "logicalDpi": 96, "logicalBaseDpi": 96, "dpr": 1.0}]}))
        env.update(QT_QPA_PLATFORM="offscreen:configfile=" + str(screen),
                   QT_QUICK_BACKEND="software", QT_SCALE_FACTOR="1")
    project = fixture(work, env, args.uhd)
    manifest = (project / "project.json").read_bytes()
    command = [args.driver, "--language", "fr", "--project", project, "--test-gestures", "--measure-scrub"]
    timeout = 270 if args.uhd else 210
    if args.hardware:
        result, hardware = run_native(command, env, timeout)
    else:
        result = subprocess.run(command, env=env, capture_output=True, text=True, timeout=timeout)
    log = result.stderr
    if result.returncode or "GM_FAIL" in log or "GM_INPUT_OK" not in log or "qrc:/" in log:
        raise SystemExit(log[-3000:] or "Pilotage QtTest incomplet")
    if manifest != (project / "project.json").read_bytes():
        raise SystemExit("Le glissement a modifié le manifeste")
    backends = re.findall(r"\bGM_BACKEND\b(.*)$", log, re.MULTILINE)
    expected = (" opengl cpu", " vulkan cpu") if args.hardware else (" software cpu",)
    if len(backends) != 1 or backends[0] not in expected:
        raise SystemExit(f"Moteur Qt inattendu ou modifié en cours de glissement · {backends}")
    print("Qt", backends[0].split()[0], "· composition CPU · montage 1080p25, titre et source VFR",
          "3840 × 2160" if args.uhd else "1920 × 1080", "à pas de 40/80 ms")

    samples = [tuple(map(int, row)) for row in
               re.findall(r"GM_SCRUB_US (\d+) (\d+) (\d+) (\d+) (\d+) (\d+)", log)]
    exact = [(*map(int, row[:-1]), row[-1]) for row in
             re.findall(r"GM_EXACT_US (\d+) (\d+) (\d+) (\d+) (\d+) ([0-9a-f]{64})", log)]
    if [(p, i) for p, i, *_ in samples] != [(p, i) for p in range(1, 6) for i in range(1, 21)]:
        raise SystemExit("Série incomplète, cinq passages de vingt sauts attendus")
    if [p for p, *_ in exact] != list(range(1, 6)) or len({r[2] for r in samples}) != 100:
        raise SystemExit("Retours exacts manquants ou positions non distinctes")
    rows = []
    for p, frame, serial, us, publish, digest in exact:
        batch = samples[(p - 1) * 20:p * 20]
        if any((a[2] < 108) == (b[2] < 108) for a, b in zip(batch, batch[1:])):
            raise SystemExit("Les recherches ne sont pas alternées")
        if frame != batch[-1][2] or serial <= batch[-1][3]:
            raise SystemExit("L’original ne correspond pas au dernier déplacement")
        check_original(work, env, project, frame, digest)
        rows.extend(("proxy", *sample) for sample in batch)
        rows.append(("original", p, 0, frame, serial, us, publish))
    if any(a[4] >= b[4] for a, b in zip(rows, rows[1:])) or any(r[5] <= 0 or r[6] > r[5] + 1 for r in rows):
        raise SystemExit("Numéros de présentation ou délais incohérents")
    try:
        phases = preview_phases(log, rows)
    except ValueError as exc:
        raise SystemExit(str(exc)) from exc
    if args.trace:
        with args.trace.open("x", encoding="utf-8", newline="") as trace:
            writer = csv.writer(trace)
            writer.writerow(SCRUB_HEADER)
            driver = file_digest(args.driver)
            writer.writerows((*row, *times, driver) for row, times in zip(rows, phases, strict=True))
        if args.hardware and os.getenv("GENMOVIE_PROOF"):
            with (Path(os.environ["GENMOVIE_PROOF"]) / "scrub.json").open("x") as stream:
                json.dump(dict(driver=driver, cli=file_digest(CLI), uhd=args.uhd, hardware=hardware,
                               backend=backends[0].strip(), trace=file_digest(args.trace)), stream)
    proxy = [sample[4] for sample in samples]
    p95 = report("Glissement en proxy chaud", proxy)
    report("Relâchement sur l’original, RVB vérifié", [sample[3] for sample in exact])
    print("Dépassements de 100 ms", sum(t > LIMIT_US for t in proxy),
          "· signal frameSwapped, hors latence physique de la dalle")
    if p95 > LIMIT_US:
        print("Objectif proxy non atteint")
        if not args.report_only:
            raise SystemExit(1)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--uhd", action="store_true", help="Source VFR 3840 × 2160 au lieu de 1920 × 1080")
    parser.add_argument("--hardware", action="store_true", help="Essai en session graphique")
    parser.add_argument("--driver", type=Path, default=STUDIO, help="Pilote QtTest isolé du studio de production")
    parser.add_argument("--trace", type=Path, help="Fichier CSV neuf pour les 105 échantillons")
    parser.add_argument("--report-only", action="store_true", help="Signaler le p95 hors cible sans échouer")
    args = parser.parse_args()
    args.driver = args.driver.absolute()
    # Borne par fichier héritée par FFmpeg. Pas de cache ni de projet utilisateur.
    soft, hard = resource.getrlimit(resource.RLIMIT_FSIZE)
    limit = min(v for v in (soft, hard, (40 if args.uhd else 24) * MIB) if v != resource.RLIM_INFINITY)
    resource.setrlimit(resource.RLIMIT_FSIZE, (limit, hard))
    with tempfile.TemporaryDirectory(prefix="gm-scrub-") as directory:
        budget = 150 if args.uhd else 80
        if shutil.disk_usage(directory).free < budget * MIB:
            raise SystemExit(f"Prévoir {budget} Mio libres dans le répertoire temporaire")
        exercise(Path(directory), args)


if __name__ == "__main__":
    main()
