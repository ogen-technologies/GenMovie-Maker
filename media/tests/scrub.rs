//! cargo test --release --offline --locked -p gm-media --test scrub -- --ignored --nocapture
//! Lecture synchrone jusqu'au bloc BGRA 1080p, sans file Qt, écran ni son.
//! Un lecteur neuf par variante et passage. Le premier accès à l'image 75
//! est isolé des recherches suivantes. Les fichiers, les empreintes et le
//! cache système peuvent déjà être chauds après la préparation du proxy.

use gm_core::{Asset, AssetId, Clip, ClipId, Format, Project};
use gm_media::{Renderer, probe, proxy};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fixture(path: &Path) -> Result<(), String> {
    let status = Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-n",
            "-filter_threads",
            "2",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=160x90:rate=25:duration=6",
            "-vf",
            r"select=not(eq(mod(n\,3)\,1)),scale=3840:2160:flags=neighbor",
            "-fps_mode",
            "vfr",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-crf",
            "28",
            "-g",
            "24",
            "-threads",
            "2",
            "-pix_fmt",
            "yuv420p",
        ])
        .arg(path)
        .status()
        .map_err(|e| e.to_string())?;
    assert!(status.success(), "Encodage de la mire UHD impossible");
    // Vérifier la cadence dans le fichier, indépendamment du filtre demandé.
    let check = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=codec_name,width,height:packet=pts",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .map_err(|e| e.to_string())?;
    assert!(check.status.success());
    let info: serde_json::Value =
        serde_json::from_slice(&check.stdout).map_err(|e| e.to_string())?;
    let video = &info["streams"][0];
    assert_eq!(video["codec_name"], "h264");
    assert_eq!(video["width"], 3840);
    assert_eq!(video["height"], 2160);
    let mut pts: Vec<_> = info["packets"]
        .as_array()
        .ok_or("Paquets vidéo absents")?
        .iter()
        .map(|p| p["pts"].as_i64().expect("PTS vidéo"))
        .collect();
    pts.sort_unstable();
    assert_eq!(pts.len(), 100);
    let steps: BTreeSet<_> = pts.windows(2).map(|p| p[1] - p[0]).collect();
    assert_eq!(steps.len(), 2, "La mire doit être VFR");
    let short = *steps.first().expect("Premier pas VFR");
    assert!(short > 0 && steps.contains(&(2 * short)));
    Ok(())
}

#[derive(Default)]
struct Measurements {
    first: Vec<u128>,
    seeks: Vec<u128>,
    refused: usize,
}

impl Measurements {
    fn pass(
        &mut self,
        pass: u64,
        project: &Project,
        original: Option<&Asset>,
        direct: bool,
    ) -> Vec<[u8; 32]> {
        let label = match (original, direct) {
            (None, _) => "original",
            (Some(_), true) => "proxy",
            (Some(_), false) => "proxy_preroll",
        };
        let mut hashes = Vec::new();
        let running = AtomicBool::new(false);
        let mut reader = Renderer::new();
        // 50 paires distinctes entre les images 0..49 et 100..149.
        // Chaque passage parcourt les deux bandes. L'original reprend la
        // première paire de la même passe, sans recherche simultanée.
        let pairs = if original.is_some() { 10 } else { 1 };
        let targets = (0..pairs).flat_map(|i| {
            let left = pass + 5 * i;
            [left, 149 - left]
        });
        let mut raw = Vec::new();
        for frame in std::iter::once(75).chain(targets) {
            let start = Instant::now();
            let result = project.plan(frame).and_then(|plan| {
                if let Some(asset) = original
                    && direct
                {
                    return reader.render_proxy(asset, &project.assets[0], &plan, &running);
                }
                if let Some(asset) = original
                    && !proxy::fresh(asset, &project.assets[0], &project.format)
                {
                    return Err("Proxy périmé".into());
                }
                reader.render(project, &plan)
            });
            let us = start.elapsed().as_micros();
            raw.push((frame, us));
            let error = match result {
                Ok(pixels) if pixels.len() == 1920 * 1080 * 4 => {
                    if original.is_some() {
                        hashes.push(Sha256::digest(pixels).into());
                    }
                    None
                }
                Ok(_) => Some("Bloc BGRA incomplet".into()),
                Err(e) => Some(e),
            };
            if let Some(e) = error {
                self.refused += 1;
                eprintln!("{label} passe={} image={frame} refus={e}", pass + 1);
            } else if frame == 75 {
                self.first.push(us);
            } else {
                self.seeks.push(us);
            }
        }
        eprintln!("{label} passe={} (image, µs)={raw:?}", pass + 1);
        hashes
    }

    fn report(&mut self, label: &str) {
        eprintln!(
            "{label} premiers_µs={:?} refus={}",
            self.first, self.refused
        );
        let times = &mut self.seeks;
        times.sort_unstable();
        let n = times.len();
        if n > 0 {
            let median = (times[(n - 1) / 2] + times[n / 2]) as f64 / 2.;
            let p = |rank: usize| times[(n * rank).div_ceil(100) - 1];
            eprintln!(
                "{label} chaud n={n} µs médiane={median} p95={} p99={} max={} >100ms={}",
                p(95),
                p(99),
                times[n - 1],
                times.iter().filter(|&&us| us > 100_000).count()
            );
        }
    }
}

#[test]
#[ignore = "qualification manuelle du scrub UHD VFR en sortie 1080p25"]
pub fn scrub_uhd_vfr() -> Result<(), String> {
    let mut project = Project::empty();
    let root =
        std::env::temp_dir().join(format!("gm-scrub-{}-{}", std::process::id(), project.id.0));
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&root)
        .map_err(|e| e.to_string())?;
    let temp = Scratch(root);
    let path = temp.0.join("uhd.mp4");
    fixture(&path)?;
    project.format = Format {
        width: 1920,
        height: 1080,
        fps: [25, 1],
        frames: 150,
        audio_hz: 48000,
    };
    let mut asset = probe(&path, &project.format, false)?;
    assert_eq!(asset.frames, project.format.frames);
    asset.id = AssetId(1);
    project.next_id = 3;
    project.clips.push(Clip {
        id: ClipId(2),
        track: gm_core::TrackId(1),
        opacity: 1.,
        transition: 0,
        speed: Vec::new(),
        audio_offset: 0,
        asset: asset.id,
        start: 0,
        end: asset.frames,
        source_in: 0,
        linked_audio: None,
        gain: 1.0,
        look: Default::default(),
        curves: Default::default(),
    });
    project.assets.push(asset);
    let original = &project.assets[0];
    let mut work = project.clone();
    work.assets[0] = proxy::prepare(
        &project,
        original.id,
        &temp.0.join("cache"),
        &AtomicBool::new(false),
    )?;
    let mut fast = Measurements::default();
    let mut before = Measurements::default();
    let mut exact = Measurements::default();
    for pass in 0u64..5 {
        let (a, b) = if pass.is_multiple_of(2) {
            (
                before.pass(pass, &work, Some(original), false),
                fast.pass(pass, &work, Some(original), true),
            )
        } else {
            (
                fast.pass(pass, &work, Some(original), true),
                before.pass(pass, &work, Some(original), false),
            )
        };
        assert_eq!(a, b, "Pixels différents après recherche sur le même proxy");
        exact.pass(pass, &project, None, false);
    }
    before.report("proxy_preroll");
    fast.report("proxy");
    exact.report("original");
    assert_eq!(before.refused + fast.refused + exact.refused, 0);
    assert_eq!((fast.seeks.len(), exact.seeks.len()), (100, 10));
    Ok(())
}
