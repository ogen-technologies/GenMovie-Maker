"""Simule le cycle Debian dans une racine jetable, sans installation système.

Le paquet de test reprend tous les fichiers du paquet local. Seuls les
propriétaires d'archive sont ramenés à l'utilisateur courant pour que dpkg
puisse écrire dans le répertoire temporaire sans privilèges.
"""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import tomllib
from native_capture import LIBRARY_SHA256

ROOT = Path(__file__).resolve().parents[1]
DIST = ROOT / "dist"
PACKAGE = "genmovie-maker"
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"]
ROUND_TRIP = ("0.11.0", "0.11.1", "0.12.0")
PREVIOUS = ("0.4.0", "0.7.0", "0.8.0", "0.9.0", "0.10.0", *ROUND_TRIP)
LIBRARY_PROBES = (55, 94, 260, 775, 1125, 1425)


def run(*cmd):
    result = subprocess.run(cmd, check=False, capture_output=True, timeout=60)
    if result.returncode:
        raise SystemExit(result.stderr.decode(errors="replace")[-2000:] or f"Échec de {cmd[0]}")
    return result.stdout


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def local_package(work, version):
    deb = DIST / f"{PACKAGE}_{version}_amd64.deb"
    if deb.is_symlink() or deb.with_suffix(".deb.sha256").read_text().strip() != f"{digest(deb)}  {deb.name}":
        raise SystemExit("Empreinte du paquet incorrecte")
    tree = work / version
    run("dpkg-deb", "--raw-extract", deb, tree)
    # Le test ne doit jamais exécuter de script de maintenance.
    if set((tree / "DEBIAN").iterdir()) != {tree / "DEBIAN/control"}:
        raise SystemExit("Le test exige un paquet sans scripts ni déclencheurs")
    if any(p.is_symlink() for p in tree.rglob("*")):
        raise SystemExit("Lien inattendu dans le paquet")
    if run("dpkg-deb", "-f", deb, "Package").strip() != PACKAGE.encode():
        raise SystemExit("Identité du paquet incorrecte")
    if run("dpkg-deb", "-f", deb, "Version").strip() != version.encode():
        raise SystemExit("Version du paquet incorrecte")
    copy = work / (version + ".deb")
    run("dpkg-deb", "-Znone", "--build", tree, copy)
    return copy, tree


def database(db, packages):
    # Lire les versions et les listes de fichiers des dépendances sur l'hôte.
    # Dans la racine isolée, dpkg n'écrit que dans sa propre base.
    info = db / "info"
    info.mkdir(parents=True)
    names = set()
    for deb in packages:
        deps = run("dpkg-deb", "-f", deb, "Depends").decode()
        names.update(dep.split()[0] for dep in deps.split(","))
    (db / "status").write_bytes(run("dpkg-query", "-s", *sorted(names)))
    for name in sorted(names):
        binary = run("dpkg-query", "-W", "-f=${binary:Package}", name).decode()
        (info / (binary + ".list")).write_bytes(run("dpkg-query", "-L", name))


def prepare_library(cli, project, version, library):
    # Même une inspection peut créer un verrou. Seule la copie jetable
    # est transmise au moteur des deux versions.
    if library.is_symlink() or not library.is_file() or digest(library) != LIBRARY_SHA256:
        raise SystemExit(f"Projet Bibliothèque du paquet {version} absent ou modifié")
    source = project.with_name("Bibliothèque historique") if version in ROUND_TRIP else project
    source.mkdir()
    manifest = source / "project.json"
    manifest.write_bytes(library.read_bytes())
    if digest(manifest) != LIBRARY_SHA256:
        raise SystemExit("La copie du projet Bibliothèque a changé")
    if source != project:
        # Le manifeste essayé doit avoir été enregistré par le binaire précédent.
        run(cli, "init", "--project", source, "--output", project)
        saved = json.loads((project / "project.json").read_bytes())
        if saved["schema"] != 7 or saved != json.loads(manifest.read_bytes()) or digest(manifest) != LIBRARY_SHA256:
            raise SystemExit(f"La {version} a modifié les données de la Bibliothèque")


def inspect_library(cli, project):
    frames = list(range(25, 1500, 50))
    plans = json.loads(run(cli, "inspect", "--project", project, "--json",
                           "--frames", ",".join(map(str, frames))))
    if [plan["frame"] for plan in plans] != frames:
        raise SystemExit("Inspection Bibliothèque incomplète")
    return plans


