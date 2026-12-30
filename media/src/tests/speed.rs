//! Oracles du prélèvement source et de la continuité des décodeurs PCM.
use super::*;

#[test]
fn synthetic_percent_phase_limits_and_still() -> Result<(), String> {
    let p = compact();
    let mut r = Renderer::new();
    let mut plan = p.plan(0)?;
    plan.audio_end = 4;
    plan.audio[0].end = 4;
    for (rate, phase, first, expected) in [
        (100, 0, 0, [960, 940, 920, 900]),
        (50, 0, 0, [960, 960, 940, 940]),
        (50, 50, 0, [960, 940, 940, 920]),
        (200, 0, 0, [960, 920, 880, 840]),
        (400, 0, 0, [960, 880, 800, 720]),
        (0, 0, 0, [0, 0, 0, 0]),
        (-50, 49, 3, [900, 920, 920, 940]),
        (-100, 99, 3, [900, 920, 940, 960]),
        (-400, 99, 12, [720, 800, 880, 960]),
    ] {
        plan.source_sample = first;
        let s = &mut plan.audio[0];
        s.rate = rate;
        s.phase = phase;
        s.source_sample = first;
        let actual = r.audio(&p, &plan)?;
        let stereo = expected.map(|sample| [sample, sample]);
        assert_eq!(
            actual,
            stereo.as_flattened(),
            "vitesse {rate} phase {phase}"
        );
    }
    for (rate, phase, first) in [
        (401, 0, 1),
        (-401, 0, 1),
        (-100, 0, 2),
        (50, 100, 0),
        (200, 0, u64::MAX - 4),
    ] {
        let s = &mut plan.audio[0];
        s.rate = rate;
        s.phase = phase;
        s.source_sample = first;
        assert!(r.audio(&p, &plan).is_err());
    }
    Ok(())
}

pub(super) fn ramp(dir: &Temp) -> Result<(Project, Vec<u8>), String> {
    let path = dir.0.join("rampe.mov");
    let status = Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-n",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=64x36:rate=30000/1001:duration=2",
            "-f",
            "lavfi",
            "-i",
            r"aevalsrc=(mod(n\,8191)-4095)/32768|(4095-mod(n\,8191))/32768:s=48000:d=2",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-threads",
            "2",
            "-video_track_timescale",
            "30000",
            "-c:a",
            "pcm_s16le",
        ])
        .arg(&path)
        .status()
        .map_err(|e| e.to_string())?;
    assert!(status.success());
    let mut p = Project::demo();
    p.format.width = 64;
    p.format.height = 36;
    p.format.fps = [30000, 1001];
    p.format.frames = 32;
    p.titles.clear();
    p.assets.truncate(1);
    let id = p.assets[0].id;
    p.assets[0] = probe(&path, &p.format, false)?;
    p.assets[0].id = id;
    p.clips.truncate(1);
    p.clips[0].end = 28;
    p.validate()?;
    let raw = decode(&path, &["-map", "0:a", "-f", "s16le"]);
    assert_eq!(raw.len(), 96_000 * 4);
    Ok((p, raw))
}

fn source(raw: &[u8], i: usize) -> [i16; 2] {
    let [a, b, c, d] = raw.as_chunks::<4>().0[i];
    [i16::from_le_bytes([a, b]), i16::from_le_bytes([c, d])]
}

#[test]
fn real_pcm_reuses_reader_and_selects_exact_source_indices() -> Result<(), String> {
    let dir = Temp::new();
    let (p, raw) = ramp(&dir)?;
    for rate in [100, 50, 125, 200, 400, -50, -100, -400] {
        let mut r = Renderer::new();
        let mut pid = None;
        for frame in 0..5 {
            let mut plan = p.plan(frame)?;
            let initial = if rate < 0 { 7_500_099_i64 } else { 200_033 };
            let cursor = initial + plan.audio_start as i64 * i64::from(rate);
            let span = &mut plan.audio[0];
            span.source_sample = cursor.div_euclid(100) as u64;
            span.rate = rate;
            span.phase = cursor.rem_euclid(100) as u8;
            plan.source_sample = span.source_sample;
            let block = r.audio(&p, &plan)?;
            for (i, pair) in block.as_chunks::<2>().0.iter().enumerate() {
                let position = (cursor + i as i64 * i64::from(rate)) / 100;
                assert_eq!(
                    *pair,
                    source(&raw, position as usize),
                    "vitesse {rate} image {frame} trame {i}"
                );
            }
            let reader = &r.sounds[&TrackId(1)];
            let id = reader.stream.process.id();
            let limit = (4 * (plan.audio_end - plan.audio_start) + 1) as usize * 4;
            assert!(reader.bytes.capacity() <= limit);
            if rate > 0 || (rate >= -100 && frame < 3) {
                assert_eq!(id, *pid.get_or_insert(id), "redémarrage à {rate} %");
            }
            if frame == 4 {
                let mut direct = Renderer::new();
                assert_eq!(direct.audio(&p, &plan)?, block);
            }
        }
        let mut still = p.plan(5)?;
        still.audio[0].rate = 0;
        assert!(r.audio(&p, &still)?.iter().all(|&s| s == 0));
        assert!(r.sounds.is_empty());
    }
    Ok(())
}

