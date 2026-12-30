use super::*;
use crate::{
    probe,
    process::{RUNNING, ffmpeg},
    tests::Temp,
};
use std::os::unix::fs::symlink;
use std::sync::atomic::{AtomicUsize, Ordering};

type Test = Result<(), String>;

fn fixture(dir: &Temp, mono: bool) -> Result<(Format, Asset), String> {
    let path = dir.0.join("-- Écho ' ;.mkv");
    let audio = if mono {
        r"aevalsrc=if(eq(n\,0)\,0.5\,0):s=48000:d=0.32"
    } else {
        r"aevalsrc=if(eq(n\,1920)\,0.25\,0)|if(eq(n\,1920)\,-0.5\,0):s=48000:d=0.36"
    };
    let mut cmd = ffmpeg();
    cmd.args([
        "-n",
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=128x72:rate=25:d=0.36",
        "-f",
        "lavfi",
        "-i",
        audio,
    ]);
    if mono {
        // Vidéo VFR à +2 s. Le premier échantillon sonore est retardé de
        // 40 ms par rapport à la première image, pas au zéro du conteneur.
        cmd.args([
            "-vf",
            "select='not(eq(mod(n,3),1))',setpts=PTS+50",
            "-fps_mode",
            "passthrough",
            "-af",
            "asetpts=PTS+97920",
        ]);
    }
    assert!(
        cmd.args(["-c:v", "ffv1", "-threads", "2", "-c:a", "pcm_s16le"])
            .arg(&path)
            .status()
            .unwrap()
            .success()
    );
    let format = Format {
        fps: [30000, 1001],
        ..Format::default()
    };
    Ok((format, probe(&path, &format, false)?))
}

#[test]
fn stereo_polarity_zoom_and_verified_reopen() -> Test {
    let (source, cache) = (Temp::new(), Temp::new());
    let (format, asset) = fixture(&source, false)?;
    let prepare = |cancel: &AtomicBool| with_cache(format, &asset, Some(&cache.0), QUOTA, cancel);
    let wave = prepare(&RUNNING)?;
    assert!(!wave.reused);
    assert_eq!(wave.samples, format.sample_at(asset.frames)?);
    let peak = [0., 0.25, -0.5, 0.];
    assert_eq!(wave.overview(1)?, [peak]);
    assert_eq!(wave.peaks(0, 3840, 2)?, [[0.; 4], peak]);
    assert_eq!(wave.peaks(1920, 1984, 1)?, [peak]);
    assert_eq!(wave.peaks(1984, wave.samples, 1)?, [[0.; 4]]);
    let cached = prepare(&RUNNING)?;
    assert!(cached.reused);
    assert_eq!(wave.rows, cached.rows);
    assert!(prepare(&AtomicBool::new(true)).is_err());

    let file = fs::read_dir(&cache.0)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let mut bytes = fs::read(&file).unwrap();
    bytes[0] ^= 0x80;
    fs::write(&file, &bytes).unwrap();
    let repaired = prepare(&RUNNING)?;
    assert!(!repaired.reused);
    assert_eq!(wave.rows, repaired.rows);
    assert_eq!(fs::read(&file).unwrap(), bytes);
    assert!(prepare(&RUNNING)?.reused);

    // Rejeter une substitution de l'original, même si le dérivé est intact.
    fs::write(asset.path.as_ref().unwrap(), b"remplace").unwrap();
    assert!(prepare(&RUNNING).is_err());
    Ok(())
}

#[test]
fn mono_vfr_uses_video_origin_and_preserves_audio_delay() -> Test {
    let source = Temp::new();
    let (format, asset) = fixture(&source, true)?;
    let wave = with_cache(format, &asset, None, 0, &RUNNING)?;
    let peaks = wave.peaks(0, 3840, 2)?;
    assert_eq!(peaks[0], [0.; 4]);
    assert!(peaks[1][1] > 0.2);
    assert_eq!(peaks[1][1], peaks[1][3]);
    assert_eq!(wave.peaks(1920, 1984, 1)?[0], peaks[1]);
    assert_eq!(wave.peaks(1984, wave.samples, 1)?, [[0.; 4]]);
    Ok(())
}

#[test]
fn full_busy_or_untrusted_cache_falls_back_to_memory() -> Test {
    let (source, cache) = (Temp::new(), Temp::new());
    let (format, asset) = fixture(&source, false)?;
    let prepare = |quota| with_cache(format, &asset, Some(&cache.0), quota, &RUNNING);
    let wave = prepare(0)?;
    assert!(!wave.reused);
    let lock = cache::lock(&cache.0, "occupé")?;
    assert_eq!(prepare(QUOTA)?.rows, wave.rows);
    drop(lock);
    assert_eq!(fs::read_dir(&cache.0).unwrap().count(), 0);
    prepare(QUOTA)?;
    let file = fs::read_dir(&cache.0)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let unrelated = cache.0.join("tiers");
    fs::rename(&file, &unrelated).unwrap();
    symlink(&unrelated, &file).unwrap();
    assert!(!prepare(QUOTA)?.reused);
    assert!(file.is_symlink());
    assert!(prepare(QUOTA)?.reused);
    Ok(())
}

#[test]
fn demo_rational_clock_and_partial_levels_match_linear_scan() -> Test {
    let mut project = Project::demo();
    project.format.fps = [30000, 1001];
    let mut asset = project.assets[0].clone();
    asset.frames = 31;
    let wave = prepare(&project, &asset, &RUNNING)?;
    let leaves = wave.samples.div_ceil(wave.bucket_samples) as usize;
    assert!(!wave.samples.is_multiple_of(wave.bucket_samples));
    for n in [1, 2, 7, 37, 512, 821] {
        let peaks = wave.overview(n)?;
        for (i, peak) in peaks.iter().enumerate() {
            let from = wave.samples * i as u64 / n as u64 / wave.bucket_samples;
            let to = (wave.samples * (i + 1) as u64 / n as u64).div_ceil(wave.bucket_samples);
            let expected = (from as usize..to as usize)
                .map(|k| wave.read(k))
                .fold(EMPTY, merge);
            assert!(to as usize <= leaves);
            assert_eq!(*peak, expected.map(|x| f32::from(x) / 32768.));
        }
    }
    assert!(wave.overview(MAX_COLUMNS + 1).is_err());
    assert!(wave.overview(0).is_err());
    assert!(wave.peaks(1, 0, 24).is_err());
    assert!(wave.peaks(0, u64::MAX, 1).is_err());
    asset.has_audio = false;
    assert!(
        prepare(&project, &asset, &RUNNING)?
            .overview(128)?
            .is_empty()
    );
    assert!(Waveform::layout(86_400 * 48_000)?.bytes() <= 4 * 1024 * 1024);
    assert!(Waveform::layout(u64::MAX).is_err());
    Ok(())
}

#[test]
fn cancellation_inside_pcm_iteration_stops_before_publication() -> Test {
    struct CancelAfter(AtomicUsize);
    impl Stop for CancelAfter {
        fn stopped(&self) -> bool {
            self.0.fetch_add(1, Ordering::Relaxed) >= 3
        }
    }
    let project = Project::demo();
    let stop = CancelAfter(AtomicUsize::new(0));
    let err = with_cache(project.format, &project.assets[0], None, QUOTA, &stop);
    assert!(err.err().is_some_and(|e| e.contains("annulé")));
    Ok(())
}
