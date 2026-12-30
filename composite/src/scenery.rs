//! Deux paysages originaux. Les silhouettes sont évaluées en coordonnées de composition.
//! Les deux décors statiques se partagent au plus 64 Mio par fil.
//! Les oiseaux évoluent au temps source de chaque pose.
use gm_core::{AssetId, Format};
use std::cell::RefCell;
type Rgb = [f32; 3];
#[derive(Default)]
struct Backdrop {
    size: (usize, usize, bool),
    bytes: Vec<u8>,
}
thread_local! { static CACHED:RefCell<[Backdrop;2]>=RefCell::default(); }

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let u = t.clamp(0., 1.);
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * u)
}
fn noise(seed: u32) -> f32 {
    let mut v = seed.wrapping_mul(0x9e3779b1);
    v = (v ^ (v >> 16)).wrapping_mul(0x85ebca6b);
    (v ^ (v >> 13)) as f32 / u32::MAX as f32
}
fn hills(x: f32, depth: usize) -> f32 {
    let phase = depth as f32 * 8.371;
    let mut r = 0.;
    let mut amp = 0.123;
    let mut freq = 4.6;
    for _ in 0..8 {
        let u = x * freq + phase;
        let i = u.floor() as u32;
        let t = u.fract();
        r += amp * (noise(i) * (1. - t) + noise(i + 1) * t - 0.5);
        amp *= 0.58;
        freq *= 2.1;
    }
    r
}
fn landscape(w: usize, h: usize, sea: bool) -> Vec<u8> {
    let mut image = vec![0; w * h * 4];
    let sky = if sea {
        [[19., 49., 81.], [88., 160., 170.], [255., 184., 132.]]
    } else {
        [[23., 28., 67.], [154., 82., 122.], [255., 150., 92.]]
    };
    let sun = if sea { (0.29, 0.445) } else { (0.747, 0.357) };
    let palette = if sea {
        [
            [120., 118., 115.],
            [75., 100., 111.],
            [44., 76., 94.],
            [24., 54., 76.],
            [11., 33., 54.],
            [7., 23., 41.],
        ]
    } else {
        [
            [198., 101., 109.],
            [145., 72., 103.],
            [96., 58., 97.],
            [63., 47., 84.],
            [38., 37., 70.],
            [17., 24., 47.],
        ]
    };
    let aspect = w as f32 / h as f32;
    let ridges: Vec<[f32; 6]> = (0..w)
        .map(|ix| {
            let x = ix as f32 / w as f32;
            std::array::from_fn(|j| {
                let mut v = 0.49 + j as f32 * 0.096 + hills(x, j + 2) * 1.6;
                if sea {
                    v += 0.19 - 0.39 * (x - 0.44).abs() + 0.16 * (x * 3.1).sin();
                } else {
                    v += 0.075 * ((x * 7. + j as f32 * 1.8).sin()) - 0.06 * (x - 0.55).abs();
                    if j >= 4 {
                        v -= 0.02 * noise(ix as u32 / 2);
                    }
                }
                v
            })
        })
        .collect();
    for iy in 0..h {
        let y = iy as f32 / h as f32;
        let sky_color = if y < 0.35 {
            mix(sky[0], sky[1], y / 0.35)
        } else {
            mix(sky[1], sky[2], (y - 0.35) / 0.24)
        };
        let jitter = noise(iy as u32);
        for (ix, points) in ridges.iter().enumerate() {
            let x = ix as f32 / w as f32;
            let grain = noise((iy * w + ix) as u32) - 0.5;
            let dx = (x - sun.0) * aspect;
            let dy = y - sun.1;
            let distance = (dx * dx + dy * dy).sqrt();
            let mut c = mix(
                sky_color,
                [255., 162., 88.],
                0.88 * (1. - distance * 2.45).max(0.).powi(2),
            );
            c = mix(
                c,
                [255., 231., 172.],
                ((0.093 - distance) * h as f32).clamp(0., 1.),
            );
            if sea && y > 0.56 {
                let v = (y - 0.56) / 0.44;
                let wave = (x * 117. + jitter * 19.).sin() * 0.03;
                c = mix([64., 124., 138.], [9., 38., 65.], v + wave + 0.08 * jitter);
                let refl =
                    (1. - (dx + wave).abs() / (0.04 + 0.24 * jitter)).max(0.) * (1. - 0.8 * v);
                c = mix(c, [255., 205., 137.], refl * jitter * 1.9);
            }
            for (j, &ridge) in points.iter().enumerate() {
                if y + 1. / (h as f32) < ridge {
                    continue;
                }
                let color = mix(
                    palette[j],
                    sky[2],
                    (y - ridge) * if sea { 0.24 } else { 0.51 },
                );
                c = mix(c, color, (y - ridge) * h as f32 + 0.5);
            }
            let at = (iy * w + ix) * 4;
            for k in 0..3 {
                image[at + k] = (c[2 - k] + grain * 4.).round() as u8;
            }
            image[at + 3] = 255;
        }
    }
    image
}
pub(super) fn paint(format: Format, asset: Option<AssetId>, source_frame: u64, image: &mut [u8]) {
    let (w, h) = (format.width as usize, format.height as usize);
    let sea = asset == Some(AssetId(2));
    CACHED.with_borrow_mut(|slots| {
        let i = usize::from(sea);
        if slots[1 - i].bytes.len() + image.len() > 64 * 1024 * 1024 {
            slots[1 - i] = Backdrop::default();
        }
        let cache = &mut slots[i];
        if cache.size != (w, h, sea) {
            cache.bytes = Vec::new();
            cache.bytes = landscape(w, h, sea);
            cache.size = (w, h, sea);
        }
        image.copy_from_slice(&cache.bytes);
    });
    let t = source_frame as f32 * format.fps[1] as f32 / format.fps[0] as f32;
    for (index, (offset, height, radius)) in [
        (0.0, 0.0, 0.013),
        (0.039, 0.033, 0.010),
        (0.017, -0.025, 0.0085),
    ]
    .into_iter()
    .enumerate()
    {
        let ox = w as f32 * ((if sea { 0.62 } else { 0.19 }) + t * 0.032 + offset);
        let oy = h as f32 * (0.28 - t * 0.008 + height + 0.007 * (t * 2. + index as f32).sin());
        let r = (h as f32 * radius).max(1.);
        for dx in -(r as i32)..=r as i32 {
            let u = (dx as f32 / r).abs();
            let y = oy
                - r * (0.29 * (u * std::f32::consts::PI).sin()
                    + 0.28 * u * (t * 5. + index as f32).cos());
            for dy in 0..=(r * 0.145 * (1. - u)) as i32 {
                let (x, y) = (ox as i32 + dx, y as i32 + dy);
                if (0..w as i32).contains(&x) && (0..h as i32).contains(&y) {
                    let i = (y as usize * w + x as usize) * 4;
                    image[i..i + 3].copy_from_slice(&[51, 28, 29]);
                }
            }
        }
    }
}
