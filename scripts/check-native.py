"""Recette QtTest dans une session jetable, hors écran ou sur le bureau."""
import argparse
import hashlib
from pathlib import Path
import json
import os
import re
import subprocess
import sys
import tempfile
from measurements import budget_ms, digest
from native_profile import run_native

root = Path(__file__).resolve().parents[1]
bin_dir = root / os.environ.get("CARGO_TARGET_DIR", "target") / "release"
cli = bin_dir / "genmovie-render"
films = {}


def check_pixels(work, log, label, source, end=200, probes=(0, 25, 50, 75, 99, 100, 199), *, start=0):
    length = end - start
    video = work / (label + ".mkv")
    plan = {int(n): int(serial) for n, serial in
            re.findall(rf"GM_FRAME {label} (\d+) (\d+)", log)}
    surface = {int(serial): digest for serial, digest in
               re.findall(r"GM_IMAGE (\d+) ([0-9a-f]{64})", log)}
    if sorted(plan) != list(probes):
        raise SystemExit("Plans incomplets pour " + label)
    evidence = subprocess.check_output([cli, "verify", *source, "--input", video,
                                        "--start", str(start), "--end", str(end)], text=True)
    print(evidence, end="", flush=True)
    # Empreintes du moteur 0.1.0, archivées dans docs/MESURES.txt.
    if label == "temoin" and "221f0eb8d8d71ee74942ed2bb9d281ceb8c7c0389d710a792b94406441e1e335" not in evidence:
        raise SystemExit("Horizon a changé depuis la 0.1")
    if label in ("temoin", "mouvement") and "7bd0e0cc9a188a83b53c4093ae3b716e46a9124db270b3b4acc8ec0f977fb50f" not in evidence:
        raise SystemExit("Le PCM de la démo a changé depuis la 0.1")
    framehash = subprocess.check_output(
        ["ffmpeg", "-nostdin", "-v", "error", "-i", video, "-map", "0:v:0",
         "-fps_mode", "passthrough", "-pix_fmt", "bgra", "-threads", "2",
         "-f", "framehash", "-"], text=True)
    decoded = [line.split(",")[-1].strip() for line in framehash.splitlines()
               if not line.startswith("#")]
    if len(decoded) != length or f"{length} images · {length*1920} trames stéréo" not in evidence:
        raise SystemExit("Durée ou nombre de trames incorrect pour " + label)
    for n, serial in plan.items():
        if not start <= n < end or surface.get(serial) != decoded[n-start]:
            raise SystemExit(f"Image programme {n} différente du rendu de {label}")
    print(label, f"· {len(probes)} image(s) du moniteur Qt identique(s) au rendu FFV1, hors guides et affichage.",
          flush=True)
    films[label] = dict(frames=length, samples=length*1920,
                        bgra=re.search(r"BGRA SHA-256 ([0-9a-f]{64})", evidence).group(1),
                        pcm=re.search(r"PCM  SHA-256 ([0-9a-f]{64})", evidence).group(1),
                        monitor={n: surface[plan[n]] for n in probes},
                        decoded={n: decoded[n-start] for n in probes})
    # Une seconde référence indépendante de la gestion des bornes du moteur.
    # Réutiliser les empreintes des images et ne décoder que 1,5 Mo de PCM.
    if label == "mouvement":
        pcm = subprocess.check_output(["ffmpeg", "-nostdin", "-v", "error", "-i", video,
                                       "-map", "0:a:0", "-c:a", "pcm_s16le", "-f", "s16le", "-"])
        stride = 1920 * 2 * 2
        films[label]["slice_pcm"] = hashlib.sha256(pcm[75*stride:125*stride]).hexdigest()
        films[label]["slice_frames"] = hashlib.sha256("".join(decoded[75:125]).encode("ascii")).hexdigest()
    if label == "extrait":
        films[label].update(start=start, end=end,
                            all_frames=hashlib.sha256("".join(decoded).encode("ascii")).hexdigest())
        if (films[label]["all_frames"] != films["mouvement"]["slice_frames"]
                or films[label]["pcm"] != films["mouvement"]["slice_pcm"]):
            raise SystemExit("L’extrait diffère des images ou du son du film entier.")
    return films[label]["pcm"]


