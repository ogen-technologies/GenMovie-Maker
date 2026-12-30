//! Surface de référence partagée par le moniteur et le rendu sans fenêtre.
//! Le fond BGRA opaque est encodé en Rec.709, la fusion des masques est linéaire.
#![forbid(unsafe_code)]
mod bands;
mod blending;
mod effects;
mod fallback;
mod layers;
mod output;
mod scenery;
pub mod scopes;
mod shapes;
pub use fallback::blend_surfaces;
pub use layers::{LayerStack, needs_stack};
pub use output::output;

use ab_glyph::{Font, FontRef, OutlinedGlyph, PxScale, ScaleFont, point};
use gm_core::{FramePlan, GraphicKind, Layer, TextAlign};
use std::borrow::Cow;
use std::sync::OnceLock;

const FONT: &[u8] = include_bytes!("../../resources/NotoSans-Bold.ttf");
const IDENTITY: [f64; 4] = [1., 0., 0., 1.];

fn validate_layer(layer: &Layer) -> Result<(), String> {
    layer.graphic.validate()?;
    gm_core::inverse_basis(layer.basis)?;
    if !(-1e7..=1e7).contains(&layer.x)
        || !(-1e7..=1e7).contains(&layer.y)
        || !(1.0..=2048.).contains(&layer.size)
        || !(0.0..=1.0).contains(&layer.opacity)
    {
        return Err("Géométrie de calque hors limites.".into());
    }
    Ok(())
}

// Le domaine a déjà composé les ancres et les parents dans le plan.
fn project(layer: &Layer, [u, v]: [f64; 2]) -> [f64; 2] {
    let [a, b, c, d] = layer.basis;
    [layer.x + a * u + b * v, layer.y + c * u + d * v]
}

fn dimensions(plan: &FramePlan, bgra: &[u8]) -> Result<(usize, usize), String> {
    let (w, h) = (plan.format.width as usize, plan.format.height as usize);
    if w == 0 || h == 0 || w > 8192 || h > 8192 || w * h > 16_777_216 || bgra.len() != w * h * 4 {
        return Err("Surface BGRA invalide ou trop grande".into());
    }
    Ok((w, h))
}

fn backdrop(plan: &FramePlan, bgra: &mut [u8]) {
    if plan.asset.is_none() {
        for p in bgra.as_chunks_mut::<4>().0 {
            p.copy_from_slice(&[0, 0, 0, 255]);
        }
    } else if plan.synthetic {
        scenery::paint(plan.format, plan.asset, plan.source_frame, bgra);
    }
}

fn titles(plan: &FramePlan, w: usize, h: usize, bgra: &mut [u8]) -> Result<(), String> {
    for layer in &plan.layers {
        // Une référence hors plage n'imprime jamais la cible seule.
        if layer.graphic.kind == GraphicKind::Null
            || layer.graphic.matte.is_some() && layer.matte.is_none()
        {
            continue;
        }
        let matte = shapes::Matte::new(layer, w, h)?;
        if layer.graphic.kind.is_text() {
            draw_text(bgra, w, h, layer, matte.as_ref())?;
        } else {
            shapes::draw(bgra, w, h, layer, matte.as_ref())?;
        }
    }
    Ok(())
}

/// Écriture en place pour les appelants qui possèdent déjà la destination.
pub fn paint(plan: &FramePlan, bgra: &mut [u8]) -> Result<(), String> {
    let (w, h) = dimensions(plan, bgra)?;
    if needs_stack(plan) {
        return layers::paint_stack(plan, bgra);
    }
    backdrop(plan, bgra);
    effects::apply_from(
        bgra,
        w,
        h,
        &plan.look,
        plan.look.amplitude(plan.source_frame),
        None,
        plan.source_frame,
    )?;
    titles(plan, w, h, bgra)
}

/// Le moniteur emprunte une image brute du cache, l'export cède son bloc
/// décodé. Le recadrage lit directement ce bloc immuable et écrit la sortie,
/// sans copie intermédiaire, même quand les paramètres changent à chaque image.
pub fn compose(plan: &FramePlan, mut decoded: Cow<'_, [u8]>) -> Result<Vec<u8>, String> {
    let (w, h) = dimensions(plan, &decoded)?;
    if needs_stack(plan) || !effects::geometry(&plan.look) {
        let mut pixels = decoded.into_owned();
        paint(plan, &mut pixels)?;
        return Ok(pixels);
    }
    if plan.asset.is_none() || plan.synthetic {
        backdrop(plan, decoded.to_mut());
    }
    let mut pixels = Vec::new();
    pixels
        .try_reserve_exact(decoded.len())
        .map_err(|_| "Mémoire insuffisante pour le recadrage.")?;
    pixels.resize(decoded.len(), 0);
    effects::apply_from(
        &mut pixels,
        w,
        h,
        &plan.look,
        plan.look.amplitude(plan.source_frame),
        Some(&decoded),
        plan.source_frame,
    )?;
    titles(plan, w, h, &mut pixels)?;
    Ok(pixels)
}

