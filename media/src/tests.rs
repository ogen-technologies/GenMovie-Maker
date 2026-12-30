use super::*;
use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

pub(super) struct Temp(pub(super) PathBuf);
impl Temp {
    pub(super) fn new() -> Self {
        static ID: AtomicU64 = AtomicU64::new(0);
        // Un essai interrompu peut laisser un répertoire sous un PID réutilisé.
        for _ in 0..1024 {
            let path = std::env::temp_dir().join(format!(
                "gm-media-{}-{}",
                std::process::id(),
                ID.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("Création du répertoire de test média impossible · {e}"),
            }
        }
        panic!("Répertoires de test média indisponibles")
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn temporary_media_tree_removes_the_nested_index() {
    let dir = Temp::new();
    let path = dir.0.clone();
    fs::create_dir(path.join("pts")).unwrap();
    fs::write(path.join("pts/index"), b"index").unwrap();
    drop(dir);
    assert!(!path.try_exists().unwrap());
}

fn compact() -> Project {
    reduced(Project::demo())
}

fn reduced(mut p: Project) -> Project {
    p.format.width = 160;
    p.format.height = 90;
    p.titles[0].size = 12.;
    p.titles[0].x = 80.;
    for key in p.titles[0]
        .curves
        .get_mut(&gm_core::PropertyKind::Y)
        .unwrap()
    {
        key.value /= 12.;
    }
    p
}

fn fixture(path: &Path, second: bool) {
    let status = Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-n",
            "-f",
            "lavfi",
            "-i",
            if second {
                "testsrc2=size=160x90:rate=25:duration=5,hflip"
            } else {
                "testsrc2=size=160x90:rate=25:duration=5"
            },
            "-f",
            "lavfi",
            "-i",
            if second {
                r"aevalsrc=if(eq(n\,19200)\,0.25\,0)|if(eq(n\,19200)\,-0.25\,0):s=48000:d=5"
            } else {
                "anullsrc=r=48000:cl=stereo:d=5"
            },
            "-c:v",
            "ffv1",
            "-threads",
            "2",
            "-c:a",
            "pcm_s16le",
        ])
        .arg(path)
        .status()
        .unwrap();
    assert!(status.success());
}

fn decode(path: &Path, args: &[&str]) -> Vec<u8> {
    let out = Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-i"])
        .arg(path)
        .args(args)
        .arg("pipe:1")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

#[test]
fn diagnostic_stereo_and_fractional_boundaries() {
    let mut p = Project::demo();
    let mut r = Renderer::new();
    let at = r.audio(&p, &p.plan(100).unwrap()).unwrap();
    assert_eq!(at.len(), 3840);
    assert_eq!(&at[..2], &[-960, -960]);
    p.format.fps = [30000, 1001];
    let actual: usize = (0..200)
        .map(|n| r.audio(&p, &p.plan(n).unwrap()).unwrap().len() / 2)
        .sum();
    assert_eq!(actual, p.format.sample_at(200).unwrap() as usize);
}

#[test]
fn no_overwrite_no_partial() {
    let dir = Temp::new();
    let path = dir.0.join("sortie.mkv");
    let p = compact();
    let cancelled = AtomicBool::new(false);
    let result = export(&p, 25..75, &path, &cancelled, |n| {
        if n == 3 {
            cancelled.store(true, Ordering::Relaxed);
        }
    });
    assert!(result.unwrap_err().contains("annulé"));
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
    fs::write(&path, b"original").unwrap();
    assert!(export(&p, 0..10, &path, &RUNNING, |_| {}).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"original");
    assert!(export(&p, 0..0, &dir.0.join("invalide.mkv"), &RUNNING, |_| {}).is_err());
}

#[test]
fn real_join_lossless_video_audio() -> Result<(), String> {
    check_join(compact())
}

#[test]
#[ignore = "validation HD 1080p25, requiert FFmpeg et un espace temporaire suffisant"]
fn real_join_1080p25() -> Result<(), String> {
    check_join(Project::demo())
}

fn check_join(mut p: Project) -> Result<(), String> {
    let dir = Temp::new();
    attach_media(&mut p, &dir)?;
    let mut r = Renderer::new();
    let cut = p.plan(100)?;
    assert_eq!(cut.source_sample, 19200);
    assert_eq!(&r.audio(&p, &cut)?[..2], &[8192, -8192]);
    let first = r.video(&p, &cut)?;
    let worker = r
        .pictures
        .values()
        .next()
        .unwrap()
        .stream
        .as_ref()
        .unwrap()
        .process
        .id();
    let next = r.video(&p, &p.plan(101)?)?;
    assert_eq!(
        worker,
        r.pictures
            .values()
            .next()
            .unwrap()
            .stream
            .as_ref()
            .unwrap()
            .process
            .id()
    );
    assert_ne!(first, next);
    let path = dir.0.join("rendu ' avec espace.mkv");
    let mut progress = 0;
    export(&p, 0..200, &path, &RUNNING, |n| progress = n)?;
    assert_eq!(progress, 200);
    compare_lossless(&p, &path, &mut r)?;
    fs::write(p.assets[1].path.as_ref().unwrap(), "remplacé").unwrap();
    assert!(r.video(&p, &cut).is_err());
    Ok(())
}

fn attach_media(p: &mut Project, dir: &Temp) -> Result<(), String> {
    for (i, asset) in p.assets.iter_mut().enumerate() {
        let path = dir.0.join(format!("-- plan '{} #été ; .mkv", i));
        fixture(&path, i == 1);
        let id = asset.id;
        *asset = probe(&path, &p.format, false)?;
        asset.id = id;
        assert_eq!(asset.frames, 125);
        assert!(asset.has_audio && !asset.hdr);
    }
    Ok(())
}

fn compare_lossless(p: &Project, path: &Path, r: &mut Renderer) -> Result<(), String> {
    let mut reader = ffmpeg();
    local_input(&mut reader, fs::File::open(path).unwrap());
    reader.args([
        "-map",
        "0:v",
        "-fps_mode",
        "passthrough",
        "-pix_fmt",
        "bgra",
        "-f",
        "rawvideo",
        "pipe:1",
    ]);
    let mut pixels = Process::reader(&mut reader, "Vérification vidéo")?;
    let sound = decode(path, &["-map", "0:a", "-f", "s16le"]);
    let size = pixel_bytes(&p.format)?;
    let mut actual = vec![0; size];
    assert_eq!(sound.len(), 384000 * 4);
    assert_eq!(&sound[192000 * 4..192000 * 4 + 4], &[0, 32, 0, 224]);
    for n in 0..200 {
        let plan = p.plan(n)?;
        let frame = r.render(p, &plan)?;
        pixels.exact(&mut actual, &RUNNING)?;
        assert!(frame == actual, "image {n}");
        let pcm = r.audio(p, &plan)?;
        let start = plan.audio_start as usize * 4;
        assert!(
            pcm.iter()
                .flat_map(|x| x.to_le_bytes())
                .eq(sound[start..start + pcm.len() * 2].iter().copied()),
            "son {n}"
        );
    }
    pixels.finish(&RUNNING)?;
    Ok(())
}

#[test]
fn delivery_profiles() -> Result<(), String> {
    let dir = Temp::new();
    let mut p = compact();
    p.format.fps = [30000, 1001];
    for extension in ["mp4", "webm", "mkv"] {
        let path = dir.0.join(format!("partiel.{extension}"));
        let report = export_with_report(&p, 80..112, &path, &RUNNING, |_| {})?;
        assert_eq!(report.frames, 32);
        assert!(report.elapsed_us > 0 && report.render_fps > 0.);
        assert_eq!(report.bytes, fs::metadata(&path).unwrap().len());
        assert!(report.peak_rss_bytes.is_none_or(|rss| rss > 0));
        let info = probe::inspect(fs::File::open(&path).unwrap(), true, &RUNNING)?;
        assert_eq!(
            Some(report.duration_us),
            probe::micros(&info["format"]["duration"])
        );
        assert_eq!(
            report.video_codec,
            info["streams"][0]["codec_name"].as_str().unwrap()
        );
        let audio = report.audio.unwrap();
        assert_eq!(
            audio.codec,
            info["streams"][1]["codec_name"].as_str().unwrap()
        );
        assert_eq!((audio.hz, audio.channels), (48_000, 2));
        assert_eq!(
            audio.pcm_frames,
            p.format.sample_at(112)? - p.format.sample_at(80)?
        );
        assert!(audio.duration_us.abs_diff(report.duration_us) <= 30_000);
        let bytes = decode(
            &path,
            &["-map", "0:v", "-pix_fmt", "bgra", "-f", "rawvideo"],
        );
        assert_eq!(bytes.len(), 32 * pixel_bytes(&p.format)?);
    }
    Ok(())
}

fn single_video(path: &Path, hdr: bool) -> Result<Project, String> {
    let mut p = compact();
    p.assets.truncate(1);
    let id = p.assets[0].id;
    let mut asset = probe(path, &p.format, hdr)?;
    asset.id = id;
    p.format.frames = asset.frames;
    p.assets[0] = asset;
    p.clips.truncate(1);
    p.clips[0].end = p.format.frames;
    p.clips[0].linked_audio = None;
    p.titles.clear();
    p.validate()?;
    Ok(p)
}

#[test]
fn cached_footage_is_borrowed_before_animated_effects() -> Result<(), String> {
    let dir = Temp::new();
    let source = dir.0.join("animation.mkv");
    fixture(&source, false);
    let p = single_video(&source, false)?;
    let mut plan = p.plan(50)?;
    let mut player = Renderer::new();
    let raw = player.video_at(&p, &plan, &RUNNING)?;
    assert!(matches!(raw, Cow::Borrowed(_)));
    let ptr = raw.as_ptr();
    let original = raw.into_owned();
    plan.layers = compact().plan(50)?.layers;
    for (zoom, pan_x, blur) in [(1.2, 0.5, 0), (1.7, -4., 3), (1., 0., 0)] {
        plan.look.zoom = zoom;
        plan.look.pan_x = pan_x;
        plan.look.blur = blur;
        let mut reference = original.clone();
        gm_composite::paint(&plan, &mut reference)?;
        assert!(reference == player.render(&p, &plan)?);
        let cached = player.video_at(&p, &plan, &RUNNING)?;
        assert!(matches!(cached, Cow::Borrowed(_)));
        assert_eq!(cached.as_ptr(), ptr);
        assert!(cached.as_ref() == original);
    }
    let mut sequential = Renderer {
        sequential: true,
        ..Renderer::default()
    };
    let raw = sequential.video_at(&p, &plan, &RUNNING)?;
    assert!(matches!(raw, Cow::Owned(_)));
    let ptr = raw.as_ptr();
    let painted = gm_composite::compose(&plan, raw)?;
    assert_eq!(painted.as_ptr(), ptr);
    assert!(sequential.pictures.values().all(|r| r.window.is_empty()));
    Ok(())
}

#[test]
fn vfr_presentation_seek_and_reverse() -> Result<(), String> {
    let dir = Temp::new();
    let path = dir.0.join("variable.mkv");
    assert!(
        Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-n",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=160x90:rate=25:duration=7",
                "-vf",
                r"select=not(eq(mod(n\,3)\,1))",
                "-fps_mode",
                "vfr",
                "-c:v",
                "ffv1",
                "-threads",
                "2"
            ])
            .arg(&path)
            .status()
            .unwrap()
            .success()
    );
    let p = single_video(&path, false)?;
    let mut r = Renderer::new();
    let mut reference = Vec::new();
    for frame in 0..p.format.frames {
        let pixels = r.video(&p, &p.plan(frame)?)?;
        if frame % 3 == 1 {
            assert!(reference.last() == Some(&pixels), "PTS précédent à {frame}");
        }
        reference.push(pixels);
    }
    for frame in [153, 1, 128, 127, 99, 150, 152, 0, 2] {
        assert!(
            reference[frame as usize] == r.video(&p, &p.plan(frame)?)?,
            "recherche à {frame}"
        );
    }
    let cache = dir.0.join("pts");
    let ix = index::prepare(&path, &cache, &RUNNING)?;
    let source = Source::read(&path, &p.format, false, true, &RUNNING).map_err(String::from)?;
    let mut indexed = Renderer::new();
    indexed.anchors.root = Some(cache);
    assert!(
        indexed
            .anchors
            .seek_us(&path, &source, 153, p.format.fps, &RUNNING)
            .is_some_and(|us| us > 0)
    );
    for frame in [153, 1, 128, 127, 99, 150, 152, 0, 2] {
        let hit = ix.at(frame, p.format.fps)?;
        assert!(
            reference[frame as usize] == indexed.video(&p, &p.plan(frame)?)?,
            "recherche indexée à {frame} · PTS {}",
            hit.pts
        );
    }
    Ok(())
}