def plans(*source):
    return subprocess.check_output([cli, "inspect", *source, "--json",
                                       "--frames", ",".join(map(str, range(200)))])


def check_portrait(work, log, audio):
    portrait = work / "portrait"
    if check_pixels(work, log, "portrait", ["--project", portrait]) != audio:
        raise SystemExit("Une variante ne doit jamais modifier le mixage")
    info = subprocess.check_output(["ffprobe", "-v", "error", "-select_streams", "v:0",
                                    "-show_entries", "stream=width,height", "-of", "csv=p=0",
                                    work / "portrait.mkv"], text=True).strip()
    if info != "1080,1920":
        raise SystemExit("La sortie verticale ne correspond pas au format annoncé")
    # Une autre vue peut être choisie pour un seul export sans modifier le projet.
    manifest = (portrait / "project.json").read_bytes()
    for target, size in [("source", b"1920 1080"), ("1080x1080", b"1080 1080")]:
        out = work / (target+".ppm")
        subprocess.run([cli, "frame", "--project", portrait, "--variant", target, "--start", "25",
                        "--output", out], check=True)
        with out.open("rb") as stream:
            if stream.readline() != b"P6\n" or stream.readline().strip() != size:
                raise SystemExit("En-tête de l’image de référence incorrect")
        out.unlink()
    if (portrait / "project.json").read_bytes() != manifest:
        raise SystemExit("Le choix du format dans la CLI a modifié le montage")
    print("Cadrage animé 1080 × 1920, son identique, sélection CLI de la source et du carré vérifiée.")
    expected = json.loads(plans("--portrait"))
    actual = json.loads(plans("--project", portrait))
    for plan in actual:
        plan["revision"] = 0
    if actual != expected:
        raise SystemExit("Le montage construit et réouvert ne correspond pas à la démo Portrait")


def library(work, env):
    command = [studio, "--language", "fr", "--exercise",
               work.as_uri(), "--audit-frames", "--library-only"]
    result = subprocess.run(command, capture_output=True, env=env, text=True, timeout=90)
    log = result.stderr
    labels = re.findall(r"GM_LIBRARY (\w+)", log)
    if result.returncode or "GM_LIBRARY_OK" not in log or "qrc:/" in log or "GM_FAIL" in log \
            or len(labels) != 35 or len(set(labels)) != 35:
        raise SystemExit(log[-3000:] or "Parcours de la bibliothèque incomplet")
    project = work / "bibliotheque"
    saved = json.loads((project / "project.json").read_text())
    effects = [effect["kind"] for clip in saved["clips"] for effect in clip["look"]["effects"]]
    if len(set(effects)) != 18 or effects != labels[-18:] or saved["schema"] != 7:
        raise SystemExit("Bibliothèque et document enregistré différents")
    print("Bibliothèque · 35 aperçus, applications et annulations, 18 effets sur trois plans animés.")
    check_pixels(work, log, "bibliotheque", ["--project", project])


