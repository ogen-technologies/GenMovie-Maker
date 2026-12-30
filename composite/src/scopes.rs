//! Instruments sur l'image programme Rec.709 en pleine plage, avant guides.
//! L'histogramme RVB compte tous les pixels. Sa hauteur logarithmique emploie
//! le même maximum pour les trois canaux. Les autres vues prennent au plus
//! 768 × 512 positions régulièrement espacées, première et dernière incluses.
//! Un détail plus petit que ce pas peut leur échapper. L'onde et la parade
//! ont une ligne par code de 0 à 255. Le vecteurscope place Cb à droite et
//! Cr en haut, avec six cibles de barres à 75 % et un cercle de rayon 0,5.
//! L'analyse n'altère ni l'image ni le document. Le tampon de densité et la
//! sortie occupent ensemble 768 Kio, indépendamment de la définition source.

const W: usize = 384;
const H: usize = 256;
const X_SAMPLES: usize = W * 2;
const Y_SAMPLES: usize = H * 2;
type Pixel = [u8; 4]; // BGRA opaque
type Histogram = [[u32; 256]; 3]; // ordre RVB
const PAPER: Pixel = [0x22, 0x17, 0x10, 255];
const GRID: Pixel = [0x43, 0x32, 0x26, 255];
const MINOR: Pixel = [0x32, 0x24, 0x1b, 255];
const SPLIT: Pixel = [0x6c, 0x5b, 0x4c, 255];
const RGB: [Pixel; 3] = [
    [105, 89, 255, 255],
    [155, 248, 75, 255],
    [255, 165, 91, 255],
];
const TRACE: Pixel = [218, 255, 118, 255];
const CHROMA: Pixel = [243, 244, 110, 255];

/// 1 histogramme RVB, 2 onde Y′, 3 parade RVB, 4 vecteurscope.
/// Sortie BGRA8 opaque de 384 × 256 pixels. Le mode 0 désactive l'analyse.
pub fn plot(bgra: &[u8], width: u32, height: u32, mode: u8) -> Option<Vec<u8>> {
    if !(1..=4).contains(&mode)
        || !(1..=8192).contains(&width)
        || !(1..=8192).contains(&height)
        || width * height > 16_777_216
        || bgra.len() != (width * height * 4) as usize
    {
        return None;
    }
    let input = bgra.as_chunks::<4>().0;
    let mut image = PAPER.repeat(W * H);
    let dst = image.as_chunks_mut::<4>().0;
    if mode == 4 {
        graticule(dst);
    } else {
        grid(dst, mode == 3);
    }
    if mode == 1 {
        draw_histogram(dst, &histogram(input));
    } else {
        let bins = density(input, width as usize, height as usize, mode);
        draw_density(dst, &bins, mode);
    }
    Some(image)
}

fn grid(dst: &mut [Pixel], parade: bool) {
    let step = if parade { 32 } else { 48 };
    for (i, p) in dst.iter_mut().enumerate() {
        let x = i % W;
        let y = H - 1 - i / W;
        if x.is_multiple_of(step * 2) || y.is_multiple_of(64) || y == 255 || x == W - 1 {
            *p = GRID;
        } else if x.is_multiple_of(step) || y.is_multiple_of(32) {
            *p = MINOR;
        }
        if parade && (x == 128 || x == 256) {
            *p = SPLIT;
        }
    }
}

fn histogram(input: &[Pixel]) -> Histogram {
    let mut counts = [[0; 256]; 3];
    for &[b, g, r, _] in input {
        counts[0][r as usize] += 1;
        counts[1][g as usize] += 1;
        counts[2][b as usize] += 1;
    }
    counts
}

fn draw_histogram(dst: &mut [Pixel], counts: &Histogram) {
    let peak = counts.iter().flatten().copied().max().unwrap_or(0);
    if peak == 0 {
        return;
    }
    let unit = (H - 1) as f32 / (peak as f32).ln_1p();
    for x in 0..W {
        let bin = x * 256 / W;
        for (c, channel) in counts.iter().enumerate() {
            if channel[bin] == 0 {
                continue;
            }
            let level = ((channel[bin] as f32).ln_1p() * unit).round() as usize;
            for y in 0..=level.min(H - 1) {
                let p = &mut dst[(H - 1 - y) * W + x];
                let edge = y + 1 >= level;
                let rgb = RGB[c];
                for k in 0..3 {
                    let light = if edge { rgb[k] } else { rgb[k] / 2 };
                    p[k] = p[k].max(light);
                }
            }
        }
    }
}

