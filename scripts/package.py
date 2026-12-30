"""Construit et valide un paquet local sans accès réseau ni installation."""
from pathlib import Path
from datetime import datetime, timezone
import argparse
import hashlib
import os
import shutil
import subprocess
import sys
import tempfile
import tomllib

sys.dont_write_bytecode = True
from notices import notices, ROOT
from sources import archive, checksum
import xml.etree.ElementTree as ET

APP_ID = "io.github.ogen_technologies.genmoviemaker"
DIST = ROOT / "dist"


def run(*args):
    subprocess.run(args, cwd=ROOT, check=True)


def publish(source):
    target = DIST / source.name
    if target.is_file() and not target.is_symlink() and source.read_bytes() == target.read_bytes():
        return target
    # Une construction ne doit jamais écraser une livraison existante.
    os.link(source, target)
    return target


def package(proof=None):
    if subprocess.check_output(["dpkg", "--print-architecture"], text=True).strip() != "amd64":
        raise SystemExit("Ce paquet cible Ubuntu amd64.")
    metadata = ROOT / "packaging" / (APP_ID + ".metainfo.xml")
    release = ET.parse(metadata).find("./releases/release")
    if proof is None and (release.get("type") == "stable" or release.get("version") == "1.0.0"):
        raise SystemExit("Une version stable requiert les mesures logicielles avec --proof.")
    day = datetime.fromisoformat(release.attrib["date"]).replace(tzinfo=timezone.utc)
    os.environ.setdefault("SOURCE_DATE_EPOCH", str(int(day.timestamp())))
    binaries = ROOT / os.environ.get('CARGO_TARGET_DIR', 'target') / 'release'
    packaging = ROOT / "packaging"
    DIST.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=DIST) as path:
        work = Path(path)
        prefix = "genmovie-maker-" + release.attrib["version"]
        src = work / (prefix + "-source.tar.gz")
        archive(src, prefix, int(day.timestamp()))
        before = checksum(src)
        if proof is None:
            run(sys.executable, ROOT / "scripts/release.py")
        else:
            # Une mesure est attachée aux exécutables exacts. La préparation
            # du paquet ne doit jamais les remplacer par une recompilation.
            from qualify import verify_software
            try:
                expected = verify_software(proof)["binaries"]
            except (ValueError, KeyError, TypeError, OSError, IndexError) as error:
                raise SystemExit(f"Qualification incomplète · {error}") from error
        stage = work / "root"
        usr = stage / "usr"
        share = usr / "share"
        docs = share / "doc/genmovie-maker"
        for folder in (stage / "DEBIAN", usr / "bin", share / "applications",
                       share / "icons/hicolor/scalable/apps", share / "metainfo", docs):
            folder.mkdir(parents=True, exist_ok=True)
        for command in ("genmovie-maker", "genmovie-render"):
            shutil.copy(binaries / command, usr / "bin" / command)
        if proof is not None:
            # Contrôler aussi les deux copies effectivement mises en paquet.
            for name in ("genmovie-maker", "genmovie-render"):
                if hashlib.sha256((usr / "bin" / name).read_bytes()).hexdigest() != expected[name]:
                    raise SystemExit(f"Exécutable différent de la version mesurée · {name}")
        launcher = share / "applications" / (APP_ID + ".desktop")
        shutil.copyfile(packaging / launcher.name, launcher)
        shutil.copyfile(ROOT / "desktop/qml/GenMovie.svg",
                        share / "icons/hicolor/scalable/apps" / (APP_ID + ".svg"))
        shutil.copyfile(packaging / (APP_ID + ".metainfo.xml"),
                        share / "metainfo" / (APP_ID + ".metainfo.xml"))
        notices(docs / "licences")
        (docs / "SOURCE.SHA256").write_text(before)
        shutil.copyfile(ROOT / "COPYING", docs / "COPYING")
        shutil.copyfile(ROOT / "README.md", docs / "README.md")
        shutil.copytree(ROOT / "docs", docs / "docs")
        (docs / "copyright").write_text(
            "GenMovie Maker · Copyright 2026 GenMovie Maker contributors · GPL-3.0-only. See COPYING.\n"
            "Third-party components and notices are listed in docs/DEPENDANCES.md and licences/.\n",
            encoding="utf-8")
        control = (packaging / "control").read_text(encoding="utf-8")
        size = sum(f.stat().st_size for f in usr.rglob("*") if f.is_file())
        (stage / "DEBIAN/control").write_text(control.rstrip()+f"\nInstalled-Size: {(size+1023)//1024}\n")
        version = next(line.split()[1] for line in control.splitlines() if line.startswith("Version:"))
        cargo = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]
        if release.attrib["version"] != version or version != cargo["version"]:
            raise SystemExit("Versions Cargo, AppStream et Debian incohérentes.")
        if ET.parse(metadata).findtext("project_license") != cargo["license"] or cargo["license"] != "GPL-3.0-only":
            raise SystemExit("Licences incohérentes.")
        run("desktop-file-validate", launcher)
        run("appstreamcli", "validate-tree", "--pedantic", "--no-net", stage)
        deb = work / f"genmovie-maker_{version}_amd64.deb"
        run("dpkg-deb", "--root-owner-group", "--build", stage, deb)
        run("dpkg-deb", "--info", deb)
        unpacked = work / "check"
        run("dpkg-deb", "--extract", deb, unpacked)
        for name in ("genmovie-maker", "genmovie-render"):
            run(unpacked / "usr/bin" / name, "--help")
        tool = unpacked / "usr/bin/genmovie-render"
        run(tool, "inspect", "--multitrack", "--frames", "99,100")
        app = unpacked / "usr/bin/genmovie-maker"
        linked = subprocess.check_output(["ldd", app], text=True)
        if "libQt6Test" in linked or "not found" in linked:
            raise SystemExit("Dépendance de test ou bibliothèque absente.")
        run(sys.executable, ROOT / "scripts/check-window.py", work / "shots", "--binary", app,
            "--demo", "multitrack", "--language", "en")
        src.unlink()
        archive(src, prefix, int(day.timestamp()))
        if checksum(src) != before:
            raise SystemExit("Les sources ont changé pendant la construction.")
        digest = hashlib.sha256(deb.read_bytes()).hexdigest()
        sums = work / (deb.name + ".sha256")
        sums.write_text(f"{digest}  {deb.name}\n")
        print(publish(deb).name, digest)
        publish(sums)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--proof", type=Path, help="Vérifier le paquet avec les mesures logicielles de cette version")
    package(parser.parse_args().proof)