def reopened_bin(work, charts):
    # 513 entrées, deux fichiers. Les 512 premières partagent l'original
    # pour exercer le tri sans recopier plusieurs gigaoctets de médias.
    folder = work / "chutier"
    subprocess.run([cli, "init", "--motion", "--output", folder], check=True)
    file = folder / "project.json"
    project = json.loads(file.read_text())
    portrait = charts / "vertical.mkv"
    subprocess.run(["ffmpeg", "-nostdin", "-v", "error", "-n",
                    "-f", "lavfi", "-i", "testsrc2=size=180x320:rate=25:duration=5",
                    "-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo:d=5",
                    "-vf", "select='not(eq(mod(n,4),2))'", "-fps_mode", "vfr",
                    "-c:v", "ffv1", "-threads", "2", "-c:a", "pcm_s16le", portrait], check=True)
    source = charts / "plan-a.mkv"
    asset = dict(project["assets"][0], path=str(source), fingerprint=digest(source))
    items = [dict(asset, name=f"Paysage {n:03}", id=n) for n in range(1, 513)]
    items.append(dict(asset, name="Aurore 513", path=str(portrait), fingerprint=digest(portrait), id=513))
    project.update(assets=items, clips=[], titles=[], next_id=514)
    file.write_text(json.dumps(project), encoding="utf-8")
    portrait.rename(charts / "aurore.mkv")
    return items[-1]["fingerprint"]


def exercise(work, portrait_only, nested_only, library_only):
    screen = work / "screen.json"
    screen.write_text(json.dumps({"screens": [{"name": "Studio", "width": 1520, "height": 1040,
                                             "logicalDpi": 96, "logicalBaseDpi": 96, "dpr": 1.0}]}))
    # Fournir une configuration sans sortie par défaut garantit une recette silencieuse.
    alsa = work / "sans-sortie.conf"
    alsa.write_text("# Aucun périphérique\n")
    env = dict(os.environ, XDG_CONFIG_HOME=str(work / "config"), XDG_CACHE_HOME=str(work / "cache"), XDG_STATE_HOME=str(work / "state"),
               QT_QPA_PLATFORM="offscreen:configfile=" + str(screen), QT_QUICK_BACKEND="software",
               QML_DISABLE_DISK_CACHE="1", ALSA_CONFIG_PATH=str(alsa))
    if not portrait_only and not nested_only:
        library(work, env)
        if library_only:
            return
        legacy = work / "ancien"
        legacy.mkdir()
        fixture = (root / "store/tests/horizon-v1.json").read_bytes()
        (legacy / "project.json").write_bytes(fixture)
        (work / "titres.srt").write_text("1\n00:00:00,500 --> 00:00:01,000\nUne séquence\n",
                                          encoding="utf-8")
        charts = work / "mires"
        subprocess.run([sys.executable, root / "scripts/fixtures.py", charts], check=True)
        portrait_hash = reopened_bin(work, charts)
        case = json.loads((charts / "cas.json").read_text())
        case["sources"][1]["path"] = "disparu.mkv"
        missing = charts / "manquant.json"
        missing.write_text(json.dumps(case))
        subprocess.run([cli, "init", "--case", missing, "--output", work / "retrouver"], check=True)
    command = [studio, "--language", "fr", "--exercise", work.as_uri(), "--audit-frames"]
    if portrait_only:
        command.append("--portrait-only")
    if nested_only:
        command.append("--nested-only")
    native = subprocess.run(command, capture_output=True, env=env, text=True, timeout=300)
    log = native.stderr
    print(log, flush=True)
    native.check_returncode()
    if "GM_OK" not in log or "GM_FAIL" in log or "qrc:/" in log:
        raise SystemExit("Échec du parcours QML ou avertissement")
    if portrait_only:
        # Empreinte du mixage complet de Superposition, avant tout cadrage.
        check_portrait(work, log, "c3ab062440c42fe1d5f16c47cf513e92f95d4afa4c36f32f542a012e065e9381")
        return
    check_pixels(work, log, "sequence", ["--project", work / "sequence"], 200, (0,40,79,80,99,100,199))
    if nested_only:
        return
    if digest(charts / "aurore.mkv") != portrait_hash:
        raise SystemExit("Le portrait déplacé a été modifié pendant la reliaison")
    if "GM_BIN_513_OK" not in log or "GM_LAYERS_OK" not in log or "GM_COPY_OK" not in log:
        raise SystemExit("Recette du chutier, des calques ou du collage incomplète")
    cycles = re.findall(r"GM_CYCLE (\d+) (\d+) (\d+) (\d+)", log)
    if [int(c[0]) for c in cycles] != list(range(1,31)):
        raise SystemExit("Boucle de réouverture incomplète")
    if os.getenv("GENMOVIE_PROOF"):
        out = Path(os.environ["GENMOVIE_PROOF"]) / "cycles.json"
        with out.open("x") as stream:
            json.dump([[int(v) for v in sample] for sample in cycles], stream)
    check_pixels(work, log, "temoin", ["--demo"])
    check_pixels(work, log, "raccord", ["--project", work / "portable"])
    check_pixels(work, log, "mouvement", ["--motion"])
    check_pixels(work, log, "extrait", ["--motion"], 125, (75,76,96,99,100,101,124), start=75)
    audio = check_pixels(work, log, "superposition", ["--multitrack"])
    check_portrait(work, log, audio)
    check_pixels(work, log, "calques", ["--project", work / "calques"], 71, (5,40,59,60,64,65,70))
    srt = (work / "reexport.srt").read_text(encoding="utf-8-sig")
    if "00:00:00,520 --> 00:00:01,000" not in srt or "Une séquence" not in srt:
        raise SystemExit("Sous-titres différents de la grille du montage")
    cli_index = json.loads(subprocess.check_output([cli, "index", "--input", charts / "plan-b.mkv",
                           "--frames", "0,19,124", "--fps", "25/1", "--json"], env=env))
    if [v["source"]["index"] for v in cli_index["hits"]] != [0,19,124] or not cli_index["index"]["reused"]:
        raise SystemExit("Désaccord sur les index du studio et de la CLI")
    print("Index créé dans le studio et relu dans la CLI · SRT vérifié sur la grille à 25 i/s.")
    if list(legacy.iterdir()) != [legacy / "project.json"] or (legacy / "project.json").read_bytes() != fixture:
        raise SystemExit("Le dossier source a changé")
    if json.loads((work / "converti/project.json").read_text())["schema"] != 7:
        raise SystemExit("Le nouveau manifeste reste au schéma antérieur")
    if plans("--demo") != plans("--project", work / "converti"):
        raise SystemExit("La conversion a changé le plan de rendu")
    print("Conversion · dossier intact et 200 plans identiques.")
    if os.getenv("GENMOVIE_PROOF"):
        with (Path(os.environ["GENMOVIE_PROOF"]) / "films.json").open("x") as stream:
            json.dump(dict(driver=digest(studio), films=films), stream, indent=2)