#[test]
fn hdr_requires_permission_and_converts() -> Result<(), String> {
    let dir = Temp::new();
    assert!(matches!(
        probe_for_import(
            &dir.0.join("HDR absent"),
            &Format::default(),
            false,
            &RUNNING
        ),
        Err(ImportError::Other(_))
    ));
    for transfer in ["smpte2084", "arib-std-b67"] {
        let path = dir.0.join(format!("{transfer}.mkv"));
        assert!(
            Command::new("ffmpeg")
                .args([
                    "-nostdin",
                    "-v",
                    "error",
                    "-n",
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc2=size=160x90:rate=25:duration=1",
                    "-vf",
                    &format!("format=yuv420p10le,setparams=color_trc={transfer}:colorspace=bt2020nc:color_primaries=bt2020"),
                    "-c:v",
                    "ffv1",
                    "-pix_fmt",
                    "yuv420p10le",
                    "-threads",
                    "2"
                ])
                .arg(&path)
                .status()
                .unwrap()
                .success()
        );
        assert!(
            probe(&path, &Format::default(), false)
                .unwrap_err()
                .contains("HDR")
        );
        assert_eq!(
            probe_for_import(&path, &Format::default(), false, &RUNNING),
            Err(ImportError::ConvertHdr)
        );
        let p = single_video(&path, true)?;
        assert!(p.assets[0].hdr);
        let work = proxy::prepare(&p, p.assets[0].id, &dir.0, &RUNNING)?;
        assert!(!work.hdr && proxy::fresh(&p.assets[0], &work, &p.format));
        let mut via_proxy = p.clone();
        via_proxy.assets[0] = work;
        let proof = Renderer::new().render(&via_proxy, &p.plan(0)?)?;
        assert_eq!(proof.len(), pixel_bytes(&p.format)?);
        let frame = Renderer::new().render(&p, &p.plan(0)?)?;
        assert!(frame.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
        assert!(frame.as_chunks::<4>().0.iter().any(|p| p[0] != p[2]));
    }
    Ok(())
}

#[test]
fn proxy_seek_matches_continuous_decoding_at_gop_edges_and_ntsc() -> Result<(), String> {
    let dir = Temp::new();
    let source = dir.0.join("mobile.mkv");
    fixture(&source, false);
    for fps in [[25, 1], [30000, 1001]] {
        let mut p = single_video(&source, false)?;
        p.format.fps = fps;
        let mut original = probe(&source, &p.format, false)?;
        original.id = p.assets[0].id;
        p.assets[0] = original.clone();
        p.format.frames = original.frames;
        p.clips[0].end = original.frames;
        p.validate()?;
        let mov = proxy::prepare(&p, original.id, &dir.0, &RUNNING)?;
        let mut reference = p.clone();
        reference.assets[0] = mov.clone();
        let mut continuous = Renderer::new();
        let mut original_reader = Renderer::new();
        let targets = [
            0,
            1,
            11,
            12,
            13,
            24,
            25,
            48,
            72,
            97,
            100,
            115,
            120,
            121,
            123,
            128,
            135,
            140,
            original.frames - 1,
        ];
        for n in 0..original.frames {
            let plan = p.plan(n)?;
            let expected = continuous.render(&reference, &plan)?;
            let raw = original_reader.render(&p, &plan)?;
            if targets.contains(&n) {
                let mut player = Renderer::new();
                let actual = player.render_proxy(&original, &mov, &plan, &RUNNING)?;
                assert!(expected == actual, "Recherche discordante {fps:?} à {n}");
                if n >= 120 {
                    // Le même MOV peut aussi être ouvert comme média ordinaire.
                    assert!(
                        expected == Renderer::new().render(&reference, &plan)?,
                        "Recherche MOV non substituée discordante {fps:?} à {n}"
                    );
                }
                assert!(
                    raw == Renderer::new().render(&p, &plan)?,
                    "Recherche originale discordante {fps:?} à {n}"
                );
            }
        }
        let mut stale = original.clone();
        stale.frames -= 1;
        assert!(
            continuous
                .render_proxy(&stale, &mov, &p.plan(0)?, &RUNNING)
                .is_err()
        );
    }
    Ok(())
}

#[test]
fn proxy_scrub_qt_trajectory_matches_continuous_vfr_and_exact_releases() -> Result<(), String> {
    use sha2::{Digest, Sha256};

    // Deux lectures séquentielles indépendantes, sans recherche ni cache
    // d'images. Seules les empreintes des programmes BGRA sont conservées.
    fn continuous(project: &Project) -> Result<Vec<[u8; 32]>, String> {
        let mut reader = Renderer {
            sequential: true,
            ..Renderer::new()
        };
        (0..project.format.frames)
            .map(|n| {
                let pixels = reader.render(project, &project.plan(n)?)?;
                Ok(Sha256::digest(pixels).into())
            })
            .collect()
    }

    let dir = Temp::new();
    let source = dir.0.join("glissement-vfr.mkv");
    assert!(
        Command::new("ffmpeg")
            .args(["-nostdin", "-v", "error", "-n", "-filter_threads", "1"])
            .args([
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=160x90:rate=25:duration=8.64"
            ])
            .args(["-vf", r"select=not(eq(mod(n\,3)\,1))", "-fps_mode", "vfr"])
            .args([
                "-c:v", "libx264", "-threads", "2", "-preset", "veryfast", "-g", "24", "-bf", "3"
            ])
            .arg(&source)
            .status()
            .unwrap()
            .success()
    );
    let mut project = single_video(&source, false)?;
    assert_eq!((project.format.frames, project.format.fps), (216, [25, 1]));
    project.titles = compact().titles;
    project.titles[0].end = 216;
    project.validate()?;
    let mut via_proxy = project.clone();
    via_proxy.assets[0] = proxy::prepare(&project, project.assets[0].id, &dir.0, &RUNNING)?;
    let proxy_frames = continuous(&via_proxy)?;
    let originals = continuous(&project)?;
    assert_eq!(originals[0], originals[1]);
    assert_ne!(originals[1], originals[2]);

    // Même trajet que benchmarkScrub dans desktop/validation/gestures.cpp.
    // Garder le même lecteur pour les cinq gestes, chauffe comprise.
    let mut monitor = Renderer::interactive();
    let mut seen = std::collections::BTreeSet::new();
    for (pass, release) in [141, 68, 138, 61, 135].into_iter().enumerate() {
        for i in 0..24 {
            let n = pass * 12 + i / 2;
            let frame = if (i + pass).is_multiple_of(2) {
                8 + (n * 17 + 1) % 83
            } else {
                125 + (n * 31 + 7) % 83
            };
            if i >= 4 {
                assert!(seen.insert(frame));
            }
            let plan = project.plan(frame as u64)?;
            let (pixels, used) =
                monitor.render_with_proxies(&project, &plan, &via_proxy.assets, &RUNNING)?;
            assert!(used, "Proxy non utilisé à l’image {frame}");
            assert!(monitor.spare.as_ref().is_none_or(|reader| {
                reader
                    .stream
                    .as_ref()
                    .is_some_and(|s| s.seek == Some(Seek::VerifiedProxy))
            }));
            let hash: [u8; 32] = Sha256::digest(pixels).into();
            assert_eq!(hash, proxy_frames[frame], "Proxy à l’image {frame}");
            if i == 23 {
                assert_eq!(frame, release);
                assert_ne!(originals[frame], proxy_frames[frame]);
                let exact: [u8; 32] = Sha256::digest(monitor.render(&project, &plan)?).into();
                assert_eq!(exact, originals[frame], "Original à l’image {frame}");
                assert!(monitor.spare.is_none(), "Un proxy est encore en réserve");
                assert_eq!(monitor.video_processes().count(), 1);
            }
        }
    }
    assert_eq!(seen.len(), 100);
    Ok(())
}

#[test]
fn proxy_v2_video_only_original_pcm_quota_and_expiry() -> Result<(), String> {
    let dir = Temp::new();
    let mut p = compact();
    let source = dir.0.join("original.mkv");
    fixture(&source, true);
    let id = p.assets[1].id;
    let mut original = probe(&source, &p.format, false)?;
    original.id = id;
    p.assets[1] = original.clone();
    assert!(
        proxy::with_quota(&p, id, &dir.0, &RUNNING, 0)
            .unwrap_err()
            .contains("Quota")
    );
    assert!(
        proxy::prepare(&p, id, &dir.0, &AtomicBool::new(true))
            .unwrap_err()
            .contains("annulé")
    );
    // Moins que les 960 000 octets nécessaires à la seule piste PCM v1.
    let generated = proxy::with_quota(&p, id, &dir.0, &RUNNING, 512 * 1024)?;
    assert!(!generated.has_audio);
    let path = generated.path.as_ref().unwrap();
    assert!(!probe(path, &p.format, false)?.has_audio);
    let record: serde_json::Value =
        serde_json::from_slice(&fs::read(path.with_extension("json")).unwrap()).unwrap();
    assert_eq!(record["version"], 2);
    assert_eq!(record["input"]["has_audio"], true);
    assert!(proxy::fresh(&original, &generated, &p.format));
    let reused = proxy::prepare(&p, id, &dir.0, &RUNNING)?;
    assert_eq!(generated, reused);
    let mut playback = p.clone();
    playback.assets[1] = generated.clone();
    let mut renderer = Renderer::new();
    let plan = p.plan(100)?;
    let first = renderer.video(&playback, &plan)?;
    // Le moniteur ne substitue le catalogue que pour la vidéo.
    assert_eq!(&renderer.audio(&p, &plan)?[..2], &[8192, -8192]);
    assert!(renderer.audio(&playback, &plan)?.iter().all(|&s| s == 0));
    let next = renderer.video(&playback, &p.plan(101)?)?;
    assert_ne!(first, next);
    let mut vertical = p.format;
    std::mem::swap(&mut vertical.width, &mut vertical.height);
    assert!(!proxy::fresh(&original, &generated, &vertical));
    let other = Format {
        fps: [30000, 1001],
        ..p.format
    };
    assert!(!proxy::fresh(&original, &generated, &other));
    fs::write(generated.path.as_ref().unwrap(), b"corrompu").unwrap();
    assert!(!proxy::fresh(&original, &generated, &p.format));
    let replaced = proxy::prepare(&p, id, &dir.0, &RUNNING)?;
    assert_ne!(replaced.path, generated.path);
    assert!(proxy::fresh(&original, &replaced, &p.format));
    fs::write(source, b"change").unwrap();
    assert!(!proxy::fresh(&original, &replaced, &p.format));
    let other = Temp::new();
    assert!(proxy::discard(&other.0, &replaced).is_err());
    assert!(proxy::discard(&dir.0, &original).is_err());
    proxy::discard(&dir.0, &replaced)?;
    assert!(!replaced.path.as_ref().unwrap().exists());
    assert!(original.path.as_ref().unwrap().exists());
    assert!(generated.path.as_ref().unwrap().exists());
    Ok(())
}

// Reproduire le contrat sérialisé par 0.1.0 indépendamment du nouveau
// générateur, y compris la clé, la variante et l'absence de version.
#[derive(serde::Serialize)]
struct LegacyInput<'a> {
    profile: &'static str,
    original: Stamp,
    sha256: &'a str,
    hdr_to_sdr: bool,
    has_audio: bool,
    format: Format,
}

