"""Archive autonome déterministe et empreinte commune au paquet et aux sources."""
import gzip
import hashlib
from pathlib import Path
import subprocess
import tarfile
import tempfile

from notices import ROOT

# Liste positive. Ne jamais inclure les projets, caches, captures d'utilisateur
# ou archives de versions précédentes dans une distribution.
GUIDES = ("README.md", "README.en.md", "CONTRIBUTING.md", "CHANGELOG.md")
TOP = ("Cargo.toml", "Cargo.lock", "rust-toolchain.toml", *GUIDES, "COPYING", "run.sh", ".gitignore")
SOURCES = ("core","store","composite","media","desktop","render-cli","resources","packaging","docs","scripts")
EXTENSIONS = {".toml",".rs",".cpp",".h",".qml",".js",".svg",".ts",".frag",".qsb",".vert",".json",
              ".py",".md",".txt",".png",".ttf",".xml",".desktop"}
def inputs():
    for name in TOP:
        yield ROOT/name
    for name in SOURCES:
        for path in sorted((ROOT/name).rglob("*")):
            if path.is_symlink():
                raise SystemExit(f"Lien interdit dans les sources {path.name}")
            if path.is_file() and (path.suffix in EXTENSIONS or path.name=="control"):
                yield path

def documentation():
    """Conserver les chemins relatifs des guides et les seuls fichiers distribués."""
    for path in inputs():
        relative = path.relative_to(ROOT)
        if relative.parts[0] == "docs" or str(relative) in (*GUIDES, "COPYING"):
            yield relative


def archive(target, prefix, epoch):
    with target.open("xb") as file, gzip.GzipFile(filename="", fileobj=file, mode="wb",mtime=epoch) as zipfile:
        with tarfile.open(fileobj=zipfile,mode="w|") as tar:
            for path in inputs():
                if path.is_symlink() or not path.is_file():
                    raise SystemExit(f"Source invalide {path.name}")
                if path.suffix not in {".png",".ttf"} and str(Path.home()).encode()+b"/" in path.read_bytes():
                    raise SystemExit(f"Chemin personnel dans {path.name}")
                info = tar.gettarinfo(str(path), str(Path(prefix)/path.relative_to(ROOT)))
                if not info.isfile():
                    raise SystemExit(f"Source non ordinaire {path.name}")
                info.uid = info.gid = 0
                info.uname = info.gname = "root"
                info.mtime=epoch
                info.mode=0o755 if path.name=="run.sh" else 0o644
                with path.open("rb") as src:
                    tar.addfile(info,src)
    # Vérification depuis les seules sources incluses. Réutilise la même
    # cible si l'intégrateur fournit CARGO_TARGET_DIR.
    with tempfile.TemporaryDirectory(prefix="genmovie-source-") as name:
        with tarfile.open(target) as tar:
            tar.extractall(name,filter="data")
        extracted=Path(name)/prefix
        subprocess.run(["cargo","metadata","--offline","--locked","--format-version","1"],
                       cwd=extracted,check=True,stdout=subprocess.DEVNULL)
        for needed in ["scripts/fixtures/cas.json","store/tests/horizon-v1.json","store/tests/mouvement-v2.json","store/tests/superposition-v3.json","store/tests/portrait-v4.json","desktop/i18n/en.ts","desktop/qml/Timecode.js"]:
            if not (extracted/needed).is_file():
                raise SystemExit(f"Ressource absente {needed}")


def checksum(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest() + "  " + path.name + "\n"
