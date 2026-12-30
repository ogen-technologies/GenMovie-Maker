//! Modèles de mouvement convertis en clés ordinaires lors de l’application.
//! Un montage enregistré ne dépend donc pas de la version de ce catalogue.
use crate::{
    Action, ClipId, EditProperty, Format, GraphicKind, Mode, PropertyKind, PropertyRef,
    SequenceView, project::MAX_EXACT,
};
use serde::{Deserialize, Serialize};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MotionPreset {
    Rise,
    Drift,
    PushIn,
    PullOut,
    Pop,
    SlideIn,
    SlideOut,
    Drop,
    Pulse,
    Float,
    Shake,
    KenBurns,
}

// Temps en millièmes de la distance entre la première et la dernière image.
// Les déplacements sont des fractions du cadre, les autres valeurs des
// multiplicateurs du repos. L’interpolation est commune aux axes d’un segment.
#[derive(Clone, Copy)]
struct Point {
    time: u64,
    x: f64,
    y: f64,
    scale: f64,
    opacity: f64,
    mode: Mode,
}

const fn point(time: u64) -> Point {
    Point {
        time,
        x: 0.,
        y: 0.,
        scale: 1.,
        opacity: 1.,
        mode: Mode::Smooth,
    }
}

impl Point {
    const fn offset(self, x: f64, y: f64) -> Self {
        Self { x, y, ..self }
    }

    const fn scale(self, scale: f64) -> Self {
        Self { scale, ..self }
    }

    const fn transparent(self) -> Self {
        Self {
            opacity: 0.,
            ..self
        }
    }

    const fn ease(self, mode: Mode) -> Self {
        Self { mode, ..self }
    }
}

const ARRIVE: Mode = Mode::Bezier {
    x1: 0.18,
    y1: 0.70,
    x2: 0.35,
    y2: 1.,
};
const LEAVE: Mode = Mode::Bezier {
    x1: 0.48,
    y1: 0.,
    x2: 0.82,
    y2: 0.30,
};
const TRAVEL: Mode = Mode::Bezier {
    x1: 0.24,
    y1: 0.12,
    x2: 0.76,
    y2: 0.88,
};

impl MotionPreset {
    pub const ALL: [Self; 12] = [
        Self::Rise,
        Self::Drift,
        Self::PushIn,
        Self::PullOut,
        Self::Pop,
        Self::SlideIn,
        Self::SlideOut,
        Self::Drop,
        Self::Pulse,
        Self::Float,
        Self::Shake,
        Self::KenBurns,
    ];