#[test]
fn alpha_source_keeps_coverage_and_rejects_flattened_proxies() -> Result<(), String> {
    use sha2::{Digest, Sha256};
    use std::io::Write;
    use std::process::Stdio;
    let dir = Temp::new();
    let path = dir.0.join("alpha.mkv");
    let mut child = Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-n",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "bgra",
            "-video_size",
            "16x8",
            "-framerate",
            "25",
            "-i",
            "pipe:0",
            "-c:v",
            "ffv1",
            "-threads",
            "1",
            "-pix_fmt",
            "bgra",
        ])
        .arg(&path)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let mut raw = [[255u8, 0, 0, 0]; 16 * 8];
    raw[0] = [0, 0, 255, 255];
    child
        .stdin
        .take()
        .unwrap()
        .write_all(raw.as_flattened())
        .unwrap();
    assert!(child.wait().unwrap().success());
    let mut p = single_video(&path, false)?;
    p.format.width = 16;
    p.format.height = 8;
    p.clips[0].look.pan_x = 0.5;
    let mut renderer = Renderer::new();
    let plan = p.plan(0)?;
    let pixels = renderer.render(&p, &plan)?;
    assert_eq!(
        &pixels[..12],
        &[0, 0, 180, 255, 0, 0, 180, 255, 0, 0, 0, 255]
    );
    // Grille plus large, sans redimensionnement de la zone utile. Les
    // quatre colonnes ajoutées de chaque côté laissent passer le fond.
    let mut wide = p.clone();
    wide.format.width = 24;
    let padded = renderer.video(&wide, &wide.plan(0)?)?;
    assert_eq!(padded[4 * 4 + 3], 255);
    for row in padded.as_chunks::<{ 24 * 4 }>().0 {
        assert!((0..4).chain(20..24).all(|x| row[x * 4 + 3] == 0));
    }
    let asset = &p.assets[0];
    assert!(
        proxy::prepare(&p, asset.id, &dir.0, &RUNNING)
            .unwrap_err()
            .contains("alpha")
    );
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);

    // Simuler une ancienne fiche de cache dont l'identité de la source est
    // toujours correcte mais qui ne préserve pas la couche transparente.
    let recipe = LegacyInput {
        profile: "v1-mov-avc-gop12-pcm48-709-mobius100",
        original: stamp(&path)?,
        sha256: asset.fingerprint.as_deref().unwrap(),
        hdr_to_sdr: false,
        has_audio: false,
        format: p.format,
    };
    let key = Sha256::digest(serde_json::to_vec(&recipe).unwrap());
    let old = dir.0.join(format!("gm-proxy-{key:x}.mov"));
    fs::write(&old, b"cache historique").unwrap();
    let fingerprint = format!("{:x}", Sha256::digest(b"cache historique"));
    let record = serde_json::json!({"input":recipe,"output":stamp(&old)?,"sha256":fingerprint});
    fs::write(
        old.with_extension("json"),
        serde_json::to_vec(&record).unwrap(),
    )
    .unwrap();
    let cached = Asset {
        path: Some(old),
        fingerprint: Some(fingerprint),
        ..asset.clone()
    };
    assert!(!proxy::fresh(asset, &cached, &p.format));
    assert!(
        proxy::prepare(&p, asset.id, &dir.0, &RUNNING)
            .unwrap_err()
            .contains("alpha")
    );
    let (fallback, used) = renderer.render_with_proxies(&p, &plan, &[cached], &RUNNING)?;
    assert!(!used && fallback == pixels);
    Ok(())
}