struct Transfer {
    decode: [f32; 256],
    encode: Vec<u8>,
}
fn transfer() -> &'static Transfer {
    static TABLE: OnceLock<Transfer> = OnceLock::new();
    TABLE.get_or_init(|| Transfer {
        decode: std::array::from_fn(|i| {
            let code = i as f32 / 255.;
            if code < 0.081 {
                code / 4.5
            } else {
                ((code + 0.099) / 1.099).powf(1. / 0.45)
            }
        }),
        encode: (0..=65535)
            .map(|i| {
                let v = i as f32 / 65535.;
                let e = if v < 0.018 {
                    4.5 * v
                } else {
                    1.099 * v.powf(0.45) - 0.099
                };
                (e * 255.).round() as u8
            })
            .collect(),
    })
}

fn font() -> Result<&'static FontRef<'static>, String> {
    static TYPEFACE: OnceLock<Option<FontRef<'static>>> = OnceLock::new();
    TYPEFACE
        .get_or_init(|| FontRef::try_from_slice(FONT).ok())
        .as_ref()
        .ok_or_else(|| "Police Noto Sans illisible".into())
}

/// Avant l'encodage, signaler un caractère impossible à produire même
/// s'il n'apparaît qu'à la dernière image de la plage.
pub fn check_glyphs(text: &str) -> Result<(), String> {
    let font = font()?;
    if let Some(c) = text
        .chars()
        .find(|c| !c.is_whitespace() && font.glyph_id(*c).0 == 0)
    {
        return Err(format!("Glyphe absent de Noto Sans pour «{c}»"));
    }
    Ok(())
}

/// Rectangle du texte ou de la forme [gauche, haut, largeur, hauteur], en pixels
/// de composition, avant rognage. Les poignées restent accessibles à opacité
/// nulle. Un titre vide, invalide ou dépourvu de contours ne donne pas de boîte.
pub fn title_bounds(layer: &Layer, width: u32) -> Option<[f64; 4]> {
    if !(1..=8192).contains(&width) {
        return None;
    }
    if !layer.graphic.kind.is_text() {
        return shapes::bounds(layer);
    }
    let mut union = None;
    layout(layer, width as usize, None, |glyph| {
        let b = glyph.bounds();
        let span = union.get_or_insert(b);
        span[0] = span[0].min(b[0]);
        span[1] = span[1].min(b[1]);
        span[2] = span[2].max(b[2]);
        span[3] = span[3].max(b[3]);
        Ok(())
    })
    .ok()?;
    let [x, y, right, bottom] = union?;
    (x < right && y < bottom).then_some([x, y, right - x, bottom - y])
}

// Conserver la rastérisation historique de Noto à l'identité. Dans les autres
// poses le tracé est projeté avant l'anticrénelage, sans agrandir de bitmap.
enum Letter {
    Native(OutlinedGlyph),
    Projected(shapes::Glyph),
}

impl Letter {
    fn bounds(&self) -> [f64; 4] {
        match self {
            Self::Native(glyph) => {
                let b = glyph.px_bounds();
                [b.min.x, b.min.y, b.max.x, b.max.y].map(f64::from)
            }
            Self::Projected(glyph) => glyph.bounds,
        }
    }

    fn draw(
        self,
        w: usize,
        h: usize,
        mut sample: impl FnMut(usize, usize, f32),
    ) -> Result<(), String> {
        match self {
            Self::Native(glyph) => {
                let b = glyph.px_bounds();
                if b.max.x <= 0. || b.max.y <= 0. || b.min.x >= w as f32 || b.min.y >= h as f32 {
                    return Ok(());
                }
                let (gw, gh) = (b.width() as usize, b.height() as usize);
                if gw.checked_mul(gh).is_none_or(|n| n > 16_777_216) {
                    return Err("Glyphe trop grand".into());
                }
                glyph.draw(|col, row, coverage| {
                    let x = (b.min.x as isize + col as isize) as usize;
                    let y = (b.min.y as isize + row as isize) as usize;
                    if x < w && y < h {
                        sample(x, y, coverage);
                    }
                });
            }
            Self::Projected(glyph) => glyph.draw(w, h, sample),
        }
        Ok(())
    }
}

