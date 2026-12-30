//! Oracle indépendant de la sélection du lecteur. FFmpeg décode une fois
//! le flux VFR entier, sans fps, trim ni recherche et associe directement
//! les PTS aux empreintes des pixels BGRA dans le multiplexeur framehash.
use super::*;
use sha2::{Digest, Sha256};

fn fixture_vfr(path: &Path, offset: &str) {
    // Deux lacunes irrégulières par groupe de sept, origine vidéo réglable,
    // une zone qui code le numéro absolu et des images B entre images clés.
    const FILTER: &str = concat!(
        "geq=lum='if(lt(X,32),16+N,lum(X,Y))':cb='cb(X,Y)':cr='cr(X,Y)',",
        r"select=not(eq(mod(n\,7)\,1)+eq(mod(n\,7)\,4))"
    );
    let result = Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-n", "-filter_threads", "2"])
        .args([
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=160x90:rate=25:duration=8",
        ])
        .args(["-vf", FILTER, "-fps_mode", "vfr", "-threads", "2"])
        .args(["-c:v", "libx264", "-crf", "10", "-g", "24", "-bf", "3"])
        .args([
            "-x264-params",
            "b-adapt=0:scenecut=0",
            "-video_track_timescale",
            "90000",
        ])
        .args(["-output_ts_offset", offset])
        .arg(path)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let frames = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "frame=pict_type",
            "-of",
            "csv=p=0",
        ])
        .arg(path)
        .output()
        .unwrap();
    assert!(frames.status.success());
    assert!(
        String::from_utf8_lossy(&frames.stdout)
            .lines()
            .any(|line| line.starts_with('B'))
    );
}

fn oracle(path: &Path) -> Vec<(i64, String)> {
    let output = Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-filter_threads",
            "2",
            "-copyts",
            "-i",
        ])
        .arg(path)
        .args([
            "-map",
            "0:v",
            "-vf",
            "scale=w=160:h=90:flags=bicubic:in_color_matrix=bt601,format=bgra",
            "-fps_mode",
            "passthrough",
            "-enc_time_base",
            "1:90000",
            "-threads:v",
            "1",
            "-pix_fmt",
            "bgra",
            "-c:v",
            "rawvideo",
            "-f",
            "framehash",
            "-hash",
            "sha256",
            "pipe:1",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let listing = String::from_utf8(output.stdout).unwrap();
    assert!(
        listing
            .lines()
            .any(|l| l.starts_with("#tb 0:") && l.ends_with("1/90000"))
    );
    let frames: Vec<_> = listing
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| {
            let fields: Vec<_> = l.split(',').map(str::trim).collect();
            assert_eq!(fields[4], "57600");
            assert_eq!(fields[5].len(), 64);
            (fields[2].parse::<i64>().unwrap(), fields[5].to_owned())
        })
        .collect();
    assert_eq!(frames.len(), 143);
    let steps: HashSet<_> = frames.windows(2).map(|p| p[1].0 - p[0].0).collect();
    assert_eq!(steps, HashSet::from([3600, 7200]));
    // Des répétitions de contenu ne doivent pas dissimuler un décalage d'une image.
    assert_eq!(
        frames
            .iter()
            .map(|(_, hash)| hash)
            .collect::<HashSet<_>>()
            .len(),
        frames.len()
    );
    frames
}

#[test]
fn vfr_b_frames_with_nonzero_origin_use_the_last_decoded_pts_at_ntsc() -> Result<(), String> {
    compare_pts("0.68", 61_200)
}

#[test]
fn vfr_short_preroll_with_b_frames_matches_the_pts_oracle_at_ntsc() -> Result<(), String> {
    compare_pts("0", 0)
}

fn compare_pts(offset: &str, origin: i64) -> Result<(), String> {
    let dir = Temp::new();
    let path = dir.0.join("vfr-b.mp4");
    fixture_vfr(&path, offset);
    let decoded = oracle(&path);
    assert_eq!(decoded[0].0, origin);
    let mut p = single_video(&path, false)?;
    p.format.fps = [30000, 1001];
    let source = Source::read(&path, &p.format, false, false, &RUNNING)?;
    assert_eq!(source.short_preroll, origin == 0);
    let mut asset = probe(&path, &p.format, false)?;
    asset.id = p.assets[0].id;
    p.format.frames = asset.frames;
    p.clips[0].end = asset.frames;
    p.assets[0] = asset;
    p.validate()?;
    assert_eq!(p.format.frames, 240);
    let cache = Temp::new();
    let index = index::prepare(&path, &cache.0, &RUNNING)?;
    assert_eq!(index.time_base, [1, 90000]);
    assert_eq!(index.origin_pts, decoded[0].0);
    assert_eq!(index.frames as usize, decoded.len());

    let verify = |reader: &mut Renderer, frame: u64| -> Result<(), String> {
        // 30000/1001 produit exactement 3003 ticks à 90 kHz.
        let time = decoded[0].0 + 3003 * frame as i64;
        let n = decoded.partition_point(|(pts, _)| *pts <= time) - 1;
        let (pts, digest) = &decoded[n];
        let hit = index.at(frame, p.format.fps)?;
        assert_eq!((hit.pts, hit.index), (*pts, n as u64), "index à {frame}");
        let actual = reader.video(&p, &p.plan(frame)?)?;
        assert_eq!(
            format!("{:x}", Sha256::digest(actual)),
            *digest,
            "image {frame}, PTS {pts}"
        );
        Ok(())
    };
    let mut continuous = Renderer::new();
    for frame in 0..p.format.frames {
        verify(&mut continuous, frame)?;
    }
    drop(continuous);
    for root in [cache.0.clone(), dir.0.join("sans-index")] {
        let mut reader = Renderer::interactive();
        reader.anchors.root = Some(root);
        for frame in [
            p.format.frames - 2,
            0,
            121,
            119,
            199,
            198,
            120,
            1,
            206,
            30,
            88,
            29,
            185,
            31,
            68,
            71,
            40,
            238,
            125,
            124,
            3,
        ] {
            verify(&mut reader, frame)?;
        }
    }
    Ok(())
}

#[test]
fn preroll_keeps_the_index_and_rounds_fractional_timestamps_down() {
    let fps = [30_000, 1_001];
    assert_eq!(original_seek_us(29, fps, true, None), None);
    assert_eq!(original_seek_us(30, fps, true, None), Some(1_000));
    assert_eq!(original_seek_us(31, fps, true, None), Some(34_366));
    assert_eq!(original_seek_us(119, fps, false, None), None);
    assert_eq!(original_seek_us(120, fps, false, None), Some(2_000_000));
    for short in [false, true] {
        assert_eq!(original_seek_us(130, fps, short, Some(445)), Some(445));
        assert_eq!(original_seek_us(u64::MAX, [1, 1], short, None), None);
    }
}