#[test]
fn legacy_proxy_reused_without_reencoding_or_space() -> Result<(), String> {
    use sha2::{Digest, Sha256};

    let dir = Temp::new();
    let source = dir.0.join("original.mkv");
    fixture(&source, true);
    let p = single_video(&source, false)?;
    let original = &p.assets[0];
    let recipe = LegacyInput {
        profile: "v1-mov-avc-gop12-pcm48-709-mobius100",
        original: stamp(&source)?,
        sha256: original.fingerprint.as_deref().unwrap(),
        hdr_to_sdr: false,
        has_audio: true,
        format: p.format,
    };
    let key = Sha256::digest(serde_json::to_vec(&recipe).unwrap());
    let path = dir.0.join(format!("gm-proxy-{key:x}-2.mov"));
    assert!(
        Command::new("ffmpeg")
            .args(["-nostdin", "-v", "error", "-n", "-i"])
            .arg(&source)
            .args([
                "-c:v",
                "libx264",
                "-threads",
                "2",
                "-g",
                "12",
                "-bf",
                "0",
                "-video_track_timescale",
                "25",
                "-c:a",
                "pcm_s16le"
            ])
            .arg(&path)
            .status()
            .unwrap()
            .success()
    );
    let info = probe(&path, &p.format, false)?;
    assert!(info.has_audio);
    let manifest = path.with_extension("json");
    let mut record = serde_json::json!({
        "input": recipe, "output": stamp(&path)?, "sha256": info.fingerprint
    });
    let raw = serde_json::to_vec(&record).unwrap();
    fs::write(&manifest, &raw).unwrap();
    let reused = proxy::with_quota(&p, original.id, &dir.0, &RUNNING, 0)?;
    assert_eq!(reused.path.as_ref(), Some(&path));
    assert!(reused.has_audio && proxy::fresh(original, &reused, &p.format));
    assert_eq!(fs::read(&manifest).unwrap(), raw);
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 3);
    for version in [2, 99] {
        record["version"] = version.into();
        fs::write(&manifest, serde_json::to_vec(&record).unwrap()).unwrap();
        assert!(!proxy::fresh(original, &reused, &p.format));
        assert!(proxy::discard(&dir.0, &reused).is_err());
        assert!(proxy::with_quota(&p, original.id, &dir.0, &RUNNING, 0).is_err());
    }
    fs::write(&manifest, &raw).unwrap();
    proxy::discard(&dir.0, &reused)?;
    assert!(source.exists() && !path.exists() && !manifest.exists());
    Ok(())
}

#[test]
fn ntsc_coarse_container_preserves_cfr() -> Result<(), String> {
    let dir = Temp::new();
    let path = dir.0.join("ntsc.mkv");
    assert!(
        Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-n",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=160x90:rate=30000/1001:duration=1",
                "-c:v",
                "ffv1",
                "-threads",
                "2"
            ])
            .arg(&path)
            .status()
            .unwrap()
            .success()
    );
    let mut p = single_video(&path, false)?;
    p.format.fps = [30000, 1001];
    let id = p.assets[0].id;
    let mut a = probe(&path, &p.format, false)?;
    a.id = id;
    p.format.frames = a.frames;
    p.clips[0].end = a.frames;
    p.assets[0] = a;
    assert_eq!(p.format.frames, 30);
    let mut r = Renderer::new();
    let pixels = decode(
        &path,
        &[
            "-vf",
            "scale=w=160:h=90:flags=bicubic:in_color_matrix=bt601,format=bgra",
            "-fps_mode",
            "passthrough",
            "-f",
            "rawvideo",
        ],
    );
    let size = pixel_bytes(&p.format)?;
    for n in 0..30 {
        let start = n as usize * size;
        assert!(
            r.video(&p, &p.plan(n)?)? == pixels[start..start + size],
            "image {n}"
        );
    }
    Ok(())
}

#[test]
fn audio_seek_impulse_after_four_seconds() -> Result<(), String> {
    let dir = Temp::new();
    let path = dir.0.join("impulsion.mkv");
    assert!(
        Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-n",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=160x90:rate=25:duration=8",
                "-f",
                "lavfi",
                "-i",
                r"aevalsrc=if(eq(n\,307200)\,0.25\,0)|if(eq(n\,307200)\,-0.25\,0):s=48000:d=8",
                "-c:v",
                "ffv1",
                "-threads",
                "2",
                "-c:a",
                "pcm_s16le"
            ])
            .arg(&path)
            .status()
            .unwrap()
            .success()
    );
    let mut p = single_video(&path, false)?;
    p.clips[0].linked_audio = Some(gm_core::ClipId(4));
    let target = p.plan(160)?;
    let audio = Renderer::new().audio(&p, &target)?;
    let pulse = audio.iter().position(|&s| s == 8192);
    assert_eq!(pulse, Some(0));
    Ok(())
}

