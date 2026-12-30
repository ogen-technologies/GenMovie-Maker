"""Génération locale de données synthétiques dans un dossier neuf."""
import argparse
from pathlib import Path
import shutil
import subprocess

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("destination", type=Path)
dest = parser.parse_args().destination
if not shutil.which("ffmpeg"):
    raise SystemExit("FFmpeg est requis.")
dest.mkdir(parents=True, exist_ok=False)
shutil.copyfile(Path(__file__).resolve().parent / "fixtures/cas.json", dest / "cas.json")
for name, source in [("plan-a", "testsrc2"), ("plan-b", "smptebars")]:
    subprocess.run(["ffmpeg", "-nostdin", "-v", "error", "-n",
                    "-f", "lavfi", "-i", f"{source}=size=640x360:rate=25:duration=5",
                    "-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo:d=5",
                    "-c:v", "ffv1", "-threads", "2", "-pix_fmt", "yuv420p",
                    "-c:a", "pcm_s16le", str(dest / (name + ".mkv"))], check=True)
print("Données de diagnostic prêtes dans", dest)
