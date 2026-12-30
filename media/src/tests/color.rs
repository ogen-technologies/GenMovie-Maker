//! Mires faites de codes YUV et RVBA écrits directement dans les plans.
//! Les valeurs attendues ne sont pas obtenues par le filtre du lecteur.
use super::*;
use std::io::Write;
use std::process::Stdio;

fn plate(
    path: &Path,
    width: u32,
    pixel: &str,
    [matrix, primaries, transfer, range]: [&str; 4],
    bytes: &[u8],
) -> Result<Project, String> {
    let tags = [
        "-colorspace",
        matrix,
        "-color_primaries",
        primaries,
        "-color_trc",
        transfer,
        "-color_range",
        range,
    ];
    let mut ffmpeg = Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-n", "-threads", "1"])
        .args([
            "-f",
            "rawvideo",
            "-pixel_format",
            pixel,
            "-video_size",
            &format!("{width}x8"),
            "-framerate",
            "25",
        ])
        .args(tags)
        .args([
            "-i", "pipe:0", "-c:v", "ffv1", "-threads", "1", "-pix_fmt", pixel,
        ])
        .args(tags)
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    ffmpeg
        .stdin
        .take()
        .unwrap()
        .write_all(&bytes.repeat(3))
        .unwrap();
    assert!(ffmpeg.wait().unwrap().success());
    let mut project = single_video(path, false)?;
    project.format.width = width;
    project.format.height = 8;
    Ok(project)
}