#[test]
#[ignore = "mesure manuelle des sauts et du retour image par image"]
fn measure_seek_and_reverse() -> Result<(), String> {
    let dir = Temp::new();
    let path = dir.0.join("seek.mkv");
    fixture(&path, true);
    let p = single_video(&path, false)?;
    for pass in 0..5 {
        let mut reference = Vec::new();
        for optimized in [pass % 2 == 1, pass % 2 == 0] {
            let mut r = Renderer::new();
            let mut result = Vec::new();
            let now = std::time::Instant::now();
            let mut jumps = Vec::new();
            for n in [0, 123, 1, 122, 2, 121, 3, 120, 4, 119] {
                let t = std::time::Instant::now();
                if !optimized {
                    r.spare = None;
                }
                result.push(r.video(&p, &p.plan(n)?)?);
                jumps.push(t.elapsed().as_micros());
            }
            let seeks = now.elapsed().as_micros();
            let mut pids = std::collections::BTreeSet::new();
            let start = std::time::Instant::now();
            for n in (90..110).rev() {
                if !optimized {
                    r.pictures.clear();
                    r.spare = None;
                }
                result.push(r.video(&p, &p.plan(n)?)?);
                pids.insert(
                    r.pictures
                        .values()
                        .next()
                        .unwrap()
                        .stream
                        .as_ref()
                        .unwrap()
                        .process
                        .id(),
                );
            }
            let reverse = start.elapsed().as_micros();
            if reference.is_empty() {
                reference = result;
            } else {
                assert!(reference == result);
            }
            eprintln!(
                "{} {} {seeks} {reverse} {} {jumps:?}",
                pass + 1,
                if optimized { "B" } else { "A" },
                pids.len()
            );
        }
    }
    Ok(())
}

#[test]
fn purge_refuses_symlinks_and_hardlinks() -> Result<(), String> {
    let dir = Temp::new();
    let source = dir.0.join("original.mkv");
    fixture(&source, false);
    let p = single_video(&source, false)?;
    for symlink in [false, true] {
        let proxy = proxy::prepare(&p, p.assets[0].id, &dir.0, &RUNNING)?;
        let path = proxy.path.as_ref().unwrap();
        if symlink {
            fs::remove_file(path).unwrap();
            std::os::unix::fs::symlink(&source, path).unwrap();
        } else {
            fs::hard_link(path, dir.0.join("lien-utilisateur")).unwrap();
        }
        assert!(super::proxy::discard(&dir.0, &proxy).is_err());
        assert!(path.exists() && source.exists());
    }
    Ok(())
}

#[test]
#[ignore = "qualification de 30 000 images et 48 048 000 trames stéréo"]
fn ntsc_30000_frames() -> Result<(), String> {
    use gm_core::{AssetId, Clip, ClipId, KeyId};
    let dir = Temp::new();
    let mut p = compact();
    p.format.width = 80;
    p.format.height = 46;
    p.format.fps = [30000, 1001];
    p.format.frames = 30000;
    let title = p.titles.remove(0);
    p.clips.clear();
    for asset in &mut p.assets {
        asset.frames = 30000;
    }
    p.next_id = 5000;
    for i in 0..301u64 {
        p.clips.push(Clip {
            id: ClipId(3 + i * 2),
            track: gm_core::TrackId(1),
            opacity: 1.,
            transition: 0,
            speed: Vec::new(),
            audio_offset: 0,
            asset: AssetId(1 + i % 2),
            start: i * 30000 / 301,
            end: (i + 1) * 30000 / 301,
            source_in: i * 30000 / 301,
            linked_audio: Some(ClipId(4 + i * 2)),
            gain: 1.0,
            look: Default::default(),
            curves: Default::default(),
        });
    }
    for i in 0..20u64 {
        let mut item = title.clone();
        item.id = ClipId(1000 + i);
        item.start = i * 1500;
        item.end = item.start + 200;
        item.x = 40.0;
        item.size = 7.0;
        for (k, key) in item
            .curves
            .get_mut(&gm_core::PropertyKind::Y)
            .unwrap()
            .iter_mut()
            .enumerate()
        {
            key.id = KeyId(2000 + i * 2 + k as u64);
            key.value *= 0.5;
        }
        p.titles.push(item);
    }
    let path = dir.0.join("ntsc-30000.mkv");
    let mut rendered = 0;
    export(&p, 0..30000, &path, &RUNNING, |n| rendered = n)?;
    assert_eq!(rendered, 30000);
    let mut video = ffmpeg();
    local_input(&mut video, fs::File::open(&path).unwrap());
    video.args([
        "-map",
        "0:v",
        "-fps_mode",
        "passthrough",
        "-pix_fmt",
        "bgra",
        "-f",
        "rawvideo",
        "pipe:1",
    ]);
    let mut audio = ffmpeg();
    local_input(&mut audio, fs::File::open(&path).unwrap());
    audio.args(["-map", "0:a", "-f", "s16le", "pipe:1"]);
    let mut pixels = Process::reader(&mut video, "Vidéo NTSC")?;
    let mut samples = Process::reader(&mut audio, "Audio NTSC")?;
    let mut rgba = vec![0; pixel_bytes(&p.format)?];
    let mut pcm = Vec::new();
    let mut renderer = Renderer::new();
    let mut total = 0usize;
    for i in 0..30000 {
        let plan = p.plan(i)?;
        pixels.exact(&mut rgba, &RUNNING)?;
        assert!(rgba == renderer.render(&p, &plan)?, "image {i}");
        let expected = renderer.audio(&p, &plan)?;
        pcm.resize(expected.len() * 2, 0);
        samples.exact(&mut pcm, &RUNNING)?;
        assert!(
            expected
                .iter()
                .flat_map(|x| x.to_le_bytes())
                .eq(pcm.iter().copied()),
            "PCM {i}"
        );
        total += pcm.len() / 4;
    }
    assert_eq!(total, 48048000);
    assert!(
        pixels
            .exact(&mut [0u8], &RUNNING)
            .unwrap_err()
            .contains("fin de flux")
    );
    assert!(
        samples
            .exact(&mut [0u8], &RUNNING)
            .unwrap_err()
            .contains("fin de flux")
    );
    Ok(())
}

fn level_fixture(path: &Path) {
    assert!(
        Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-n",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=160x90:rate=25:duration=1",
                "-f",
                "lavfi",
                "-i",
                "aevalsrc=0.25|-0.25:s=48000:d=1",
                "-c:v",
                "ffv1",
                "-threads",
                "2",
                "-c:a",
                "pcm_s16le"
            ])
            .arg(path)
            .status()
            .unwrap()
            .success()
    );
}

#[test]
fn stereo_fade_before_clipping_survives_two_cuts_and_export() -> Result<(), String> {
    use gm_core::{Action, ClipId, Controller, Look};
    let dir = Temp::new();
    let path = dir.0.join("palier.mkv");
    level_fixture(&path);
    let mut p = single_video(&path, false)?;
    let c = &mut p.clips[0];
    c.source_in = 5;
    c.end = 10;
    c.linked_audio = Some(ClipId(4));
    c.gain = 8.0;
    c.look = Look {
        start: 5,
        end: 15,
        audio_in: 2,
        audio_out: 2,
        fade_in: 2,
        fade_out: 2,
        zoom: 1.5,
        pan_x: 5.,
        pan_y: -2.,
        exposure: 0.25,
        saturation: 0.8,
        vignette: 0.7,
        blur: 2,
        ..Look::default()
    };
    let clip = c.id;
    let mut editor = Controller::new(p.clone())?;
    editor.apply(Action::Split(clip, 1))?;
    editor.apply(Action::Split(editor.project().clips[1].id, 9))?;
    let mut a = Renderer::new();
    let mut b = Renderer::new();
    let mut pcm = Vec::new();
    let mut bgra = Vec::new();
    for frame in 0..10 {
        let first = p.plan(frame)?;
        let split = editor.project().plan(frame)?;
        let reference = a.audio(&p, &first)?;
        assert_eq!(reference, b.audio(editor.project(), &split)?);
        pcm.extend(reference);
        bgra.extend(a.render(&p, &first)?);
    }
    let frames = pcm.as_chunks::<2>().0;
    assert_eq!(frames.len(), 19200);
    assert_eq!(frames[0], [0, 0]);
    assert_eq!(frames[1], [17, -17]);
    assert_eq!(frames[960], [16384, -16384]);
    assert_eq!(frames[1920], [32767, -32768]);
    for i in 0..3840 {
        assert_eq!(frames[i], frames[19199 - i]);
    }
    let path = dir.0.join("fondu.mkv");
    export(editor.project(), 0..10, &path, &RUNNING, |_| {})?;
    let rendered = decode(&path, &["-map", "0:a", "-f", "s16le"]);
    assert!(pcm.iter().flat_map(|x| x.to_le_bytes()).eq(rendered));
    assert!(
        bgra == decode(
            &path,
            &["-map", "0:v", "-pix_fmt", "bgra", "-f", "rawvideo"]
        )
    );
    Ok(())
}