// Coordonnée la plus proche sur une autre grille, sans décaler les bords.
fn mapped(i: usize, count: usize, target: usize) -> usize {
    if count == 1 {
        target / 2
    } else {
        (i * (target - 1) + (count - 1) / 2) / (count - 1)
    }
}

fn luma([b, g, r, _]: Pixel) -> i32 {
    2126 * i32::from(r) + 7152 * i32::from(g) + 722 * i32::from(b)
}

const CX: i32 = 192;
const CY: i32 = 128;
const RADIUS: i32 = 102;

fn vector(pixel: Pixel) -> (usize, usize) {
    // Rec.709 non linéaire en pleine plage. Les produits restent dans i32.
    let y = luma(pixel);
    let offset = |channel: u8, scale: i32| {
        let n = (10_000 * i32::from(channel) - y) * RADIUS;
        let d = 255 * scale;
        (n + n.signum() * (d / 2)) / d
    };
    let x = CX + offset(pixel[0], 9278);
    let y = CY - offset(pixel[2], 7874);
    (x as usize, y as usize)
}

fn graticule(dst: &mut [Pixel]) {
    for (i, p) in dst.iter_mut().enumerate() {
        let dx = (i % W) as i32 - CX;
        let dy = (i / W) as i32 - CY;
        let d2 = dx * dx + dy * dy;
        if (d2 - RADIUS * RADIUS).abs() <= RADIUS || dx == 0 || dy == 0 {
            *p = GRID;
        } else if (d2 - RADIUS * RADIUS / 4).abs() <= RADIUS / 2
            || dx.abs() == dy.abs() && d2 < RADIUS * RADIUS
        {
            *p = MINOR;
        }
    }
    for color in [
        [0, 0, 191, 255],
        [0, 191, 191, 255],
        [0, 191, 0, 255],
        [191, 191, 0, 255],
        [191, 0, 0, 255],
        [191, 0, 191, 255],
    ] {
        let (x, y) = vector(color);
        let mut marker = color;
        for c in &mut marker[..3] {
            *c = if *c == 0 { 80 } else { 205 };
        }
        for row in y - 4..=y + 4 {
            for col in x - 4..=x + 4 {
                if row.abs_diff(y) == 4 || col.abs_diff(x) == 4 {
                    dst[row * W + col] = marker;
                }
            }
        }
    }
}

fn density(input: &[Pixel], w: usize, h: usize, mode: u8) -> Vec<u32> {
    let mut bins = vec![0; W * H];
    let nx = w.min(X_SAMPLES);
    let ny = h.min(Y_SAMPLES);
    let mut columns = [(0usize, 0usize); X_SAMPLES];
    for (i, entry) in columns[..nx].iter_mut().enumerate() {
        let x = mapped(i, nx, w);
        let col = if mode == 3 {
            2 + mapped(x, w, 124)
        } else {
            mapped(x, w, W)
        };
        *entry = (x, col);
    }
    for j in 0..ny {
        let row = mapped(j, ny, h) * w;
        for &(x, col) in &columns[..nx] {
            let pixel = input[row + x];
            match mode {
                2 => {
                    let code = ((luma(pixel) + 5_000) / 10_000) as usize;
                    bins[(255 - code) * W + col] += 1;
                }
                3 => {
                    let [b, g, r, _] = pixel;
                    for (c, code) in [r, g, b].into_iter().enumerate() {
                        bins[(255 - code as usize) * W + c * 128 + col] += 1;
                    }
                }
                _ => {
                    let (u, v) = vector(pixel);
                    bins[v * W + u] += 1;
                }
            }
        }
    }
    bins
}

