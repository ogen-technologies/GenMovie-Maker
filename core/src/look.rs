//! Réglages de plan exprimés dans l'espace de composition. Les bornes des
//! fondus sont des indices source absolus pour conserver la phase à la coupe.
use crate::{EffectKind, EffectStack, PropertyKind};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MaskShape {
    #[default]
    None,
    Ellipse,
    Rectangle,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
    Add,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub zoom: f64,
    pub pan_x: f64,
    pub pan_y: f64,
    /// Degrés horaires. Les tours complets sont conservés pour l'animation.
    pub rotation: f64,
    pub anchor_x: f64,
    pub anchor_y: f64,
    pub exposure: f64,
    pub saturation: f64,
    pub contrast: f64,
    pub temperature: f64,
    pub vignette: f64,
    pub blur: u32,
    /// Corrections sur la couleur droite, après les réglages de base.
    #[serde(skip_serializing_if = "EffectStack::is_empty")]
    pub effects: EffectStack,
    /// Centre et dimensions en fractions du cadre de sortie.
    pub mask: MaskShape,
    pub mask_x: f64,
    pub mask_y: f64,
    pub mask_width: f64,
    pub mask_height: f64,
    pub feather: f64,
    pub invert: bool,
    pub blend: BlendMode,
    pub fade_in: u64,
    pub fade_out: u64,
    pub audio_in: u64,
    pub audio_out: u64,
    pub start: u64,
    pub end: u64,
}
impl Default for Look {
    fn default() -> Self {
        Self {
            zoom: 1.,
            pan_x: 0.,
            pan_y: 0.,
            rotation: 0.,
            anchor_x: 0.5,
            anchor_y: 0.5,
            exposure: 0.,
            saturation: 1.,
            contrast: 1.,
            temperature: 0.,
            vignette: 0.,
            blur: 0,
            effects: EffectStack::default(),
            mask: MaskShape::None,
            mask_x: 0.5,
            mask_y: 0.5,
            mask_width: 0.75,
            mask_height: 0.75,
            feather: 0.,
            invert: false,
            blend: BlendMode::Normal,
            fade_in: 0,
            fade_out: 0,
            audio_in: 0,
            audio_out: 0,
            start: 0,
            end: 0,
        }
    }
}
impl Look {
    pub fn validate(&self) -> Result<(), String> {
        if !PropertyKind::Zoom.accepts(self.zoom)
            || !PropertyKind::PanX.accepts(self.pan_x)
            || !PropertyKind::PanY.accepts(self.pan_y)
            || !PropertyKind::Rotation.accepts(self.rotation)
            || !(0.0..=1.).contains(&self.anchor_x)
            || !(0.0..=1.).contains(&self.anchor_y)
        {
            return Err("Recadrage, rotation ou point d’ancrage hors limites".into());
        }
        if !PropertyKind::MaskX.accepts(self.mask_x)
            || !PropertyKind::MaskY.accepts(self.mask_y)
            || !(0.01..=2.).contains(&self.mask_width)
            || !(0.01..=2.).contains(&self.mask_height)
            || !(0.0..=1.).contains(&self.feather)
        {
            return Err("Position, taille ou contour du masque hors limites".into());
        }
        if !EffectKind::Exposure.accepts(self.exposure)
            || !EffectKind::Saturation.accepts(self.saturation)
            || !EffectKind::Contrast.accepts(self.contrast)
            || !EffectKind::Temperature.accepts(self.temperature)
            || !EffectKind::Vignette.accepts(self.vignette)
            || self.blur > 32
        {
            return Err("Étalonnage ou flou hors limites".into());
        }
        if self.end < self.start
            || self.fade_in > self.end - self.start
            || self.fade_out > self.end - self.start
            || self.audio_in > self.end - self.start
            || self.audio_out > self.end - self.start
            || self.end > (1u64 << 53) - 1
        {
            return Err("Bornes de fondu hors limites".into());
        }
        Ok(())
    }
    pub fn amplitude(&self, source_frame: u64) -> f32 {
        let mut a = 1.0f32;
        if self.fade_in > 0 {
            a = a.min(source_frame.saturating_sub(self.start) as f32 / self.fade_in as f32);
        }
        if self.fade_out > 0 {
            a = a.min(
                self.end.saturating_sub(1).saturating_sub(source_frame) as f32
                    / self.fade_out as f32,
            );
        }
        a
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_look_defaults_to_no_mask_no_rotation_and_normal_blend() {
        let legacy: Look = serde_json::from_str(r#"{"pan_x":12.5,"blur":2}"#).unwrap();
        assert_eq!(
            legacy,
            Look {
                pan_x: 12.5,
                blur: 2,
                ..Look::default()
            }
        );
        assert_eq!(
            (legacy.rotation, legacy.anchor_x, legacy.anchor_y),
            (0., 0.5, 0.5)
        );
        assert_eq!((legacy.temperature, legacy.contrast), (0., 1.));
        assert_eq!(
            (legacy.mask, legacy.blend),
            (MaskShape::None, BlendMode::Normal)
        );
        assert_eq!(
            (
                legacy.mask_x,
                legacy.mask_y,
                legacy.mask_width,
                legacy.mask_height
            ),
            (0.5, 0.5, 0.75, 0.75)
        );
        assert!(!legacy.invert && legacy.feather == 0.);
        for (mask, blend, shape_name, blend_name) in [
            (MaskShape::None, BlendMode::Normal, "none", "normal"),
            (MaskShape::Rectangle, BlendMode::Add, "rectangle", "add"),
            (
                MaskShape::Ellipse,
                BlendMode::Multiply,
                "ellipse",
                "multiply",
            ),
            (MaskShape::Ellipse, BlendMode::Screen, "ellipse", "screen"),
        ] {
            let look = Look {
                mask,
                blend,
                ..legacy
            };
            let v = serde_json::to_value(look).unwrap();
            assert_eq!(v["mask"], shape_name);
            assert_eq!(v["blend"], blend_name);
            assert_eq!(serde_json::from_value::<Look>(v).unwrap(), look);
        }
        assert!(serde_json::from_str::<Look>(r#"{"mask":"oval"}"#).is_err());
    }

    #[test]
    fn spatial_and_color_limits_are_checked_even_when_inactive() {
        let l = Look {
            rotation: -3600.,
            anchor_x: 0.,
            anchor_y: 1.,
            contrast: 2.,
            temperature: -1.,
            mask_x: 1.,
            mask_y: 0.,
            mask_width: 2.,
            mask_height: 0.01,
            feather: 1.,
            ..Look::default()
        };
        assert!(l.validate().is_ok());
        for invalid in [
            Look {
                rotation: -3600.01,
                ..l
            },
            Look {
                anchor_x: f64::NAN,
                ..l
            },
            Look { anchor_y: -1., ..l },
            Look {
                contrast: 2.01,
                ..l
            },
            Look {
                temperature: 1.1,
                ..l
            },
            Look {
                mask_x: f64::INFINITY,
                ..l
            },
            Look { mask_y: -0.01, ..l },
            Look {
                mask_width: 0.009,
                ..l
            },
            Look {
                mask_height: 2.001,
                ..l
            },
            Look {
                feather: 1.001,
                ..l
            },
        ] {
            assert!(invalid.validate().is_err());
        }
    }

    #[test]
    fn fade_matches_absolute_phase() {
        let l = Look {
            start: 10,
            end: 110,
            fade_in: 10,
            fade_out: 10,
            ..Look::default()
        };
        assert!(l.validate().is_ok());
        assert_eq!(
            [10, 15, 20, 99, 104, 109].map(|n| l.amplitude(n)),
            [0., 0.5, 1., 1., 0.5, 0.]
        );
        assert!(
            Look {
                exposure: f64::NAN,
                ..l
            }
            .validate()
            .is_err()
        );
    }
}