const KEYS: [(i64, i32); 7] = [
    (0, 100),
    (3, 50),
    (7, 200),
    (10, 0),
    (13, -100),
    (16, -50),
    (20, 125),
];

fn tick(frame: i64) -> i64 {
    frame * 8008 / 5
}

// Oracle indépendant du remappage du domaine. Additionner les longueurs
// parcourues sur chaque branche dans l'unité de l'horloge concernée.
fn expected(at: i64, clock: impl Fn(i64) -> i64) -> (usize, i32) {
    let (mut previous, mut position, mut rate) = (0, 0, 100);
    for (frame, key) in KEYS {
        let boundary = clock(frame);
        if boundary > at {
            break;
        }
        position += (boundary - previous) * i64::from(rate);
        rate = key;
        previous = boundary;
    }
    position += (at - previous) * i64::from(rate) - i64::from(rate < 0);
    (position.div_euclid(100) as usize, rate)
}

fn expected_pcm(raw: &[u8], output: i64) -> [i16; 2] {
    let local = output - 240;
    if !(0..tick(28)).contains(&local) {
        return [0; 2];
    }
    let (input, rate) = expected(local, tick);
    if rate == 0 {
        return [0; 2];
    }
    let gain = 1. + 2. * (local as f64 / tick(16) as f64).min(1.);
    let rise = input as f64 / tick(7) as f64;
    let fall = (tick(17) - 1 - input as i64).max(0) as f64 / (tick(17) - tick(10)) as f64;
    let envelope = rise.min(fall).min(1.);
    source(raw, input).map(|s| (f64::from(s) * (gain * envelope)).round() as i16)
}

#[test]
fn remap_cuts_reopen_and_lossless_render_at_ntsc() -> Result<(), String> {
    use gm_core::{Action, Controller, Key, KeyId, Look, Mode, PropertyKind, SpeedKey};
    let dir = Temp::new();
    let (original, raw) = ramp(&dir)?;
    let mut p = original.clone();
    p.tracks[0].gain = 2.;
    let c = &mut p.clips[0];
    c.audio_offset = 240;
    c.look = Look {
        start: 0,
        end: 17,
        audio_in: 7,
        audio_out: 7,
        ..Look::default()
    };
    c.curves.insert(
        PropertyKind::Gain,
        vec![
            Key {
                id: KeyId(10),
                at: 0,
                value: 0.5,
                mode: Mode::Linear,
            },
            Key {
                id: KeyId(11),
                at: 16,
                value: 1.5,
                mode: Mode::Hold,
            },
        ],
    );
    p.next_id = 12;
    let id = c.id;
    let mut editor = Controller::new(p)?;
    editor.apply(Action::Speed(
        id,
        KEYS.map(|(at, rate)| SpeedKey { at, rate }).to_vec(),
    ))?;
    let uncut = editor.project().clone();
    editor.apply(Action::Group(vec![
        Action::Split(id, 18),
        Action::Split(id, 11),
        Action::Split(id, 5),
    ]))?;
    let reopened: Project =
        serde_json::from_slice(&serde_json::to_vec(editor.project()).unwrap()).unwrap();
    reopened.validate()?;
    let (mut reference, mut monitor, mut source_frames) =
        (Renderer::new(), Renderer::new(), Renderer::new());
    let mut video = Vec::new();
    let mut audio = Vec::new();
    for frame in 0..30 {
        let plan = reopened.plan(frame)?;
        let before = uncut.plan(frame)?;
        let pixels = monitor.render(&reopened, &plan)?;
        let pcm = monitor.audio(&reopened, &plan)?;
        assert!(
            pixels == reference.render(&uncut, &before)?,
            "image après coupe {frame}"
        );
        assert_eq!(
            pcm,
            reference.audio(&uncut, &before)?,
            "son après coupe {frame}"
        );
        if frame < 28 {
            let (target, _) = expected(frame as i64, |f| f);
            assert_eq!(plan.source_frame, target as u64);
            let original_plan = original.plan(target as u64)?;
            assert!(
                pixels == source_frames.render(&original, &original_plan)?,
                "image source du bloc {frame}"
            );
        }
        if frame == 11 || frame == 12 {
            assert!(plan.audio.is_empty() && pcm.iter().all(|&s| s == 0));
        }
        for (i, pair) in pcm.as_chunks::<2>().0.iter().enumerate() {
            let at = plan.audio_start as i64 + i as i64;
            assert_eq!(
                *pair,
                expected_pcm(&raw, at),
                "trame sonore {at} à l'image {frame}"
            );
        }
        if [3, 5, 8, 11, 13, 16, 19, 21, 28].contains(&frame) {
            let mut direct = Renderer::new();
            assert!(pixels == direct.render(&reopened, &plan)?);
            assert_eq!(pcm, direct.audio(&reopened, &plan)?);
        }
        video.extend(pixels);
        audio.extend(pcm.iter().flat_map(|x| x.to_le_bytes()));
    }
    let path = dir.0.join("vitesse.mkv");
    export(&reopened, 0..30, &path, &RUNNING, |_| {})?;
    assert!(audio == decode(&path, &["-map", "0:a", "-f", "s16le"]));
    assert!(
        video
            == decode(
                &path,
                &["-map", "0:v", "-pix_fmt", "bgra", "-f", "rawvideo"]
            )
    );
    Ok(())
}