#[test]
fn fade_limits_and_ntsc_phase() -> Result<(), String> {
    let mut p = Project::demo();
    p.format.fps = [30000, 1001];
    let mut plan = p.plan(0)?;
    plan.look.start = 1;
    plan.look.end = 5;
    plan.look.audio_in = 2;
    plan.look.audio_out = 2;
    let e = Envelope::new(&plan.format, &plan.look)?.unwrap();
    assert_eq!((e.start, e.end, e.rise, e.fall), (1601, 8008, 3203, 3204));
    assert_eq!(e.amplitude(1601), 0.);
    assert_eq!(e.amplitude(8007), 0.);
    assert!((e.amplitude(6405) - 0.5).abs() < 1e-10);
    let mut r = Renderer::new();
    plan.look.audio_out = 5;
    assert!(r.audio(&p, &plan).is_err());
    plan.look.end = u64::MAX;
    assert!(r.audio(&p, &plan).is_err());
    plan.look = Default::default();
    plan.gain = f64::NAN;
    assert!(r.audio(&p, &plan).is_err());
    plan.gain = 1.;
    plan.source_sample = u64::MAX;
    assert!(r.audio(&p, &plan).is_err());
    Ok(())
}

#[test]
fn portrait_avc_variable_pts_and_aac() -> Result<(), String> {
    let dir = Temp::new();
    let landscape = dir.0.join("source.mp4");
    let portrait = dir.0.join("rotation.mp4");
    assert!(
        Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-n",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=160x90:rate=25:duration=6",
                "-f",
                "lavfi",
                "-i",
                "anullsrc=r=48000:cl=stereo:d=6",
                "-vf",
                r"select=not(eq(mod(n\,3)\,1))",
                "-fps_mode",
                "vfr",
                "-c:v",
                "libx264",
                "-g",
                "24",
                "-threads",
                "2",
                "-c:a",
                "aac"
            ])
            .arg(&landscape)
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-n",
                "-display_rotation:v:0",
                "90",
                "-i"
            ])
            .arg(&landscape)
            .args(["-map", "0", "-c", "copy"])
            .arg(&portrait)
            .status()
            .unwrap()
            .success()
    );
    let mut p = single_video(&portrait, false)?;
    assert!(p.assets[0].has_audio);
    p.format.width = 90;
    p.format.height = 160;
    p.clips[0].linked_audio = Some(gm_core::ClipId(4));
    let mut r = Renderer::new();
    let first = r.video(&p, &p.plan(0)?)?;
    assert!(r.video(&p, &p.plan(1)?)? == first);
    assert!(r.video(&p, &p.plan(2)?)? != first);
    let expected = decode(
        &portrait,
        &[
            "-map",
            "0:v:0",
            "-frames:v",
            "1",
            "-vf",
            "scale=flags=bicubic:in_color_matrix=bt601,format=bgra",
            "-f",
            "rawvideo",
        ],
    );
    assert!(first == expected);
    let mut late = Vec::new();
    for frame in 3..=123 {
        late = r.video(&p, &p.plan(frame)?)?;
    }
    assert!(late == Renderer::new().video(&p, &p.plan(123)?)?);
    let block = r.audio(&p, &p.plan(123)?)?;
    assert_eq!(block.len(), 3840);
    let id = p.assets[0].id;
    let clip = p.clips[0].id;
    let moved = dir.0.join("téléphone déplacé.mp4");
    fs::rename(&portrait, &moved).unwrap();
    assert!(r.video(&p, &p.plan(123)?).is_err());
    let mut editor = gm_core::Controller::new(p)?;
    let format = editor.project().format;
    let wrong = probe(&landscape, &format, false)?;
    assert!(editor.apply(gm_core::Action::Relink(id, wrong)).is_err());
    editor.apply(gm_core::Action::Relink(id, probe(&moved, &format, false)?))?;
    editor.apply(gm_core::Action::Split(clip, 120))?;
    let restored = editor.project();
    let plan = restored.plan(123)?;
    assert!(late == r.render(restored, &plan)?);
    assert_eq!(r.audio(restored, &plan)?, block);
    editor.undo()?;
    editor.undo()?;
    assert!(moved.is_file());
    Ok(())
}

#[test]
fn export_checks_only_visible_titles_before_creating_output() -> Result<(), String> {
    use gm_core::{Action, Controller};
    let temp = Temp::new();
    let mut p = compact();
    let title = p.titles[0].id;
    p.titles[0].start = 100;
    p.titles[0].text = "HORIZON\u{10ffff}".into();
    let mut editor = Controller::new(p)?;
    editor.apply(Action::Nest(vec![title]))?;
    let path = temp.0.join("plage.mkv");
    let err = export(editor.project(), 99..101, &path, &RUNNING, |_| {}).unwrap_err();
    assert!(err.contains("Glyphe absent"), "{err}");
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 0);
    export(editor.project(), 99..100, &path, &RUNNING, |_| {})
}

#[test]
fn glyph_preflight_follows_local_opacity_not_rest() -> Result<(), String> {
    use gm_core::{Key, KeyId, Mode, PropertyKind};
    let temp = Temp::new();
    let mut p = compact();
    let title = &mut p.titles[0];
    title.start = 100;
    title.text = "\u{10ffff}".into();
    title.curves.insert(
        PropertyKind::Opacity,
        vec![
            Key {
                id: KeyId(10),
                at: 0,
                value: 0.,
                mode: Mode::Hold,
            },
            Key {
                id: KeyId(11),
                at: 6,
                value: 1.,
                mode: Mode::Hold,
            },
        ],
    );
    p.next_id = 12;
    export(
        &p,
        100..106,
        &temp.0.join("invisible.mkv"),
        &RUNNING,
        |_| {},
    )?;
    p.titles[0].opacity = 0.;
    let path = temp.0.join("visible.mkv");
    let mut started = false;
    let message = export(&p, 100..107, &path, &RUNNING, |_| started = true).unwrap_err();
    assert!(message.contains("Glyphe absent") && !started && !path.exists());
    Ok(())
}

