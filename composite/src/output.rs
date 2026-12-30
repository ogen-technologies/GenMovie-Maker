//! Variante de diffusion appliquée au programme fini, titres compris.
//! Les coordonnées de fenêtre sont continues, les centres aux demi-entiers.
//! Réduction par intégrale d'aire, agrandissement bilinéaire à bord prolongé.
//! Les deux filtres travaillent sur les codes Rec.709 décodés en lumière linéaire.

use super::{dimensions, transfer};
use gm_core::FramePlan;

type Linear = [f32; 3];

#[derive(Clone, Copy)]
struct Kernel {
    first: usize,
    last: usize,
    weights: [f32; 3],
}

impl Kernel {
    /// Le pixel de sortie couvre [left, left + step[ dans l'axe source.
    fn new(left: f64, step: f64, size: usize) -> Self {
        if step <= 1. {
            let center = (left + step * 0.5 - 0.5).clamp(0., (size - 1) as f64);
            let weight = center.fract() as f32;
            return Self {
                first: center.floor() as usize,
                last: center.ceil() as usize,
                weights: [1. - weight, 0., weight],
            };
        }
        let left = left.max(0.);
        let right = (left + step).min(size as f64);
        let first = left.floor() as usize;
        let last = right.ceil() as usize - 1;
        // La fenêtre couvre deux pixels de bord éventuellement partiels
        // et un nombre quelconque de pixels entiers, sans table par voisin.
        let unit = 1. / (right - left);
        Self {
            first,
            last,
            weights: [
                ((first as f64 + 1. - left) * unit) as f32,
                unit as f32,
                ((right - last as f64) * unit) as f32,
            ],
        }
    }

    fn taps(self) -> impl Iterator<Item = (usize, f32)> {
        (self.first..=self.last).map(move |i| {
            let index = if i == self.first {
                0
            } else if i == self.last {
                2
            } else {
                1
            };
            (i, self.weights[index])
        })
    }
}

fn horizontal(src: &[[u8; 4]], columns: &[Kernel], out: &mut [Linear]) {
    let lut = &transfer().decode;
    for (dst, kernel) in out.iter_mut().zip(columns) {
        let mut sum = [0.; 3];
        for (x, weight) in kernel.taps() {
            let pixel = src[x];
            for c in 0..3 {
                sum[c] += weight * lut[pixel[c] as usize];
            }
        }
        *dst = sum;
    }
}