    /// La première propriété est celle à ouvrir dans l’éditeur de courbes.
    pub const fn properties(self, title: bool) -> &'static [PropertyKind] {
        use PropertyKind::*;
        match (self, title) {
            (Self::Rise, true) => &[Y, Opacity],
            (Self::Rise, false) => &[PanY, ClipOpacity, Zoom],
            (Self::Drift, true) => &[X],
            (Self::Drift, false) => &[PanX, Zoom],
            (Self::PushIn | Self::PullOut | Self::Pop | Self::Pulse, true) => &[Size],
            (Self::PushIn | Self::PullOut | Self::Pop | Self::Pulse, false) => &[Zoom],
            (Self::SlideIn | Self::SlideOut, true) => &[X, Opacity],
            (Self::SlideIn | Self::SlideOut, false) => &[PanX, ClipOpacity, Zoom],
            (Self::Drop | Self::Float, true) => &[Y],
            (Self::Drop | Self::Float, false) => &[PanY, Zoom],
            (Self::Shake, true) => &[X, Y],
            (Self::KenBurns, true) => &[X, Y, Size],
            (Self::Shake | Self::KenBurns, false) => &[PanX, PanY, Zoom],
        }
    }

    pub const fn min_frames(self) -> u64 {
        self.points().len() as u64
    }

    const fn points(self) -> &'static [Point] {
        const RISE: &[Point] = &[
            point(0).offset(0., 0.075).transparent().ease(ARRIVE),
            point(1000),
        ];
        const DRIFT: &[Point] = &[
            point(0).offset(-0.035, 0.).ease(TRAVEL),
            point(1000).offset(0.035, 0.),
        ];
        const PUSH_IN: &[Point] = &[point(0).ease(TRAVEL), point(1000).scale(1.16)];
        const PULL_OUT: &[Point] = &[point(0).scale(1.16).ease(TRAVEL), point(1000)];
        const POP: &[Point] = &[
            point(0).scale(0.60).ease(ARRIVE),
            point(460).scale(1.16),
            point(720).scale(0.94),
            point(1000),
        ];
        const SLIDE_IN: &[Point] = &[
            point(0).offset(-0.125, 0.).transparent().ease(ARRIVE),
            point(720).offset(0.012, 0.),
            point(1000),
        ];
        const SLIDE_OUT: &[Point] = &[
            point(0).ease(LEAVE),
            point(1000).offset(0.14, 0.).transparent(),
        ];
        const DROP: &[Point] = &[
            point(0).offset(0., -0.075).ease(LEAVE),
            point(540).ease(ARRIVE),
            point(770).offset(0., -0.018).ease(LEAVE),
            point(1000),
        ];
        const PULSE: &[Point] = &[point(0), point(420).scale(1.10), point(1000)];
        const FLOAT: &[Point] = &[
            point(0).ease(ARRIVE),
            point(210).offset(0., -0.018),
            point(520).offset(0., 0.016),
            point(780).offset(0., -0.009),
            point(1000),
        ];
        const SHAKE: &[Point] = &[
            point(0),
            point(100).offset(0.018, -0.012),
            point(240).offset(-0.014, 0.009),
            point(380).offset(0.009, 0.006),
            point(590).offset(-0.006, -0.005),
            point(780).offset(0.003, 0.002),
            point(1000),
        ];
        const KEN_BURNS: &[Point] = &[
            point(0).offset(-0.025, 0.018).scale(1.07).ease(TRAVEL),
            point(1000).offset(0.045, -0.030).scale(1.21),
        ];
        match self {
            Self::Rise => RISE,
            Self::Drift => DRIFT,
            Self::PushIn => PUSH_IN,
            Self::PullOut => PULL_OUT,
            Self::Pop => POP,
            Self::SlideIn => SLIDE_IN,
            Self::SlideOut => SLIDE_OUT,
            Self::Drop => DROP,
            Self::Pulse => PULSE,
            Self::Float => FLOAT,
            Self::Shake => SHAKE,
            Self::KenBurns => KEN_BURNS,
        }
    }

    fn value(self, p: Point, kind: PropertyKind, rest: f64, format: Format) -> Result<f64, String> {
        use PropertyKind::*;
        let value = match kind {
            X | PanX => rest + p.x * f64::from(format.width),
            Y | PanY => rest + p.y * f64::from(format.height),
            Size => rest * p.scale,
            Opacity | ClipOpacity => rest * p.opacity,
            Zoom => {
                // À pivot centré, le déplacement maximal vaut (zoom - 1) / 2
                // de la dimension du cadre. La marge fixe évite de pomper
                // lorsque la trajectoire change plusieurs fois de sens.
                let factor = match self {
                    Self::Shake | Self::Float => 1.04,
                    Self::Drop => 1.16,
                    Self::Pop => 1. + (p.scale - 0.60) * 0.30,
                    // Marge de 4 % sur le déplacement pour les centres des pixels.
                    _ => p.scale.max(1. + 2.08 * p.x.abs().max(p.y.abs())),
                };
                rest * factor
            }
            _ => return Err("Propriété incompatible avec ce mouvement".into()),
        };
        if !kind.accepts(value) {
            return Err(format!(
                "Le mouvement dépasse les limites de {}",
                kind.label()
            ));
        }
        Ok(value)
    }

    // Arrondir sur la grille puis réserver au moins une image à chaque
    // point restant. Les poses courtes gardent ainsi tous leurs rebonds.
    fn timings(self, visible: Range<u64>, frames: u64) -> Result<Vec<(i64, Point)>, String> {
        let available = visible.end - visible.start;
        let duration = if frames == 0 {
            available
        } else {
            frames.min(available)
        };
        let n = self.min_frames();
        if duration < n {
            return Err(format!("Ce mouvement demande au moins {n} images visibles"));
        }
        let start = if self == Self::SlideOut {
            visible.end - duration
        } else {
            visible.start
        };
        let mut next = start;
        let mut keys = Vec::with_capacity(n as usize);
        for (i, &p) in self.points().iter().enumerate() {
            // La durée est bornée à MAX_EXACT, même multipliée par 1 000
            // elle tient dans un u64.
            let ideal = start + ((duration - 1) * p.time + 500) / 1000;
            let at = ideal.clamp(next, start + duration - n + i as u64);
            keys.push((at as i64, p));
            next = at + 1;
        }
        Ok(keys)
    }
}

