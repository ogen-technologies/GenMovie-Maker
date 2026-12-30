"""Lance l'application construite sur des écrans Qt hors écran isolés."""
from pathlib import Path
import argparse
import json
import os
import struct
import subprocess
import tempfile

root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser()
parser.add_argument("directory", type=Path)
parser.add_argument("--language", choices=["fr","en"], default="fr")
parser.add_argument("--demo", choices=["motion","multitrack","demo","portrait"], default="motion")
parser.add_argument("--binary", type=Path,
                    default=root / os.environ.get('CARGO_TARGET_DIR', 'target') / 'release/genmovie-maker')
args = parser.parse_args()
args.directory.mkdir(parents=True, exist_ok=True)
with tempfile.TemporaryDirectory(prefix="genmovie-display-") as name:
    for w,h,scale in [(680,450,1),(1440,940,1),(1100,700,1),(1366,768,1),(1366,768,1.25),(1100,700,1.5),(1540,980,1)]:
        work = Path(name)
        config = work / 'screen.json'
        prefix = f"{w}x{h}-{scale}"
        config.write_text(json.dumps({'screens':[{'name':'Studio','width':round((w+80)*scale),
          'height':round((h+100)*scale),'logicalDpi':96,'logicalBaseDpi':96,'dpr':1.0}]}))
        env = dict(os.environ, XDG_CONFIG_HOME=str(work / prefix), XDG_CACHE_HOME=str(work / 'cache'), XDG_STATE_HOME=str(work / 'state'),
                   QT_QPA_PLATFORM='offscreen:configfile='+str(config),QT_SCALE_FACTOR=str(scale),
                   QT_QUICK_BACKEND='software',QML_DISABLE_DISK_CACHE='1')
        image = args.directory / (prefix+'.png')
        process = subprocess.run([args.binary, "--"+args.demo, "--language", args.language, "--screenshot", image],
                                 env=env, timeout=15, capture_output=True, text=True)
        if process.stderr:
            print(process.stderr)
        process.check_returncode()
        if 'qrc:/' in process.stderr:
            raise SystemExit("Avertissement QML pour " + prefix)
        with image.open('rb') as f:
            pixels = struct.unpack('>II',f.read(24)[16:])
        print(prefix, *pixels)
        if any(abs(a-b*scale)>1 for a,b in zip(pixels,(w,h))):
            raise SystemExit("Dimensions inattendues pour " + prefix)
