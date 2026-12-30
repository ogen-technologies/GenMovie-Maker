"""Contrôles croisés du témoin dix minutes et de la trace de présentation native."""
import re
import subprocess

from measurements import digest, initial_still, ntsc_media, require, single, trace_json
from native_profile import validate_device

PREROLL = 60
PCM = PREROLL * 8008 // 5


def check_project(folder, cli, oracle):
    """Retrouver les 120 couples du lecteur CPU dans les plans relus depuis le manifeste."""
    ntsc_media(oracle)
    manifest = folder / "project.json"
    require(not folder.is_symlink() and not manifest.is_symlink() and manifest.is_file()
            and manifest.stat().st_size <= 2_000_000, "Manifeste NTSC invalide.")
    model = trace_json(manifest.read_text())
    frames = PREROLL + oracle["frames"]
    require(model["format"] == dict(width=64, height=36, frames=frames, fps=oracle["fps"], audio_hz=48_000)
            and len(model["assets"]) == len(model["tracks"]) == 2 and len(model["clips"]) == 302
            and len(model["titles"]) == 20, "Projet NTSC incomplet.")
    hashes = {"project.json": digest(manifest)}
    for index, asset in enumerate(model["assets"]):
        name = f"source-{index}.mkv"
        source = folder / name
        require(asset["path"] == name and not source.is_symlink() and source.is_file()
                and 0 < source.stat().st_size < 4 * 1024**2 and digest(source) == asset["fingerprint"],
                "Média du témoin absent ou remplacé.")
        hashes[name] = asset["fingerprint"]
    # Pour l'audio, retrouver la toute première image dont la borne de fin
    # tombe strictement après l'impulsion, y compris si elle précède le flash.
    requested = {0, PREROLL-1, frames-1}
    expected = []
    for track in range(2):
        for tick in range(60):
            frame = PREROLL + oracle["video_frames"][track][tick]
            sample = PCM + oracle["audio_samples"][track][tick]
            audio = ((sample+1)*5-1) // 8008
            requested.update((frame, audio))
            expected.append((track, tick, frame, sample, audio))
    data = subprocess.check_output([cli, "inspect", "--project", folder, "--frames",
                                    ",".join(map(str, sorted(requested))), "--json"], timeout=30)
    plans = {p["frame"]: p for p in trace_json(data)}
    require(set(plans) == requested and not plans[0]["video"] and not plans[PREROLL-1]["audio"]
            and plans[frames-1]["audio_end"] == PCM + oracle["samples"],
            "Préroulage ou plage utile du témoin invalide.")
    for track, tick, frame, sample, audio in expected:
        require(any(layer["track"] == track+1 and not layer["synthetic"]
                    and layer["source_frame"] == frame-PREROLL-7*track for layer in plans[frame]["video"]),
                f"Flash absent du plan {frame}.")
        require(any(span["track"] == track+1 and not span["synthetic"]
                    and span["start"] <= sample < span["end"]
                    and span["source_sample"] + sample - span["start"] == tick * 480_000
                    for span in plans[audio]["audio"]), f"Impulsion absente du plan {audio}.")
    require(digest(manifest) == hashes["project.json"], "Manifeste NTSC modifié à l'ouverture.")
    print("CLI · 60 images de préroulage puis 17 983 images utiles, 120 couples flash et impulsion.")
    return hashes


def verify_presentation(report, oracle, profile):
    require(validate_device(report["hardware"]) == profile[3], "Poste différent pour le témoin NTSC.")
    log = "\n".join(report["raw"])
    require("GM_FAIL" not in log and "qrc:/" not in log, "Échec de lecture du témoin.")
    single(log, "GM_END", "")
    require(single(log, "GM_BACKEND", r"(opengl|vulkan) cpu")[0] == profile[0], "Repli du témoin.")
    period, capacity, sent, heard = map(int, single(log, "GM_CLOCK", r"audio 0 0 (\d+) (\d+) (\d+) (\d+)"))
    require((period, capacity) == profile[1:3] and sent == heard == PCM + oracle["samples"],
            "Le témoin doit rester sur la même sortie audio pendant toute la lecture.")
    rows = [tuple(map(int, row.split())) for row in re.findall(r"\bGM_SWAP\b(.*)$", log, re.MULTILINE)]
    marks = {PREROLL+frame for track in oracle["video_frames"] for frame in track}
    previous = (initial_still(log), -1, -1, 0)
    for serial, frame, sample, ns in rows:
        require(serial > previous[0] and previous[1] < frame < PREROLL + oracle["frames"]
                and previous[2] <= sample <= sent and ns > previous[3], "Présentation NTSC non monotone.")
        marks.discard(frame)
        previous = serial, frame, sample, ns
    require(not marks and rows[0][1] < PREROLL and rows[-1][3] - rows[0][3] >= 599 * 10**9,
            "Témoin NTSC incomplet ou flash manqué.")
