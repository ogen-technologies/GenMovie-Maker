"""Contrôle du catalogue Qt sans modifier les sources du studio."""
import os
from pathlib import Path
import re
import subprocess
import tempfile
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[1]
TOOL = Path("/usr/lib/qt6/bin/lupdate")
LUPDATE = os.environ.get("LUPDATE", str(TOOL) if TOOL.is_file() else "lupdate")


def catalog(path, check=False):
    keys = set()
    for context in ET.parse(path).findall("context"):
        for message in context.findall("message"):
            source = message.findtext("source")
            key = context.findtext("name"), source
            if key in keys:
                raise SystemExit(f"Message dupliqué {key}")
            keys.add(key)
            if check:
                translation = message.find("translation")
                if translation is None or translation.get("type") or not translation.text:
                    raise SystemExit(f"Traduction incomplète {key}")
                if sorted(re.findall(r"%[1-9]\d*",source)) != sorted(re.findall(r"%[1-9]\d*",translation.text)):
                    raise SystemExit(f"Arguments de traduction différents {key}")
    return keys


with tempfile.TemporaryDirectory(prefix="gm-i18n-") as directory:
    path = Path(directory) / "sources.ts"
    subprocess.run([LUPDATE, "desktop/qml", "-silent", "-locations", "none",
                    "-source-language", "fr", "-target-language", "en", "-ts", path],
                   cwd=ROOT, check=True)
    expected = catalog(path)
    actual = catalog(ROOT / "desktop/i18n/en.ts", True)
    if actual != expected:
        raise SystemExit(f"Catalogue à actualiser {sorted(expected ^ actual)[:8]}")
    print(f"Qt Linguist · {len(actual)} messages anglais et arguments vérifiés")
