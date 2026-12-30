"""Recueille la recette logicielle et vérifie les preuves hors ligne."""
import argparse
import csv
from datetime import datetime, timezone
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib

from measurements import budget_ms, check_rate, digest, ntsc_media, playback, require, trace_json
from measurements import PREVIEW_PHASES, SCRUB_HEADER, check_phases
from native_capture import LIBRARY_SHA256, av_errors, compare_pixels, visible_on_screen
from native_profile import run_native, validate_device
from ntsc_fixture import PCM, PREROLL, check_project, verify_presentation
from sources import ROOT, inputs

BIN = ROOT / os.environ.get("CARGO_TARGET_DIR", "target") / "release"
BINS = ("genmovie-maker", "genmovie-render")
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"]
PARTS = {"tests": ("ntsc.json",), "gestures": ("geometry.json",),
         "films": ("films.json", "cycles.json"), "scrub": ("scrub.csv",)}
SETUP = tuple(name for group in PARTS.values() for name in group)
RAW = (*SETUP, "playback.json", "exports.json")
NATIVE = tuple((backend, f"{backend}-{i}.json") for i in range(1, 6)
               for backend in (("cpu", "qrhi") if i % 2 else ("qrhi", "cpu")))
PILOT = "pilote-qt-test"


def source_id():
    # Le registre écrit après les essais n'entre pas dans l'identité du code.
    # Le paquet contrôle en plus l'intégralité de l'archive, documentation incluse.
    sha = hashlib.sha256()
    for path in inputs():
        name = path.relative_to(ROOT)
        if name.parts[0] == "docs" or path.suffix == ".md":
            continue
        sha.update(name.as_posix().encode() + b"\0" + bytes.fromhex(digest(path)))
    return sha.hexdigest()


def binaries():
    return {name: digest(BIN/name) for name in BINS}


