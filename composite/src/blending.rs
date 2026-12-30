//! Masque dans le cadre de sortie, après les effets de la couche. La surface
//! de destination est opaque, les couleurs restent linéaires jusqu'aux titres.
use gm_core::{BlendMode, Look, MaskShape};

pub(super) struct Mask {
    shape: MaskShape,
    center: [f32; 2],
    inverse_radius: [f32; 2],
    feather: f32,
    invert: bool,
}

impl Mask {
    pub(super) fn new(look: &Look, w: usize, h: usize) -> Self {
        Self {
            shape: look.mask,
            // Centres des pixels aux demi-entiers du cadre de composition.
            center: [
                (look.mask_x * w as f64 - 0.5) as f32,
                (look.mask_y * h as f64 - 0.5) as f32,
            ],
            inverse_radius: [
                (2. / (look.mask_width * w as f64)) as f32,
                (2. / (look.mask_height * h as f64)) as f32,
            ],
            feather: look.feather as f32,
            invert: look.invert,
        }
    }

    pub(super) fn coverage(&self, x: usize, y: usize) -> f32 {
        if self.shape == MaskShape::None {
            return 1.;
        }
        let u = (x as f32 - self.center[0]) * self.inverse_radius[0];
        let v = (y as f32 - self.center[1]) * self.inverse_radius[1];
        let d = if self.shape == MaskShape::Ellipse {
            (u * u + v * v).sqrt()
        } else {
            u.abs().max(v.abs())
        };
        let coverage = if self.feather == 0. {
            f32::from(u8::from(d <= 1.))
        } else {
            // Courbe douce entre le bord et la zone entièrement couverte.
            let t = ((1. - d) / self.feather).clamp(0., 1.);
            t * t * (3. - 2. * t)
        };
        if self.invert { 1. - coverage } else { coverage }
    }
}

pub(super) fn over(mode: BlendMode, bg: &mut [f32; 3], fg: [f32; 3], alpha: f32) {
    for (dst, src) in bg.iter_mut().zip(fg) {
        let color = match mode {
            BlendMode::Normal => src,
            BlendMode::Multiply => *dst * src,
            BlendMode::Screen => *dst + (1. - *dst) * src,
            BlendMode::Add => (*dst + src).min(1.),
        };
        *dst += (color - *dst) * alpha;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ellipse_rectangle_feather_and_inversion() {
        let mut look = Look {
            mask: MaskShape::Ellipse,
            mask_width: 8. / 9.,
            mask_height: 8. / 9.,
            ..Look::default()
        };
        let ellipse = Mask::new(&look, 9, 9);
        assert_eq!(ellipse.coverage(4, 4), 1.);
        assert_eq!(ellipse.coverage(0, 4), 1.);
        assert_eq!(ellipse.coverage(1, 1), 0.);
        look.mask = MaskShape::Rectangle;
        let rect = Mask::new(&look, 9, 9);
        assert_eq!(rect.coverage(1, 1), 1.);
        look.feather = 0.5;
        let soft = Mask::new(&look, 9, 9);
        assert_eq!(soft.coverage(0, 4), 0.);
        assert_eq!(soft.coverage(1, 4), 0.5);
        assert_eq!(soft.coverage(2, 4), 1.);
        look.invert = true;
        let negative = Mask::new(&look, 9, 9);
        for y in 0..9 {
            for x in 0..9 {
                assert_eq!(soft.coverage(x, y) + negative.coverage(x, y), 1.);
            }
        }
        look.mask = MaskShape::None;
        assert_eq!(Mask::new(&look, 9, 9).coverage(4, 4), 1.);
    }

    #[test]
    fn combination_is_linear_with_opacity_after_blending() {
        for (mode, expected) in [
            (BlendMode::Normal, [0.625, 0.5, 0.625]),
            (BlendMode::Multiply, [0.5625, 0.375, 0.25]),
            (BlendMode::Screen, [0.8125, 0.625, 0.625]),
            (BlendMode::Add, [0.875, 0.75, 0.625]),
        ] {
            let mut background = [0.75, 0.5, 0.25];
            over(mode, &mut background, [0.5, 0.5, 1.], 0.5);
            assert_eq!(background, expected);
        }
    }
}
