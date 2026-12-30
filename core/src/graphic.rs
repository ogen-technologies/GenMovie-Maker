//! Attributs d'un calque de la piste T. Sa pose et ses clés restent sur Title.
use crate::ClipId;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GraphicKind {
    #[default]
    Text,
    Rectangle,
    Ellipse,
    Bezier,
    Caption,
    Null,
}

impl GraphicKind {
    pub fn is_text(self) -> bool {
        matches!(self, Self::Text | Self::Caption)
    }

    pub fn is_shape(self) -> bool {
        matches!(self, Self::Rectangle | Self::Ellipse | Self::Bezier)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextAlign {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Graphic {
    pub kind: GraphicKind,
    /// Liens résolus exclusivement dans la définition contenant ce calque.
    pub parent: Option<ClipId>,
    pub matte: Option<ClipId>,
    /// Rotation horaire en degrés, appliquée après les échelles locales.
    pub rotation: f64,
    pub scale_x: f64,
    pub scale_y: f64,
    /// Ancre en pixels locaux depuis le centre, avant mise à l'échelle.
    pub anchor_x: f64,
    pub anchor_y: f64,
    pub fill: [u8; 3],
    pub stroke: [u8; 3],
    /// Épaisseur en pixels de sortie.
    pub stroke_width: f64,
    /// Largeur divisée par la hauteur de la forme.
    pub aspect: f64,
    /// Espacement additionnel en fraction de la taille des caractères.
    pub tracking: f64,
    pub align: TextAlign,
    /// Extrémités et points de contrôle de la cubique dans la boîte unité.
    pub path: [[f64; 2]; 4],
}

impl Default for Graphic {
    fn default() -> Self {
        Self {
            kind: GraphicKind::Text,
            parent: None,
            matte: None,
            rotation: 0.,
            scale_x: 1.,
            scale_y: 1.,
            anchor_x: 0.,
            anchor_y: 0.,
            fill: [255; 3],
            stroke: [0; 3],
            stroke_width: 0.,
            aspect: 1.,
            tracking: 0.,
            align: TextAlign::Center,
            path: [[0., 1.], [0., 0.], [1., 0.], [1., 1.]],
        }
    }
}

impl Graphic {
    pub fn is_transformed(&self) -> bool {
        self.rotation != 0.
            || self.scale_x != 1.
            || self.scale_y != 1.
            || self.anchor_x != 0.
            || self.anchor_y != 0.
    }

    pub fn validate(&self) -> Result<(), String> {
        if !(-3600.0..=3600.).contains(&self.rotation) {
            return Err("Rotation du calque hors limites".into());
        }
        if !(0.01..=16.).contains(&self.scale_x) || !(0.01..=16.).contains(&self.scale_y) {
            return Err("Échelle du calque hors limites".into());
        }
        if !(-8192.0..=8192.).contains(&self.anchor_x)
            || !(-8192.0..=8192.).contains(&self.anchor_y)
        {
            return Err("Ancre du calque hors limites".into());
        }
        if !(0.0..=64.).contains(&self.stroke_width) {
            return Err("Épaisseur de contour hors limites".into());
        }
        if !(0.1..=10.).contains(&self.aspect) {
            return Err("Rapport largeur sur hauteur hors limites".into());
        }
        if !(-0.1..=1.).contains(&self.tracking) {
            return Err("Espacement des caractères hors limites".into());
        }
        if self.path.iter().flatten().any(|v| !(0.0..=1.).contains(v)) {
            return Err("Point de Bézier hors de la forme".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Action, ClipId, Controller, FramePlan, Mode, Project, PropertyKind};

    type Test = Result<(), String>;

    #[test]
    fn older_titles_and_flattened_layers_default_to_plain_text() -> Test {
        let p = Project::demo();
        let plan = p.plan(50)?;
        let mut legacy = serde_json::to_value(&p).unwrap();
        legacy["titles"][0]
            .as_object_mut()
            .unwrap()
            .remove("graphic");
        assert_eq!(serde_json::from_value::<Project>(legacy).unwrap(), p);
        let mut old_plan = serde_json::to_value(&plan).unwrap();
        old_plan["layers"][0]
            .as_object_mut()
            .unwrap()
            .remove("graphic");
        old_plan["layers"][0]
            .as_object_mut()
            .unwrap()
            .remove("basis");
        assert_eq!(serde_json::from_value::<FramePlan>(old_plan).unwrap(), plan);
        let g = plan.layers[0].graphic;
        assert_eq!(g.kind, GraphicKind::Text);
        assert_eq!(
            (g.fill, g.align, g.tracking),
            ([255; 3], TextAlign::Center, 0.)
        );
        for (kind, name, text) in [
            (GraphicKind::Text, "text", true),
            (GraphicKind::Caption, "caption", true),
            (GraphicKind::Bezier, "bezier", false),
            (GraphicKind::Rectangle, "rectangle", false),
            (GraphicKind::Ellipse, "ellipse", false),
            (GraphicKind::Null, "null", false),
        ] {
            let wire = serde_json::json!({"kind": name, "align": "right"});
            let decoded = serde_json::from_value::<Graphic>(wire).unwrap();
            assert_eq!(
                decoded,
                Graphic {
                    kind,
                    align: TextAlign::Right,
                    ..g
                }
            );
            assert_eq!(kind.is_text(), text);
        }
        Ok(())
    }

    #[test]
    fn shape_motion_survives_cut_nesting_and_independent_copy() -> Test {
        let shape = Graphic {
            kind: GraphicKind::Bezier,
            aspect: 1.5,
            fill: [48, 96, 188],
            stroke: [255; 3],
            stroke_width: 5.,
            path: [[0., 1.], [0.25, 0.], [0.75, 0.], [1., 1.]],
            ..Default::default()
        };
        let mut c = Controller::new(Project::empty())?;
        let a = ClipId(c.project().next_id);
        c.apply(Action::Group(vec![
            Action::AddTitle(String::new(), 20, 120),
            Action::Graphic(a, shape),
            Action::SetKey(a, 20, 100., Mode::Smooth),
            Action::SetKey(a, 119, 300., Mode::Hold),
        ]))?;
        let reference = c.project().clone();
        let b = ClipId(reference.next_id);
        c.apply(Action::Split(a, 70))?;
        c.apply(Action::Nest(vec![a, b]))?;
        let first = c.project().instances[0];
        c.apply(Action::DuplicateInstance(first.id, 120))?;
        for f in 20..120 {
            let expected = reference.plan(f)?.layers.remove(0);
            let layers = c.project().plan(f)?.layers;
            assert_eq!(layers, c.project().plan(f + 100)?.layers);
            assert_eq!(layers[0].graphic, shape);
            assert_eq!(layers[0].y, expected.y);
            assert_eq!(layers[0].id, if f < 70 { a } else { b });
        }
        let linked = Graphic {
            kind: GraphicKind::Ellipse,
            ..shape
        };
        c.apply(Action::InSequence(
            first.composition,
            Box::new(Action::Graphic(b, linked)),
        ))?;
        assert_eq!(c.project().plan(70)?.layers[0].graphic, linked);
        assert_eq!(c.project().plan(170)?.layers[0].graphic, linked);
        c.apply(Action::MakeIndependent(c.project().instances[1].id))?;
        let copy = c
            .project()
            .composition(c.project().instances[1].composition)
            .unwrap();
        let old_keys = &c.project().composition(first.composition).unwrap().titles[1].curves;
        assert_ne!(copy.titles[1].id, b);
        assert_ne!(
            copy.titles[1].curves[&PropertyKind::Y][0].id,
            old_keys[&PropertyKind::Y][0].id
        );
        c.apply(Action::InSequence(
            first.composition,
            Box::new(Action::Graphic(b, shape)),
        ))?;
        assert_eq!(c.project().plan(70)?.layers[0].graphic, shape);
        assert_eq!(c.project().plan(170)?.layers[0].graphic, linked);
        let bytes = serde_json::to_vec(c.project()).unwrap();
        let reopened: Project = serde_json::from_slice(&bytes).unwrap();
        reopened.validate()?;
        assert_eq!(&reopened, c.project());
        c.undo()?;
        assert_eq!(c.project().plan(70)?.layers[0].graphic, linked);
        c.redo()?;
        assert_eq!(c.project().compositions, reopened.compositions);
        Ok(())
    }

    #[test]
    fn ten_thousand_captions_commit_in_one_undoable_group() -> Test {
        let caption = Graphic {
            kind: GraphicKind::Caption,
            ..Graphic::default()
        };
        let mut c = Controller::new(Project::empty())?;
        let first = c.project().next_id;
        let mut actions = Vec::with_capacity(40_000);
        for i in 0..10_000 {
            let id = ClipId(first + i);
            actions.extend([
                Action::AddTitle(i.to_string(), i, i + 1),
                Action::Graphic(id, caption),
                Action::Style(id, 960., 54., 1.),
                Action::SetY(id, 928.8),
            ]);
        }
        c.apply(Action::Group(actions))?;
        let last = c.project().plan(9_999)?.layers.remove(0);
        assert_eq!(last.text, "9999");
        assert_eq!(last.graphic, caption);
        c.undo()?;
        assert!(c.project().titles.is_empty());
        assert!(!c.can_undo());
        Ok(())
    }

    #[test]
    fn graphic_validation_applies_to_groups_nested_captions_and_locked_layers() -> Test {
        let caption = Graphic {
            kind: GraphicKind::Caption,
            align: TextAlign::Left,
            tracking: -0.1,
            aspect: 10.,
            stroke_width: 64.,
            ..Default::default()
        };
        let mut c = Controller::new(Project::demo())?;
        let id = c.project().titles[0].id;
        c.apply(Action::Graphic(id, caption))?;
        c.apply(Action::Nest(vec![id]))?;
        let seq = c.project().instances[0].composition;
        let local = |a| Action::InSequence(seq, Box::new(a));
        let before = c.project().clone();
        let mut bad = caption;
        bad.path[3][1] = -0.01;
        for g in [
            Graphic {
                aspect: 0.09,
                ..caption
            },
            Graphic {
                stroke_width: 64.1,
                ..caption
            },
            Graphic {
                tracking: f64::NAN,
                ..caption
            },
            Graphic {
                path: [[0., f64::INFINITY]; 4],
                ..caption
            },
            bad,
        ] {
            let edit = Action::Group(vec![
                Action::Text(id, "Autre".into()),
                Action::Graphic(id, g),
            ]);
            assert!(c.apply(local(edit)).is_err());
            assert_eq!(&before, c.project());
            let mut invalid = before.clone();
            invalid.compositions[0].titles[0].graphic = g;
            assert!(invalid.validate().is_err());
        }
        c.apply(Action::Lock(2, true))?;
        assert!(
            c.apply(local(Action::Graphic(id, Graphic::default())))
                .is_err()
        );
        assert_eq!(c.project().plan(0)?.layers[0].graphic, caption);
        Ok(())
    }
}