#[test]
fn motion_seven_curves_split_partial_ntsc_matches_pixels_and_pcm() -> Result<(), String> {
    use gm_core::{Action, Controller, PropertyKind};
    let mut p = Project::motion();
    p.format.fps = [30000, 1001];
    for (frame, expected) in [
        (25, [720., 810., 100., 0.6, 1., -48., 24.]),
        (50, [960., 567., 130., 0.8, 1.1, 0., 0.]),
        (75, [1200., 324., 160., 1., 1.2, 48., -24.]),
    ] {
        let plan = p.plan(frame)?;
        let l = &plan.layers[0];
        let actual = [
            l.x,
            l.y,
            l.size,
            l.opacity,
            plan.look.zoom,
            plan.look.pan_x,
            plan.look.pan_y,
        ];
        for (a, b) in actual.into_iter().zip(expected) {
            assert!(
                (a - b).abs() < 1e-10,
                "image {frame}, obtenu {a}, attendu {b}"
            );
        }
    }
    // Conserver les sept courbes en réduisant les grandeurs spatiales au
    // douzième. Moins de cinq Mio de pixels pour la comparaison complète.
    p.format.width = 160;
    p.format.height = 90;
    for (kind, keys) in p.titles[0].curves.iter_mut().chain(&mut p.clips[0].curves) {
        if !matches!(kind, PropertyKind::Opacity | PropertyKind::Zoom) {
            for key in keys {
                key.value /= 12.;
            }
        }
    }
    let mut editor = Controller::new(p.clone())?;
    editor.apply(Action::Split(p.clips[0].id, 47))?;
    let cut = editor.project();
    let dir = Temp::new();
    let file = dir.0.join("mouvement.mkv");
    let range = 23..104;
    export(cut, range.clone(), &file, &RUNNING, |_| {})?;
    let video = decode(
        &file,
        &[
            "-map",
            "0:v",
            "-fps_mode",
            "passthrough",
            "-pix_fmt",
            "bgra",
            "-f",
            "rawvideo",
        ],
    );
    let sound = decode(&file, &["-map", "0:a", "-f", "s16le"]);
    let size = pixel_bytes(&p.format)?;
    let first = p.format.sample_at(range.start)?;
    let count = p.format.sample_at(range.end)? - first;
    assert_eq!(count, 129730);
    assert_ne!(count, p.format.sample_at(range.end - range.start)?);
    assert_eq!(sound.len(), count as usize * 4);
    assert_eq!(video.len(), (range.end - range.start) as usize * size);
    let mut baseline = Project::demo();
    baseline.format = p.format;
    let mut player = Renderer::new();
    let mut reference = vec![0; size];
    for frame in range.clone() {
        let plan = p.plan(frame)?;
        let after = cut.plan(frame)?;
        assert_eq!(plan.look, after.look);
        assert_eq!(plan.layers, after.layers);
        assert_eq!(plan.source_frame, after.source_frame);
        assert_eq!(plan.source_sample, after.source_sample);
        gm_composite::paint(&plan, &mut reference)?;
        let offset = (frame - range.start) as usize * size;
        assert!(reference == video[offset..offset + size], "FFV1 à {frame}");
        assert!(
            reference == player.render(cut, &after)?,
            "moniteur à {frame}"
        );
        let pcm = player.audio(&baseline, &baseline.plan(frame)?)?;
        let pos = (plan.audio_start - first) as usize * 4;
        assert!(
            pcm.iter()
                .flat_map(|x| x.to_le_bytes())
                .eq(sound[pos..pos + pcm.len() * 2].iter().copied()),
            "PCM à {frame}"
        );
    }
    Ok(())
}

#[test]
fn multitrack_adds_before_saturation_and_honours_solo() -> Result<(), String> {
    let mut p = reduced(Project::multitrack());
    let mut r = Renderer::new();
    let mut plan = p.plan(50)?;
    assert_eq!(plan.audio.len(), 2);
    // Deux crêtes opposées et synchrones, chacune hors plage à elle seule.
    plan.audio[0].gain = 64.;
    plan.audio[1].source_sample = 19_200;
    plan.audio[1].gain = 40.;
    assert_eq!(&r.audio(&p, &plan)?[..2], &[23_040, 23_040]);
    plan.audio[1].gain = 1.;
    assert_eq!(&r.audio(&p, &plan)?[..2], &[i16::MAX; 2]);
    plan.audio[1].track = plan.audio[0].track;
    assert!(r.audio(&p, &plan).is_err());
    plan.audio[1].track = TrackId(2);
    plan.audio[1].end += 1;
    assert!(r.audio(&p, &plan).is_err());

    p.tracks[1].hidden = true;
    p.tracks[1].solo = true;
    let solo = p.plan(45)?;
    assert_eq!(solo.video.len(), 1);
    let sound = r.audio(&p, &solo)?;
    assert!(sound[..240 * 2].iter().all(|&x| x == 0));
    assert_eq!(&sound[240 * 2..241 * 2], &[-480, -480]);
    p.tracks[0].hidden = true;
    assert_eq!(sound, r.audio(&p, &p.plan(45)?)?);
    p.tracks[1].muted = true;
    assert!(r.audio(&p, &p.plan(45)?)?.iter().all(|&x| x == 0));
    Ok(())
}

#[test]
fn multitrack_real_dissolve_cut_and_delayed_pcm_export() -> Result<(), String> {
    use gm_core::{Action, Controller};
    let dir = Temp::new();
    let mut p = reduced(Project::multitrack());
    attach_media(&mut p, &dir)?;
    let mut editor = Controller::new(p.clone())?;
    editor.apply(Action::Split(p.clips[0].id, 80))?;
    let split = editor.project();
    let mut r = Renderer::new();
    let sound = r.audio(&p, &p.plan(45)?)?;
    assert_eq!(&sound[240 * 2..241 * 2], &[4096, -4096]);
    assert!(sound[..240 * 2].iter().all(|&x| x == 0));
    let cut = p.plan(100)?;
    assert_eq!(cut.video.len(), 3);
    assert_eq!(cut.video[0].source_frame, 100);
    assert_eq!(cut.video[1].source_frame, 10);
    assert_eq!(cut.video[1].opacity, 0.5);
    assert_eq!(cut.video[2].source_frame, 65);
    let mut active = Vec::new();
    for frame in [99, 100, 101] {
        let plan = p.plan(frame)?;
        r.render(&p, &plan)?;
        r.audio(&p, &plan)?;
        assert_eq!((r.pictures.len(), r.sounds.len()), (3, 2));
        let pids: Vec<_> = plan
            .video
            .iter()
            .map(|l| r.pictures[&l.clip].stream.as_ref().unwrap().process.id())
            .collect();
        if frame == 99 {
            active = pids;
        } else {
            assert_eq!(active, pids);
        }
        let cached: usize = r
            .pictures
            .values()
            .flat_map(|reader| reader.window.iter().map(|(_, pixels)| pixels.len()))
            .sum();
        assert!(cached <= WINDOW_BYTES);
    }
    for (frame, pictures, sounds) in [(106, 2, 2), (140, 1, 2), (141, 1, 1)] {
        let plan = p.plan(frame)?;
        r.render(&p, &plan)?;
        r.audio(&p, &plan)?;
        assert_eq!((r.pictures.len(), r.sounds.len()), (pictures, sounds));
    }
    drop(r);
    // Le moniteur de référence est évalué avant la coupe, le fichier après.
    let path = dir.0.join("superposition.mkv");
    export(split, 0..200, &path, &RUNNING, |_| {})?;
    compare_lossless(&p, &path, &mut Renderer::new())?;
    Ok(())
}

#[test]
fn stale_proxy_falls_back_only_for_its_layer() -> Result<(), String> {
    let dir = Temp::new();
    let mut p = reduced(Project::multitrack());
    attach_media(&mut p, &dir)?;
    let proxies = [
        proxy::prepare(&p, p.assets[0].id, &dir.0, &RUNNING)?,
        proxy::prepare(&p, p.assets[1].id, &dir.0, &RUNNING)?,
    ];
    let mut monitor = Renderer::new();
    let plan = p.plan(100)?;
    let (both, used) = monitor.render_with_proxies(&p, &plan, &proxies, &RUNNING)?;
    assert!(used);
    fs::write(proxies[0].path.as_ref().unwrap(), b"ancien").unwrap();
    let (actual, used) = monitor.render_with_proxies(&p, &plan, &proxies, &RUNNING)?;
    assert!(used && actual != both);
    let mut reference = p.clone();
    reference.assets[1] = proxies[1].clone();
    assert!(actual == Renderer::new().render(&reference, &plan)?);
    assert_eq!(&monitor.audio(&p, &plan)?[..2], &[8192, -8192]);
    fs::write(proxies[1].path.as_ref().unwrap(), b"ancien").unwrap();
    let (original, used) = monitor.render_with_proxies(&p, &plan, &proxies, &RUNNING)?;
    assert!(!used && original == Renderer::new().render(&p, &plan)?);
    Ok(())
}

#[test]
fn export_checks_virtual_handles_and_audio_tail_before_render() -> Result<(), String> {
    let dir = Temp::new();
    let mut p = reduced(Project::multitrack());
    p.assets[1].path = Some(dir.0.join("absent.mkv"));
    p.tracks[1].hidden = true;
    p.tracks[1].muted = true;
    let path = dir.0.join("essai.mkv");
    // Pas de contribution à 94, puis B apparaît avant son début nominal à 100.
    export(&p, 94..95, &dir.0.join("valide.mkv"), &RUNNING, |_| {})?;
    assert!(export(&p, 95..96, &path, &RUNNING, |_| panic!()).is_err());
    assert!(!path.exists());
    p.tracks[0].hidden = true;
    p.tracks[0].muted = true;
    p.tracks[1].muted = false;
    assert!(export(&p, 140..141, &path, &RUNNING, |_| panic!()).is_err());
    assert!(!path.exists());
    export(&p, 141..142, &path, &RUNNING, |_| {})?;
    Ok(())
}

