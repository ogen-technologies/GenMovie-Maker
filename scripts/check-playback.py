"""Lecture Qt 1080p25 après préchauffage, deux plans superposés et un titre."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

from measurements import check_rate, digest, playback
from native_profile import run_native


def compressed_media(work, index, frames):
    # Deux flux indépendants, impulsion PCM et rectangle blanc synchrones.
    # Retarder le marqueur de 2 s pour l'aligner sur le début de la mesure.
    target = work / f"source-{index}.mkv"
    color = "0x263e65" if index == 0 else "0x348b77"
    video = (f"color={color}:size=1920x1080:rate=25:duration={frames / 25},"
             f"drawbox=x={180+index*800}:y=90:w=240:h=240:color=white:t=fill:"
             "enable='eq(mod(n+200,250),0)'")
    sound = ("aevalsrc=if(lt(mod(n+384000\\,480000)\\,480)\\,0.12\\,0)"
             if index == 0 else "aevalsrc=0")
    subprocess.run(["ffmpeg", "-nostdin", "-v", "error", "-n", "-f", "lavfi", "-i", video,
                    "-f", "lavfi", "-i", sound + f":s=48000:d={frames / 25}", "-ac", "2",
                    "-c:v", "libx264", "-threads", "2", "-preset", "veryfast", "-g", "25",
                    "-pix_fmt", "yuv420p", "-c:a", "flac", target], check=True, timeout=160)
    return target


def prepare(work, binaries, seconds, compressed):
    source = work / "lecture"
    subprocess.run([binaries/"genmovie-render", "init", "--multitrack", "--output", source],
                   check=True, timeout=10)
    path = source / "project.json"
    project = json.loads(path.read_text())
    end = 50 + seconds * 25
    project["format"]["frames"] = end
    for i, asset in enumerate(project["assets"]):
        asset["frames"] = end + 5
        if compressed:
            original = compressed_media(source, i, asset["frames"])
            asset.update(path=original.name, fingerprint=digest(original))
    project["clips"].pop(1)
    for clip in project["clips"]:
        clip.update(start=0, end=end, source_in=0, transition=0, audio_offset=0)
    project["titles"][0]["end"] = end
    path.write_text(json.dumps(project))
    return source


def measure(args, work):
    env = dict(os.environ, XDG_CONFIG_HOME=str(work/"config"), XDG_CACHE_HOME=str(work/"cache"),
               XDG_STATE_HOME=str(work/"state"), QML_DISABLE_DISK_CACHE="1")
    if args.compositor == "qrhi" and not args.hardware:
        raise SystemExit("La mesure QRhi demande une session graphique avec --hardware.")
    if args.hardware:
        if not (env.get("DISPLAY") or env.get("WAYLAND_DISPLAY")) or not all(
                Path(p).is_dir() for p in ("/dev/dri", "/dev/snd")):
            raise SystemExit("Une session graphique, un GPU et une sortie ALSA sont requis.")
    else:
        alsa = work / "silent.conf"
        alsa.write_text("# Aucune sortie audio\n")
        env.update(QT_QPA_PLATFORM="offscreen", QT_QUICK_BACKEND="software", ALSA_CONFIG_PATH=str(alsa))
    compressed = args.compressed or args.hardware
    app = args.bin_dir/"genmovie-maker"
    fingerprints = {p: digest(args.bin_dir/p) for p in ("genmovie-maker", "genmovie-render")}
    source = prepare(work, args.bin_dir, args.seconds, compressed)
    started = time.monotonic_ns()
    command = [app, "--language", "fr", "--project", source, "--measure-playback",
               "--compositor", args.compositor]
    if args.hardware:
        child, hardware = run_native(command, env, args.seconds+45)
    else:
        child = subprocess.run(command, env=env, capture_output=True, text=True, timeout=args.seconds+45)
    finished = time.monotonic_ns()
    elapsed = (finished - started) / 1_000_000_000
    if child.returncode:
        raise SystemExit(child.stderr[-1500:] or "Parcours de lecture incomplet.")
    try:
        stats, rows = playback(child.stderr, args.seconds, args.hardware)
    except ValueError as error:
        raise SystemExit(f"{child.stderr[-900:]}\n{error}") from error
    if stats["composition"] != args.compositor:
        raise SystemExit(f'Compositeur demandé {args.compositor}, mesuré {stats["composition"]}.')
    if any(digest(args.bin_dir/name) != value for name, value in fingerprints.items()):
        raise SystemExit("Les exécutables ont changé pendant la mesure.")
    stats.update(binaries=fingerprints, compressed=compressed, process_s=round(elapsed, 3),
                 started_ns=started, finished_ns=finished)
    if args.hardware:
        stats.update(hardware=hardware)
    if args.trace:
        with args.trace.open("x") as trace:
            print("serie,image_programme,trame_horloge,temps_ns", file=trace)
            for row in rows:
                print(*row, sep=",", file=trace)
    if args.report:
        with args.report.open("x") as report:
            json.dump(dict(stats=stats, raw=[line for line in child.stderr.splitlines()
                                            if "GM_" in line]), report, indent=2)
    print("Qt", stats["backend"], "· composition", stats["composition"], "· horloge", stats["clock"],
          "· sources", "H.264/FLAC" if compressed else "synthétiques", "·", round(elapsed, 3), "s")
    print("1080p25 · images à temps", stats["ontime"], "/", stats["expected"],
          "· absentes", stats["missing"], "· avance", stats["early"], "· retard", stats["late"])
    print("Décalage absolu à la borne d’image (ms)", stats["offset_abs_ms"])
    print("SHA-256", fingerprints["genmovie-maker"])
    print("Le signal Qt exclut la latence de la dalle et la dérive physique.")
    try:
        check_rate(stats)
    except ValueError as error:
        raise SystemExit(str(error)) from error


def main():
    root = Path(__file__).resolve().parents[1]
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--compositor", choices=("cpu", "qrhi"), default="cpu",
                        help="Contrôler le compositeur effectivement présenté par Qt")
    parser.add_argument("--hardware", action="store_true", help="Session native et sortie ALSA")
    parser.add_argument("--compressed", action="store_true", help="Utiliser deux fichiers H.264/FLAC")
    parser.add_argument("--bin-dir", type=Path, default=root / os.environ.get("CARGO_TARGET_DIR","target") / "release")
    parser.add_argument("--seconds", type=int, default=60, choices=range(1,121), metavar="1..120")
    parser.add_argument("--trace", type=Path, help="Nouveau fichier CSV de mesures")
    parser.add_argument("--report", type=Path, help="Nouveau rapport JSON avec les traces et les empreintes")
    with tempfile.TemporaryDirectory(prefix="gm-playback-") as directory:
        measure(parser.parse_args(), Path(directory))


if __name__ == "__main__":
    main()
