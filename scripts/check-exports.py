"""Rejoue le cas de blocage en série. Un seul MP4 temporaire à la fois."""
from pathlib import Path
import hashlib
import json
import os
import subprocess
import tempfile
import time

root = Path(__file__).resolve().parents[1]
cli = root / os.environ.get("CARGO_TARGET_DIR","target") / "release/genmovie-render"
with tempfile.TemporaryDirectory(prefix="genmovie-exports-") as name:
    work = Path(name)
    hashes = set()
    measurements = []
    for i in range(10):
        output = work / "Mouvement.mp4"
        begin = time.monotonic()
        receipt = json.loads(subprocess.check_output(
            [cli, "export", "--motion", "--output", output, "--json"], timeout=160))
        elapsed = time.monotonic() - begin
        result = subprocess.check_output(["ffprobe","-v","error","-count_frames","-show_streams",
                                         "-of","json",output])
        tracks = json.loads(result)["streams"]
        video, audio = tracks
        if not (video["codec_name"]=="h264" and video["nb_read_frames"]=="200"
                and video["width"]==1920 and video["height"]==1080
                and audio["codec_name"]=="aac" and audio["channels"]==2
                and audio["sample_rate"]=="48000"
                and all(abs(float(stream["duration"])-8)<0.03 for stream in tracks)):
            raise SystemExit("Sortie incomplète")
        report = receipt["report"]
        sound = report["audio"]
        if not (receipt["start"] == 0 and receipt["end"] == 200 and report["frames"] == 200
                and report["bytes"] == output.stat().st_size and report["elapsed_us"] > 0
                and report["render_fps"] > 0 and report["peak_rss_bytes"] > 0
                and abs(report["duration_us"]-8_000_000) < 30_000
                and report["video_codec"] == video["codec_name"] and sound["codec"] == audio["codec_name"]
                and sound["hz"] == 48_000 and sound["channels"] == 2 and sound["pcm_frames"] == 384_000):
            raise SystemExit("Rapport d’export incohérent avec le MP4 décodé")
        with output.open("rb") as stream:
            digest = hashlib.file_digest(stream,"sha256").hexdigest()
        print(f"{i+1:02} {elapsed:.3f} s {output.stat().st_size} octets {digest}", flush=True)
        hashes.add(digest)
        measurements.append(dict(seconds=round(elapsed, 6), bytes=output.stat().st_size,
                                 sha256=digest, frames=int(video["nb_read_frames"]),
                                 duration=[float(s["duration"]) for s in tracks], report=report))
        output.unlink()
        if list(work.iterdir()):
            raise SystemExit("Résidu après publication")
    print(f"10 rendus décodés, {len(hashes)} empreinte(s) SHA-256.")
    if os.getenv("GENMOVIE_PROOF"):
        with (Path(os.environ["GENMOVIE_PROOF"]) / "exports.json").open("x") as stream:
            json.dump(dict(cli=hashlib.sha256(cli.read_bytes()).hexdigest(),
                           renders=measurements), stream, indent=2)
