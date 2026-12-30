//! Textures et lumières sur la couleur droite du plan. Toutes les variations
//! sont indexées par l’image source, y compris au retour arrière ou en pause.
use super::{Linear, luma};
use gm_core::EffectKind;

#[derive(Clone, Copy)]
pub(super) enum Finish {
    Grain {
        seed: u32,
        amount: f32,
    },
    Dust {
        seed: u32,
        cell: f32,
        radius: f32,
        amount: f32,
    },
    LightLeak {
        scale: [f32; 2],
        center: f32,
        amount: f32,
    },
    Flare {
        center: [f32; 2],
        spread: f32,
        streak: f32,
        amount: f32,
    },
    Letterbox {
        height: f32,
        crop: f32,
    },
    Scanlines {
        frequency: f32,
        gain: f32,
    },
    Halftone {
        frequency: f32,
        sharpness: f32,
        amount: f32,
    },
    Posterize {
        steps: f32,
        inverse: f32,
        amount: f32,
    },
}

// Bruit de coordonnées. Les produits modulaires sont indépendants du profil
// de compilation. Chaque pixel est adressable sans état pseudo-aléatoire.
fn noise(mut n: u32) -> u32 {
    n ^= n >> 16;
    n = n.wrapping_mul(0x7feb_352d);
    n ^= n >> 15;
    n = n.wrapping_mul(0x846c_a68b);
    n ^ (n >> 16)
}

fn seed(frame: u64) -> u32 {
    noise(frame as u32 ^ noise((frame >> 32) as u32))
}

fn smooth(t: f32) -> f32 {
    t * t * (3. - 2. * t)
}

// Oscillation lente avec vitesse nulle aux extrémités. Réduire la phase
// entière avant la conversion flottante préserve les positions lointaines.
fn wave(frame: u64, period: u64, offset: u64) -> f32 {
    let phase = (frame % period + offset) % period;
    smooth(1. - (2. * phase as f32 / period as f32 - 1.).abs())
}

fn falloff(distance_squared: f32) -> f32 {
    let t = (1. - distance_squared).max(0.);
    t * t
}

fn screen(color: Linear, light: Linear) -> Linear {
    std::array::from_fn(|i| color[i] + (1. - color[i]) * light[i])
}

impl Finish {
    pub(super) fn new(
        kind: EffectKind,
        amount: f32,
        size: [usize; 2],
        source_frame: u64,
    ) -> Option<Self> {
        let [w, h] = size.map(|d| d as f32);
        let short = w.min(h);
        let frame = source_frame;
        Some(match kind {
            EffectKind::Grain => Self::Grain {
                seed: seed(frame),
                amount,
            },
            EffectKind::Dust => {
                let pitch = (short / 12.).max(8.);
                Self::Dust {
                    seed: seed(frame) ^ 0x4ab7_9d31,
                    cell: 1. / pitch,
                    radius: (pitch * 0.035).max(1.3).recip() * pitch,
                    amount,
                }
            }
            EffectKind::LightLeak => Self::LightLeak {
                scale: [
                    (w * (0.28 + 0.28 * wave(frame, 211, 48))).recip(),
                    h.recip(),
                ],
                center: 0.18 + 0.64 * wave(frame, 347, 69),
                amount: amount * (0.72 + 0.28 * wave(frame, 157, 17)),
            },
            EffectKind::Flare => Self::Flare {
                center: [
                    w * (0.24 + 0.52 * wave(frame, 593, 57)),
                    h * (0.33 + 0.12 * wave(frame, 439, 80)),
                ],
                spread: (short * 0.0038).max(1.).recip(),
                streak: 1. / (w * 0.56),
                amount,
            },
            EffectKind::Letterbox => Self::Letterbox {
                height: h,
                // À mi-course, passer de 16/9 à 2,39:1. En portrait on
                // conserve la proportion de hauteur retirée sur chaque bord.
                crop: h * amount * (1. - (16. / 9.) / 2.39),
            },
            EffectKind::Scanlines => Self::Scanlines {
                frequency: (short / 1080.).round().max(1.).recip(),
                gain: 1. - 0.85 * amount,
            },
            EffectKind::Halftone => {
                let pitch = (short / 90.).max(7.);
                Self::Halftone {
                    frequency: 1. / pitch,
                    sharpness: 0.5 * pitch,
                    amount,
                }
            }
            EffectKind::Posterize => {
                // Une quantification perceptuelle, de 255 à 2 intervalles.
                // Fondre le premier palier pour garder un vrai zéro.
                let steps = (2. / amount.max(0.01).powi(2)).round().min(255.);
                Self::Posterize {
                    steps,
                    inverse: steps.recip(),
                    amount: (10. * amount).min(1.),
                }
            }
            _ => return None,
        })
    }

