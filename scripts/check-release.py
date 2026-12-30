"""Contrôle croisé du paquet Debian, des sources locales et de leur archive."""
import argparse
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile

sys.dont_write_bytecode = True
from sources import ROOT, checksum, documentation, inputs
from release_info import release_info, check_guides
from signature import verify_signature


def require(condition, message):
    if not condition:
        raise SystemExit(message)


def verify(work, test, dist, signer):
    release = release_info()
    version = release.version
    check_guides(version)
    prefix = "genmovie-maker-" + version
    archive = dist / (prefix + "-source.tar.gz")
    deb = dist / f"genmovie-maker_{version}_amd64.deb"
    sums = dist / (prefix + "-SHA256SUMS")
    for path in (deb, archive, sums):
        require(path.is_file() and not path.is_symlink(), f"Fichier manquant ou lien interdit {path.name}")
    signed = sums.with_name(sums.name + ".asc")
    if release.stable or signed.exists() or signed.is_symlink() or signer:
        require(signer, "Fournir l’empreinte publique du signataire attendu avec --signer.")
        verify_signature(sums, signer)
    source_hash = checksum(archive)
    require(sums.read_text() == checksum(deb) + source_hash, "Empreintes de la livraison incohérentes")
    require(subprocess.check_output(["dpkg-deb", "-f", deb, "Version"], text=True).strip() == version,
            "Version interne du paquet incompatible.")
    pkg = work / "package"
    subprocess.run(["dpkg-deb", "--extract", deb, pkg], check=True)
    docs = pkg / "usr/share/doc/genmovie-maker"
    require(not any(p.is_symlink() for p in pkg.rglob("*")), "Lien interdit dans le paquet")
    for name in documentation():
        require((docs / name).is_file() and not (docs / name).is_symlink()
                and (docs / name).read_bytes() == (ROOT / name).read_bytes(),
                f"Documentation manquante ou différente dans le paquet · {name}")
    proof = docs / "SOURCE.SHA256"
    require(proof.read_text() == source_hash, "La construction vise une autre archive")
    binaries = ROOT / os.environ.get("CARGO_TARGET_DIR", "target") / "release"
    for name in ("genmovie-maker", "genmovie-render"):
        exe = pkg / "usr/bin" / name
        require(exe.is_file() and not exe.is_symlink(), f"Exécutable absent {name}")
        data = exe.read_bytes()
        require(not any(p in data for p in (b"/home/", b"/tmp/", b"/Users/")),
                f"Chemin de développement dans {name}")
        local = binaries / name
        require(local.is_file() and not local.is_symlink() and data == local.read_bytes(),
                f"Le binaire de livraison manque ou diffère du paquet pour {name}")
        print(name, len(data), "octets contrôlés", flush=True)

    # Refuser tout contenu supplémentaire et comparer avant d'exécuter quoi
    # que ce soit de l'archive, y compris un script Cargo ou un script Python.
    expected = {p.relative_to(ROOT): p for p in inputs()}
    seen = set()
    with tarfile.open(archive, "r:gz") as tar:
        for member in tar:
            relative = Path(member.name)
            require(member.isfile() and relative.is_relative_to(prefix),
                    f"Entrée inattendue dans l’archive {relative}")
            relative = relative.relative_to(prefix)
            require(relative in expected and relative not in seen,
                    f"Fichier supplémentaire ou dupliqué {relative}")
            path = expected[relative]
            require(member.size == path.stat().st_size, f"Longueur différente pour {relative}")
            with tar.extractfile(member) as content:
                require(content.read() == path.read_bytes(), f"Contenu différent pour {relative}")
            seen.add(relative)
            tar.extract(member, work, filter="data")
    require(seen == set(expected), "Archive incomplète")
    print("Paquet et archive concordants,", len(seen), "fichiers sources identiques.", flush=True)
    if test:
        env = dict(os.environ)
        env["CARGO_TARGET_DIR"] = str((ROOT / env.get("CARGO_TARGET_DIR", "target")).resolve())
        for cmd in [[sys.executable, "scripts/check-i18n.py"],
                    ["cargo", "test", "--offline", "--locked", "--workspace"]]:
            subprocess.run(cmd, check=True, env=env, cwd=work / prefix)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--test-source", action="store_true", help="Tester depuis l’archive extraite")
    parser.add_argument("--dist", type=Path, default=ROOT/"dist", help="Répertoire local de la livraison")
    parser.add_argument("--signer", help="Empreinte OpenPGP complète attendue, obtenue indépendamment")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="genmovie-verification-") as directory:
        verify(Path(directory), args.test_source, args.dist, args.signer)