#[test]
fn automated_pcm_and_opacity_follow_delayed_keys_at_ntsc() -> Result<(), String> {
    use gm_core::{Action, Controller, Key, KeyId, Mode, PropertyKind};
    let dir = Temp::new();
    let path = dir.0.join("palier.mkv");
    level_fixture(&path);
    let mut p = single_video(&path, false)?;
    p.format.fps = [30_000, 1_001];
    p.format.frames = 8;
    p.next_id = 15;
    p.tracks[0].gain = 2.;
    let c = &mut p.clips[0];
    c.end = 6;
    c.look.end = 6;
    c.look.audio_in = 2;
    c.gain = 0.;
    c.opacity = 0.;
    c.linked_audio = Some(ClipId(4));
    let key = |id, at, value| Key {
        id: KeyId(id),
        at,
        value,
        mode: Mode::Linear,
    };
    c.curves.insert(
        PropertyKind::Gain,
        vec![key(10, 0, 0.), key(11, 2, 1.), key(12, 4, 0.)],
    );
    c.curves.insert(
        PropertyKind::ClipOpacity,
        vec![key(13, 0, 0.), key(14, 2, 1.)],
    );
    p.validate()?;
    let mut renderer = Renderer::new();
    let start = p.plan(0)?;
    assert_eq!(start.gain, 0.);
    let first = renderer.audio(&p, &start)?;
    assert_eq!(first[0], 0);
    assert!(first[1600] > 0);
    assert_eq!(p.plan(1)?.video[0].opacity, 0.5);

    p.clips[0].audio_offset = 240;
    let mut editor = Controller::new(p.clone())?;
    editor.apply(Action::Split(p.clips[0].id, 1))?;
    let split = editor.project();
    let mut reference = Vec::new();
    let mut video = Vec::new();
    for frame in 0..8 {
        let plan = p.plan(frame)?;
        reference.extend(renderer.audio(&p, &plan)?);
        video.extend(renderer.render(&p, &plan)?);
    }
    // Grille 30 000/1 001, sommet de la rampe et fin du fondu à
    // floor(2 × 48 000 × 1 001 / 30 000) + 240 = 3 443 trames.
    let pairs = reference.as_chunks::<2>().0;
    for (sample, pair) in pairs.iter().enumerate() {
        let x = sample.saturating_sub(240) as f64 / 3203.;
        let gain = (1. - (x - 1.).abs()).max(0.);
        let expected = (16_384. * gain * x.min(1.)).round() as i16;
        assert_eq!(*pair, [expected, -expected], "trame {sample}");
    }
    assert_eq!(pairs[3443], [16384, -16384]);
    let path = dir.0.join("gain-anime.mkv");
    export(split, 0..8, &path, &RUNNING, |_| {})?;
    let actual = decode(&path, &["-map", "0:a", "-f", "s16le"]);
    assert!(reference.iter().flat_map(|x| x.to_le_bytes()).eq(actual));
    assert!(
        video
            == decode(
                &path,
                &["-map", "0:v", "-pix_fmt", "bgra", "-f", "rawvideo"]
            )
    );
    Ok(())
}

#[test]
fn masked_animation_matches_partial_export_across_dissolve() -> Result<(), String> {
    use gm_core::{BlendMode, Key, KeyId, Look, MaskShape, Mode, PropertyKind};
    let dir = Temp::new();
    let mut p = reduced(Project::multitrack());
    let top = &mut p.clips[2];
    top.look = Look {
        mask: MaskShape::Ellipse,
        mask_width: 0.62,
        mask_height: 0.91,
        feather: 0.35,
        blend: BlendMode::Screen,
        zoom: 1.2,
        anchor_x: 0.4,
        anchor_y: 0.55,
        contrast: 0.8,
        temperature: 0.25,
        blur: 1,
        ..Look::default()
    };
    for (kind, from, to) in [
        (PropertyKind::Rotation, -45., 45.),
        (PropertyKind::MaskX, 0.25, 0.75),
        (PropertyKind::MaskY, 0.625, 0.375),
    ] {
        let id = p.next_id;
        top.curves.insert(
            kind,
            vec![
                Key {
                    id: KeyId(id),
                    at: 54,
                    value: from,
                    mode: Mode::Linear,
                },
                Key {
                    id: KeyId(id + 1),
                    at: 66,
                    value: to,
                    mode: Mode::Linear,
                },
            ],
        );
        p.next_id += 2;
    }
    let left = p.plan(94)?.video.pop().unwrap().look;
    assert_eq!(
        (left.rotation, left.mask_x, left.mask_y),
        (-45., 0.25, 0.625)
    );
    let middle = p.plan(100)?.video.pop().unwrap().look;
    assert_eq!(
        (middle.rotation, middle.mask_x, middle.mask_y),
        (0., 0.5, 0.5)
    );
    let path = dir.0.join("masque.mkv");
    export(&p, 94..107, &path, &RUNNING, |_| {})?;
    let pixels = decode(
        &path,
        &["-map", "0:v", "-pix_fmt", "bgra", "-f", "rawvideo"],
    );
    let size = pixel_bytes(&p.format)?;
    assert_eq!(pixels.len(), size * 13);
    let mut renderer = Renderer::new();
    for (frame, image) in (94..107).zip(pixels.chunks_exact(size)) {
        assert!(
            renderer.render(&p, &p.plan(frame)?)? == image,
            "image {frame}"
        );
    }
    Ok(())
}

#[test]
fn nested_vector_and_caption_preflight_matches_lossless() -> Result<(), String> {
    use gm_core::{Action, Controller, Graphic, GraphicKind, Mode, TextAlign};
    let dir = Temp::new();
    let mut p = compact();
    let id = p.titles[0].id;
    let shape = Graphic {
        kind: GraphicKind::Bezier,
        fill: [245, 22, 32],
        stroke: [49, 142, 201],
        stroke_width: 2.,
        aspect: 2.,
        ..Graphic::default()
    };
    // Le libellé masqué d'une forme n'est ni dessiné ni inspecté comme texte.
    p.titles[0].text = "\u{10ffff}".into();
    let mut editor = Controller::new(p)?;
    editor.apply(Action::Graphic(id, shape))?;
    editor.apply(Action::SetKey(id, 3, 43., Mode::Linear))?;
    editor.apply(Action::Nest(vec![id]))?;
    let caption = ClipId(editor.project().next_id);
    editor.apply(Action::AddTitle("Lumière".into(), 0, 8))?;
    editor.apply(Action::Graphic(
        caption,
        Graphic {
            kind: GraphicKind::Caption,
            fill: [32, 218, 122],
            align: TextAlign::Left,
            tracking: 0.1,
            ..Graphic::default()
        },
    ))?;
    let p = editor.project();
    let path = dir.0.join("graphique.mkv");
    export(p, 0..8, &path, &RUNNING, |_| {})?;
    let pixels = decode(
        &path,
        &["-map", "0:v", "-pix_fmt", "bgra", "-f", "rawvideo"],
    );
    let mut monitor = Renderer::new();
    for (frame, image) in pixels.chunks_exact(pixel_bytes(&p.format)?).enumerate() {
        let plan = p.plan(frame as u64)?;
        assert_eq!(plan.layers.len(), 2);
        assert!(monitor.render(p, &plan)? == image, "image {frame}");
    }
    editor.apply(Action::Text(caption, "\u{10ffff}".into()))?;
    let refused = dir.0.join("invalide.mkv");
    assert!(
        export(editor.project(), 0..8, &refused, &RUNNING, |_| {})
            .unwrap_err()
            .contains("Glyphe")
    );
    assert!(!refused.exists());
    Ok(())
}

mod color;
mod nested;
mod pictures;
mod presentation;
mod speed;
mod variant;