/// Convertit une seule fois la surface BGRA opaque de la séquence principale
/// en celle de la sortie active. Les deux grilles conservent leurs propres
/// dimensions. Sans variante le tampon d'entrée est rendu tel quel.
///
/// Le calcul est séparable. Une ligne source est lue au plus une fois, les
/// recouvrements entre lignes de sortie réutilisent les deux dernières lignes
/// filtrées. Hors entrée et sortie, trois lignes RVB f32 et un noyau par
/// colonne suffisent, soit au plus 544 Kio à la largeur maximale.
pub fn output(plan: &FramePlan, source: Vec<u8>) -> Result<Vec<u8>, String> {
    let (src_w, src_h) = dimensions(plan, &source)?;
    let Some(view) = plan.output else {
        return Ok(source);
    };
    view.validate()?;
    let (w, h) = (view.width as usize, view.height as usize);
    if w == src_w && h == src_h && view.pose.zoom == 1. {
        return Ok(source);
    }

    let bytes = w
        .checked_mul(h)
        .and_then(|n| n.checked_mul(4))
        .filter(|&n| n <= 64 * 1024 * 1024)
        .ok_or("Dimensions de sortie invalides.")?;
    let mut image = Vec::new();
    image
        .try_reserve_exact(bytes)
        .map_err(|_| "Mémoire insuffisante pour la variante.")?;

    // Même pas sur les deux axes. Les fractions x et y ne déplacent que
    // le débattement encore disponible après remplissage puis zoom.
    let step = (src_w as f64 / w as f64).min(src_h as f64 / h as f64) / view.pose.zoom;
    let left = (src_w as f64 - w as f64 * step).max(0.) * view.pose.x;
    let top = (src_h as f64 - h as f64 * step).max(0.) * view.pose.y;
    let columns: Vec<_> = (0..w)
        .map(|x| Kernel::new(left + x as f64 * step, step, src_w))
        .collect();
    let mut scratch = vec![[0.; 3]; w * 3];
    let (sum, rows) = scratch.split_at_mut(w);
    let mut loaded = [None; 2];
    let pixels = source.as_chunks::<4>().0;
    let lut = &transfer().encode;
    for y in 0..h {
        sum.fill([0.; 3]);
        let vertical = Kernel::new(top + y as f64 * step, step, src_h);
        for (row, weight) in vertical.taps() {
            let slot = row % 2;
            let filtered = &mut rows[slot * w..(slot + 1) * w];
            if loaded[slot] != Some(row) {
                horizontal(&pixels[row * src_w..(row + 1) * src_w], &columns, filtered);
                loaded[slot] = Some(row);
            }
            for (dst, sample) in sum.iter_mut().zip(filtered) {
                for c in 0..3 {
                    dst[c] += weight * sample[c];
                }
            }
        }
        for color in sum.iter() {
            let [b, g, r] = color.map(|c| lut[(c.clamp(0., 1.) * 65535.).round() as usize]);
            image.extend_from_slice(&[b, g, r, 255]);
        }
    }
    Ok(image)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gm_core::{Framing, OutputView, Project};

    fn plan([sw, sh]: [u32; 2], [width, height]: [u32; 2]) -> FramePlan {
        let mut p = Project::demo().plan(0).unwrap();
        p.format.width = sw;
        p.format.height = sh;
        p.output = Some(OutputView {
            width,
            height,
            pose: Framing::default(),
        });
        p
    }

    fn image(codes: impl IntoIterator<Item = u8>) -> Vec<u8> {
        codes
            .into_iter()
            .flat_map(|x| [x, 255 - x, 56, 255])
            .collect()
    }

    #[test]
    fn identity_keeps_the_allocation_and_bad_views_fail_before_resampling() {
        let mut p = plan([4, 2], [4, 2]);
        let pixels = image(0..8);
        let ptr = pixels.as_ptr();
        let pixels = output(&p, pixels).unwrap();
        assert_eq!(pixels.as_ptr(), ptr);
        p.output = None;
        let pixels = output(&p, pixels).unwrap();
        assert_eq!(pixels.as_ptr(), ptr);
        assert!(output(&p, image(0..7)).is_err());
        for dims in [[0, 2], [2, 1], [8194, 2], [8192, 8192]] {
            assert!(output(&plan([4, 2], dims), image(0..8)).is_err());
        }
        let mut p = plan([4, 2], [4, 2]);
        for [x, y, zoom] in [
            [f64::NAN, 0., 1.],
            [0., 1.01, 1.],
            [1., 0., 0.],
            [0., 0., 4.1],
        ] {
            p.output.as_mut().unwrap().pose = Framing { x, y, zoom };
            assert!(output(&p, image(0..8)).is_err());
        }
    }

    #[test]
    fn origin_is_a_fraction_of_available_travel_after_zoom() -> Result<(), String> {
        let mut p = plan([4, 2], [2, 2]);
        for (x, expected) in [(0., [0, 1, 4, 5]), (0.5, [1, 2, 5, 6]), (1., [2, 3, 6, 7])] {
            p.output.as_mut().unwrap().pose.x = x;
            assert_eq!(output(&p, image(0..8))?, image(expected));
        }
        let mut p = plan([2, 4], [2, 2]);
        p.output.as_mut().unwrap().pose.y = 1.;
        assert_eq!(output(&p, image(0..8))?, image(4..8));
        let mut p = plan([4, 4], [2, 2]);
        p.output.as_mut().unwrap().pose = Framing {
            x: 1.,
            y: 1.,
            zoom: 2.,
        };
        assert_eq!(output(&p, image(0..16))?, image([10, 11, 14, 15]));
        Ok(())
    }

    #[test]
    fn pixel_centres_and_extended_edges_are_interpolated_in_linear_light() -> Result<(), String> {
        let p = plan([2, 2], [4, 4]);
        let result = output(&p, image([0, 255, 0, 255]))?;
        // Codes Rec.709 pour des luminances linéaires 0, 1/4, 3/4, 1.
        let row = [
            [0, 255, 56, 255],
            [125, 221, 56, 255],
            [221, 125, 56, 255],
            [255, 0, 56, 255],
        ];
        assert_eq!(result, row.as_flattened().repeat(4));
        let mut p = plan([4, 2], [2, 2]);
        p.output.as_mut().unwrap().pose.x = 0.25;
        assert_eq!(
            output(&p, image([0, 255, 0, 255].repeat(2)))?,
            [180, 180, 56, 255].repeat(4)
        );
        Ok(())
    }

    #[test]
    fn reduction_covers_partial_and_interior_pixels() -> Result<(), String> {
        let p = plan([8, 8], [2, 2]);
        let stripes = image([255, 0, 0, 0].repeat(16));
        assert_eq!(output(&p, stripes)?, [125, 221, 56, 255].repeat(4));
        let mut p = plan([8, 6], [4, 2]);
        p.output.as_mut().unwrap().pose.y = 0.25;
        // Première rangée blanche sur le canal bleu. Le cadrage commence
        // à y = 0,5 et chaque pixel de sortie couvre deux lignes source.
        let source = image((0..48).map(|i| if i < 8 { 255 } else { 0 }));
        let pixels = output(&p, source)?;
        assert_eq!(pixels[..16], [125, 221, 56, 255].repeat(4));
        assert_eq!(pixels[16..], [0, 255, 56, 255].repeat(4));
        Ok(())
    }

    #[test]
    fn portrait_demo_keeps_the_title_inside_its_safe_area() -> Result<(), String> {
        // Indépendant du rééchantillonneur. Dans ce montage 16:9 vers 9:16,
        // le remplissage utilise toute la hauteur avant application du zoom.
        let project = Project::portrait();
        for n in 0..project.format.frames {
            let frame = project.plan(n)?;
            let view = frame.output.ok_or("Sortie verticale absente")?;
            let height = f64::from(frame.format.height) / view.pose.zoom;
            let width = height * f64::from(view.width) / f64::from(view.height);
            let left = view.pose.x * (f64::from(frame.format.width) - width);
            let top = view.pose.y * (f64::from(frame.format.height) - height);
            let [x, y, w, h] = crate::title_bounds(&frame.layers[0], frame.format.width)
                .ok_or("Titre illisible")?;
            assert!(
                x >= left + width * 0.05
                    && x + w <= left + width * 0.95
                    && y >= top + height * 0.05
                    && y + h <= top + height * 0.95,
                "Titre en dehors des guides à l’image {n}"
            );
        }
        Ok(())
    }

    #[test]
    fn full_hd_portrait_uses_only_the_central_strip() -> Result<(), String> {
        let p = plan([1920, 1080], [1080, 1920]);
        // Largeur couverte 607,5, origine 656,25. Les premiers et derniers
        // centres nécessitent les colonnes 656 et 1263, sans débordement.
        let row = image((0..1920).map(|x| if (656..1264).contains(&x) { 255 } else { 0 }));
        let result = output(&p, row.repeat(1080))?;
        assert_eq!(result.len(), 1080 * 1920 * 4);
        assert!(
            result
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| *p == [255, 0, 56, 255])
        );
        Ok(())
    }
}
