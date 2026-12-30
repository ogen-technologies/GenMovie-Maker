//! Secours ponctuel pour une paire déjà décodée lorsque le graphe Qt disparaît.
//! Les trois surfaces suivent le contrat du shader de mélange du moniteur.
use super::{bands, transfer};

/// Rec.709 opaque sur les deux vidéos, titre linéaire prémultiplié en BGRA8.
/// Le titre transparent peut être représenté par un seul pixel. Le résultat
/// remplace le fond fourni par l'appelant, sans réouvrir les médias.
pub fn blend_surfaces(
    bottom: &mut [u8],
    upper: &[u8],
    overlay: &[u8],
    width: u32,
    weight: f64,
) -> bool {
    let width = width as usize;
    if !(1..=8192).contains(&width)
        || bottom.is_empty()
        || bottom.len() > 3840 * 2160 * 4
        || !bottom.len().is_multiple_of(width * 4)
        || bottom.len() / (width * 4) > 8192
        || bottom.len() != upper.len()
        || (overlay.len() != 4 && overlay.len() != bottom.len())
        || !(0.0..=1.0).contains(&weight)
    {
        return false;
    }
    let lut = transfer();
    let weight = weight as f32;
    let upper = upper.as_chunks::<4>().0;
    let overlay = overlay.as_chunks::<4>().0;
    bands::render(bottom.as_chunks_mut::<4>().0, width, |rows, band| {
        for (i, dst) in band.iter_mut().enumerate() {
            let at = rows.start * width + i;
            let fg = upper[at];
            let title = overlay[if overlay.len() == 1 { 0 } else { at }];
            let visible = 1. - f32::from(title[3]) / 255.;
            for c in 0..3 {
                let a = lut.decode[dst[c] as usize];
                let b = lut.decode[fg[c] as usize];
                let light = f32::from(title[c]) / 255. + visible * (a + weight * (b - a));
                dst[c] = lut.encode[(light.clamp(0., 1.) * 65535.).round() as usize];
            }
            dst[3] = 255;
        }
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LayerStack, text_overlay};
    use std::borrow::Cow;

    #[test]
    fn recovery_matches_linear_stack_and_preserves_a_partly_transparent_title() -> Result<(), String>
    {
        let mut plan = gm_core::Project::multitrack().plan(50)?;
        plan.format.width = 224;
        plan.format.height = 96;
        for layer in &mut plan.video {
            layer.synthetic = false;
        }
        let title = &mut plan.layers[0];
        title.text = "ÉTÉ".into();
        title.x = 112.;
        title.y = 48.;
        title.size = 50.;
        title.opacity = 0.64;
        title.graphic.fill = [220, 42, 34];
        let bg = [17, 26, 53, 255].repeat(224 * 96);
        let fg = [241, 134, 97, 255].repeat(224 * 96);
        for has_title in [true, false] {
            let overlay = if has_title {
                text_overlay(&plan)?.unwrap()
            } else {
                plan.layers.clear();
                vec![0; 4]
            };
            let mut reference = LayerStack::new(&plan)?;
            reference.push(Some(Cow::Borrowed(&bg)))?;
            reference.push(Some(Cow::Borrowed(&fg)))?;
            let expected = reference.finish()?;
            let mut actual = bg.clone();
            assert!(blend_surfaces(
                &mut actual,
                &fg,
                &overlay,
                224,
                plan.video[1].opacity,
            ));
            assert_ne!(actual, bg);
            assert_ne!(actual, fg);
            // Chaque canal et l'alpha du titre ont déjà été arrondis en
            // linéaire sur 8 bits, comme dans la texture du shader.
            let tolerance = if has_title { 5 } else { 0 };
            assert!(
                actual
                    .iter()
                    .zip(expected)
                    .all(|(&x, y)| x.abs_diff(y) <= tolerance)
            );
        }
        Ok(())
    }

    #[test]
    fn invalid_surfaces_leave_the_image_intact() {
        let mut bg = [31; 8];
        for (width, weight, upper, title) in [
            (0, 0.3, 8, 4),
            (3, 0.3, 8, 4),
            (2, f64::NAN, 8, 4),
            (2, 1.5, 8, 4),
            (2, 0.3, 4, 4),
            (2, 0.3, 8, 7),
        ] {
            assert!(!blend_surfaces(
                &mut bg,
                &[0; 8][..upper],
                &[0; 8][..title],
                width,
                weight
            ));
            assert_eq!(bg, [31; 8]);
        }
    }
}
