//! cargo test --release --locked --offline -p gm-media --test ntsc_media -- --ignored --nocapture
//! Deux fichiers FFV1/FLAC réellement importés. Les repères sont dans les
//! pistes sources. Les titres sont indépendants des flashes et des impulsions.
//! Mesure hors ligne des sorties CPU et PCM, sans périphérique ni horloge Qt.
//! Les trames décodées ne sont jamais accumulées ou écrites sur disque.
use gm_core::{Action, ClipId, Controller, Format, Project, Track, TrackId};
use gm_media::{Renderer, probe};
use serde_json::json;
use std::fs;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

const WIDTH: usize = 64;
const HEIGHT: usize = 36;
const FPS: [u32; 2] = [30_000, 1_001];
const HZ: u64 = 48_000;
const PERIOD: u64 = HZ * 10;
const OFFSET: u64 = 7; // décalage de la piste B en images
const DELAY: u64 = 240; // retard supplémentaire du son lié, en trames PCM
const MAX_FILE: u64 = 4 * 1024 * 1024;
// Multiple de cinq. Le décalage tombe exactement sur une trame PCM, sans
// changer l'arrondi des coupes et des impulsions du témoin indépendant.
const PREROLL: u64 = 60;

struct Fixtures(PathBuf);

impl Fixtures {
    fn new(seconds: u64) -> Result<Self, String> {
        let path = std::env::temp_dir().join(format!("gm-ntsc-{}-{seconds}", std::process::id()));
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .map_err(|e| e.to_string())?;
        Ok(Self(path))
    }

    fn path(&self, track: usize) -> PathBuf {
        self.0.join(format!("source-{track}.mkv"))
    }
}

impl Drop for Fixtures {
    fn drop(&mut self) {
        for track in 0..2 {
            let _ = fs::remove_file(self.path(track));
        }
        let _ = fs::remove_dir(&self.0);
    }
}

fn generate(path: &Path, seconds: u64, track: usize) -> Result<u64, String> {
    // Une seule image blanche sur fond noir au plus près de chaque dizaine
    // de secondes. Ne pas répéter un pas arrondi à 300 images.
    let x = if track == 0 { 0 } else { WIDTH - 8 };
    let flash = format!(
        "drawbox=x={x}:y=0:w=8:h=8:color=white:t=fill:enable='eq(n,round(round(n*1001/300000)*300000/1001))*lt(round(n*1001/300000),{})'",
        seconds / 10
    );
    let video = format!("color=black:size={WIDTH}x{HEIGHT}:rate=30000/1001:duration={seconds}");
    // Une trame à gauche pour A et une à droite, de signe opposé, pour B.
    let signal = if track == 0 {
        r"if(eq(mod(n\,480000)\,0)\,0.25\,0)|0"
    } else {
        r"0|if(eq(mod(n\,480000)\,0)\,-0.5\,0)"
    };
    let audio = format!("aevalsrc={signal}:s=48000:d={seconds}");
    let status = Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-n",
            "-filter_threads",
            "1",
            "-f",
            "lavfi",
            "-i",
            &video,
            "-f",
            "lavfi",
            "-i",
            &audio,
            "-vf",
            &flash,
            "-fps_mode",
            "passthrough",
            "-c:v",
            "ffv1",
            "-g",
            "12",
            "-threads:v",
            "1",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "flac",
            "-sample_fmt",
            "s16",
            "-threads:a",
            "1",
            "-fs",
            &MAX_FILE.to_string(),
        ])
        .arg(path)
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("Génération impossible sur la piste {track}"));
    }
    let bytes = fs::metadata(path).map_err(|e| e.to_string())?.len();
    assert!(bytes < MAX_FILE);
    Ok(bytes)
}

