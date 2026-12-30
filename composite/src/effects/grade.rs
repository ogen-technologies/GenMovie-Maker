//! Étalonnage en Rec.709 linéaire sur la couleur droite, avant le fondu.
//! Les trois composantes sont stockées dans l’ordre bleu, vert, rouge.
use super::{Linear, luma};
use gm_core::EffectKind;

const GRAY: f32 = 0.18;

#[derive(Clone, Copy)]
pub(super) enum Grade {
    Identity,
    Shadows(f32),
    Highlights(f32),
    Lift(f32),
    Crush { floor: f32, slope: f32 },
    Vibrance(f32),
    Tint(Linear),
    Hue { dc: f32, br: f32, rb: f32 },
    SplitTone(f32),
    Silver(f32),
    Sepia(f32),
    Bleach(f32),
}

/// Une variation dans le plan de chrominance à luminance constante.
fn chroma(blue: f32, red: f32) -> Linear {
    [blue, -luma([blue, 0., red]) / 0.7152, red]
}

/// Si la couleur sort du gamut, ramener sa chrominance vers le gris le
/// plus proche de même luminance. Le rapport des écarts de couleur est
/// préservé, y compris si plusieurs composantes débordent de part et d’autre.
fn fit(rgb: Linear, y: f32) -> Linear {
    let [b, g, r] = rgb;
    let low = b.min(g).min(r);
    let high = b.max(g).max(r);
    if low >= 0. && high <= 1. {
        return rgb;
    }
    let y = y.clamp(0., 1.);
    let mut scale = 1_f32;
    if low < 0. {
        scale = y / (y - low);
    }
    if high > 1. {
        scale = scale.min((1. - y) / (high - y));
    }
    rgb.map(|c| (y + (c - y) * scale).clamp(0., 1.))
}

fn mix(base: Linear, target: Linear, amount: f32) -> Linear {
    std::array::from_fn(|i| (1. - amount) * base[i] + amount * target[i])
}

/// Courbe en S continue, fixant le noir, le gris 18 % et le blanc.
fn print_curve(y: f32, contrast: f32) -> f32 {
    y + contrast * y * (1. - y) * (y - GRAY) / (y + GRAY)
}

impl Grade {
    /// Les limites et le neutre de la pile sont contrôlés par le domaine.
    pub(super) fn new(kind: EffectKind, amount: f32) -> Option<Self> {
        let grade = match kind {
            EffectKind::Shadows => Self::Shadows(amount),
            EffectKind::Highlights => Self::Highlights(amount),
            EffectKind::BlackPoint if amount >= 0. => Self::Lift(0.05 * amount),
            EffectKind::BlackPoint => {
                let floor = -0.05 * amount;
                Self::Crush {
                    floor,
                    slope: 1. / (1. - floor),
                }
            }
            EffectKind::Vibrance => Self::Vibrance(amount),
            EffectKind::Tint => Self::Tint(chroma(0.6 * amount, 0.6 * amount)),
            EffectKind::Hue => {
                // Rotation dans les axes (B−Y)/(1−Kb), (R−Y)/(1−Kr).
                // Un angle positif va du rouge au vert en passant par le jaune.
                let (s, c) = match amount {
                    180. | -180. => (0., -1.),
                    90. => (1., 0.),
                    -90. => (-1., 0.),
                    _ => amount.to_radians().sin_cos(),
                };
                const RATIO: f32 = (1. - 0.0722) / (1. - 0.2126);
                Self::Hue {
                    dc: c - 1.,
                    br: -s * RATIO,
                    rb: s / RATIO,
                }
            }
            EffectKind::SplitTone => Self::SplitTone(amount),
            EffectKind::Silver => Self::Silver(amount),
            EffectKind::Sepia => Self::Sepia(amount),
            EffectKind::Bleach => Self::Bleach(amount),
            _ => return None,
        };
        Some(if amount == 0. { Self::Identity } else { grade })
    }

