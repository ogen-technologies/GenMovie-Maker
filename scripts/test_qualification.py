"""Cas négatifs de qualification, sans fenêtre, clé privée ou matériel."""
import copy
import csv
from fractions import Fraction
import json
import shutil
import subprocess
import tomllib
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

import qualify
import validate
from measurements import playback, check_rate, budget_ms, ntsc_media, trace_json
from measurements import SCRUB_HEADER, preview_phases, check_phases
from native_profile import validate_device
from native_capture import av_errors, compare_pixels, physical_offsets, visible_on_screen
from ntsc_fixture import PREROLL, PCM, verify_presentation
from qualify import verify_exports, verify_films, verify_playback
from signature import check_signer, verify_signature
from release_info import APP_ID, MANUALS, ROOT, check_guides, release_info


def trace(n, gap=0, errors=0, backend="cpu", seed=0):
    return "\n".join(["GM_STILL 1 0", f"GM_BACKEND vulkan {backend}",
                      *(f"GM_SWAP {i+2} {i} {i*1920} {i*40000000+1+(i%5)*seed}" for i in range(50+n)),
                      f"GM_CLOCK audio {gap} {errors} 480 3840 2976000 2976000",
                      "qml: GM_END"])


def device(index):
    profile = dict(kernel="test", arch="x86_64", boot="f"*64, pci="0000:00:02.0",
                   vendor="0x8086", device="0x1111", driver="i915", qpa="wayland",
                   session="wayland", screens={"test": "a"*64}, ac=[1], governor="test")
    return dict(profile=profile, render=dict(pci=profile["pci"], driver="i915", client=str(index),
                                            engine="drm-engine-render", start=1, end=2))


def playback_report(expected, backend="cpu", index=0):
    log = trace(1500, backend=backend, seed=index)
    start = (1 + index*65)*10**9
    stats = dict(playback(log, 60, True)[0], compressed=True, binaries=expected,
                 hardware=device(index), started_ns=start, finished_ns=start+63*10**9, process_s=63.0)
    return dict(raw=log.splitlines(), stats=stats, campaign=qualify.identity(dict(binaries=expected)))


def fixture_ntsc():
    # Oracle rationnel des positions attendues. Les tailles et le temps sont
    # des entrées de test isolées, aucun de ces nombres n’est un relevé.
    flashes = [round(Fraction(t*30_000, 1_001)) for t in range(0, 600, 10)]
    impulses = [t*48_000 for t in range(0, 600, 10)]
    return dict(seconds=600, fps=[30_000, 1_001], hz=48_000, tracks=2, cuts=300, titles=20,
                frames=17_983, samples=28_801_572, elapsed_us=1, source_bytes=128,
                video_frames=[flashes, [f+7 for f in flashes]],
                audio_samples=[impulses, [a+11_451 for a in impulses]], max_abs_fifths=4527)


class TestRelease(unittest.TestCase):
    def test_workspace_and_public_instructions(self):
        release = release_info()
        self.assertEqual(release.version, qualify.VERSION)
        check_guides(release.version)

    def test_version_drift_is_rejected(self):
        version = release_info().version
        meta = f"packaging/{APP_ID}.metainfo.xml"
        members = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["members"]
        with TemporaryDirectory() as work:
            root = Path(work)
            for name in ("Cargo.toml", "Cargo.lock", "packaging/control", meta,
                         "README.md", "README.en.md", "CHANGELOG.md", *MANUALS,
                         *(f"{m}/Cargo.toml" for m in members)):
                (root / name).parent.mkdir(exist_ok=True, parents=True)
                shutil.copyfile(ROOT / name, root / name)
            self.assertEqual(release_info(root).version, version)
            check_guides(version, root)
            for name, old, new in (("Cargo.lock", f'version = "{version}"', 'version = "99.0.0"'),
                                   (f"{members[0]}/Cargo.toml", "version.workspace = true", 'version = "99.0.0"'),
                                   ("packaging/control", f"Version: {version}", "Version: 99.0.0"),
                                   (meta, f'version="{version}"', 'version="99.0.0"'),
                                   ("README.md", f"_{version}_amd64.deb", "_99.0.0_amd64.deb"),
                                   ("README.en.md", f"Maker {version}", "Maker 99.0.0"),
                                   ("README.en.md", "sha256sum -c", "sha256sum"),
                                   ("docs/GUIDE.md", f"Maker {version}", "Maker 99.0.0"),
                                   ("CHANGELOG.md", f"## {version}", "## 99.0.0")):
                with self.subTest(file=name):
                    path = root / name
                    original = path.read_text()
                    self.assertIn(old, original)
                    path.write_text(original.replace(old, new, 1))
                    with self.assertRaises(SystemExit):
                        check_guides(release_info(root).version, root)
                    path.write_text(original)