// Une géométrie commune aux guides et au dessin. Seul le dessin peut ignorer
// les lignes hors cadre ou totalement transparentes.
fn layout(
    l: &Layer,
    w: usize,
    height: Option<usize>,
    mut emit: impl FnMut(Letter) -> Result<(), String>,
) -> Result<(), String> {
    validate_layer(l)?;
    if !(1..=8192).contains(&w) || l.text.len() > 8192 {
        return Err("Paramètres de titre hors limites".into());
    }
    if height.is_some() && l.opacity == 0. || l.text.is_empty() {
        return Ok(());
    }
    let font = font()?;
    let lines = l.text.lines();
    let mut size = l.size as f32;
    // L'approche des capitales est proportionnelle à la hauteur demandée.
    let measure = |s: &str, px: f32| {
        let scale = font.as_scaled(PxScale::from(px * 1.35));
        let spacing = if s.chars().all(|c| !c.is_lowercase()) {
            px * 0.17
        } else {
            px * 0.02
        } + px * l.graphic.tracking as f32;
        let width = (s
            .chars()
            .map(|c| scale.h_advance(scale.glyph_id(c)) + spacing)
            .sum::<f32>()
            - spacing)
            .max(0.);
        (width, spacing)
    };
    let max = lines.clone().map(|s| measure(s, size).0).fold(0., f32::max);
    if max > w as f32 * 0.94 {
        size *= w as f32 * 0.94 / max;
    }
    let scale = font.as_scaled(PxScale::from(size * 1.35));
    let line_count = lines.clone().count();
    let native = l.basis == IDENTITY;
    let (ox, oy) = if native {
        (l.x as f32, l.y as f32)
    } else {
        (0., 0.)
    };
    for (i, s) in lines.enumerate() {
        let (width, spacing) = measure(s, size);
        let y = (oy + size * (0.356 + 1.18 * (i as f32 - (line_count - 1) as f32 * 0.5))).round();
        let mut x = ox
            - match l.graphic.align {
                TextAlign::Left => 0.,
                TextAlign::Center => width * 0.5,
                TextAlign::Right => width,
            };
        if native && height.is_some_and(|h| y < -size * 2. || y > h as f32 + size * 2.) {
            continue;
        }
        for c in s.chars() {
            let mut glyph = scale.scaled_glyph(c);
            if glyph.id.0 == 0 && !c.is_whitespace() {
                return Err(format!("Glyphe absent de Noto Sans pour «{c}»"));
            }
            glyph.position = point(x, y);
            x += scale.h_advance(glyph.id) + spacing;
            if native {
                if let Some(glyph) = font.outline_glyph(glyph) {
                    emit(Letter::Native(glyph))?;
                }
            } else if let Some(outline) = font.outline(glyph.id) {
                emit(Letter::Projected(shapes::Glyph::new(
                    l,
                    glyph.position,
                    scale.scale_factor(),
                    outline,
                )?))?;
            }
        }
    }
    Ok(())
}

fn linear_bgr([r, g, b]: [u8; 3]) -> [f32; 3] {
    let lut = &transfer().decode;
    [b, g, r].map(|v| lut[v as usize])
}

fn sample_text(
    w: usize,
    h: usize,
    l: &Layer,
    matte: Option<&shapes::Matte>,
    mut emit: impl FnMut(usize, f32),
) -> Result<(), String> {
    layout(l, w, Some(h), |glyph| {
        glyph.draw(w, h, |x, y, coverage| {
            let a = coverage.clamp(0., 1.) * l.opacity as f32;
            if a <= 0. {
                return;
            }
            let a = a * matte.map_or(1., |m| m.at(x, y));
            if a <= 0. {
                return;
            }
            emit((y * w + x) * 4, a);
        })
    })
}

fn draw_text(
    image: &mut [u8],
    w: usize,
    h: usize,
    l: &Layer,
    matte: Option<&shapes::Matte>,
) -> Result<(), String> {
    let fill = linear_bgr(l.graphic.fill);
    let table = transfer();
    sample_text(w, h, l, matte, |at, a| {
        for (component, color) in image[at..at + 3].iter_mut().zip(fill) {
            let v = table.decode[*component as usize] * (1. - a) + color * a;
            *component = table.encode[(v * 65535.).round().min(65535.) as usize];
        }
    })
}