def sync_directory(path):
    fd = os.open(path, os.O_DIRECTORY | os.O_RDONLY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def publish(source, target):
    """Un seul lien exclusif après écriture et synchronisation complètes."""
    require(not source.is_symlink() and source.is_file(), f"Fichier absent · {source.name}")
    with source.open("rb") as stream:
        os.fsync(stream.fileno())
    os.link(source, target)
    sync_directory(target.parent)


def write_json(path, data):
    with tempfile.TemporaryDirectory(dir=path.parent, prefix=".releve-") as work:
        src = Path(work) / path.name
        src.write_text(json.dumps(data, indent=2, allow_nan=False), encoding="utf-8")
        publish(src, path)


def check_pilot(path, expected):
    require(not path.is_symlink() and path.is_file() and os.access(path, os.X_OK)
            and digest(path) == expected, "Pilote QtTest absent ou modifié.")


def isolate_pilot(folder):
    src, dest = BIN / BINS[0], folder / PILOT
    expected = load(folder, "geometry.json")["driver"]
    check_pilot(src, expected)
    if not os.path.lexists(dest):
        # Copier les octets. Un lien avec la cible Cargo exposerait la copie
        # du pilote à une écriture ultérieure de l'éditeur de liens.
        with tempfile.TemporaryDirectory(dir=folder, prefix=".pilote-") as work:
            copy = Path(work) / PILOT
            shutil.copyfile(src, copy)
            copy.chmod(0o500)
            check_pilot(copy, expected)
            publish(copy, dest)
    check_pilot(dest, expected)
    require(not src.samefile(dest), "Le pilote est lié à la cible de production.")


def load(folder, name):
    file = folder / name
    limit = 8192 if name == "ntsc.json" else 2_000_000
    require(not file.is_symlink() and file.is_file() and file.stat().st_size <= limit,
            f"Preuve absente ou invalide · {name}")
    return trace_json(file.read_text(encoding="utf-8"))


def verify_playback(data, expected, hardware, *, seen=None):
    details = data["stats"]
    require(details["binaries"] == expected, "La mesure de lecture vise un autre binaire.")
    require(details["compressed"] is True and details["seconds"] == 60,
            "Deux sources compressées et 60 secondes de lecture sont obligatoires.")
    require(isinstance(data["raw"], list)
            and all(isinstance(line, str) and len(line.splitlines()) == 1 for line in data["raw"]),
            "Lignes de présentation invalides.")
    result, rows = playback("\n".join(data["raw"]), 60, hardware)
    # La comparaison JSON distingue aussi false de 0 dans les compteurs imbriqués.
    measured = {key: details.get(key) for key in result}
    require(json.dumps(measured, sort_keys=True, allow_nan=False) == json.dumps(result, sort_keys=True),
            "La trace et le résumé diffèrent.")
    start, end = details.get("started_ns"), details.get("finished_ns")
    require(type(start) is int and type(end) is int and 0 < start < end < 2**64
            and end - start >= max(60 * 10**9, rows[-1][3])
            and details.get("process_s") == round((end-start)/10**9, 3),
            "Fenêtre monotone du processus de lecture incohérente.")
    check_rate(result)
    if seen is not None:
        # Changer le nom du moteur, le préfixe du journal ou l’origine des
        # horodatages ne transforme pas une lecture en un nouveau passage.
        timeline = [(frame, sample, ns-rows[0][3]) for _, frame, sample, ns in rows]
        signature = hashlib.sha256(json.dumps(timeline).encode()).digest()
        require(signature not in seen, "Mesure réutilisée.")
        seen.add(signature)
    return result


def verify_films(data, driver):
    require(data["driver"] == driver, "Les images proviennent d’un autre pilote Qt.")
    films = data["films"]
    require(set(films) == {"temoin", "raccord", "mouvement", "extrait", "superposition", "portrait", "calques", "sequence", "bibliotheque"},
            "Les neuf films de référence sont requis.")
    for label, film in films.items():
        length = {"calques": 71, "extrait": 50}.get(label, 200)
        positions = {"calques": [5,40,59,60,64,65,70], "sequence": [0,40,79,80,99,100,199],
                     "extrait": [75,76,96,99,100,101,124]}
        frames = positions.get(label, [0,25,50,75,99,100,199])
        require(film["frames"] == length and film["samples"] == length * 1920
                and set(film["monitor"]) == set(map(str, frames)) and film["monitor"] == film["decoded"]
                and all(re.fullmatch(r"[a-f0-9]{64}", s)
                        for s in [film["pcm"], film["bgra"], *film["monitor"].values()]),
                f"Parité des images ou du son invalide · {label}")
    full, clip = films["mouvement"], films["extrait"]
    require((clip.get("start"), clip.get("end")) == (75, 125)
            and re.fullmatch(r"[a-f0-9]{64}", clip.get("all_frames", ""))
            and clip["all_frames"] == full.get("slice_frames") and clip["pcm"] == full.get("slice_pcm")
            and all(clip["monitor"][n] == full["monitor"][n] for n in ("75","99","100")),
            "L’extrait ne correspond pas au film complet.")
    require(films["portrait"]["pcm"] == films["superposition"]["pcm"]
            and films["temoin"]["pcm"] == films["mouvement"]["pcm"] == films["bibliotheque"]["pcm"],
            "Mixage altéré par une transformation graphique.")


def verify_exports(data, cli):
    require(data["cli"] == cli and len(data["renders"]) == 10, "Série d’exports non conforme.")
    for render in data["renders"]:
        report = render["report"]
        audio = report["audio"]
        require(report["frames"] == render["frames"] and report["video_codec"] == "h264"
                and report["bytes"] == render["bytes"] and abs(report["duration_us"]-8_000_000) < 30_000
                and 0 < report["elapsed_us"] <= (render["seconds"] + .001) * 1e6
                and math.isclose(report["render_fps"], 200e6 / report["elapsed_us"], rel_tol=1e-8)
                and type(report["peak_rss_bytes"]) is int and report["peak_rss_bytes"] > 0
                and audio["codec"] == "aac" and audio["channels"] == 2 and audio["hz"] == 48_000
                and audio["pcm_frames"] == 384_000 and abs(audio["duration_us"]-8_000_000) < 30_000,
                "Rapport du moteur incohérent avec le MP4.")
        require(render["frames"] == 200 and len(render["duration"]) == 2
                and all(abs(t-8) < .03 for t in render["duration"])
                and render["bytes"] > 0 and math.isfinite(render["seconds"]) and render["seconds"] > 0
                and re.fullmatch(r"[a-f0-9]{64}", render["sha256"]), "Export incomplet.")


def check_measurement_binaries(geometry, production, driver):
    require(geometry["driver"] == driver and driver != production["genmovie-maker"],
            "Pilote QtTest différent du pilote attendu ou encore actif dans la cible finale.")
    require(geometry["cli"] == production["genmovie-render"],
            "La CLI utilisée pour les gestes diffère de la CLI de production.")


def verify_software(folder, *, quiet=False):
    receipt = load(folder, "software.json")
    require(receipt["version"] == VERSION and receipt["code"] == source_id(),
            "Version ou code source modifié depuis les essais.")
    expected = binaries()
    require(receipt["binaries"] == expected, "Les exécutables ont changé.")
    for name in RAW:
        path = folder / name
        require(not path.is_symlink() and path.is_file() and path.stat().st_size <= 2_000_000
                and digest(path) == receipt["files"][name], f"Trace absente ou altérée · {name}")
    geometry = load(folder, "geometry.json")
    check_measurement_binaries(geometry, expected, receipt["driver"])
    gesture = budget_ms(geometry["samples_ms"], 33)
    offsets = ntsc_media(load(folder, "ntsc.json"))
    verify_films(load(folder, "films.json"), receipt["driver"])
    verify_exports(load(folder, "exports.json"), expected["genmovie-render"])
    cycles = load(folder, "cycles.json")
    require([c[0] for c in cycles] == list(range(1, 31))
            and all(len(c) == 4 and min(c[1:]) > 0 for c in cycles), "Mesure d’endurance incomplète.")
    # Une croissance persistante des descripteurs ou des fils exige une analyse.
    for field in (2, 3):
        require(min(c[field] for c in cycles[-5:]) <= max(c[field] for c in cycles[5:10]),
                "Accumulation de ressources après 30 cycles.")
    scrub, _ = verify_scrub(folder, receipt)
    stats = verify_playback(load(folder, "playback.json"), expected, False)
    if not quiet:
        print(f"Logiciel {VERSION} · gestes p95 {gesture['p95']} ms · proxy UHD p95 {scrub['p95']} ms"
              f" · lecture {stats['ontime']}/{stats['expected']} · 30 cycles · 9 films · 10 exports"
              f" · NTSC CPU 120 repères, écart A/V max {offsets['max']:.4f} ms")
    return receipt


def verify_scrub(folder, receipt):
    path = folder / "scrub.csv"
    require(not path.is_symlink() and path.is_file() and path.stat().st_size <= 100_000,
            "Trace de glissement invalide.")
    with path.open(newline="") as stream:
        reader = csv.DictReader(stream)
        require(reader.fieldnames == list(SCRUB_HEADER), "Colonnes de glissement incompatibles.")
        samples = list(reader)
    require(len(samples) == 105, "Glissement incomplet.")
    durations = []
    positions = []
    previous, last = 0, None
    for i, row in enumerate(samples):
        require(None not in row and None not in row.values(), "Ligne de glissement invalide.")
        original = i % 21 == 20
        serial = int(row["requete"])
        require(row["driver_sha256"] == receipt["driver"] and serial > previous,
                "Pilote ou ordre de présentation des images incompatible.")
        previous = serial
        position = int(row["image"])
        if original:
            require(position == last, "Le relâchement ne correspond pas au dernier saut.")
        else:
            require(0 <= position < 216 and position not in positions and
                    (i % 21 == 0 or (last is not None and (last < 108) != (position < 108))),
                    "Les sauts doivent être distincts et alternés.")
            positions.append(position)
            last = position
        require(row["qualite"] == ("original" if original else "proxy")
                and int(row["passage"]) == i // 21 + 1 and
                int(row["saut"]) == (0 if original else i % 21 + 1),
                "Ordre des recherches invalide.")
        delay_us = int(row["qt_vers_frameSwapped_us"])
        check_phases([int(row[name]) for name in PREVIEW_PHASES], int(row["file_vers_publication_us"]))
        require(delay_us > 0 and 0 <= int(row["file_vers_publication_us"]) <= delay_us + 1,
                "Délai de présentation invalide.")
        if not original:
            durations.append(delay_us / 1000)
    return budget_ms(durations, 100), positions


def check_stage(folder):
    state = load(folder, "prepared.json")
    require(state["version"] == VERSION and state["code"] == source_id()
            and state["binaries"] == binaries(), "Code ou exécutables modifiés entre les étapes.")
    require(state["kernel"] == platform.release() and state["arch"] == platform.machine()
            and state["os"] == platform.freedesktop_os_release()["PRETTY_NAME"],
            "Environnement modifié entre les étapes.")
    for name in SETUP:
        path = folder / name
        require(not path.is_symlink() and path.is_file() and path.stat().st_size <= 2_000_000
                and digest(path) == state["files"][name], f"Trace initiale altérée · {name}")
    ntsc_media(load(folder, "ntsc.json"))
    return state


def section(folder, part, expected):
    """Publier un lot complet et lié à la même construction de validation."""
    target = folder / part
    names = PARTS[part]
    if os.path.lexists(target):
        require(not target.is_symlink() and target.is_dir(), f"Lot invalide · {part}")
        record = load(target, "section.json")
        require(record["source"] == expected, f"Code ou environnement modifié · {part}")
        require(record["binaries"] == binaries(), f"Exécutables de validation modifiés · {part}")
        for name in names:
            path = target / name
            require(not path.is_symlink() and path.is_file() and path.stat().st_size <= 2_000_000
                    and digest(path) == record["files"][name], f"Lot altéré · {name}")
        print(f"Lot contrôlé et réutilisé · {part}", flush=True)
        return
    before = binaries() if part != "tests" else None
    with tempfile.TemporaryDirectory(dir=folder, prefix=".essai-") as work:
        tmp = Path(work)
        stage = tmp / part
        stage.mkdir()
        env = dict(os.environ, GENMOVIE_PROOF=str(stage))
        subprocess.run([sys.executable, "-B", "scripts/validate.py", "--full", "--prepare", "--part", part],
                       check=True, cwd=ROOT, env=env)
        require(source_id() == expected["code"], "Code modifié pendant les essais.")
        after = binaries()
        require(before is None or before == after, f"Pilote QtTest modifié pendant {part}")
        with (stage / "section.json").open("x") as stream:
            json.dump(dict(source=expected, binaries=after, files={n: digest(stage/n) for n in names}), stream)
        require(not os.path.lexists(target), f"Sortie déjà présente · {part}")
        stage.rename(target)


def validate(stage, folder):
    if stage == "--prepare":
        expected = dict(code=source_id(), kernel=platform.release(), arch=platform.machine(),
                        os=platform.freedesktop_os_release()["PRETTY_NAME"])
        for part in PARTS:
            section(folder, part, expected)
        for part, names in PARTS.items():
            for name in names:
                src, dst = folder / part / name, folder / name
                if not os.path.lexists(dst):
                    os.link(src, dst)
                require(not dst.is_symlink() and src.samefile(dst), f"Sortie étrangère · {name}")
        isolate_pilot(folder)
        subprocess.run([sys.executable, "-B", "scripts/release.py"], check=True, cwd=ROOT)
        driver = load(folder / "tests", "section.json")["binaries"]["genmovie-maker"]
        check_pilot(folder / PILOT, driver)
        check_measurement_binaries(load(folder, "geometry.json"), binaries(), driver)
    else:
        env = dict(os.environ, GENMOVIE_PROOF=str(folder))
        subprocess.run([sys.executable, "-B", "scripts/validate.py", "--full", stage], check=True, cwd=ROOT, env=env)


def prepare(folder, resume=False):
    before = source_id()
    if resume:
        require(not folder.is_symlink() and folder.is_dir() and (folder / "tests").is_dir()
                and not os.path.lexists(folder / "prepared.json"),
                "Reprise impossible. Utiliser une préparation interrompue après les tests.")
        # Une interruption lors du retour aux binaires de production peut
        # avoir remplacé le pilote. Recréer et comparer la construction exacte.
        tests = folder / "tests"
        require(not tests.is_symlink(), "Lien interdit dans les preuves.")
        record = load(tests, "section.json")
        require(record["source"]["code"] == before, "Code modifié depuis les essais.")
        if not all((BIN/name).is_file() for name in BINS) or record["binaries"] != binaries():
            subprocess.run([sys.executable, "-B", "scripts/release.py", "--validation"], check=True, cwd=ROOT)
    else:
        folder.mkdir(mode=0o700, parents=True, exist_ok=False)
    validate("--prepare", folder)
    require(source_id() == before, "Code modifié pendant la recette, preuves invalidées.")
    ntsc_media(load(folder, "ntsc.json"))
    state = dict(version=VERSION, code=before, binaries=binaries(),
                 driver=load(folder, "geometry.json")["driver"],
                 files={p: digest(folder/p) for p in SETUP},
                 os=platform.freedesktop_os_release()["PRETTY_NAME"],
                 kernel=platform.release(), arch=platform.machine())
    write_json(folder / "prepared.json", state)
    print("Première étape terminée · essais de lecture et d’export en attente.", flush=True)


def finish_batch(folder, target, before, remaining):
    # La série validée reste récupérable même après l'interruption d'un
    # des liens publics. Le fichier software.json est publié le dernier.
    with tempfile.TemporaryDirectory(dir=folder, prefix=".mesures-") as work:
        stage = Path(work)
        validate("--finish", stage)
        require(check_stage(folder) == before, "Mesures modifiées pendant les essais.")
        for name in SETUP:
            os.link(folder / name, stage / name)
        receipt = dict(before, utc=datetime.now(timezone.utc).isoformat())
        receipt["files"] = {**before["files"], **{n: digest(stage / n) for n in remaining}}
        with (stage / "software.json").open("x") as stream:
            json.dump(receipt, stream, indent=2)
        verify_software(stage, quiet=True)
        for name in [*remaining, "software.json"]:
            with (stage / name).open("rb") as stream:
                os.fsync(stream.fileno())
        sync_directory(stage)
        require(not os.path.lexists(target), "Lot final déjà présent.")
        stage.rename(target)
        sync_directory(folder)


def finish(folder):
    before = check_stage(folder)
    remaining = [name for name in RAW if name not in SETUP]
    target = folder / "final"
    if not os.path.lexists(target):
        for name in [*remaining, "software.json"]:
            require(not os.path.lexists(folder / name), f"Sortie déjà présente · {name}")
        finish_batch(folder, target, before, remaining)
    require(not target.is_symlink() and target.is_dir()
            and {p.name for p in target.iterdir()} == {*RAW, "software.json"},
            "Lot final incomplet ou étranger.")
    receipt = verify_software(target, quiet=True)
    require(all(receipt[k] == v for k, v in before.items() if k != "files")
            and all(receipt["files"][n] == before["files"][n] for n in SETUP),
            "Lot final d’une autre préparation.")
    for name in (*RAW, "software.json"):
        dest = folder / name
        if os.path.lexists(dest):
            require(not dest.is_symlink() and (target / name).samefile(dest), f"Sortie étrangère · {name}")
    for name in (*remaining, "software.json"):
        if not os.path.lexists(folder / name):
            publish(target / name, folder / name)
    verify_software(folder)


def identity(data):
    return hashlib.sha256(json.dumps(data, sort_keys=True, allow_nan=False).encode()).hexdigest()


def verify_native(folder, receipt, *, count=len(NATIVE), pending=None):
    # La présence d'un pilote Qt accéléré n'atteste pas du calcul du
    # compositeur sur le GPU. Chaque passage fournit le backend réel.
    seen = set()
    previous_end = 0
    profile = None
    totals = {"cpu": [], "qrhi": []}
    for backend, name in NATIVE[:count]:
        data = pending if pending is not None and name == NATIVE[count-1][1] else load(folder, name)
        require(data["campaign"] == identity(receipt), f"Autre campagne · {name}")
        result = verify_playback(data, receipt["binaries"], True, seen=seen)
        require(result["composition"] == backend, f"Compositeur inattendu · {name}")
        require(data["stats"]["started_ns"] >= previous_end,
                f"Ordre alterné ou fenêtres monotones invalides · {name}")
        previous_end = data["stats"]["finished_ns"]
        current = (result["backend"], result["alsa"]["period"], result["alsa"]["capacity"],
                   validate_device(data["stats"]["hardware"]))
        require(profile is None or profile == current, f"Profil Qt ou ALSA modifié · {name}")
        profile = current
        totals[backend].append(result["ontime"])
    if count < len(NATIVE) or pending is not None:
        return
    print("Lecture native · cinq paires alternées, images à temps sur 1 500 par passage",
          "· CPU", totals["cpu"], "· QRhi", totals["qrhi"])
    return profile


def record_native(folder):
    receipt = verify_software(folder)
    require(not os.path.lexists(folder / "echec-natif.json"),
            "Un passage natif a échoué. Conserver ses traces et recommencer la campagne.")
    existing = [os.path.lexists(folder / name) for _, name in NATIVE]
    count = sum(existing)
    require(count < len(NATIVE) and existing == sorted(existing, reverse=True),
            "Sortie déjà présente ou série discontinue.")
    verify_native(folder, receipt, count=count)
    print(f"Lecture native avec impulsions audio · {count} passages validés sur 10.", flush=True)
    for i, (backend, name) in enumerate(NATIVE[count:], count + 1):
        print("+", name, flush=True)
        with tempfile.TemporaryDirectory(dir=folder, prefix=".lecture-") as work:
            stage = Path(work)
            try:
                subprocess.run([sys.executable, "-B", "scripts/check-playback.py", "--hardware",
                                "--compressed", "--compositor", backend, "--seconds", "60",
                                "--bin-dir", BIN, "--report", stage / name], cwd=ROOT, check=True)
                require(verify_software(folder, quiet=True) == receipt, "Preuves logicielles modifiées.")
                data = dict(load(stage, name), campaign=identity(receipt))
                verify_native(folder, receipt, count=i, pending=data)
            except (subprocess.CalledProcessError, ValueError, KeyError, TypeError) as error:
                # Si le passage a produit une trace, ne jamais la remplacer
                # silencieusement par un nouvel essai qui aurait réussi.
                if (stage / name).is_file():
                    write_json(folder / "echec-natif.json", dict(name=name, error=type(error).__name__,
                               report=load(stage, name), campaign=identity(receipt)))
                raise
            write_json(folder / name, data)
    verify_native(folder, receipt)


def verify_interactions(folder, receipt, profile):
    require(not folder.is_symlink() and folder.is_dir(), "Essais natifs de gestes absents.")
    geometry = load(folder, "geometry.json")
    scrub = load(folder, "scrub.json")
    for report in (geometry, scrub):
        require(report["driver"] == receipt["driver"]
                and report["cli"] == receipt["binaries"]["genmovie-render"]
                and validate_device(report["hardware"]) == profile[3],
                "Le pilote, la CLI ou le profil de mesure des gestes diffère de la campagne.")
    budget_ms(geometry["samples_ms"], 33)
    _, positions = verify_scrub(folder, receipt)
    require(positions == verify_scrub(folder.parent, receipt)[1],
            "Positions de recherche différentes du témoin logiciel.")
    require(scrub["backend"] == profile[0] + " cpu" and scrub["uhd"] is True
            and scrub["trace"] == digest(folder / "scrub.csv"),
            "Glissement UHD non conforme au profil natif.")
    return positions


def record_interactions(folder):
    receipt = verify_software(folder)
    profile = verify_native(folder, receipt)
    pilot = folder / PILOT
    check_pilot(pilot, receipt["driver"])
    target = folder / "interactions"
    require(not os.path.lexists(target), "Mesures de gestes déjà présentes.")
    with tempfile.TemporaryDirectory(dir=folder, prefix=".gestes-") as work:
        stage = Path(work)
        env = dict(os.environ, GENMOVIE_PROOF=work)
        for script, flags in [("check-native.py", ["--gestures-only"]),
                              ("check-scrub.py", ["--uhd", "--trace", stage / "scrub.csv"])]:
            subprocess.run([sys.executable, "-B", f"scripts/{script}", "--driver", pilot,
                            "--hardware", *flags], cwd=ROOT, env=env, check=True)
        check_pilot(pilot, receipt["driver"])
        require(verify_software(folder, quiet=True) == receipt, "Production modifiée pendant les gestes.")
        verify_interactions(stage, receipt, profile)
        require(not os.path.lexists(target), "Mesures de gestes déjà présentes.")
        stage.rename(target)
        sync_directory(folder)
    print("Bureau · 100 gestes et 100 recherches UHD, pilote isolé, production inchangée.")


def record_ntsc(folder, project):
    receipt = verify_software(folder)
    profile = verify_native(folder, receipt)
    oracle = load(folder, "ntsc.json")
    target = folder / "ntsc-native.json"
    require(not os.path.lexists(target), "Lecture NTSC déjà présente.")
    require(Path("/dev/snd").is_dir(), "Une sortie ALSA est requise.")
    hashes = check_project(project, BIN / BINS[1], oracle)
    print("Début de la lecture NTSC avec 60 images de préroulage.", flush=True)
    with tempfile.TemporaryDirectory(prefix="genmovie-ntsc-") as work:
        env = dict(os.environ, XDG_CONFIG_HOME=work+"/config", XDG_CACHE_HOME=work+"/cache",
                   XDG_STATE_HOME=work+"/state", QML_DISABLE_DISK_CACHE="1")
        child, hardware = run_native([BIN / BINS[0], "--language", "fr", "--project", project,
                                      "--measure-playback", "--compositor", "cpu"], env, 660)
    require(verify_software(folder, quiet=True) == receipt and check_project(project, BIN / BINS[1], oracle) == hashes,
            "Exécutable, témoin ou preuves modifiés pendant la lecture.")
    report = dict(campaign=identity(receipt), hardware=hardware, files=hashes,
                  raw=[line for line in child.stderr.splitlines() if "GM_" in line])
    verify_presentation(report, oracle, profile)
    write_json(target, report)
    print("Lecture NTSC terminée. Rapprocher les 120 repères de la capture physique.")


CHECKS = ("loss_recovery", "resource_plateau", "zero_audio_gaps", "ten_minutes", "keyboard", "orca",
          "wayland", "x11", "fr", "en", "gnome", "pin", "install_ubuntu_26_04_amd64",
          "upgrade_0_4", "upgrade_0_10", "remove_preserving_projects", "reinstall", "storage_recovery")


def forms(folder, receipt):
    require(not os.path.lexists(folder / "echec-natif.json"), "Échec enregistré dans la campagne native.")
    profile = verify_native(folder, receipt)
    positions = verify_interactions(folder / "interactions", receipt, profile)
    oracle = load(folder, "ntsc.json")
    witness = load(folder, "ntsc-native.json")
    require(witness["campaign"] == identity(receipt), "Témoin d’une autre campagne.")
    verify_presentation(witness, oracle, profile)
    files = [name for _, name in NATIVE] + ["ntsc-native.json", "interactions/geometry.json",
                                            "interactions/scrub.json", "interactions/scrub.csv"]
    campaign = identity({name: digest(folder / name) for name in files})
    deb = ROOT / "dist" / f"genmovie-maker_{VERSION}_amd64.deb"
    upgrades = {}
    for previous in ("0.4.0", "0.10.0"):
        old = ROOT / "dist" / f"genmovie-maker_{previous}_amd64.deb"
        upgrades[previous] = dict(deb_sha256=digest(old), before=None, after=None, reinstalled=None)
    observation = dict(campaign=campaign, binaries=receipt["binaries"], code=receipt["code"],
                       deb_sha256=digest(deb), upgrades=upgrades, hardware=profile[3],
                       period=profile[1], capacity=profile[2], adapter="", audio="", display="", power="",
                       capture="", checks=dict.fromkeys(CHECKS))
    pairs = [[[PREROLL + f, PCM + t, None, None] for f, t in zip(frames, samples)]
             for frames, samples in zip(oracle["video_frames"], oracle["audio_samples"])]
    capture = dict(campaign=campaign, av=pairs, gestures=[[i, None, None] for i in range(1, 101)],
                   scrub=[[i, None, None] for i in positions],
                   pixels={b: dict(frame=None, pts_us=None, duration_us=40_000, sha256=None,
                                   format="rgb24-bt709-1920x1080") for b in ("cpu", "qrhi")})
    return observation, capture


def write_forms(folder, receipt):
    obs, capture = forms(folder, receipt)
    target = folder / "physical"
    require(not os.path.lexists(target), "Formulaires déjà présents.")
    with tempfile.TemporaryDirectory(dir=folder, prefix=".saisie-") as work:
        write_json(Path(work) / "observations.json", obs)
        write_json(Path(work) / "capture.json", capture)
        require(not os.path.lexists(target), "Formulaires déjà présents.")
        Path(work).rename(target)
        sync_directory(folder)
    print("Deux formulaires à compléter dans physical/. Voir docs/RECETTE-NATIVE.md.")


def verify_observations(folder, receipt):
    expected, template = forms(folder, receipt)
    physical = folder / "physical"
    require(not physical.is_symlink() and physical.is_dir(), "Mesures physiques absentes.")
    field = load(physical, "observations.json")
    capture = load(physical, "capture.json")
    for key in ("campaign", "code", "binaries", "hardware", "period", "capacity", "deb_sha256"):
        require(field[key] == expected[key], f"Observation d’une autre campagne · {key}")
    require(capture["campaign"] == expected["campaign"], "Capture d’une autre campagne.")
    for key in ("adapter", "audio", "display", "power", "capture"):
        require(isinstance(field[key], str) and field[key].strip(), f"Information manquante · {key}")
    for check in CHECKS:
        require(field["checks"].get(check) is True, f"Contrôle réel non validé · {check}")
    for version, reference in expected["upgrades"].items():
        result = field["upgrades"][version]
        require(result["deb_sha256"] == reference["deb_sha256"]
                and re.fullmatch(r"[a-f0-9]{64}", result["before"])
                and (version != "0.10.0" or result["before"] == LIBRARY_SHA256)
                and result["before"] == result["after"] == result["reinstalled"],
                f"Mise à niveau incorrecte depuis {version}.")
    offsets = av_errors(capture["av"], load(folder, "ntsc.json"))
    visible = visible_on_screen(capture, [row[0] for row in template["scrub"]])
    traces = {b: load(folder, b+"-1.json")["raw"] for b in ("cpu", "qrhi")}
    pixels = compare_pixels(physical, capture["pixels"], traces)
    print("Écarts A/V absolus (ms)", offsets, "· gestes et glissement visibles (ms)", visible,
          "· composantes RVB", pixels, "· cycle Debian contrôlé.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path, help="Dossier local de preuves, hors des sources")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--record", action="store_true", help="Exécuter validate.py --full dans un dossier neuf")
    mode.add_argument("--prepare", action="store_true", help="Exécuter les essais métier, les gestes et les neuf films")
    mode.add_argument("--resume", action="store_true", help="Reprendre les lots après une interruption de --prepare")
    mode.add_argument("--finish", action="store_true", help="Vérifier la première étape puis mesurer lecture et exports")
    mode.add_argument("--software", action="store_true", help="Relire la recette logicielle uniquement")
    mode.add_argument("--native", action="store_true",
                      help="Après la recette logicielle, mesurer cinq paires CPU/QRhi avec sortie audio réelle")
    mode.add_argument("--interactions", action="store_true", help="Après --native, mesurer gestes et glissement sur le bureau")
    mode.add_argument("--ntsc", metavar="PROJET", type=Path, help="Lire le projet de check-ntsc.py sur le poste équipé")
    mode.add_argument("--forms", action="store_true", help="Préparer les formulaires de recette associés aux traces natives")
    args = parser.parse_args()
    folder = args.folder.absolute()
    if args.ntsc is not None:
        record_ntsc(folder, args.ntsc.absolute())
        return
    if args.forms:
        write_forms(folder, verify_software(folder))
        return
    if args.interactions:
        record_interactions(folder)
        return
    if args.native:
        record_native(folder)
        return
    if args.prepare or args.record or args.resume:
        prepare(folder, resume=args.resume)
    if args.finish or args.record:
        finish(folder)
    if args.prepare or args.finish or args.record or args.resume:
        return
    receipt = verify_software(folder)
    if not args.software:
        verify_observations(folder, receipt)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, KeyError, TypeError, OSError, IndexError, OverflowError, RecursionError,
            subprocess.SubprocessError) as error:
        sys.exit(f"Qualification incomplète · {error}")