#[test]
fn tagged_yuv_levels_and_primaries_reach_the_same_rec709_working_space() -> Result<(), String> {
    let dir = Temp::new();
    // Y = 128, Cb = 128, Cr = 176. Conversion de la matrice source puis
    // des primaires en lumière linéaire et écrêtage dans le cube 709.
    for (tags, expected) in [
        (
            ["smpte170m", "smpte170m", "smpte170m", "tv"],
            [130, 95, 202],
        ),
        (["bt709", "bt709", "bt709", "tv"], [130, 105, 216]),
        (["bt709", "bt709", "bt709", "pc"], [128, 106, 204]),
        (["bt2020nc", "bt2020", "bt2020-10", "tv"], [131, 74, 255]),
        (["bt2020nc", "bt2020", "bt2020-10", "pc"], [128, 80, 240]),
    ] {
        let path = dir.0.join(format!("{}-{}.mkv", tags[0], tags[3]));
        let mut bytes = if tags[3] == "tv" {
            [16, 126, 235, 128]
        } else {
            [0, 128, 255, 128]
        }
        .repeat(32);
        bytes.extend([128; 128]);
        bytes.extend([128, 128, 128, 176].repeat(32));
        let p = plate(&path, 16, "yuv444p", tags, &bytes)?;
        let pixels = Renderer::new().video(&p, &p.plan(0)?)?;
        for (index, reference) in [[0; 3], [128; 3], [255; 3], expected]
            .into_iter()
            .enumerate()
        {
            let pixel = &pixels[index * 4..index * 4 + 4];
            assert_eq!(pixel[3], 255);
            assert!(
                pixel
                    .iter()
                    .zip(reference)
                    .all(|(&x, y)| x.abs_diff(y) <= 2),
                "{tags:?} · pixel {index} · {pixel:?} au lieu de {reference:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn srgb_one_pixel_edges_preserve_coverage_even_with_odd_width() -> Result<(), String> {
    let dir = Temp::new();
    let path = dir.0.join("alpha-srgb.mkv");
    let row = [
        [0, 0, 0, 0],
        [32, 32, 32, 32],
        [64, 64, 64, 128],
        [128, 128, 128, 192],
        [255, 255, 255, 255],
        [0, 255, 0, 255],
        [255, 0, 0, 255],
        [0, 0, 255, 255],
    ];
    let pattern = row.repeat(2);
    let bytes = pattern[..15].as_flattened().repeat(8);
    let p = plate(
        &path,
        15,
        "bgra",
        ["rgb", "bt709", "iec61966-2-1", "pc"],
        &bytes,
    )?;
    let pixels = Renderer::new().video(&p, &p.plan(0)?)?;
    // sRGB 128 représente une intensité linéaire de 0,21586, soit le code
    // 115 en Rec.709. Les composantes alpha restent des couvertures.
    for line in pixels.as_chunks::<{ 15 * 4 }>().0 {
        for (index, gray) in [0, 17, 48, 115, 255].into_iter().enumerate() {
            assert!(
                line[index * 4..index * 4 + 3]
                    .iter()
                    .all(|v| v.abs_diff(gray) <= 1)
            );
        }
        for (pixel, original) in line.as_chunks::<4>().0.iter().zip(&pattern) {
            assert_eq!(pixel[3], original[3]);
            if original.contains(&255) {
                assert!(pixel.iter().zip(original).all(|(a, b)| a.abs_diff(*b) <= 1));
            }
        }
    }
    assert!(
        proxy::prepare(&p, p.assets[0].id, &dir.0, &RUNNING)
            .unwrap_err()
            .contains("alpha")
    );
    Ok(())
}

#[test]
fn proxy_normalizes_srgb_once_ignores_old_recipes_and_matches_lossless_output() -> Result<(), String>
{
    use sha2::{Digest, Sha256};
    let dir = Temp::new();
    let path = dir.0.join("gris-srgb.mkv");
    let p = plate(
        &path,
        16,
        "bgr0",
        ["rgb", "bt709", "iec61966-2-1", "pc"],
        &[128, 128, 128, 0].repeat(16 * 8),
    )?;
    let asset = &p.assets[0];
    let recipe = LegacyInput {
        profile: "v2-mov-avc-gop12-video-709-mobius100",
        original: stamp(&path)?,
        sha256: asset.fingerprint.as_deref().unwrap(),
        hdr_to_sdr: false,
        has_audio: false,
        format: p.format,
    };
    let key = Sha256::digest(serde_json::to_vec(&recipe).unwrap());
    let stale = dir.0.join(format!("gm-proxy-{key:x}.mov"));
    fs::write(&stale, b"v2").unwrap();
    let fingerprint = format!("{:x}", Sha256::digest(b"v2"));
    let record = serde_json::json!({"version":2,"input":recipe,"output":stamp(&stale)?,"sha256":fingerprint});
    fs::write(
        stale.with_extension("json"),
        serde_json::to_vec(&record).unwrap(),
    )
    .unwrap();
    let old = Asset {
        path: Some(stale.clone()),
        fingerprint: Some(fingerprint),
        ..asset.clone()
    };
    assert!(proxy::with_quota(&p, asset.id, &dir.0, &RUNNING, 0).is_err());
    let fresh = proxy::prepare(&p, asset.id, &dir.0, &RUNNING)?;
    assert_ne!(fresh.path, old.path);
    assert!(proxy::fresh(asset, &fresh, &p.format));
    assert!(!proxy::fresh(asset, &old, &p.format));
    assert_eq!(fs::read(&stale).unwrap(), b"v2");
    let plan = p.plan(0)?;
    let mut reader = Renderer::new();
    let exact = reader.render(&p, &plan)?;
    assert!(exact[0].abs_diff(115) <= 1);
    let (preview, used) = reader.render_with_proxies(&p, &plan, &[fresh], &RUNNING)?;
    assert!(used && preview.iter().zip(&exact).all(|(a, b)| a.abs_diff(*b) <= 4));
    let out = dir.0.join("reference.mkv");
    export(&p, 0..3, &out, &RUNNING, |_| {})?;
    let frame = decode(
        &out,
        &["-frames:v", "1", "-pix_fmt", "bgra", "-f", "rawvideo"],
    );
    assert_eq!(frame, exact);
    Ok(())
}

#[test]
fn anamorphic_rotation_offers_the_frame_actually_decoded() -> Result<(), String> {
    let dir = Temp::new();
    let movie = dir.0.join("anamorphose.mp4");
    let rotated = dir.0.join("portrait.mp4");
    assert!(
        Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-nostdin",
                "-n",
                "-f",
                "lavfi",
                "-i",
                "color=white:size=120x90:rate=25:duration=0.2,setsar=4/3",
                "-c:v",
                "libx264",
                "-threads",
                "1"
            ])
            .arg(&movie)
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-nostdin",
                "-n",
                "-display_rotation:v:0",
                "90",
                "-i"
            ])
            .arg(&movie)
            .args(["-c", "copy"])
            .arg(&rotated)
            .status()
            .unwrap()
            .success()
    );
    let size = probe_with_size(&rotated, &Format::default(), false, &RUNNING)?.1;
    assert_eq!(size, Some([90, 160]));
    let mut p = single_video(&rotated, false)?;
    [p.format.width, p.format.height] = size.unwrap();
    let frame = Renderer::new().video(&p, &p.plan(0)?)?;
    assert!(
        frame.iter().all(|&code| code >= 250),
        "Bord noir après correction de l'aspect"
    );
    Ok(())
}