fn montage(
    files: &Fixtures,
    seconds: u64,
    cuts: u64,
    titles: u64,
) -> Result<(Controller, u64), String> {
    let mut p = Project::demo();
    let frames = (seconds * 30_000).div_ceil(1_001);
    p.format = Format {
        fps: FPS,
        frames,
        width: WIDTH as u32,
        height: HEIGHT as u32,
        audio_hz: HZ as u32,
    };
    p.tracks.push(Track {
        id: TrackId(2),
        ..Default::default()
    });
    let mut bytes = 0;
    let mut splits = Vec::new();
    for (i, (asset, clip)) in p.assets.iter_mut().zip(&mut p.clips).enumerate() {
        let path = files.path(i);
        bytes += generate(&path, seconds, i)?;
        let id = asset.id;
        *asset = probe(&path, &p.format, false)?;
        asset.id = id;
        assert!(asset.has_audio && asset.frames >= frames && asset.fingerprint.is_some());
        clip.track = TrackId(1 + i as u64);
        clip.start = if i == 0 { 0 } else { OFFSET };
        clip.end = frames;
        clip.source_in = 0;
        clip.opacity = if i == 0 { 1. } else { 0.5 };
        clip.audio_offset = if i == 0 { 0 } else { DELAY as i64 };
        for cut in (1..=cuts / 2).rev() {
            let frame = clip.start + (frames - clip.start) * cut / (cuts / 2 + 1);
            splits.push(Action::Split(clip.id, frame));
        }
    }

    // Le titre alterne entre les deux moitiés du cadre. Vérifier sa position
    // sur les pixels produits, y compris au moment d'une coupe ou d'un flash.
    let template = p.titles.remove(0);
    for block in 0..titles {
        let mut title = template.clone();
        title.id = ClipId(p.next_id);
        p.next_id += 1;
        title.text = "I".into();
        title.graphic.fill = [0, 255, 0];
        title.x = if block.is_multiple_of(2) { 16. } else { 48. };
        title.y = 18.;
        title.size = 12.;
        title.start = frames * block / titles;
        title.end = frames * (block + 1) / titles;
        title.curves.clear();
        p.titles.push(title);
    }
    let mut editor = Controller::new(p)?;
    editor.apply(Action::Group(splits))?;
    assert_eq!(editor.project().clips.len() as u64, cuts + 2);
    Ok((editor, bytes))
}

fn with_preroll(source: &Project) -> Result<Project, String> {
    let mut p = source.clone();
    p.name = "Synchronisation NTSC".into();
    p.format.frames += PREROLL;
    for clip in &mut p.clips {
        clip.start += PREROLL;
        clip.end += PREROLL;
    }
    for title in &mut p.titles {
        title.start += PREROLL;
        title.end += PREROLL;
    }
    p.validate()?;
    assert_eq!(p.format.sample_at(PREROLL)?, 96_096);
    for frame in [0, OFFSET, source.format.frames - 1] {
        let before = source.plan(frame)?;
        let after = p.plan(frame + PREROLL)?;
        assert_eq!(before.audio_start + 96_096, after.audio_start);
        assert_eq!(before.audio_end + 96_096, after.audio_end);
        assert_eq!(before.video.len(), after.video.len());
    }
    Ok(p)
}

// Exclusivement dans un répertoire neuf demandé par le pilote de recette.
// Les deux fichiers sont bornés et le manifeste relatif est écrit en dernier.
fn save_fixture(dir: &Path, mut p: Project, files: &Fixtures) -> std::io::Result<()> {
    fs::DirBuilder::new().mode(0o700).create(dir)?;
    for (i, asset) in p.assets.iter_mut().enumerate() {
        let name = PathBuf::from(format!("source-{i}.mkv"));
        let mut src = fs::File::open(files.path(i))?;
        let mut dest = fs::File::create_new(dir.join(&name))?;
        std::io::copy(&mut src, &mut dest)?;
        dest.sync_all()?;
        asset.path = Some(name);
    }
    let manifest = fs::File::create_new(dir.join("project.json"))?;
    serde_json::to_writer(&manifest, &p)?;
    manifest.sync_all()
}

