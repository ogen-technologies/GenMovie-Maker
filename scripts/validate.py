"""Rejoue les contrôles du workspace en série dans une seule cible Cargo."""
from pathlib import Path
import json
import os
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
from measurements import ntsc_media, single, trace_json
from release import build_env

root=Path(__file__).resolve().parents[1]
proof = os.getenv("GENMOVIE_PROOF")
def output(flag, filename):
    return [flag, str(Path(proof)/filename)] if proof else []
def run(*argv):
    print("+", *argv, flush=True)
    subprocess.run(argv, cwd=root, check=True)


def measure_ntsc(fixture=None):
    print("+ témoin NTSC · 10 min, deux pistes compressées", flush=True)
    env = build_env()
    env.pop("GENMOVIE_NTSC_FIXTURE", None)
    if fixture is not None:
        env["GENMOVIE_NTSC_FIXTURE"] = str(fixture.absolute())
    test = subprocess.run(["cargo", "test", "--release", "--locked", "--offline",
                           "-p", "gm-media", "--test", "ntsc_media", "--",
                           "--ignored", "--test-threads=1", "--nocapture"],
                          cwd=root, env=env, text=True, stdout=subprocess.PIPE,
                          stderr=subprocess.STDOUT)
    if test.returncode:
        print(test.stdout[-2500:], file=sys.stderr)
        test.check_returncode()
    payload, = single(test.stdout, "GM_NTSC", r"(\{.*\})")
    data = trace_json(payload)
    offsets = ntsc_media(data)
    if fixture is not None:
        from ntsc_fixture import check_project
        cli = root / env.get("CARGO_TARGET_DIR", "target") / "release/genmovie-render"
        check_project(fixture, cli, data)
    if proof:
        with (Path(proof) / "ntsc.json").open("x", encoding="utf-8") as stream:
            json.dump(data, stream, separators=(",", ":"), allow_nan=False)
    else:
        print("GM_NTSC", payload)
    print(f"NTSC CPU · {data['frames']} images · {data['samples']} trames PCM"
          f" · {data['source_bytes']} octets sources · {data['elapsed_us']/1e6:.3f} s de traitement"
          f" · 120 écarts absolus A/V (ms) {offsets}", flush=True)


def tests():
    run(sys.executable, "scripts/check-i18n.py")
    run(sys.executable, "-B", "scripts/test_qualification.py")
    run("cargo", "fmt", "--all", "--", "--check")
    run("cargo", "clippy", "--locked", "--offline", "--workspace", "--all-features",
        "--all-targets", "--", "-D", "warnings")
    run("cargo", "test", "--locked", "--offline", "--workspace")
    run("cargo", "test", "--locked", "--offline", "-p", "gm-media", "--lib",
        "--", "--ignored", "--test-threads=1", "--nocapture")
    print("+ mesure UHD à cadence variable", flush=True)
    subprocess.run(["cargo", "test", "--release", "--locked", "--offline", "-p", "gm-media",
                    "--test", "scrub", "--", "--ignored", "--nocapture"],
                   cwd=root, env=build_env(), check=True)
    subprocess.run(["cargo", "test", "--release", "--locked", "--offline", "-p", "gm-composite",
                    "--lib", "measure_", "--", "--ignored", "--test-threads=1", "--nocapture"],
                   cwd=root, env=build_env(), check=True)
    run(sys.executable, "scripts/release.py", "--validation")
    if "--full" in sys.argv:
        with tempfile.TemporaryDirectory(prefix="genmovie-ntsc-") as work:
            measure_ntsc(Path(work) / "Synchronisation")


def prepare(part=None):
    if part is None or part == "tests":
        tests()
    # La phase de tests a déjà construit le pilote. Ne pas rouvrir Cargo
    # pendant les passages qui vérifient son empreinte avant et après.
    studio = root / os.environ.get("CARGO_TARGET_DIR", "target") / "release/genmovie-maker"
    if part is None or part == "gestures":
        run(sys.executable, "-B", "scripts/check-native.py", "--driver", studio, "--gestures-only")
    if part is None or part == "films":
        run(sys.executable, "-B", "scripts/check-native.py", "--driver", studio, "--pixels-only")
    if part is None or part == "scrub":
        if "--full" in sys.argv:
            run(sys.executable, "-B", "scripts/check-scrub.py", "--driver", studio,
                "--uhd", *output("--trace", "scrub.csv"))
    if part is None:
        run(sys.executable, "scripts/release.py")


def finish():
    if "--full" in sys.argv:
        run(sys.executable, "-B", "scripts/check-playback.py", "--compressed", *output("--report", "playback.json"))
    with tempfile.TemporaryDirectory(prefix='genmovie-screens-') as name:
        run(sys.executable, "scripts/check-window.py", name)
        run(sys.executable, "scripts/check-window.py", str(Path(name)/"en"),"--demo","multitrack","--language","en")
        run(sys.executable, "scripts/check-window.py", str(Path(name)/"portrait"),"--demo","portrait")
    if "--full" in sys.argv:
        run(sys.executable,"scripts/check-exports.py")
    run(sys.executable,"scripts/distribution.py","--source-only")


if __name__ == "__main__":
    if "--finish" not in sys.argv:
        prepare(sys.argv[sys.argv.index("--part")+1] if "--part" in sys.argv else None)
    if "--prepare" not in sys.argv:
        finish()