/// Une seule couche de texte ou de sous-titres en BGRA8 linéaire prémultiplié,
/// aux dimensions de la composition avant recadrage. Le lecteur de texture
/// combine ces valeurs directement avec le fond linéaire avant encodage.
/// None indique un plan sans calque ou nécessitant le compositeur complet.
pub fn text_overlay(plan: &FramePlan) -> Result<Option<Vec<u8>>, String> {
    let [layer] = plan.layers.as_slice() else {
        return Ok(None);
    };
    if !layer.graphic.kind.is_text() || layer.graphic.matte.is_some() && layer.matte.is_none() {
        return Ok(None);
    }
    plan.format.validate()?;
    validate_layer(layer)?;
    let (w, h) = (plan.format.width as usize, plan.format.height as usize);
    let matte = shapes::Matte::new(layer, w, h)?;
    let [b, g, r] = linear_bgr(layer.graphic.fill);
    let mut image = Vec::new();
    image
        .try_reserve_exact(w * h * 4)
        .map_err(|_| "Mémoire insuffisante pour la surcouche de texte.")?;
    image.resize(w * h * 4, 0u8);
    sample_text(w, h, layer, matte.as_ref(), |at, a| {
        // Des contours de deux glyphes peuvent se recouvrir. Accumuler
        // aussi l'alpha, sans dévoiler le fond ni appliquer l'opacité deux fois.
        for (dst, src) in image[at..at + 4].iter_mut().zip([b, g, r, 1.]) {
            *dst = (f32::from(*dst) * (1. - a) + src * a * 255.).round() as u8;
        }
    })?;
    Ok(Some(image))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gm_core::Project;

    #[test]
    fn linear_text_overlay_matches_cpu_with_alpha_transform_and_matte() -> Result<(), String> {
        let mut plan = Project::demo().plan(50)?;
        plan.format.width = 224;
        plan.format.height = 96;
        let layer = &mut plan.layers[0];
        layer.text = "ÉTÉ".into();
        layer.x = 112.;
        layer.y = 48.;
        layer.size = 50.;
        layer.opacity = 0.73;
        layer.graphic.fill = [238, 120, 35];
        let table = transfer();
        for masked in [false, true] {
            if masked {
                let layer = &mut plan.layers[0];
                layer.graphic.kind = GraphicKind::Caption;
                layer.basis = [0.95, -0.15, 0.15, 0.95];
                let mut matte = layer.clone();
                matte.id = gm_core::ClipId(250);
                matte.graphic.kind = GraphicKind::Ellipse;
                matte.graphic.aspect = 1.6;
                matte.opacity = 0.61;
                layer.graphic.matte = Some(matte.id);
                layer.matte = Some(Box::new(matte));
            }
            let overlay = text_overlay(&plan)?.unwrap();
            assert_eq!(overlay.len(), 224 * 96 * 4);
            let pixels = overlay.as_chunks::<4>().0;
            assert!(pixels.iter().any(|p| p[3] == 0));
            assert!(pixels.iter().any(|p| p[2] > p[1] && p[1] > p[0]));
            assert!(pixels.iter().all(|p| p[..3].iter().all(|v| *v <= p[3])));
            for bg in [[0, 0, 0, 255], [255; 4], [244, 45, 115, 255]] {
                let mut reference = bg.repeat(224 * 96);
                titles(&plan, 224, 96, &mut reference)?;
                for (src, cpu) in pixels.iter().zip(reference.as_chunks::<4>().0) {
                    for i in 0..3 {
                        let alpha = f32::from(src[3]) / 255.;
                        let value =
                            f32::from(src[i]) / 255. + table.decode[bg[i] as usize] * (1. - alpha);
                        let code = table.encode[(value.clamp(0., 1.) * 65535.).round() as usize];
                        // Un demi-pas sur la couleur et un sur l'alpha en
                        // linéaire, pente maximale Rec.709 de 4,5 puis arrondi.
                        assert!(
                            code.abs_diff(cpu[i]) <= 5,
                            "{src:?} sur {bg:?} donne {code} au lieu de {cpu:?}"
                        );
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn text_overlay_defers_other_stacks_and_rejects_bad_dimensions() -> Result<(), String> {
        let mut plan = Project::demo().plan(50)?;
        let mut layer = plan.layers.pop().unwrap();
        assert!(text_overlay(&plan)?.is_none());
        plan.layers = vec![layer.clone(), layer.clone()];
        assert!(text_overlay(&plan)?.is_none());
        plan.layers.truncate(1);
        plan.layers[0].graphic.kind = GraphicKind::Rectangle;
        assert!(text_overlay(&plan)?.is_none());
        layer.graphic.matte = Some(gm_core::ClipId(99));
        plan.layers[0] = layer;
        assert!(text_overlay(&plan)?.is_none());
        plan.layers[0].graphic.matte = None;
        plan.format.height = u32::MAX;
        assert!(text_overlay(&plan).is_err());
        Ok(())
    }

    #[test]
    fn exact_mask_and_bounds() {
        let mut project = Project::demo();
        project.format.width = 320;
        project.format.height = 180;
        let mut plan = project.plan(50).unwrap();
        plan.layers[0].x = 160.;
        plan.layers[0].y = 90.;
        plan.layers[0].size = 24.;
        let mut a = vec![0; 320 * 180 * 4];
        let mut b = a.clone();
        assert!(paint(&plan, &mut a[4..]).is_err());
        paint(&plan, &mut a).unwrap();
        paint(&plan, &mut b).unwrap();
        assert_eq!(a, b);
        assert!(a.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
        plan.layers[0].opacity = 0.;
        paint(&plan, &mut b).unwrap();
        assert_ne!(a, b);
    }

    #[test]
    fn title_bounds_use_autofit_unclipped_multiline_contours() {
        let mut l = Project::demo().plan(50).unwrap().layers.remove(0);
        l.text = "GÉNÉRIQUE\nMusique et lumière".into();
        l.x = 160.;
        l.y = 90.;
        l.size = 160.;
        let [x, y, width, height] = title_bounds(&l, 320).unwrap();
        assert!((280.0..=304.).contains(&width));
        assert!(height > 30. && height < 180.);
        let mut image = vec![0; 320 * 180 * 4];
        draw_text(&mut image, 320, 180, &l, None).unwrap();
        let mut edges = [320., 180., 0., 0.];
        for (i, p) in image.as_chunks::<4>().0.iter().enumerate() {
            if p[0] == 0 {
                continue;
            }
            let (col, row) = ((i % 320) as f64, (i / 320) as f64);
            assert!((x..x + width).contains(&col) && (y..y + height).contains(&row));
            edges[0] = col.min(edges[0]);
            edges[1] = row.min(edges[1]);
            edges[2] = (col + 1.).max(edges[2]);
            edges[3] = (row + 1.).max(edges[3]);
        }
        for (ink, contour) in edges.into_iter().zip([x, y, x + width, y + height]) {
            assert!((ink - contour).abs() <= 2.);
        }
        l.x -= 200.;
        l.y -= 120.;
        l.opacity = 0.;
        assert_eq!(
            title_bounds(&l, 320),
            Some([x - 200., y - 120., width, height])
        );
        assert!(title_bounds(&l, 0).is_none());
        l.text.clear();
        assert!(title_bounds(&l, 320).is_none());
        l.text = "\u{10ffff}".into();
        assert!(title_bounds(&l, 320).is_none());
    }

    #[test]
    fn crop_moves_only_the_footage() {
        let mut plan = Project::demo().plan(50).unwrap();
        plan.format.width = 320;
        plan.format.height = 180;
        plan.synthetic = false;
        plan.layers[0].x = 160.;
        plan.layers[0].y = 90.;
        plan.layers[0].size = 24.;
        let mut plain = [0, 0, 0, 255].repeat(320 * 180);
        plain[..4].fill(255);
        let mut cropped = plain.clone();
        paint(&plan, &mut plain).unwrap();
        plan.look.zoom = 2.;
        plan.look.pan_x = -8.5;
        plan.look.pan_y = 0.5;
        paint(&plan, &mut cropped).unwrap();
        assert_eq!(&plain[..4], &[255; 4]);
        assert_eq!(&cropped[..4], &[0, 0, 0, 255]);
        assert!(plain[4..] == cropped[4..]);
        assert!(cropped.as_chunks::<4>().0.iter().any(|p| p[0] > 0));
    }

    #[test]
    fn transfer_is_invertible_on_eight_bits() {
        let t = transfer();
        for (i, d) in t.decode.iter().enumerate() {
            assert_eq!(t.encode[(d * 65535.).round() as usize], i as u8);
        }
    }
}