class TestQualification(unittest.TestCase):
    def test_scrub_verifies_phases_on_proxy_and_original(self):
        rows = []
        for batch in range(5):
            for step in range(20):
                position = batch * 10 + step // 2 + 108 * (step % 2)
                rows.append(["proxy", batch+1, step+1, position, len(rows)+1, 200, 125,
                             2, 100, 8, 10, 5, "driver"])
            rows.append(["original", batch+1, 0, position, len(rows)+1, 400, 325,
                         2, 300, 8, 10, 5, "driver"])
        with TemporaryDirectory() as name:
            root = Path(name)

            def verify(samples):
                with (root / "scrub.csv").open("w", newline="") as stream:
                    csv.writer(stream).writerows([SCRUB_HEADER, *samples])
                return qualify.verify_scrub(root, {"driver": "driver"})

            self.assertEqual(len(verify(rows)[1]), 100)
            for row, col, value in ((0, 8, 101), (20, 7, -1), (104, 11, 0)):
                altered = copy.deepcopy(rows)
                altered[row][col] = value
                with self.assertRaises(ValueError):
                    verify(altered)

    def test_preview_identity_and_single_rounding(self):
        rows = [("proxy", 1, 1, 43, 7, 240, 216)]
        phase = "GM_PREVIEW_US 7 43 2 170 15 13 15"
        self.assertEqual(preview_phases(phase, rows), [[2, 170, 15, 13, 15]])
        for log in ("", phase + "\n" + phase, phase.replace("43", "44"),
                    phase.replace("170", "168"), phase.replace("170", "-170"), phase + " 1"):
            with self.subTest(log=log), self.assertRaises(ValueError):
                preview_phases(log, rows)

    def test_preview_phases_reject_forged_total(self):
        check_phases([1, 10, 4, 3, 2], 20)
        for parts in ([0, 0, 0, 0, 0], [1, 0, 0, 0, 20], [1, 9, 10], [1, -1, 4, 6, 10]):
            with self.assertRaises(ValueError):
                check_phases(parts, 20)

    def test_only_the_studio_changes_between_measurement_and_production(self):
        studio = {"genmovie-maker": "studio", "genmovie-render": "cli"}
        geometry = dict(driver="pilot", cli="cli")
        qualify.check_measurement_binaries(geometry, studio, "pilot")
        with self.assertRaisesRegex(ValueError, "CLI"):
            qualify.check_measurement_binaries(dict(geometry, cli="instrumented"), studio, "pilot")
        with self.assertRaisesRegex(ValueError, "QtTest"):
            qualify.check_measurement_binaries(geometry, studio, "other")
        with self.assertRaisesRegex(ValueError, "QtTest"):
            qualify.check_measurement_binaries(dict(geometry, driver="studio"), studio, "studio")

    def prepared(self, folder):
        def fake_validate(phase, path):
            self.assertEqual(phase, "--prepare")
            for name in qualify.SETUP:
                data = fixture_ntsc() if name == "ntsc.json" else {"driver":"test"}
                (path / name).write_text(json.dumps(data))

        with patch.object(qualify, "validate", fake_validate), patch("builtins.print"):
            qualify.prepare(folder)

    @patch.object(qualify, "binaries", return_value={"cli": "initial"})
    def test_change_between_stages_refused_before_execution(self, mocked):
        with TemporaryDirectory() as work:
            folder = Path(work) / "proof"
            self.prepared(folder)
            with patch.object(qualify, "validate") as run:
                mocked.return_value = {"cli": "changed"}
                with self.assertRaisesRegex(ValueError, "exécutables"):
                    qualify.finish(folder)
                mocked.return_value = {"cli": "initial"}
                (folder / "scrub.csv").write_text("different")
                with self.assertRaisesRegex(ValueError, "scrub.csv"):
                    qualify.finish(folder)
                run.assert_not_called()

    @patch.object(qualify, "binaries", return_value={"cli": "initial"})
    def test_interrupted_export_keeps_initial_stage(self, _mocked):
        with TemporaryDirectory() as work:
            folder = Path(work) / "proof"
            self.prepared(folder)
            expected = qualify.check_stage(folder)
            def cancel(phase, path):
                self.assertEqual(phase, "--finish")
                (path / "playback.json").write_text("partial")
                raise InterruptedError()
            with patch.object(qualify, "validate", cancel), self.assertRaises(InterruptedError):
                qualify.finish(folder)
            self.assertEqual(qualify.check_stage(folder), expected)
            self.assertEqual({p.name for p in folder.iterdir()}, {*qualify.SETUP, "prepared.json"})

    @patch.object(qualify, "binaries", return_value={"cli": "initial"})
    def test_interrupted_publication_resumes_without_rerender_or_overwrite(self, _mocked):
        publish = qualify.publish

        def finish(phase, path):
            self.assertEqual(phase, "--finish")
            for name in ("playback.json", "exports.json"):
                (path / name).write_text("{}")

        def interrupt(source, dest):
            if dest.name == "exports.json":
                raise InterruptedError()
            publish(source, dest)

        with TemporaryDirectory() as work:
            folder = Path(work) / "proof"
            self.prepared(folder)
            with patch.object(qualify, "validate", side_effect=finish) as run, \
                    patch.object(qualify, "verify_software", side_effect=lambda path, **kw: qualify.load(path, "software.json")):
                with patch.object(qualify, "publish", interrupt), self.assertRaises(InterruptedError):
                    qualify.finish(folder)
                self.assertFalse((folder / "software.json").exists())
                original = (folder / "playback.json").stat().st_ino
                foreign = folder / "exports.json"
                foreign.write_text("{}")
                with self.assertRaisesRegex(ValueError, "étrangère"):
                    qualify.finish(folder)
                self.assertEqual(foreign.read_text(), "{}")
                foreign.unlink()
                qualify.finish(folder)
                self.assertEqual((folder / "playback.json").stat().st_ino, original)
                self.assertTrue((folder / "software.json").is_file())
                run.assert_called_once()

    def test_isolated_qt_test_survives_production_and_refuses_substitution(self):
        with TemporaryDirectory() as work:
            root = Path(work)
            src = root / qualify.BINS[0]
            src.write_bytes(b"test")
            src.chmod(0o700)
            expected = qualify.digest(src)
            (root / "geometry.json").write_text(json.dumps(dict(driver=expected)))
            with patch.object(qualify, "BIN", root):
                qualify.isolate_pilot(root)
            src.write_bytes(b"production")
            pilot = root / qualify.PILOT
            qualify.check_pilot(pilot, expected)
            pilot.unlink()
            pilot.symlink_to(src)
            with self.assertRaises(ValueError):
                qualify.check_pilot(pilot, qualify.digest(src))

    @patch.object(qualify, "binaries", return_value={"app":"qt"})
    @patch.object(qualify, "source_id", return_value="code")
    def test_section_reuses_only_verified_job_inputs_and_outputs(self, _mocked, binaries):
        with TemporaryDirectory() as work:
            folder = Path(work)
            expected = {"code":"code"}
            def save(*args, **kwargs):
                path = Path(kwargs["env"]["GENMOVIE_PROOF"]) / "ntsc.json"
                path.write_text(json.dumps(fixture_ntsc()))
            with patch.object(qualify.subprocess,"run",side_effect=save) as run, patch("builtins.print"):
                qualify.section(folder, "tests", expected)
                qualify.section(folder, "tests", expected)
                self.assertEqual(run.call_count,1)
                with self.assertRaisesRegex(ValueError, "environnement"):
                    qualify.section(folder, "tests", dict(expected, kernel="autre"))
                binaries.return_value = {"app":"autre"}
                with self.assertRaisesRegex(ValueError, "Exécutables"):
                    qualify.section(folder, "tests", expected)
                binaries.return_value = {"app":"qt"}
                (folder/"tests"/"ntsc.json").write_text("different")
                with self.assertRaisesRegex(ValueError, "altéré"):
                    qualify.section(folder, "tests", expected)
                self.assertEqual(run.call_count,1)

    @patch.object(qualify, "binaries", return_value={"app":"qt"})
    def test_failed_section_is_never_reusable(self, _mocked):
        with TemporaryDirectory() as work:
            folder = Path(work)
            with patch.object(qualify.subprocess, "run", side_effect=InterruptedError):
                with self.assertRaises(InterruptedError):
                    qualify.section(folder,"films",{"code":"code"})
            self.assertEqual(list(folder.iterdir()), [])
            with self.assertRaisesRegex(ValueError,"Reprise impossible"):
                qualify.prepare(folder, resume=True)

    def test_incomplete_render_or_wrong_frame_cannot_pass(self):
        film = dict(frames=200, samples=384000, bgra="a"*64, pcm="b"*64)
        shots = {str(n): "c"*64 for n in (0,25,50,75,99,100,199)}
        films = {k:dict(film, monitor=shots, decoded=shots)
                 for k in ("temoin", "raccord", "mouvement", "superposition", "portrait", "bibliotheque")}
        for label, n, frames in (("calques", 71, (5,40,59,60,64,65,70)),
                                 ("sequence", 200, (0,40,79,80,99,100,199))):
            samples = {str(i): "d"*64 for i in frames}
            films[label] = dict(film, frames=n, samples=1920*n, monitor=samples, decoded=samples.copy())
        frames = {str(n): "c"*64 for n in (75,76,96,99,100,101,124)}
        films["mouvement"].update(slice_frames="f"*64, slice_pcm="a"*64)
        films["extrait"] = dict(film, start=75, end=125, frames=50, samples=96000,
                                monitor=frames, decoded=frames.copy(), all_frames="f"*64, pcm="a"*64)
        verify_films(dict(films=films, driver="qt"), "qt")
        for change in (dict(start=74, end=124), dict(pcm="b"*64), dict(all_frames="1"*64),
                       dict(monitor=dict(frames, **{"100":"2"*64}), decoded=dict(frames, **{"100":"2"*64}))):
            with self.assertRaisesRegex(ValueError, "extrait"):
                altered = dict(films, extrait=dict(films["extrait"], **change))
                verify_films(dict(films=altered, driver="qt"), "qt")
        films["sequence"]["decoded"]["80"] = "e"*64
        with self.assertRaises(ValueError):
            verify_films(dict(films=films, driver="qt"), "qt")
        delivery = dict(frames=200, video_codec="h264", bytes=42, duration_us=8_000_000,
                        elapsed_us=1_000_000, render_fps=200, peak_rss_bytes=200_000_000,
                        audio=dict(codec="aac", channels=2, hz=48_000, pcm_frames=384_000,
                                   duration_us=8_000_000))
        report = dict(cli="cli", renders=[dict(seconds=2, duration=[8,8], frames=200, bytes=42,
                                               sha256="d"*64, report=copy.deepcopy(delivery)) for _ in range(10)])
        verify_exports(report, "cli")
        report["renders"][2]["report"]["audio"]["pcm_frames"] -= 1
        with self.assertRaises(ValueError):
            verify_exports(report, "cli")
        report["renders"][2]["report"]["audio"]["pcm_frames"] += 1
        report["renders"][9]["frames"] = 199
        with self.assertRaises(ValueError):
            verify_exports(report, "cli")

    def test_ntsc_requires_exact_timebase_and_all_markers(self):
        data = fixture_ntsc()
        self.assertAlmostEqual(ntsc_media(data)["max"], 18.8625)
        for field, update in (("tracks", 1), ("seconds", 20), ("frames", 17982), ("fps", [30, 1]),
                              ("samples", 28800000), ("cuts", 299), ("titles", 19), ("elapsed_us", True),
                              ("max_abs_fifths", 4528), ("source_bytes", 8*1024**2), ("source_bytes", 0)):
            with self.subTest(field=field), self.assertRaises(ValueError):
                ntsc_media(dict(data, **{field:update}))
        for field in ("video_frames", "audio_samples"):
            for track in (0, 1):
                for mutate in (lambda row: row.pop(), lambda row: row.append(0),
                               lambda row: row.__setitem__(1, row[0]),
                               lambda row: row.__setitem__(20, row[20]+1),
                               lambda row: row.__setitem__(0, False)):
                    broken = copy.deepcopy(data)
                    mutate(broken[field][track])
                    with self.assertRaises(ValueError):
                        ntsc_media(broken)

    def test_ntsc_is_one_compact_report_never_overwritten(self):
        line = "GM_NTSC " + json.dumps(fixture_ntsc()) + "\n"
        with TemporaryDirectory() as work, patch.object(validate, "proof", work), \
                patch.object(validate, "build_env", return_value={}), \
                patch.object(validate.subprocess, "run") as run, patch("builtins.print"):
            path = Path(work) / "ntsc.json"
            for log in ("", line+line, 'GM_NTSC {"seconds": 20}\n'):
                run.return_value = subprocess.CompletedProcess([], 0, stdout=log)
                with self.assertRaises(ValueError):
                    validate.measure_ntsc()
                self.assertFalse(path.exists())
            run.return_value = subprocess.CompletedProcess([], 1, stdout=line)
            with self.assertRaises(subprocess.CalledProcessError):
                validate.measure_ntsc()
            self.assertFalse(path.exists())
            run.return_value = subprocess.CompletedProcess([], 0, stdout="test en cours ... " + line)
            validate.measure_ntsc()
            self.assertEqual(qualify.load(Path(work), "ntsc.json"), fixture_ntsc())
            self.assertLess(path.stat().st_size, 8192)
            with self.assertRaises(FileExistsError):
                validate.measure_ntsc()
        for text in ('{"elapsed_us": 0, "elapsed_us": 1}', '{"v": NaN}', '{"v": 1e309}'):
            with self.assertRaises(ValueError):
                trace_json(text)

    def test_receipt_requires_matching_timings_and_executables(self):
        expected = {"genmovie-maker": "a"*64, "genmovie-render": "b"*64}
        report = playback_report(expected)
        stats = report["stats"]
        self.assertEqual(verify_playback(report, expected, True)["ontime"], 1500)
        for forged in (dict(report, raw=trace(1499).splitlines()),
                       dict(report, stats=dict(stats, ontime=1499)),
                       dict(report, stats=dict(stats, alsa=dict(stats["alsa"], interruptions=False))),
                       dict(report, stats=dict(stats, compressed=False)),
                       dict(report, stats=dict(stats, binaries={})),
                       dict(report, stats=dict(stats, started_ns=0)),
                       dict(report, stats=dict(stats, finished_ns=2*10**9, process_s=1)),
                       dict(report, stats=dict(stats, process_s=62.0)),
                       dict(report, stats=dict(stats, seconds=4))):
            with self.assertRaises(ValueError):
                verify_playback(forged, expected, True)

    def test_native_passes_alternate_and_refuse_overwrite(self):
        receipt = {"binaries": {"driver":"test"}}
        order = ["cpu-1", "qrhi-1", "qrhi-2", "cpu-2", "cpu-3",
                 "qrhi-3", "qrhi-4", "cpu-4", "cpu-5", "qrhi-5"]
        calls = []

        def fake_probe(args, **_kwargs):
            output = args[args.index("--report")+1]
            backend = args[args.index("--compositor")+1]
            self.assertIn("--hardware", args)
            self.assertIn("--compressed", args)
            self.assertEqual(output.stem, order[len(calls)])
            self.assertTrue(output.stem.startswith(backend))
            output.write_text(json.dumps(playback_report(receipt["binaries"], backend, len(calls))))
            calls.append(output.name)

        with TemporaryDirectory() as work, patch.object(qualify, "verify_software", return_value=receipt), \
                patch.object(qualify.subprocess, "run", fake_probe), patch("builtins.print"):
            folder = Path(work)
            qualify.record_native(folder)
            self.assertEqual({p.name for p in folder.iterdir()}, {name+".json" for name in order})
            with self.assertRaisesRegex(ValueError, "déjà présente"):
                qualify.record_native(folder)
            self.assertEqual(len(calls), 10)

    def test_native_interruption_and_preexisting_last_report(self):
        def interrupt(args, **_kwargs):
            args[args.index("--report")+1].write_text("interrompu")
            raise InterruptedError()

        with TemporaryDirectory() as work, patch.object(qualify, "verify_software", return_value={}), \
                patch.object(qualify.subprocess, "run", side_effect=interrupt) as run, patch("builtins.print"):
            folder = Path(work)
            (folder / "software.json").write_text("initial")
            with self.assertRaises(InterruptedError):
                qualify.record_native(folder)
            self.assertEqual({p.name for p in folder.iterdir()}, {"software.json"})
            (folder / "qrhi-5.json").write_text("à conserver")
            with self.assertRaisesRegex(ValueError, "déjà présente"):
                qualify.record_native(folder)
            run.assert_called_once()
            self.assertEqual((folder / "qrhi-5.json").read_text(), "à conserver")

    def test_native_restores_only_a_valid_prefix(self):
        receipt = {"binaries": {"driver":"test"}}
        calls = []

        def probe(args, **kwargs):
            output = args[args.index("--report")+1]
            if len(calls) == 2:
                calls.append("pause")
                raise InterruptedError()
            index = len(calls) - int("pause" in calls)
            backend, name = qualify.NATIVE[index]
            self.assertEqual(output.name, name)
            calls.append(name)
            output.write_text(json.dumps(playback_report(receipt["binaries"], backend, index)))

        with TemporaryDirectory() as work, patch.object(qualify, "verify_software", return_value=receipt), \
                patch.object(qualify.subprocess, "run", probe), patch("builtins.print"):
            folder = Path(work)
            with self.assertRaises(InterruptedError):
                qualify.record_native(folder)
            self.assertEqual(sorted(p.name for p in folder.iterdir()), ["cpu-1.json", "qrhi-1.json"])
            with patch.object(qualify, "verify_software", return_value=dict(receipt, code="nouveau")), \
                    self.assertRaisesRegex(ValueError, "campagne"):
                qualify.record_native(folder)
            qualify.record_native(folder)
            self.assertEqual(len(calls), 11)
            self.assertEqual(len(list(folder.iterdir())), 10)

    def test_device_requires_an_active_intel_engine(self):
        self.assertEqual(validate_device(device(1))["driver"], "i915")
        for field, update in (("profile", dict(driver="llvmpipe")), ("profile", dict(vendor="0x10de")),
                              ("render", dict(start=2)), ("render", dict(pci="0000:01:00.0")),
                              ("profile", dict(screens={})), ("profile", dict(qpa="offscreen"))):
            current = device(1)
            current[field].update(update)
            with self.assertRaises(ValueError):
                validate_device(current)

    def test_native_rejects_replays_overlaps_and_fallbacks(self):
        receipt = {"binaries": {"driver":"test"}}
        first = playback_report(receipt["binaries"])
        for reason in ("réutilisée", "monotones", "Compositeur", "Profil Qt"):
            second = playback_report(receipt["binaries"], "qrhi", 1)
            if reason == "réutilisée":
                second["raw"] = trace(1500, backend="qrhi").splitlines()
            elif reason == "monotones":
                second["stats"].update(started_ns=10**9, finished_ns=64*10**9)
            elif reason == "Compositeur":
                second = playback_report(receipt["binaries"], "cpu", 1)
            else:
                second["raw"][1] = "GM_BACKEND opengl qrhi"
                second["stats"]["backend"] = "opengl"
            with patch.object(qualify, "load", side_effect=[first, second]), \
                    self.assertRaisesRegex(ValueError, reason):
                qualify.verify_native(None, receipt)

    def test_physical_offsets_use_ntsc_frame_duration_on_both_tracks(self):
        track = [-33.36, 33.36]*30
        self.assertEqual(physical_offsets([track, track])[0]["max"], 33.36)
        for bad in ([track], track, [track, track[:-1]], [track, track+[0]]):
            with self.assertRaises(ValueError):
                physical_offsets(bad)
        for value in (True, float("nan"), 1001/30, -1001/30, 39.9):
            with self.assertRaises(ValueError):
                physical_offsets([track, track[:-1]+[value]])

    def test_physical_av_is_recomputed_with_preroll_and_two_independent_series(self):
        oracle = fixture_ntsc()
        pairs = [[[PREROLL + f, PCM + t, round(f * 1001 * 10**6 / 30), round(t * 10**6 / 48)]
                  for f, t in zip(frames, samples)]
                 for frames, samples in zip(oracle["video_frames"], oracle["audio_samples"])]
        result = av_errors(pairs, oracle)
        self.assertAlmostEqual(max(r["max"] for r in result), 18.8625, places=5)
        for column, difference in ((0, -PREROLL), (1, 1), (2, 60_000_000), (3, 10**10)):
            invalid = copy.deepcopy(pairs)
            invalid[1][32][column] += difference
            with self.assertRaises(ValueError):
                av_errors(invalid, oracle)
        with self.assertRaises(ValueError):
            av_errors([pairs[0], pairs[0]], oracle)

    def test_native_ntsc_requires_all_presentations_and_final_pcm(self):
        oracle = fixture_ntsc()
        frames = sorted([0, 18042] + [n + PREROLL for track in oracle["video_frames"] for n in track])
        report = dict(hardware=device(1), raw=["GM_STILL 1 0", "GM_BACKEND opengl cpu",
                      *(f"GM_SWAP {i+2} {n} {n*8008//5} {n*1001*10**6//30+1}" for i, n in enumerate(frames)),
                      "GM_CLOCK audio 0 0 480 3840 28897668 28897668", "GM_END"])
        profile = ("opengl", 480, 3840, device(1)["profile"])
        verify_presentation(report, oracle, profile)
        for i in [0, 1, 5, 120, -2, -1]:
            invalid = copy.deepcopy(report)
            invalid["raw"].pop(i)
            with self.assertRaises(ValueError):
                verify_presentation(invalid, oracle, profile)

    def test_physical_latency_rejects_reuse_and_other_positions(self):
        positions = list(range(111, 211))
        capture = dict(gestures=[[i, i*10**8, i*10**8+20_000_000] for i in range(1, 101)],
                       scrub=[[i, i*10**8, i*10**8+89_000_000] for i in positions])
        self.assertEqual(visible_on_screen(capture, positions)[1]["p95"], 89.0)
        with self.assertRaises(ValueError):
            visible_on_screen(capture, positions[::-1])
        with self.assertRaises(ValueError):
            visible_on_screen(dict(capture, scrub=capture["gestures"]), range(1, 101))
        with self.assertRaises(ValueError):
            visible_on_screen(dict(capture, scrub=capture["scrub"][:-1]), positions)

    def test_no_pixel_evidence_without_complete_frame_at_measured_position(self):
        position = dict(frame=62, pts_us=2_480_000, duration_us=40_000, format="rgb24-bt709-1920x1080")
        with TemporaryDirectory() as work:
            path = Path(work) / "cpu.rgb"
            path.touch()
            traces = dict(cpu=["GM_SWAP 1 62 119040 1"])
            with self.assertRaisesRegex(ValueError, "vide"):
                compare_pixels(path.parent, dict(cpu=position), traces)
            with self.assertRaisesRegex(ValueError, "absente"):
                compare_pixels(path.parent, dict(cpu=position), dict(cpu=["GM_SWAP 1 61 119040 1"]))

    def test_limit_includes_missing_frames(self):
        check_rate(playback(trace(1485), 60, True)[0])
        with self.assertRaises(ValueError):
            check_rate(playback(trace(1484), 60, True)[0])

    def test_startup_is_not_part_of_the_score(self):
        with self.assertRaises(ValueError):
            playback(trace(0), 60, True)

    def test_software_requires_cpu_warmup_and_real_monotone_duration(self):
        log = trace(1500).replace("vulkan", "software").replace("audio", "video")
        self.assertEqual(playback(log, 60, False)[0]["composition"], "cpu")
        lines = log.splitlines()
        fast = [f"{line.rsplit(' ', 1)[0]} {i+1}" if line.startswith("GM_SWAP ") else line
                for i, line in enumerate(lines)]
        for forged in (log.replace("cpu", "qrhi"), "\n".join(lines[:2]+lines[52:]), "\n".join(fast)):
            with self.assertRaises(ValueError):
                playback(forged, 60, False)

    def test_playback_starts_after_the_presented_still_without_skipping_duplicates(self):
        log = trace(1500)
        first = "GM_STILL 1 0"
        for bad in (log.replace(first, ""), log.replace(first, "GM_STILL 1 1"),
                    log.replace(first, "GM_STILL 2 0"), log.replace(first, "") + "\n" + first,
                    log + "\n" + first, log.replace("GM_SWAP 3 1 ", "GM_SWAP 3 0 ")):
            with self.assertRaises(ValueError):
                playback(bad, 60, True)

    def test_rejects_bad_audio_and_monitor(self):
        for log in (trace(1500, gap=1), trace(1500, errors=1),
                    trace(1500).replace("vulkan", "software"),
                    trace(1500).replace("audio", "video"),
                    trace(1500).replace("2976000", "2966000"),
                    trace(1500).replace("GM_END", ""),
                    trace(1500).replace("GM_SWAP 4 ", "GM_SWAP 3 "),
                    trace(1500).replace("GM_CLOCK", "NO_CLOCK"),
                    trace(1500) + "\nGM_BACKEND opengl qrhi"):
            with self.assertRaises(ValueError):
                playback(log, 60, True)

    def test_missing_and_late_at_distinct_frames(self):
        log = trace(1499).replace("GM_SWAP 52 50 96000 ", "GM_SWAP 52 50 97920 ")
        stats, rows = playback(log, 60, True)
        self.assertEqual(len(rows), 1499)
        self.assertEqual((stats["missing"], stats["late"], stats["ontime"]), (1, 1, 1498))

    def test_gesture_budget(self):
        budget_ms([33]*95+[34]*5, 33)
        for values in ([32]*99, [float("nan")]*100, [101]*100, [0]*100, [True]*100):
            with self.assertRaises(ValueError):
                budget_ms(values, 100)

    def test_signing_identity(self):
        primary, subkey = "AB"*20, "BC"*20
        good = f"[GNUPG:] VALIDSIG {subkey} 2026-12-30 123 0 4 0 1 10 00 {primary}"
        self.assertEqual(check_signer(good, primary), subkey)
        for status, key in [(good, "CD"*20), (good, subkey[:16]), ("", primary),
                            (good+"\n[GNUPG:] REVKEYSIG 123", primary),
                            (good+"\n"+good, primary)]:
            with self.assertRaises(SystemExit):
                check_signer(status, key)
        with TemporaryDirectory() as work, self.assertRaises(SystemExit):
            verify_signature(Path(work) / "manifest", primary)


if __name__ == "__main__":
    unittest.main()
