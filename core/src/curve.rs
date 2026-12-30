use crate::{AudioSpan, Curve, GainSegment, Key, Mode, PropertyKind};
use std::ops::Range;

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// Contrôles internes d'une cubique dont les extrémités valent 0 et 1.
#[derive(Clone, Copy)]
struct Axis(f64, f64);

impl Axis {
    fn at(self, s: f64) -> f64 {
        let z = 1.0 - s;
        s * (3.0 * z * (z * self.0 + s * self.1) + s * s)
    }

    fn derivative(self, s: f64) -> f64 {
        let z = 1.0 - s;
        3.0 * (z * z * self.0 + 2.0 * z * s * (self.1 - self.0) + s * s * (1.0 - self.1))
    }

    /// Newton contraint à l'encadrement courant, dichotomie aux tangentes verticales.
    fn parameter(self, x: f64) -> f64 {
        let (mut lo, mut hi, mut s) = (0.0, 1.0, x);
        for _ in 0..52 {
            let error = self.at(s) - x;
            if error.abs() < 1e-14 {
                break;
            }
            if error < 0.0 {
                lo = s;
            } else {
                hi = s;
            }
            let tangent = self.derivative(s);
            let next = if tangent > 1e-12 {
                s - error / tangent
            } else {
                lo
            };
            s = if lo < next && next < hi {
                next
            } else {
                (lo + hi) * 0.5
            };
        }
        s
    }

    // Subdivision de De Casteljau, remise dans les coordonnées des deux segments.
    fn split(self, s: f64) -> Result<[f64; 4], String> {
        let a = s * self.0;
        let b = lerp(self.0, self.1, s);
        let c = lerp(self.1, 1.0, s);
        let d = lerp(a, b, s);
        let e = lerp(b, c, s);
        let mid = lerp(d, e, s);
        if mid == 0.0 || mid == 1.0 {
            return Err(
                "Subdivision impossible à cette hauteur avec des poignées relatives".into(),
            );
        }
        Ok([
            a / mid,
            d / mid,
            (e - mid) / (1.0 - mid),
            (c - mid) / (1.0 - mid),
        ])
    }
}

impl Mode {
    pub fn validate(self) -> Result<(), String> {
        if let Self::Bezier { x1, y1, x2, y2 } = self
            && (!(0.0..=1.0).contains(&x1)
                || !(x1..=1.0).contains(&x2)
                || !y1.is_finite()
                || !y2.is_finite()
                || y1.abs() > 1e6
                || y2.abs() > 1e6)
        {
            return Err("Poignées de Bézier invalides ou croisées".into());
        }
        Ok(())
    }

    fn axes(self) -> Option<(Axis, Axis)> {
        match self {
            Self::Bezier { x1, y1, x2, y2 } => Some((Axis(x1, x2), Axis(y1, y2))),
            Self::Smooth => Some((Axis(1.0 / 3.0, 2.0 / 3.0), Axis(0.0, 1.0))),
            _ => None,
        }
    }

    pub fn progress(self, u: f64) -> f64 {
        let u = u.clamp(0.0, 1.0);
        if u == 0.0 || u == 1.0 {
            return u;
        }
        match self {
            Self::Hold => 0.0,
            Self::Linear => u,
            Self::Smooth => u * u * (3.0 - 2.0 * u),
            Self::Bezier { x1, y1, x2, y2 } => Axis(y1, y2).at(Axis(x1, x2).parameter(u)),
        }
    }

    pub(crate) fn split(self, u: f64) -> Result<(Self, Self), String> {
        let Some((x, y)) = self.axes() else {
            return Ok((self, self));
        };
        let s = x.parameter(u);
        let [a, b, c, d] = x.split(s)?.map(|v| v.clamp(0.0, 1.0));
        let [p, q, r, t] = y.split(s)?;
        Ok((
            Self::Bezier {
                x1: a,
                y1: p,
                x2: b,
                y2: q,
            },
            Self::Bezier {
                x1: c,
                y1: r,
                x2: d,
                y2: t,
            },
        ))
    }
}