def gestures(work):
    """Événements de fenêtre réels via QtTest, projet et paramètres isolés."""
    screen = work / "screen.json"

    silent = work / "gestures.conf"
    silent.write_text("# Aucune sortie audio pour les gestes QtTest\n")
    hardware = None
    def drive(width, height, scale, *source, language="fr"):
        nonlocal hardware
        env = dict(os.environ, XDG_CONFIG_HOME=str(work / f"prefs-{width}-{scale}-{language}"),
                   XDG_CACHE_HOME=str(work / "cache"), XDG_STATE_HOME=str(work / "state"),
                   QML_DISABLE_DISK_CACHE="1", ALSA_CONFIG_PATH=str(silent))
        command = [studio, "--language", language, *source, "--test-gestures"]
        if args.hardware:
            result, hardware = run_native(command, env, 40)
        else:
            screen.write_text(json.dumps({"screens": [{"name": "Studio", "width": round((width+80)*scale),
                "height": round((height+100)*scale), "logicalDpi": 96, "logicalBaseDpi": 96, "dpr": 1.0}]}))
            env.update(QT_QPA_PLATFORM="offscreen:configfile=" + str(screen),
                       QT_QUICK_BACKEND="software", QT_SCALE_FACTOR=str(scale))
            result = subprocess.run(command, capture_output=True, env=env, text=True, timeout=40)
        log = result.stderr
        print(log, flush=True)
        result.check_returncode()
        if ("GM_INPUT_OK" not in log or "GM_FAIL" in log or "qrc:/" in log
                or ("--motion" in source and "GM_RANGE_OK" not in log)
                or ("--motion" in source and "--range-only" not in source and "GM_WINDOW_OK" not in log)):
            raise SystemExit("Échec des gestes QtTest")
        return log

    if not args.hardware:
        for w,h,scale in [(1440,940,1), (680,450,1), (1100,700,1.5), (1366,768,1.25), (1540,980,1)]:
            drive(w, h, scale, "--motion")
        drive(680, 450, 1, "--motion", language="en")
        # Couvrir les échelles intermédiaires et une surface physique Full HD.
        for w,h,scale in [(1100,700,1), (1100,700,1.25), (1366,768,1), (1366,768,1.5), (1536,864,1.25)]:
            drive(w, h, scale, "--motion", "--range-only", language="en")
    # 2 000 poses V1 liées, titre et premier plan animés, sans fichier média.
    montage = work / "charge"
    subprocess.run([cli, "init", "--motion", "--output", montage], check=True)
    manifest = montage / "project.json"
    data = json.loads(manifest.read_text())
    for i in range(2, 2000):
        pos = data["format"]["frames"]
        ident = data["next_id"]
        data["clips"].append(dict(data["clips"][1], id=ident, linked_audio=ident+1, start=pos, end=pos+25))
        data["format"]["frames"] += 25
        data["next_id"] += 2
    manifest.write_text(json.dumps(data))
    log = drive(1100,700,1,"--project",montage,"--measure-gestures")
    batches = re.findall(r"GM_GEOMETRY_US (\d+) ([0-9 ]+)", log)
    if [p for p, _ in batches] != list("12345") or any(len(row.split()) != 20 for _, row in batches):
        raise SystemExit("Cinq passages de vingt gestes sont requis")
    samples = [int(n) / 1000 for _, row in batches for n in row.split()]
    try:
        stats = budget_ms(samples, 33)
    except ValueError as error:
        raise SystemExit(str(error)) from error
    if os.getenv("GENMOVIE_PROOF"):
        with (Path(os.environ["GENMOVIE_PROOF"]) / "geometry.json").open("x") as stream:
            report = dict(driver=digest(studio), cli=digest(cli), samples_ms=samples)
            if hardware:
                report.update(hardware=hardware)
            json.dump(report, stream)
    print("Geste Qt → frameSwapped, 2 000 plans, ms p50/p95/p99/max",
          *(stats[q] for q in ("p50","p95","p99","max")), "hors 33 ms", stats["violations"], flush=True)


parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument("--driver", type=Path, help="Pilote QtTest existant. Ne lance aucune compilation")
parser.add_argument("--hardware", action="store_true", help="Mesurer les 100 gestes sur le bureau avec --gestures-only et --driver")
modes=parser.add_mutually_exclusive_group()
modes.add_argument("--pixels-only",action="store_true")
modes.add_argument("--gestures-only",action="store_true")
modes.add_argument("--library-only",action="store_true",help="Tester les modèles et le film avec les nouveaux effets")
modes.add_argument("--portrait-only",action="store_true",help="Rejouer les variantes avec un seul film temporaire")
modes.add_argument("--nested-only",action="store_true",help="Rejouer l’imbrication et la préparation de livraison")
args=parser.parse_args()
if args.hardware and not (args.driver and args.gestures_only):
    parser.error("--hardware exige --gestures-only et --driver.")
studio = args.driver.absolute() if args.driver else bin_dir / "genmovie-maker"
if not args.driver:
    subprocess.run([sys.executable, root / "scripts/release.py", "--validation"], cwd=root, check=True)
with tempfile.TemporaryDirectory(prefix="genmovie-test-") as name:
    if not args.pixels_only and not args.portrait_only and not args.nested_only and not args.library_only:
        gestures(Path(name))
    if not args.gestures_only:
        exercise(Path(name), args.portrait_only, args.nested_only, args.library_only)