fn draw_density(dst: &mut [Pixel], bins: &[u32], mode: u8) {
    let peak = bins.iter().copied().max().unwrap_or(0).max(1);
    let unit = 0.46 / (peak as f32).ln_1p();
    for (i, &count) in bins.iter().enumerate() {
        if count == 0 {
            continue;
        }
        let x = i % W;
        let y = i / W;
        let ink = match mode {
            2 => TRACE,
            3 => RGB[x / 128],
            _ => CHROMA,
        };
        let level = 0.54 + (count as f32).ln_1p() * unit;
        for row in y.saturating_sub(1)..=(y + 1).min(H - 1) {
            for col in x.saturating_sub(1)..=(x + 1).min(W - 1) {
                let d = row.abs_diff(y) + col.abs_diff(x);
                let strength = level * [1., 0.55, 0.28][d];
                let p = &mut dst[row * W + col];
                for c in 0..3 {
                    p[c] = p[c].max((f32::from(ink[c]) * strength).round() as u8);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const RED: Pixel = [0, 0, 255, 255];
    const GREEN: Pixel = [0, 255, 0, 255];
    const BLUE: Pixel = [255, 0, 0, 255];

    #[test]
    fn rejects_inconsistent_surfaces_and_disabled_mode() {
        for (w, h, mode) in [
            (0, 1, 1),
            (u32::MAX, u32::MAX, 1),
            (8192, 8192, 1),
            (8193, 1, 2),
            (1, 1, 0),
            (1, 1, 5),
            (2, 1, 3),
        ] {
            assert!(plot(&RED, w, h, mode).is_none());
        }
        assert!(plot(&[0; 5], 1, 1, 1).is_none());
        for mode in 1..=4 {
            let frame = plot(&RED, 1, 1, mode).unwrap();
            assert_eq!(frame.len(), 384 * 256 * 4);
            let pixels = frame.as_chunks::<4>().0;
            assert!(pixels.iter().all(|p| p[3] == 255));
            assert!(pixels.contains(&PAPER));
            assert!(pixels.contains(&GRID));
        }
    }

    #[test]
    fn histogram_includes_small_outliers_beyond_sampling_grid() {
        let n = (X_SAMPLES + 1) * (Y_SAMPLES + 1);
        let mut pixels = vec![[0, 0, 0, 255]; n];
        pixels[n / 2] = [12, 34, 56, 255];
        let counts = histogram(&pixels);
        for (channel, bin) in counts.iter().zip([56, 34, 12]) {
            assert_eq!(channel[bin], 1);
            assert_eq!(channel[0] as usize, n - 1);
            assert_eq!(channel.iter().sum::<u32>() as usize, n);
        }
        let frame = plot(&[0, 128, 255, 255], 1, 1, 1).unwrap();
        let pixels = frame.as_chunks::<4>().0;
        assert_eq!(pixels[0], RGB[2]);
        assert_eq!(pixels[W / 2], RGB[1]);
        assert_eq!(pixels[W - 1], RGB[0]);
    }

    #[test]
    fn waveform_codes_and_parade_use_full_range_and_rgb_order() {
        let input = [RED, GREEN, BLUE, [0, 0, 0, 255], [255; 4]];
        let wave = density(&input, 5, 1, 2);
        for (column, code) in [(0, 54), (96, 182), (192, 18), (287, 0), (383, 255)] {
            assert_eq!(wave[(255 - code) * W + column], 1);
        }
        assert_eq!(wave.iter().sum::<u32>(), 5);
        let frame = plot(&[0, 128, 255, 255], 1, 1, 3).unwrap();
        let pixels = frame.as_chunks::<4>().0;
        assert_eq!(pixels[64], RGB[0]);
        assert_eq!(pixels[127 * W + 192], RGB[1]);
        assert_eq!(pixels[255 * W + 320], RGB[2]);
    }

    #[test]
    fn neutral_axis_and_saturated_vectors_hit_calibrated_coordinates() {
        for code in 0..=255 {
            assert_eq!(vector([code, code, code, 255]), (192, 128));
        }
        assert_eq!(vector(RED), (169, 26));
        assert_eq!(vector(GREEN), (113, 221));
        assert_eq!(vector(BLUE), (294, 137));
        let bars = [RED, GREEN, BLUE];
        let frame = plot(bars.as_flattened(), 3, 1, 4).unwrap();
        let pixels = frame.as_chunks::<4>().0;
        assert_eq!(pixels[26 * W + 169], CHROMA);
        assert_eq!(pixels[221 * W + 113], CHROMA);
        assert_eq!(pixels[137 * W + 294], CHROMA);
        // Boîte rouge à 75 %, distincte de la barre saturée mesurée.
        let (x, y) = vector([0, 0, 191, 255]);
        assert_eq!(pixels[y * W + x + 4], [80, 80, 205, 255]);
        assert_eq!(
            pixels[(CY as usize) * W + CX as usize + RADIUS as usize],
            GRID
        );
    }

    #[test]
    fn spatial_limit_keeps_first_and_last_source_pixels() {
        let (w, h) = (X_SAMPLES + 19, Y_SAMPLES + 27);
        let mut pixels = vec![[128, 128, 128, 255]; w * h];
        pixels[0] = [0, 0, 0, 255];
        pixels[w * h - 1] = [255; 4];
        let bins = density(&pixels, w, h, 2);
        assert_eq!(bins.iter().sum::<u32>() as usize, X_SAMPLES * Y_SAMPLES);
        assert_eq!(bins[(H - 1) * W], 1);
        assert_eq!(bins[W - 1], 1);
    }
}