impl<'a> Curve<'a> {
    /// Clé strictement précédente dans la plage locale visible, fin exclue.
    /// Le rognage ne retire aucune clé de la courbe servant à l'évaluation.
    pub fn previous_key(&self, at: i64, visible: Range<i64>) -> Option<&'a Key> {
        let i = self.keys.partition_point(|k| k.at < at.min(visible.end));
        self.keys[..i].last().filter(|k| visible.contains(&k.at))
    }

    pub fn next_key(&self, at: i64, visible: Range<i64>) -> Option<&'a Key> {
        let i = self
            .keys
            .partition_point(|k| k.at <= at || k.at < visible.start);
        self.keys.get(i).filter(|k| visible.contains(&k.at))
    }

    /// Segment sortant à la date locale, même si une borne a été rognée.
    pub fn segment_at(&self, at: i64) -> Option<(&'a Key, &'a Key)> {
        let i = self.keys.partition_point(|k| k.at <= at);
        Some((self.keys[..i].last()?, self.keys.get(i)?))
    }

    pub fn value_at(&self, frame: i64) -> f64 {
        let i = self.keys.partition_point(|key| key.at <= frame);
        if i == 0 {
            return self.keys.first().map_or(self.rest, |key| key.value);
        }
        let left = &self.keys[i - 1];
        if frame == left.at || i == self.keys.len() {
            return left.value;
        }
        let right = &self.keys[i];
        let u = distance(frame, left.at) / distance(right.at, left.at);
        lerp(left.value, right.value, left.mode.progress(u))
    }

    /// Enveloppe complète, y compris les clés cachées par un rognage.
    pub(crate) fn bounds(&self) -> (f64, f64) {
        let Some(first) = self.keys.first() else {
            return (self.rest, self.rest);
        };
        let (mut lo, mut hi) = (first.value, first.value);
        for pair in self.keys.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            lo = lo.min(b.value);
            hi = hi.max(b.value);
            for v in a.mode.extrema(a.value, b.value).into_iter().flatten() {
                lo = lo.min(v);
                hi = hi.max(v);
            }
        }
        (lo, hi)
    }

    /// Pente sortante en unités de la propriété par seconde. None signale une tangente verticale.
    pub fn velocity_at(&self, frame: i64, fps: [u32; 2]) -> Option<f64> {
        if fps.contains(&0) {
            return None;
        }
        let Some((a, b)) = self.segment_at(frame) else {
            return Some(0.0);
        };
        if a.value == b.value {
            return Some(0.);
        }
        let span = distance(b.at, a.at);
        let factor = match a.mode.axes() {
            Some((x, y)) => {
                let s = x.parameter(distance(frame, a.at) / span);
                let dx = x.derivative(s);
                if dx != 0. {
                    y.derivative(s) / dx
                } else if s == 0. && y.0 == 0. && x.1 != 0. {
                    // Si les deux premières dérivées s'annulent, la pente
                    // de départ est donnée par les dérivées secondes.
                    y.1 / x.1
                } else if s == 0. && y.0 == 0. && y.1 == 0. {
                    // Les deux axes sont alors exactement s³.
                    1.
                } else {
                    return None;
                }
            }
            None if a.mode == Mode::Hold => 0.0,
            None => 1.0,
        };
        let v = (b.value - a.value) * factor * f64::from(fps[0]) / (span * f64::from(fps[1]));
        v.is_finite().then_some(v)
    }

    /// Norme de la vitesse de deux composantes exprimées dans la même unité.
    pub fn speed_at(&self, y: &Curve<'_>, at: i64, fps: [u32; 2]) -> Option<f64> {
        let speed = self.velocity_at(at, fps)?.hypot(y.velocity_at(at, fps)?);
        speed.is_finite().then_some(speed)
    }
}

fn distance(a: i64, b: i64) -> f64 {
    (i128::from(a) - i128::from(b)) as f64
}

impl Mode {
    /// L'abscisse temporelle est monotone. Les racines de la dérivée de
    /// l'ordonnée suffisent donc pour contrôler tout le segment, même masqué.
    pub(crate) fn validate_segment(
        self,
        kind: PropertyKind,
        from: f64,
        to: f64,
    ) -> Result<(), String> {
        if self
            .extrema(from, to)
            .into_iter()
            .flatten()
            .any(|v| !kind.accepts(v))
        {
            return Err(format!(
                "La courbe de Bézier dépasse les limites de {}",
                kind.label()
            ));
        }
        Ok(())
    }

    fn extrema(self, from: f64, to: f64) -> [Option<f64>; 2] {
        let Self::Bezier { y1, y2, .. } = self else {
            return [None; 2];
        };
        let axis = Axis(y1, y2);
        // B'(t)/3 = a t² + b t + c. La seconde racine par produit évite
        // l'annulation soustractive pour les segments presque linéaires.
        let a = 1.0 + 3.0 * (y1 - y2);
        let b = 2.0 * (y2 - 2.0 * y1);
        let c = y1;
        let at = |s: f64| (s > 0. && s < 1.).then(|| lerp(from, to, axis.at(s)));
        if a == 0.0 {
            return [if b != 0.0 { at(-c / b) } else { None }, None];
        }
        let discriminant = b * b - 4.0 * a * c;
        if discriminant < 0.0 {
            return [None; 2];
        }
        let q = -0.5 * (b + discriminant.sqrt().copysign(b));
        [at(q / a), if q != 0.0 { at(c / q) } else { None }]
    }

    pub(crate) fn reversed(self) -> Self {
        match self {
            Self::Bezier { x1, y1, x2, y2 } => Self::Bezier {
                x1: 1.0 - x2,
                y1: 1.0 - y2,
                x2: 1.0 - x1,
                y2: 1.0 - y1,
            },
            other => other,
        }
    }
}

impl GainSegment {
    #[inline]
    pub(crate) fn at(&self, sample: u64) -> f64 {
        let q = i128::from(sample);
        if q <= self.start {
            return self.from;
        }
        if q >= self.end {
            return self.to;
        }
        let u = q.abs_diff(self.start) as f64 / self.end.abs_diff(self.start) as f64;
        lerp(self.from, self.to, self.mode.progress(u))
    }
}

impl AudioSpan {
    /// Gain de pose et de piste, évalué sans recherche ni allocation, avant
    /// les fondus de source et avant sommation dans le tampon de mixage.
    #[inline]
    pub fn gain_at(&self, sample: u64) -> f64 {
        self.automation
            .as_ref()
            .map_or(self.gain, |curve| curve.at(sample))
    }
}