    pub(super) fn apply(self, color: Linear, x: usize, y: usize) -> Linear {
        match self {
            Self::Grain { seed, amount } => {
                let bits = noise(seed ^ ((y as u32) << 16 | x as u32));
                let triangular = ((bits & 65535) as f32 - (bits >> 16) as f32) / 65535.;
                let mid = luma(color);
                let grain = triangular * amount * (0.016 + 0.38 * mid * (1. - mid));
                color.map(|c| (c + grain).clamp(0., 1.))
            }
            Self::Dust {
                seed,
                cell,
                radius,
                amount,
            } => {
                // Au plus une poussière par cellule. Son contour reste dans
                // sa cellule, ce qui évite de lire les huit voisines.
                let u = (x as f32 + 0.5) * cell;
                let v = (y as f32 + 0.5) * cell;
                let bits = noise(seed ^ ((v as u32) << 16 | u as u32));
                if bits & 7 != 0 {
                    return color;
                }
                let dx = (u.fract() - 0.2 - ((bits >> 8) & 255) as f32 * (0.6 / 255.)) * radius;
                let dy = (v.fract() - 0.2 - ((bits >> 16) & 255) as f32 * (0.6 / 255.)) * radius;
                let size = 1. + (bits >> 24) as f32 * (2. / 255.);
                let opacity = amount * falloff((dx * dx + dy * dy * 0.8) * size);
                let speck = if bits & 8 == 0 { 0.01 } else { 0.92 };
                color.map(|c| c + (speck - c) * opacity)
            }
            Self::LightLeak {
                scale,
                center,
                amount,
            } => {
                let dy = (y as f32 + 0.5) * scale[1] - center;
                let dx = (x as f32 + 0.5) * scale[0] + 0.16 * dy;
                let halo = amount * falloff(dx * dx + 2.25 * dy * dy);
                let core = amount * falloff(12. * dx * dx + 3. * dy * dy);
                screen(
                    color,
                    [
                        0.025 * halo + 0.09 * core,
                        0.085 * halo + 0.43 * core,
                        0.78 * halo + 0.22 * core,
                    ],
                )
            }
            Self::Flare {
                center,
                spread,
                streak,
                amount,
            } => {
                let x = x as f32 + 0.5 - center[0];
                let dy = (y as f32 + 0.5 - center[1]) * spread;
                if dy.abs() > 14. {
                    return color;
                }
                let dx = x * spread;
                let distance = dx * dx + dy * dy;
                let glint = amount * falloff(distance / 9.);
                let glow = amount * falloff(distance / 196.);
                let beam = amount * falloff((x * streak).powi(2) + dy * dy / 4.);
                screen(
                    color,
                    [
                        0.32 * glint + 0.14 * glow + 0.54 * beam,
                        0.53 * glint + 0.08 * glow + 0.29 * beam,
                        0.67 * glint + 0.02 * glow + 0.07 * beam,
                    ],
                )
            }
            Self::Letterbox { height, crop } => {
                // Couverture sous-pixel pour ne pas déplacer une bordure
                // entière quand le curseur avance d’un cran.
                let y = y as f32;
                let visible = ((y + 1.).min(height - crop) - y.max(crop)).clamp(0., 1.);
                color.map(|c| c * visible)
            }
            Self::Scanlines { frequency, gain } => {
                if (y as f32 * frequency) as u32 & 1 == 0 {
                    color
                } else {
                    color.map(|c| c * gain)
                }
            }
            Self::Halftone {
                frequency,
                sharpness,
                amount,
            } => {
                // La trame est inclinée de 45°. Le rapport des distances aux
                // centres noir et blanc donne des points à contour progressif.
                let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
                let u = ((x + y) * frequency).fract() - 0.5;
                let v = ((x - y) * frequency).fract().abs() - 0.5;
                let dark = u * u + v * v;
                let light = (0.5 - u.abs()).powi(2) + (0.5 - v.abs()).powi(2);
                let threshold = dark / (dark + light);
                color.map(|c| {
                    let dot = smooth((c + sharpness * (c - threshold)).clamp(0., 1.));
                    c + (dot - c) * amount
                })
            }
            Self::Posterize {
                steps,
                inverse,
                amount,
            } => color.map(|c| {
                let level = (c.sqrt() * steps).round() * inverse;
                c + (level * level - c) * amount
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use EffectKind::*;

    const KINDS: [EffectKind; 8] = [
        Grain, Dust, LightLeak, Flare, Letterbox, Scanlines, Halftone, Posterize,
    ];
    const SAMPLE: Linear = [0.08, 0.3, 0.56];

    #[test]
    fn accepted_types_neutral_and_limits() {
        for (kind, _) in EffectKind::CATALOG {
            assert_eq!(
                Finish::new(kind, 0., [16, 9], 0).is_some(),
                KINDS.contains(&kind)
            );
        }
        for kind in KINDS {
            for size @ [w, h] in [
                [1, 1],
                [1, 7],
                [7, 1],
                [127, 79],
                [3840, 2160],
                [2160, 3840],
            ] {
                for amount in [0., 0.01, 0.5, 1.] {
                    let filter = Finish::new(kind, amount, size, u64::MAX).unwrap();
                    for color in [[0.; 3], [1.; 3], SAMPLE, [1., 0., 1.]] {
                        for (x, y) in [(0, 0), (w / 2, h / 2), (w - 1, h - 1)] {
                            let result = filter.apply(color, x, y);
                            assert!(
                                result.into_iter().all(|c| (0. ..=1.).contains(&c)),
                                "{kind:?}"
                            );
                            if amount == 0. {
                                assert_eq!(result, color, "{kind:?}");
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn effects_are_distinct_and_seeking_keeps_the_same_texture() {
        let render = |kind, frame| {
            let effect = Finish::new(kind, 0.75, [96, 54], frame).unwrap();
            (0..96 * 54).map(move |i| effect.apply(SAMPLE, i % 96, i / 96))
        };
        for (index, kind) in KINDS.into_iter().enumerate() {
            assert!(render(kind, 37).any(|p| p != SAMPLE), "{kind:?}");
            for other in &KINDS[..index] {
                assert!(
                    render(kind, 37).ne(render(*other, 37)),
                    "{kind:?} et {other:?}"
                );
            }
            let expected: Vec<_> = render(kind, 37).collect();
            assert_eq!(
                render(kind, 38).ne(expected.iter().copied()),
                matches!(kind, Grain | Dust | LightLeak | Flare),
                "{kind:?}"
            );
            assert!(render(kind, 37).eq(expected));
        }
        assert_ne!(seed(7), seed(7 + (1 << 32)));
    }

    #[test]
    fn neutral_grain_and_sparse_dust() {
        let grain = Finish::new(Grain, 0.25, [320, 180], 25).unwrap();
        let dust = Finish::new(Dust, 0.35, [320, 180], 25).unwrap();
        let mut sum = 0_f64;
        let mut count = 0;
        for y in 0..180 {
            for x in 0..320 {
                let [b, g, r] = grain.apply([0.18; 3], x, y);
                assert_eq!([b, g], [r, r]);
                sum += f64::from(g);
                if dust.apply(SAMPLE, x, y) != SAMPLE {
                    count += 1;
                }
            }
        }
        assert!((sum / 57_600. - 0.18).abs() < 0.0002);
        assert!((1..576).contains(&count));
    }

    #[test]
    fn leak_warms_the_edge_and_flare_spreads_horizontally() {
        let leak = Finish::new(LightLeak, 0.3, [1920, 1080], 0).unwrap();
        let [b, g, r] = leak.apply([0.; 3], 0, 430);
        assert!(r > g && g > b && b > 0.);
        assert_eq!(leak.apply(SAMPLE, 1919, 430), SAMPLE);
        let flare = Finish::new(Flare, 0.4, [1920, 1080], 0).unwrap();
        let Finish::Flare { center: [x, y], .. } = flare else {
            unreachable!()
        };
        let (x, y) = (x as usize, y as usize);
        let [b, g, r] = flare.apply([0.; 3], x + 250, y);
        assert!(b > g && g > r && r > 0.);
        assert_eq!(flare.apply(SAMPLE, x, y + 250), SAMPLE);
        assert_eq!(flare.apply([1.; 3], x, y), [1.; 3]);
    }

    #[test]
    fn cinema_bars_preserve_symmetry_and_cover_fractional_rows() {
        for [w, h] in [[1920, 1080], [1080, 1920], [16, 9]] {
            let bars = Finish::new(Letterbox, 0.5, [w, h], 0).unwrap();
            let visible = |y| bars.apply([1.; 3], 0, y)[0];
            assert_eq!(visible(0), 0.);
            assert_eq!(visible(h / 2), 1.);
            for y in 0..h / 2 {
                assert!((visible(y) - visible(h - 1 - y)).abs() < 0.0002);
            }
            let height = (0..h).map(visible).sum::<f32>();
            assert!((height / h as f32 - (16. / 9.) / 2.39).abs() < 0.00001);
        }
    }

    #[test]
    fn screen_and_posterization_preserve_endpoints() {
        let dots = Finish::new(Halftone, 1., [1920, 1080], 0).unwrap();
        let steps = Finish::new(Posterize, 0.75, [1920, 1080], 0).unwrap();
        let mut levels = Vec::new();
        for x in 0..=255 {
            assert_eq!(dots.apply([1.; 3], x, 0), [1.; 3]);
            assert_eq!(dots.apply([0.; 3], x, 0), [0.; 3]);
            let level = steps.apply([x as f32 / 255.; 3], x, 0)[0];
            levels.push(level);
        }
        levels.dedup();
        assert_eq!(levels, [0., 0.0625, 0.25, 0.5625, 1.]);
        let lines = Finish::new(Scanlines, 1., [3840, 2160], 0).unwrap();
        assert_eq!(lines.apply(SAMPLE, 0, 1), SAMPLE);
        assert!(lines.apply(SAMPLE, 0, 2)[1] < SAMPLE[1]);
        assert_eq!(lines.apply(SAMPLE, 0, 4), SAMPLE);
    }
}
