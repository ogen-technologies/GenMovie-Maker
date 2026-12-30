"""Construit les exécutables avec chemins de compilation neutralisés."""
from pathlib import Path
import argparse
import os
import shlex
import shutil
import subprocess

root = Path(__file__).resolve().parents[1]
cargo = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")).resolve()


def build_env():
    env = dict(os.environ)
    # qt-build-utils lance rcc avec un environnement vide. Le format 1
    # omet la date des ressources, notamment celle du catalogue régénéré.
    # Restreindre la compression à zlib pour ce format de ressources.
    env["CXX_QT_AUTORCC_OPTIONS"] = "--format-version:1:--no-zstd"
    sdk = env.get("QMAKE") or shutil.which("qmake6")
    if not sdk:
        raise SystemExit("Définir QMAKE avec le chemin vers qmake6.")
    headers = subprocess.check_output([sdk, "-query", "QT_INSTALL_HEADERS"], text=True).strip()
    target = (root / env.get("CARGO_TARGET_DIR", "target")).resolve()
    maps = [(str(Path.home()), "local"), (str(root), "genmovie"), (str(cargo), "cargo"),
            (headers, "qt"), (str(target), "build")]
    flags = shlex.split(env.get("RUSTFLAGS", ""))
    if env.get("CARGO_ENCODED_RUSTFLAGS"):
        flags = env["CARGO_ENCODED_RUSTFLAGS"].split("\x1f")
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(
        flags + [f"--remap-path-prefix={src}={dest}" for src, dest in maps])
    env["CC_SHELL_ESCAPED_FLAGS"] = "1"
    env["CXXFLAGS"] = env.get("CXXFLAGS", "") + " -DQT_NO_DEBUG " + shlex.join(
        [f"-ffile-prefix-map={src}={dest}" for src, dest in maps])
    return env


def build(validation):
    env = build_env()
    args = ["cargo", "build", "--offline", "--locked", "--release"]
    # Cargo unifie les fonctionnalités des dépendances communes dans un
    # même appel. Conserver la CLI de production pour toutes les mesures.
    subprocess.run([*args, "--workspace"], cwd=root, env=env, check=True)
    if validation:
        subprocess.run([*args, "-p", "genmovie-maker", "--features", "native-validation"],
                       cwd=root, env=env, check=True)
    for command in ["genmovie-maker", "genmovie-render"]:
        executable = root / env.get("CARGO_TARGET_DIR", "target") / "release" / command
        data = executable.read_bytes()
        forbidden = (b"/home/", b"/tmp/", b"/Users/", str(root).encode(), str(cargo).encode())
        if any(p in data for p in forbidden):
            raise SystemExit("Chemin de développement trouvé dans " + command)
        print(command, len(data), "octets")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--validation", action="store_true", help="Inclure le pilote Qt de test")
    build(parser.parse_args().validation)