def library_pixels(cli, project, work):
    # Deux instants du panoramique, entrée du titre, vibrance, grain et
    # trame d'impression. Un seul PPM temporaire à la fois, sans Qt.
    output = work / "image.ppm"
    header = b"P6\n960 540\n255\n"
    pixels = {}
    for frame in LIBRARY_PROBES:
        run(cli, "frame", "--project", project, "--start", str(frame), "--output", output)
        with output.open("rb") as stream:
            if stream.read(len(header)) != header or output.stat().st_size != len(header) + 960 * 540 * 3:
                raise SystemExit(f"Image Bibliothèque invalide à la position {frame}")
            pixels[frame] = hashlib.file_digest(stream, "sha256").hexdigest()
        output.unlink()
    if len(set(pixels.values())) != len(pixels):
        raise SystemExit("Images distinctes attendues dans la Bibliothèque")
    return pixels


def upgrade(previous_version):
    with tempfile.TemporaryDirectory(prefix="genmovie-dpkg-") as directory:
        work = Path(directory)
        tree = work / "test"
        db = tree / "var/lib/dpkg"
        previous, _ = local_package(work, previous_version)
        current, reference = local_package(work, VERSION)
        database(db, [previous, current])
        dpkg = ["dpkg", f"--root={tree}", f"--admindir={db}", f"--log={work/'dpkg.log'}",
                "--force-not-root", "--no-triggers"]
        run(*dpkg, "--install", previous)
        cli = tree / "usr/bin/genmovie-render"
        project = tree / "home/test/Film source"
        project.parent.mkdir(parents=True)
        plans = pixels = None
        if previous_version in ("0.10.0", *ROUND_TRIP):
            prepare_library(cli, project, previous_version,
                            tree / "usr/share/doc/genmovie-maker/docs/Bibliotheque.json")
            plans = inspect_library(cli, project)
            if previous_version in ROUND_TRIP:
                pixels = library_pixels(cli, project, work)
        else:
            run(cli, "init", "--multitrack", "--output", project)
        original = {p.name: digest(p) for p in project.iterdir() if p.is_file()}
        run(*dpkg, "--install", current)
        for src in (reference / "usr").rglob("*"):
            if src.is_file() and digest(src) != digest(tree / src.relative_to(reference)):
                raise SystemExit(f"Écart du paquet installé pour {src.name}")
        if pixels is not None:
            current_pixels = library_pixels(cli, project, work)
            for frame, expected in pixels.items():
                if current_pixels[frame] != expected:
                    raise SystemExit(f"Rendu RVB différent à l’image {frame} de la Bibliothèque")
        clone = project.with_name("Copie verticale")
        run(cli, "init", "--project", project, "--variant", "1080x1920", "--output", clone)
        copy = digest(clone / "project.json")
        run(*dpkg, "--purge", PACKAGE)
        if any(p.is_file() for p in (tree / "usr").rglob("*")):
            raise SystemExit("Fichiers résiduels du paquet dans la racine temporaire")
        if original != {p.name: digest(p) for p in project.iterdir() if p.is_file()} or copy != digest(clone / "project.json"):
            raise SystemExit("Un projet a été modifié lors de la mise à niveau ou du retrait")
        run(*dpkg, "--install", current)
        if digest(cli) != digest(reference / "usr/bin/genmovie-render"):
            raise SystemExit("CLI différente après réinstallation")
        if plans is not None and inspect_library(cli, project) != plans:
            raise SystemExit("Les plans de rendu de la Bibliothèque ont changé")
        for path, expected in ((project, original["project.json"]), (clone, copy)):
            run(cli, "inspect", "--project", path, "--frames", "0")
            if digest(path / "project.json") != expected:
                raise SystemExit("Un projet a été modifié après réinstallation")
        print(f"Simulation dpkg {previous_version} → {VERSION} → retrait → réinstallation."
              f" Deux projets conservés. SHA-256 du projet initial {original['project.json']}.")
        if pixels is not None:
            print("Bibliothèque · 30 plans identiques · empreintes SHA-256 RVB avant et après",
                  json.dumps(pixels, sort_keys=True))


if __name__ == "__main__":
    if os.geteuid() == 0:
        raise SystemExit("Lancer sans privilèges administrateur")
    for version in PREVIOUS:
        upgrade(version)
