"""Contrôle les versions annoncées avant la préparation et la vérification d’une livraison."""
from dataclasses import dataclass
from datetime import date
import re
import tomllib
import xml.etree.ElementTree as ET

from notices import ROOT

APP_ID = "io.github.ogen_technologies.genmoviemaker"
MANUALS = ("docs/GUIDE.md", "docs/QUICKSTART.md", "docs/EFFETS.md", "docs/PLAN.md")


@dataclass(frozen=True)
class Release:
    version: str
    day: date
    stable: bool


def release_info(root=ROOT):
    workspace = tomllib.loads((root / "Cargo.toml").read_text())["workspace"]
    version = workspace["package"]["version"]
    lock = tomllib.loads((root / "Cargo.lock").read_text())["package"]
    local = [(p["name"], p["version"]) for p in lock if "source" not in p]
    members = []
    for path in workspace["members"]:
        package = tomllib.loads((root / path / "Cargo.toml").read_text())["package"]
        if package["version"] != {"workspace": True}:
            raise SystemExit(f"{path}/Cargo.toml doit hériter de la version du workspace.")
        members.append((package["name"], version))
    if sorted(members) != sorted(local):
        raise SystemExit("Versions des composants locaux incohérentes dans Cargo.lock.")

    control = (root / "packaging/control").read_text()
    if re.findall(r"^Version:[ \t]*(\S+)[ \t]*$", control, re.MULTILINE) != [version]:
        raise SystemExit("Versions Cargo et Debian incohérentes.")
    metadata = ET.parse(root / "packaging" / (APP_ID + ".metainfo.xml"))
    license_id = workspace["package"]["license"]
    if license_id != "GPL-3.0-only" or metadata.findtext("project_license") != license_id:
        raise SystemExit("Licences incohérentes.")
    entry = metadata.find("releases/release")
    if entry is None or entry.get("version") != version or entry.get("type") not in {"development", "stable"}:
        raise SystemExit("Version ou statut AppStream incompatible.")
    # La version initialement réservée à la première stable conserve ses exigences.
    stable = entry.get("type") == "stable" or version == "1.0.0"
    return Release(version, date.fromisoformat(entry.attrib["date"]), stable)


def check_guides(version, root=ROOT):
    deb = f"genmovie-maker_{version}_amd64.deb"
    install = f"sha256sum -c {deb}.sha256 &&\nsudo apt install ./{deb}"
    for name in ("README.md", "README.en.md"):
        text = (root / name).read_text(encoding="utf-8")
        if not text.startswith(f"# GenMovie Maker {version}\n"):
            raise SystemExit(f"{name} doit annoncer la version {version}.")
        packages = set(re.findall(r"genmovie-maker_[^/\s`]+_amd64\.deb", text))
        if packages != {deb} or install not in text:
            raise SystemExit(f"Commande d’installation incohérente dans {name}.")
    for name in MANUALS:
        if not (root / name).read_text(encoding="utf-8").startswith(f"# GenMovie Maker {version} · "):
            raise SystemExit(f"Version incohérente dans {name}.")
    changelog = (root / "CHANGELOG.md").read_text(encoding="utf-8")
    latest = re.search(r"^## (\S+)", changelog, re.MULTILINE)
    if not latest or latest[1] != version:
        raise SystemExit("Première version de CHANGELOG.md incohérente.")


if __name__ == "__main__":
    release = release_info()
    check_guides(release.version)
    print(f"GenMovie Maker {release.version} · versions et guides concordants")