fn witness(seconds: u64, cuts: u64, titles: u64) -> Result<(), String> {
    let files = Fixtures::new(seconds)?;
    let (editor, source_bytes) = montage(&files, seconds, cuts, titles)?;
    let p = editor.project();
    let mut reader = Renderer::new();
    let mut video_frames = [Vec::new(), Vec::new()];
    let mut audio_samples = [Vec::new(), Vec::new()];
    let mut samples = 0;
    let frames = p.format.frames;
    // Un pas d'image fait exactement 8 008 cinquièmes de trame PCM.
    let start = Instant::now();
    for frame in 0..frames {
        let plan = p.plan(frame)?;
        assert_eq!(plan.video.len(), 1 + usize::from(frame >= OFFSET));
        assert!(plan.video.iter().all(|l| !l.synthetic));
        let pixels = reader.render(p, &plan)?;
        let pixels = pixels.as_chunks::<4>().0;
        assert_eq!(pixels.len(), WIDTH * HEIGHT);
        for (i, x) in [4, WIDTH - 4].into_iter().enumerate() {
            let [b, g, r, _] = pixels[4 * WIDTH + x];
            if b.min(g).min(r) > 80 {
                video_frames[i].push(frame);
            }
        }
        let mut title = [false; 2];
        for (k, &[b, g, r, _]) in pixels.iter().enumerate() {
            if g > 200 && b < 95 && r < 95 {
                title[usize::from(k % WIDTH >= WIDTH / 2)] = true;
            }
        }
        let block = ((frame + 1) * titles - 1) / frames;
        let left = block.is_multiple_of(2);
        assert_eq!(title, [left, !left], "Titre de l'image {frame}");

        let end = (frame + 1) * 8_008 / 5;
        assert_eq!((plan.audio_start, plan.audio_end), (samples, end));
        let pcm = reader.audio(p, &plan)?;
        assert_eq!(pcm.len() as u64, 2 * (end - samples));
        for &pair in pcm.as_chunks::<2>().0 {
            match pair {
                [0, 0] => {}
                [8192, 0] => audio_samples[0].push(samples),
                [0, -16384] => audio_samples[1].push(samples),
                _ => return Err(format!("PCM inattendu à {samples} : {pair:?}")),
            }
            samples += 1;
        }
    }
    let elapsed_us = start.elapsed().as_micros();
    assert_eq!(samples, frames * 8_008 / 5);
    assert!(samples >= seconds * HZ);
    let ticks = seconds / 10;
    let mut max_abs_fifths = 0;
    for track in 0..2 {
        assert_eq!(
            video_frames[track].len() as u64,
            ticks,
            "Flashes piste {track}"
        );
        assert_eq!(
            audio_samples[track].len() as u64,
            ticks,
            "Impulsions piste {track}"
        );
        for tick in 0..ticks {
            let image = video_frames[track][tick as usize];
            let sample = audio_samples[track][tick as usize];
            let shift = OFFSET * track as u64;
            let delay = DELAY * track as u64;
            assert_eq!(image, (tick * 300_000 + 500) / 1_001 + shift);
            assert_eq!(sample, tick * PERIOD + shift * 8_008 / 5 + delay);
            let error = (5 * sample).abs_diff(8_008 * image);
            assert!(error < 8_008, "Décalage A/V piste {track} repère {tick}");
            max_abs_fifths = max_abs_fifths.max(error);
        }
    }
    let ready = with_preroll(p)?;
    if seconds == 600
        && let Some(path) = std::env::var_os("GENMOVIE_NTSC_FIXTURE")
    {
        save_fixture(Path::new(&path), ready, &files).map_err(|error| error.to_string())?;
    }
    // Une ligne autonome, vérifiable à partir des 120 paires brutes.
    eprintln!(
        "GM_NTSC {}",
        json!({
            "seconds": seconds, "fps": p.format.fps, "hz": p.format.audio_hz,
            "frames": frames, "samples": samples, "tracks": p.tracks.len(),
            "cuts": p.clips.len()-2, "titles": p.titles.len(),
            "source_bytes": source_bytes, "elapsed_us": elapsed_us,
            "video_frames": video_frames, "audio_samples": audio_samples,
            "max_abs_fifths": max_abs_fifths,
        })
    );
    Ok(())
}

#[test]
fn two_compressed_tracks_and_real_markers() -> Result<(), String> {
    witness(20, 10, 2)
}

#[test]
#[ignore = "10 minutes de médias réels, lancer en profil release"]
fn ten_minutes_of_compressed_media() -> Result<(), String> {
    witness(600, 300, 20)
}