    pub(super) fn apply(self, color: Linear) -> Linear {
        let [b, g, r] = color;
        let y = luma(color);
        match self {
            Self::Identity => color,
            Self::Shadows(amount) => {
                let t = (1. - 2. * y).max(0.);
                let gain = 1. + amount * t * t;
                fit(color.map(|c| c * gain), y * gain)
            }
            Self::Highlights(amount) => {
                let t = ((y - GRAY) / (1. - GRAY)).max(0.);
                let delta = amount * t * t * (1. - y);
                fit(color.map(|c| c + delta), y + delta)
            }
            Self::Lift(amount) => color.map(|c| c + amount * (1. - c)),
            Self::Crush { floor, slope } => {
                if y <= floor {
                    return [0.; 3];
                }
                let gain = ((y - floor) * slope / y).min(1.);
                color.map(|c| c * gain)
            }
            Self::Vibrance(amount) => {
                let lo = b.min(g).min(r);
                let hi = b.max(g).max(r);
                if lo == hi || lo == 0. {
                    return color;
                }
                // Le renfort décroît avec la saturation. Le secteur rouge
                // à jaune reçoit une protection douce des tons de peau.
                let mut gain = amount * (lo / hi);
                if amount > 0. && r > g && g > b {
                    let t = (g - b) / (r - b);
                    gain *= 1. - 2. * t * (1. - t);
                }
                fit(color.map(|c| c + gain * (c - y)), y)
            }
            Self::Tint(tint) => {
                let weight = y * (1. - y);
                fit(std::array::from_fn(|i| color[i] + tint[i] * weight), y)
            }
            Self::Hue { dc, br, rb } => {
                if b == g && g == r {
                    return color;
                }
                let db = b - y;
                let dr = r - y;
                let delta = chroma(dc * db + br * dr, dc * dr + rb * db);
                fit(std::array::from_fn(|i| color[i] + delta[i]), y)
            }
            Self::SplitTone(amount) => {
                let (tone, weight) = if y < GRAY {
                    (chroma(0.38, -0.72), (GRAY - y) / GRAY)
                } else {
                    (chroma(-0.7, 0.61), (y - GRAY) / (y + GRAY))
                };
                let weight = amount * y * (1. - y) * weight;
                fit(std::array::from_fn(|i| color[i] + tone[i] * weight), y)
            }
            Self::Silver(amount) => {
                // Filtre orangé virtuel, plus sensible au rouge qu’au bleu.
                let mono = 0.047 * b + 0.633 * g + 0.32 * r;
                mix(color, [print_curve(mono, 0.65); 3], amount)
            }
            Self::Sepia(amount) => {
                let tone = chroma(-0.78, 0.72);
                let target = tone.map(|c| y + c * y * (1. - y));
                mix(color, target, amount)
            }
            Self::Bleach(amount) => {
                // Superposition d’un tirage argentique et des couches couleur.
                let mono = print_curve(y, 0.95);
                let target = color.map(|c| 0.57 * mono + 0.43 * print_curve(c, 0.95));
                mix(color, target, amount)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use EffectKind::*;

    const KINDS: [EffectKind; 10] = [
        Shadows, Highlights, BlackPoint, Vibrance, Tint, Hue, SplitTone, Silver, Sepia, Bleach,
    ];

    fn grade(kind: EffectKind, value: f32, rgb: Linear) -> Linear {
        Grade::new(kind, value).unwrap().apply(rgb)
    }

    fn near(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-6, "{a} ≠ {b}");
    }

    #[test]
    fn exact_neutral_and_distinct_responses() {
        assert!(Grade::new(Exposure, 0.).is_none());
        let patches = [[0.08, 0.1, 0.12], [0.44, 0.6, 0.24], [0.95, 0.94, 0.6]];
        let mut responses = Vec::new();
        for kind in KINDS {
            assert_eq!(patches.map(|p| grade(kind, 0., p)), patches);
            let value = if kind == Hue { 45. } else { 0.75 };
            let result = patches.map(|p| grade(kind, value, p));
            assert_ne!(result, patches, "{kind:?}");
            assert!(!responses.contains(&result), "{kind:?}");
            responses.push(result);
        }
    }

    #[test]
    fn gamut_and_luminance_hold_at_the_edges_of_the_cube() {
        for kind in KINDS {
            let (min, max) = kind.bounds();
            for value in [min as f32, max as f32, max as f32 * 0.4375] {
                let effect = Grade::new(kind, value).unwrap();
                for i in 0..125 {
                    let color = [i / 25, i / 5 % 5, i % 5].map(|v| v as f32 * 0.25);
                    let out = effect.apply(color);
                    assert!(
                        out.iter().all(|v| (0.0..=1.0).contains(v)),
                        "{kind:?} {value} {color:?} → {out:?}"
                    );
                    if matches!(kind, Hue | Tint | SplitTone | Sepia | Vibrance) {
                        near(luma(out), luma(color));
                    }
                }
            }
        }
    }

    #[test]
    fn tone_controls_are_monotonic_and_selective() {
        for kind in [Shadows, Highlights, BlackPoint, Silver, Bleach] {
            let (min, max) = kind.bounds();
            for value in [min as f32, max as f32] {
                let effect = Grade::new(kind, value).unwrap();
                let mut last = 0.;
                for n in 0..=255 {
                    let [b, g, r] = effect.apply([n as f32 / 255.; 3]);
                    near(b, g);
                    near(g, r);
                    assert!(r >= last, "{kind:?} {value} à {n}");
                    last = r;
                }
                near(last, 1.);
            }
        }
        assert_eq!(grade(Shadows, 1., [0.7; 3]), [0.7; 3]);
        assert_eq!(grade(Highlights, -1., [0.1; 3]), [0.1; 3]);
        near(grade(Shadows, 1., [0.25; 3])[0], 0.3125);
        assert!(grade(Highlights, -1., [0.7; 3])[0] < 0.6);
        near(grade(BlackPoint, 1., [0.; 3])[0], 0.05);
        assert_eq!(grade(BlackPoint, -1., [0.03; 3]), [0.; 3]);
    }

    #[test]
    fn hue_is_reversible_inside_gamut_and_leaves_grays_untouched() {
        let sample = [0.35, 0.46, 0.54];
        for angle in [30., 90., 135., 180., -120.] {
            let rotated = grade(Hue, angle, sample);
            let restored = grade(Hue, -angle, rotated);
            for (a, b) in restored.into_iter().zip(sample) {
                near(a, b);
            }
            assert_eq!(grade(Hue, angle, [0.6; 3]), [0.6; 3]);
        }
        assert_eq!(grade(Hue, 180., sample), grade(Hue, -180., sample));
        let [b, g, r] = grade(Hue, 120., [0., 0., 1.]);
        assert!(g > r && g > b);
    }

    #[test]
    fn vibrance_boosts_muted_colors_and_protects_skin_and_primaries() {
        let saturated = [1., 0.45, 0.];
        assert_eq!(grade(Vibrance, 1., saturated), saturated);
        assert_eq!(grade(Vibrance, 1., [0.18; 3]), [0.18; 3]);
        let warm = [0.2, 0.3, 0.4];
        let cool = [0.4, 0.3, 0.2];
        let spread = |rgb: Linear| (rgb[2] - rgb[0]).abs();
        let skin = spread(grade(Vibrance, 1., warm));
        let boosted = spread(grade(Vibrance, 1., cool));
        assert!(spread(warm) < skin && skin < boosted);
        assert!(spread(grade(Vibrance, -1., cool)) < spread(cool));
    }

    #[test]
    fn tint_split_tone_and_prints_have_their_own_color_signatures() {
        let [b, g, r] = grade(Tint, 1., [GRAY; 3]);
        assert!(b == r && b > g);
        let [b, g, r] = grade(Tint, -1., [GRAY; 3]);
        assert!(b == r && b < g);
        let [b, g, r] = grade(SplitTone, 1., [0.08; 3]);
        assert!(b > g && g > r);
        let [b, g, r] = grade(SplitTone, 1., [0.6; 3]);
        assert!(r > g && g > b);
        let [b, g, r] = grade(Sepia, 1., [0.08; 3]);
        assert!(r > g && g > b);
        let sample = [0.14, 0.42, 0.82];
        let [b, g, r] = grade(Silver, 1., sample);
        assert_eq!([b, g], [r; 2]);
        let [b, g, r] = grade(Bleach, 1., sample);
        assert!(r > g && g > b && r - b < sample[2] - sample[0]);
        for kind in [Silver, Bleach] {
            assert!(grade(kind, 1., [0.08; 3])[0] < 0.08);
            assert!(grade(kind, 1., [0.6; 3])[0] > 0.6);
        }
    }
}