impl SequenceView<'_> {
    /// `visible` est l'intersection de la pose et de l'occurrence en images
    /// de la définition, fin exclue. Zéro demande toute la durée visible.
    /// Le groupe retourné s’applique dans cette même définition, en un geste.
    pub fn motion_preset(
        self,
        id: ClipId,
        preset: MotionPreset,
        visible: Range<u64>,
        frames: u64,
        replace: bool,
    ) -> Result<(Action, PropertyKind), String> {
        let title = self.titles.iter().find(|t| t.id == id);
        let clip = self.clips.iter().find(|c| c.id == id);
        let span = match (title, clip) {
            (Some(t), None) => t.start..t.end,
            (None, Some(c)) => c.start..c.end,
            _ => return Err("Sélectionnez un plan, un titre ou une forme".into()),
        };
        if visible.is_empty()
            || visible.start < span.start
            || visible.end > span.end
            || visible.end > self.format.frames
            || visible.end > MAX_EXACT
        {
            return Err("Plage du mouvement hors de la pose visible".into());
        }
        let window = visible.start - span.start..visible.end - span.start;
        let keys = preset.timings(window.clone(), frames)?;
        let properties = preset.properties(title.is_some());
        let mut actions = Vec::with_capacity((keys.len() + 2) * properties.len());
        for &kind in properties {
            if title.is_some_and(|t| t.graphic.kind == GraphicKind::Null)
                && matches!(kind, PropertyKind::Opacity | PropertyKind::Size)
            {
                return Err("Choisissez une animation de position pour un objet nul".into());
            }
            let curve = title
                .and_then(|t| t.curve(kind))
                .or_else(|| clip.and_then(|c| c.curve(kind)))
                .ok_or("Propriété de mouvement introuvable")?;
            let target = PropertyRef { owner: id, kind };
            let edit = |change| Action::EditProperty(target, change);
            if !curve.keys.is_empty() {
                if curve
                    .keys
                    .iter()
                    .any(|k| k.at < window.start as i64 || k.at >= window.end as i64)
                {
                    return Err(format!(
                        "Des clés de {} sont masquées. Réétendez la pose pour les modifier.",
                        kind.label()
                    ));
                }
                if !replace {
                    return Err(format!(
                        "Confirmez le remplacement des clés de {}",
                        kind.label()
                    ));
                }
                // Clear conserve la valeur évaluée. Restaurer ensuite le
                // repos initial pour éviter une dérive d’un modèle au suivant.
                actions.push(edit(EditProperty::Clear(keys[0].0)));
                actions.push(edit(EditProperty::Rest(curve.rest)));
            }
            for &(at, p) in &keys {
                let value = preset.value(p, kind, curve.rest, self.format)?;
                actions.push(edit(EditProperty::Set(at, value, p.mode)));
            }
        }
        Ok((Action::Group(actions), properties[0]))
    }
}

#[cfg(test)]
mod tests;
