//! Recadrage et flou en lumière linéaire, correction primaire, pile puis fondu
//! et masque. Les titres sont composés ensuite, hors de cette pile.
mod finish;
mod grade;
#[cfg(test)]
mod library_tests;
use super::bands;
use super::blending::{Mask, over};
use super::{Transfer, transfer};
use finish::Finish;
use gm_core::{BlendMode, EffectKind, EffectStack, Look, MAX_EFFECTS, MaskShape, VideoLayer};
use grade::Grade;

type Linear = [f32; 3]; // B, G, R
type Premultiplied = [f32; 4]; // B × A, G × A, R × A, A
type Pixel = [u8; 4];

// Même filtre pour une surface opaque et pour une couche. La seconde
// écrit directement dans l'accumulateur, sans copie ni quantification BGRA.
trait Target {
    fn sample(&self, filter: &Filter, x: usize, y: usize) -> Premultiplied;
    fn write(&mut self, index: usize, color: Linear, coverage: f32);
}

struct Opaque<'a> {
    pixels: &'a mut [Pixel],
    offset: usize,
    decoded: Option<&'a [Pixel]>,
    lut: &'static Transfer,
}

impl Target for Opaque<'_> {
    fn sample(&self, filter: &Filter, x: usize, y: usize) -> Premultiplied {
        match self.decoded {
            Some(full) => filter.sample(full, x, y),
            // Sans recadrage seule la position courante est lue en place.
            None => filter.decode(self.pixels[y * filter.size[0] + x - self.offset]),
        }
    }

    fn write(&mut self, index: usize, color: Linear, coverage: f32) {
        let [b, g, r] = color.map(|v| self.lut.encode[(v * coverage * 65535.).round() as usize]);
        self.pixels[index - self.offset] = [b, g, r, 255];
    }
}

struct Layer<'a> {
    decoded: &'a [Pixel],
    linear: &'a mut [Linear],
    offset: usize,
    opacity: f32,
    mode: BlendMode,
    incoming: Option<&'a Incoming<'a>>,
}

impl Target for Layer<'_> {
    fn sample(&self, filter: &Filter, x: usize, y: usize) -> Premultiplied {
        filter.sample(self.decoded, x, y)
    }

    fn write(&mut self, index: usize, color: Linear, coverage: f32) {
        let mut alpha = coverage * self.opacity;
        if let Some(right) = &self.incoming {
            alpha *= dissolve_factor(right.opacity, right.coverage(index));
        }
        over(
            self.mode,
            &mut self.linear[index - self.offset],
            color,
            alpha,
        );
    }
}

// Le domaine compense déjà l'opacité globale du voisin. Après un « over »,
// le facteur de gauche doit rester indépendant de l'alpha et du masque de
// droite. Quand la droite est opaque, aucune correction n'est nécessaire.
pub(super) fn dissolve_factor(opacity: f32, coverage: f32) -> f32 {
    if coverage < 1. {
        (1. - opacity) / (1. - opacity * coverage)
    } else {
        1.
    }
}

struct Coverage<'a> {
    input: &'a [Pixel],
    values: Vec<f32>,
}

impl Target for Coverage<'_> {
    fn sample(&self, filter: &Filter, x: usize, y: usize) -> Premultiplied {
        filter.sample(self.input, x, y)
    }
    fn write(&mut self, index: usize, _color: Linear, coverage: f32) {
        self.values[index] = coverage;
    }
}

struct Incoming<'a> {
    mask: Mask,
    width: usize,
    pixels: &'a [Pixel],
    opacity: f32,
    filtered: Option<Vec<f32>>,
}

fn check_dissolve_budget(count: usize) -> Result<(), String> {
    // Un BGRA et une couverture f32 par pixel, 3840 × 2160 compris.
    let bytes = size_of::<Pixel>() + size_of::<f32>();
    if count > 64 * 1024 * 1024 / bytes {
        return Err("Le fondu avec alpha filtré dépasse la réserve de 64 Mio. Réduire la définition de la séquence.".into());
    }
    Ok(())
}

impl<'a> Incoming<'a> {
    fn new(
        layer: &VideoLayer,
        bytes: &'a [u8],
        w: usize,
        h: usize,
    ) -> Result<Option<Self>, String> {
        let pixels = bytes.as_chunks::<4>().0;
        let look = &layer.look;
        let opaque = pixels.iter().all(|p| p[3] == 255);
        if opaque && look.mask == MaskShape::None {
            return Ok(None);
        }
        // Le même filtre calcule la couverture de droite aux mêmes centres.
        // Une seule carte d'alpha (32 Mio maximum) lorsque les échantillons
        // changent de position ou sont filtrés, jamais une seconde pile RGB.
        let filtered = if !opaque && (geometry(look) || look.blur > 0) {
            check_dissolve_budget(pixels.len())?;
            let mut values = Vec::new();
            values
                .try_reserve_exact(pixels.len())
                .map_err(|_| "Mémoire insuffisante pour le fondu.")?;
            values.resize(pixels.len(), 0.);
            let mut target = Coverage {
                input: pixels,
                values,
            };
            let filter = Filter::new(w, h, look, 1., pixels, layer.source_frame)?;
            if look.blur != 0 {
                filter.blur(&mut target, look.blur as usize)?;
            } else {
                filter.rows(&mut target, 0..h);
            }
            Some(target.values)
        } else {
            None
        };
        Ok(Some(Self {
            mask: Mask::new(look, w, h),
            width: w,
            pixels,
            opacity: layer.opacity as f32,
            filtered,
        }))
    }
    fn coverage(&self, index: usize) -> f32 {
        if let Some(map) = &self.filtered {
            return map[index];
        }
        self.mask.coverage(index % self.width, index / self.width)
            * (f32::from(self.pixels[index][3]) / 255.)
    }
}

/// Les coefficients sont préparés une seule fois par couche. Les corrections
/// travaillent dans le même registre RGB, sans surface ni quantification
/// intermédiaire. Chaque étape borne sa sortie avant l'étape suivante.
#[derive(Clone, Copy)]
enum Correction {
    Gain(Linear),
    Saturation(f32),
    Contrast(f32),
    Vignette(f32),
    Grade(Grade),
    Finish(Finish),
}

struct Corrections {
    steps: [Correction; MAX_EFFECTS],
    len: usize,
    fade: f32,
}

fn balance(temperature: f32) -> Linear {
    // Température positive, rouge +0,5 EV et bleu −0,5 EV au maximum.
    let warmth = (0.5 * temperature).exp2();
    [1. / warmth, 1., warmth]
}

fn luma([b, g, r]: Linear) -> f32 {
    0.0722 * b + 0.7152 * g + 0.2126 * r
}

impl Corrections {
    fn new(
        stack: &EffectStack,
        fade: f32,
        size: [usize; 2],
        source_frame: u64,
    ) -> Result<Self, String> {
        let mut steps = [Correction::Gain([1.; 3]); MAX_EFFECTS];
        let mut len = 0;
        for effect in stack.iter().filter(|e| e.is_active()) {
            let amount = effect.amount as f32;
            steps[len] = match effect.kind {
                EffectKind::Exposure => Correction::Gain([amount.exp2(); 3]),
                EffectKind::Temperature => Correction::Gain(balance(amount)),
                EffectKind::Saturation => Correction::Saturation(amount),
                EffectKind::Contrast => Correction::Contrast(amount),
                EffectKind::Vignette => Correction::Vignette(amount),
                kind => Grade::new(kind, amount)
                    .map(Correction::Grade)
                    .or_else(|| {
                        Finish::new(kind, amount, size, source_frame).map(Correction::Finish)
                    })
                    .ok_or("Effet vidéo sans traitement de référence")?,
            };
            len += 1;
        }
        Ok(Self { steps, len, fade })
    }

    fn apply(&self, mut rgb: Linear, x: usize, y: usize, vignette: impl Fn(f32) -> f32) -> Linear {
        for step in &self.steps[..self.len] {
            rgb = match *step {
                Correction::Gain(scale) => std::array::from_fn(|i| rgb[i] * scale[i]),
                Correction::Saturation(amount) => {
                    let y = luma(rgb);
                    rgb.map(|c| y + (c - y) * amount)
                }
                Correction::Contrast(amount) => rgb.map(|c| c * amount + (1. - amount) * 0.18),
                Correction::Grade(grade) => grade.apply(rgb),
                Correction::Finish(finish) => finish.apply(rgb, x, y),
                Correction::Vignette(amount) => {
                    let gain = vignette(amount);
                    rgb.map(|c| c * gain)
                }
            }
            .map(|c| c.clamp(0., 1.));
        }
        rgb.map(|c| c * self.fade)
    }
}

struct Filter {
    size: [usize; 2],
    center: [f32; 2],
    pivot: [f32; 2],
    axes: [f32; 2],
    pan: [f32; 2],
    scale: f32,
    gain: f32,
    saturation: f32,
    contrast: f32,
    balance: Linear,
    vignette: f32,
    corrections: Corrections,
    mask: Mask,
    resample: bool,
    border: Premultiplied,
    lut: &'static Transfer,
}

impl Filter {
    fn new(
        w: usize,
        h: usize,
        look: &Look,
        amplitude: f32,
        source: &[Pixel],
        source_frame: u64,
    ) -> Result<Self, String> {
        // Les quarts de tour sont exacts, y compris pour un grand cadre.
        let axes = match look.rotation.rem_euclid(360.) {
            0. => [1., 0.],
            90. => [0., 1.],
            180. => [-1., 0.],
            270. => [0., -1.],
            degrees => {
                let (s, c) = degrees.to_radians().sin_cos();
                [c as f32, s as f32]
            }
        };
        let center = [(w - 1) as f32 * 0.5, (h - 1) as f32 * 0.5];
        let pivot = if look.zoom == 1. && axes == [1., 0.] {
            center
        } else {
            [
                (w as f64 * look.anchor_x - 0.5) as f32,
                (h as f64 * look.anchor_y - 0.5) as f32,
            ]
        };
        let corrections = Corrections::new(&look.effects, amplitude, [w, h], source_frame)?;
        // Conserver l'arrondi historique quand aucune correction n'est active.
        // Sinon le fondu suit le contraste afin que le noir reste noir.
        let fade = if corrections.len == 0 { amplitude } else { 1. };
        let resample = geometry(look);
        // Conserver l'extension noire historique des images opaques. Le
        // contour d'une source détourée prolonge sa transparence.
        let border = if resample && source.iter().all(|p| p[3] == 255) {
            [0., 0., 0., 1.]
        } else {
            [0.; 4]
        };
        Ok(Self {
            size: [w, h],
            center,
            pivot,
            axes,
            pan: [look.pan_x as f32, look.pan_y as f32],
            scale: 1. / look.zoom as f32,
            gain: (look.exposure as f32).exp2() * fade,
            saturation: look.saturation as f32,
            contrast: look.contrast as f32,
            balance: balance(look.temperature as f32),
            vignette: look.vignette as f32,
            corrections,
            mask: Mask::new(look, w, h),
            resample,
            border,
            lut: transfer(),
        })
    }

    fn decode(&self, [b, g, r, a]: Pixel) -> Premultiplied {
        let alpha = f32::from(a) / 255.;
        let channel = |code: u8| self.lut.decode[code as usize] * alpha;
        [channel(b), channel(g), channel(r), alpha]
    }

    fn sample(&self, src: &[Pixel], x: usize, y: usize) -> Premultiplied {
        let [w, h] = self.size;
        if !self.resample {
            return self.decode(src[y * w + x]);
        }
        let [cx, cy] = self.pivot;
        // Transformation inverse autour des centres de pixels. Le décalage
        // reste en pixels de sortie, quelle que soit la valeur du zoom.
        let dx = x as f32 - cx - self.pan[0];
        let dy = y as f32 - cy - self.pan[1];
        let [c, s] = self.axes;
        let u = (c * dx + s * dy) * self.scale + cx;
        let v = (c * dy - s * dx) * self.scale + cy;
        let (left, top) = (u.floor() as isize, v.floor() as isize);
        let (fx, fy) = (u - left as f32, v - top as f32);
        let read = |col: isize, row: isize| {
            if (col as usize) < w && (row as usize) < h {
                self.decode(src[row as usize * w + col as usize])
            } else {
                self.border
            }
        };
        let row = |j| {
            let a = read(left, j);
            let b = read(left + 1, j);
            std::array::from_fn::<_, 4, _>(|i| a[i] + (b[i] - a[i]) * fx)
        };
        let a = row(top);
        let b = row(top + 1);
        std::array::from_fn(|i| a[i] + (b[i] - a[i]) * fy)
    }

    fn emit(
        &self,
        dst: &mut impl Target,
        x: usize,
        y: usize,
        [b, g, r, alpha]: Premultiplied,
        rows: usize,
    ) {
        let i = y * self.size[0] + x;
        if alpha <= 0. {
            dst.write(i, [0.; 3], 0.);
            return;
        }
        // La correction agit sur la couleur droite. Les pixels opaques
        // conservent l'ordre des opérations de la référence en lumière linéaire.
        let count = rows as f32;
        let (color, weight) = if alpha == count {
            ([b, g, r], 1. / count)
        } else {
            ([b / alpha, g / alpha, r / alpha], 1.)
        };
        let coverage = (alpha / count).clamp(0., 1.) * self.mask.coverage(x, y);
        dst.write(i, self.finish(color, x, y, weight), coverage);
    }

    fn finish(&self, color: Linear, x: usize, y: usize, weight: f32) -> Linear {
        let vignette = |amount: f32| {
            let dx = 2. * (x as f32 - self.center[0]) / self.size[0] as f32;
            let dy = 2. * (y as f32 - self.center[1]) / self.size[1] as f32;
            let u = ((dx * dx + dy * dy - 0.4) / 0.6).clamp(0., 1.);
            1. - amount * u * u * (3. - 2. * u)
        };
        let mut gain = self.gain * weight;
        if self.vignette > 0. {
            gain *= vignette(self.vignette);
        }
        let luma = luma(color);
        // Le biais du contraste a pour pivot le gris linéaire à 18 %.
        // Une somme de flou n'est normalisée qu'une fois, dans le gain.
        let bias = (1. - self.contrast) * 0.18 / weight;
        let base = std::array::from_fn(|i| {
            let c = (luma + (color[i] - luma) * self.saturation) * self.balance[i];
            ((c * self.contrast + bias) * gain).clamp(0., 1.)
        });
        if self.corrections.len == 0 {
            return base;
        }
        self.corrections.apply(base, x, y, vignette)
    }

    fn rows(&self, dst: &mut impl Target, rows: std::ops::Range<usize>) {
        for y in rows {
            for x in 0..self.size[0] {
                let color = dst.sample(self, x, y);
                self.emit(dst, x, y, color, 1);
            }
        }
    }

    fn blur(&self, dst: &mut impl Target, radius: usize) -> Result<(), String> {
        let [w, h] = self.size;
        let span = radius * 2 + 1;
        // Chaque ligne entre une fois dans la somme verticale et en sort
        // une fois. Au maximum 65 lignes + une ligne source et une somme.
        let mut buffer = Vec::new();
        let count = w * (span + 2);
        buffer
            .try_reserve_exact(count)
            .map_err(|_| "Mémoire insuffisante pour le flou.")?;
        buffer.resize(count, [0f32; 4]);
        let (row, rest) = buffer.split_at_mut(w);
        let (columns, ring) = rest.split_at_mut(w);
        for y in 0..h + radius {
            let offset = (y % span) * w;
            let slot = &mut ring[offset..offset + w];
            if y >= span {
                for (sum, previous) in columns.iter_mut().zip(slot.iter()) {
                    for i in 0..4 {
                        sum[i] -= previous[i];
                    }
                }
            }
            if y < h {
                for (x, pixel) in row.iter_mut().enumerate() {
                    *pixel = dst.sample(self, x, y);
                }
                let mut sum = [0.; 4];
                for x in 0..w + radius {
                    if x >= span {
                        for i in 0..4 {
                            sum[i] -= row[x - span][i];
                        }
                    }
                    if x < w {
                        for i in 0..4 {
                            sum[i] += row[x][i];
                        }
                    }
                    if x >= radius {
                        let j = x - radius;
                        let n = (x + 1).min(w) - j.saturating_sub(radius);
                        slot[j] = sum.map(|v| v / n as f32);
                        for i in 0..4 {
                            columns[j][i] += slot[j][i];
                        }
                    }
                }
            }
            if y >= radius {
                let j = y - radius;
                let n = (y + 1).min(h) - j.saturating_sub(radius);
                for (x, &color) in columns.iter().enumerate() {
                    self.emit(dst, x, j, color, n);
                }
            }
        }
        Ok(())
    }
}

pub(super) fn geometry(look: &Look) -> bool {
    look.zoom != 1. || look.pan_x != 0. || look.pan_y != 0. || look.rotation % 360. != 0.
}

pub(super) fn neutral(look: &Look, amplitude: f32) -> bool {
    !geometry(look)
        && look.exposure == 0.
        && look.saturation == 1.
        && look.contrast == 1.
        && look.temperature == 0.
        && look.vignette == 0.
        && look.blur == 0
        && !look.effects.is_active()
        && amplitude == 1.
}

#[cfg(test)]
fn apply(pixels: &mut [u8], w: usize, h: usize, look: &Look, amplitude: f32) -> Result<(), String> {
    apply_from(pixels, w, h, look, amplitude, None, 0)
}

/// Entrée BGRA droite, sortie Rec.709 opaque sur noir. Au plus 64 Mio pour
/// la copie géométrique et 8,375 Mio pour les lignes de flou RGBA.
pub(super) fn apply_from(
    pixels: &mut [u8],
    w: usize,
    h: usize,
    look: &Look,
    amplitude: f32,
    decoded: Option<&[u8]>,
    source_frame: u64,
) -> Result<(), String> {
    if w == 0 || h == 0 || w > 8192 || h > 8192 || w * h > 16_777_216 || pixels.len() != w * h * 4 {
        return Err("Dimensions de la surface d’effets invalides.".into());
    }
    look.validate()?;
    if !(0.0..=1.0).contains(&amplitude) {
        return Err("Amplitude vidéo hors limites.".into());
    }
    let geometry = geometry(look);
    if decoded.is_some_and(|src| !geometry || src.len() != pixels.len()) {
        return Err("Source du recadrage invalide.".into());
    }
    let pixels = pixels.as_chunks_mut::<4>().0;
    if neutral(look, amplitude) && look.mask == MaskShape::None && look.blend != BlendMode::Multiply
    {
        // La voie à une seule couche se compose elle aussi sur du noir
        // opaque. Aucun filtre ni tampon auxiliaire pour les pixels opaques.
        for pixel in pixels.iter_mut().filter(|p| p[3] != 255) {
            let lut = transfer();
            let alpha = f32::from(pixel[3]) / 255.;
            for value in &mut pixel[..3] {
                *value =
                    lut.encode[(lut.decode[*value as usize] * alpha * 65535.).round() as usize];
            }
            pixel[3] = 255;
        }
        return Ok(());
    }
    if amplitude == 0. || look.blend == BlendMode::Multiply {
        pixels.fill([0, 0, 0, 255]);
        return Ok(());
    }
    let mut copy = Vec::new();
    let source = if let Some(src) = decoded {
        Some(src.as_chunks::<4>().0)
    } else if geometry {
        copy.try_reserve_exact(pixels.len())
            .map_err(|_| "Mémoire insuffisante pour le recadrage.")?;
        copy.extend_from_slice(pixels);
        Some(copy.as_slice())
    } else {
        None
    };
    let filter = Filter::new(
        w,
        h,
        look,
        amplitude,
        source.unwrap_or(pixels),
        source_frame,
    )?;
    let opaque = |pixels, offset| Opaque {
        pixels,
        offset,
        decoded: source,
        lut: filter.lut,
    };
    if look.blur != 0 {
        return filter.blur(&mut opaque(pixels, 0), look.blur as usize);
    }
    bands::render(pixels, w, |rows, pixels| {
        filter.rows(&mut opaque(pixels, rows.start * w), rows);
    });
    Ok(())
}

/// Le compositeur a vérifié la taille et la couche avant cet appel.
pub(super) fn accumulate(
    bytes: &[u8],
    linear: &mut [Linear],
    w: usize,
    h: usize,
    layer: &VideoLayer,
    next: Option<(&VideoLayer, &[u8])>,
) -> Result<(), String> {
    let look = &layer.look;
    let amplitude = look.amplitude(layer.source_frame);
    let opacity = layer.opacity as f32;
    let incoming = match next {
        Some((right, pixels)) => Incoming::new(right, pixels, w, h)?,
        None => None,
    };
    let decoded = bytes.as_chunks::<4>().0;
    if neutral(look, amplitude) && look.mask == MaskShape::None {
        let lut = &transfer().decode;
        for (index, (out, pixel)) in linear.iter_mut().zip(decoded).enumerate() {
            let mut alpha = opacity * (f32::from(pixel[3]) / 255.);
            if let Some(right) = &incoming {
                alpha *= dissolve_factor(right.opacity, right.coverage(index));
            }
            let color = std::array::from_fn(|i| lut[pixel[i] as usize]);
            over(look.blend, out, color, alpha);
        }
        return Ok(());
    }
    let filter = Filter::new(w, h, look, amplitude, decoded, layer.source_frame)?;
    let target = |linear, offset| Layer {
        decoded,
        linear,
        offset,
        opacity,
        mode: look.blend,
        incoming: incoming.as_ref(),
    };
    if look.blur != 0 {
        return filter.blur(&mut target(linear, 0), look.blur as usize);
    }
    bands::render(linear, w, |rows, linear| {
        filter.rows(&mut target(linear, rows.start * w), rows);
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gm_core::{Action, Controller, EditEffects, Effect, EffectId, Project};
    use std::borrow::Cow;
    const WHITE: Pixel = [255, 255, 255, 255];
    const BLACK: Pixel = [0, 0, 0, 255];
    const RED: Pixel = [0, 0, 255, 255];

    #[test]
    fn filtered_dissolve_reserves_at_most_sixty_four_mib() {
        for n in [1920 * 1080, 3840 * 2160, 8192 * 1024] {
            assert!(check_dissolve_budget(n).is_ok());
        }
        for n in [8192 * 1024 + 1, 4096 * 2160, usize::MAX] {
            assert!(check_dissolve_budget(n).is_err());
        }
    }

    fn process(pixels: &mut [Pixel], w: usize, look: &Look, amplitude: f32) {
        let h = pixels.len() / w;
        apply(pixels.as_flattened_mut(), w, h, look, amplitude).unwrap();
    }

    fn stack(entries: &[(EffectKind, f64, bool)]) -> EffectStack {
        let items = entries
            .iter()
            .enumerate()
            .map(|(i, &(kind, amount, enabled))| Effect {
                id: EffectId(i as u64 + 1),
                kind,
                amount,
                enabled,
            })
            .collect::<Vec<_>>();
        EffectStack::new(&items).unwrap()
    }

    #[test]
    fn bands_keep_absolute_coordinates_through_alpha_and_dissolve() -> Result<(), String> {
        let (w, h) = (677, 391);
        let mut plan = Project::multitrack().plan(72)?;
        let (left, right) = plan.video.split_at_mut(1);
        let (left, right) = (&mut left[0], &mut right[0]);
        left.look.rotation = 7.;
        left.look.mask = MaskShape::Ellipse;
        left.look.effects = stack(&[
            (EffectKind::Tint, 0.3, true),
            (EffectKind::Grain, 0.4, true),
            (EffectKind::Halftone, 0.5, true),
        ]);
        right.look.zoom = 1.07;
        right.look.mask = MaskShape::Rectangle;
        right.opacity = 0.4;
        let pixels: Vec<u8> = (0..w * h)
            .flat_map(|i| [i as u8, 177, (i / w) as u8, (i % 251) as u8])
            .collect();
        let draw = || -> Result<_, String> {
            let mut out = vec![[0.24; 3]; w * h];
            accumulate(&pixels, &mut out, w, h, left, Some((right, &pixels)))?;
            Ok(out)
        };
        let expected = bands::serial(draw)?;
        assert!(expected == draw()?);
        Ok(())
    }

    #[test]
    fn disabled_and_neutral_effects_preserve_reference_bytes_exactly() {
        use EffectKind::*;
        let disabled = stack(&[
            (Exposure, 2., false),
            (Vignette, 0.9, false),
            (Temperature, 0., true),
            (Saturation, 1., true),
            (Contrast, 1., true),
        ]);
        let pixels: Vec<Pixel> = (0..=255).map(|p| [p, !p, p / 2, p]).collect();
        for base in [
            Look::default(),
            Look {
                saturation: 0.7,
                contrast: 1.15,
                exposure: 0.4,
                temperature: -0.75,
                vignette: 0.3,
                mask: MaskShape::Ellipse,
                feather: 0.25,
                pan_x: -0.5,
                blur: 2,
                ..Look::default()
            },
        ] {
            for fade in [1., 0.57, 0.] {
                let mut expected = pixels.clone();
                process(&mut expected, 16, &base, fade);
                let mut actual = pixels.clone();
                process(
                    &mut actual,
                    16,
                    &Look {
                        effects: disabled,
                        ..base
                    },
                    fade,
                );
                assert_eq!(actual, expected);
            }
        }
    }

    #[test]
    fn ordered_corrections_precede_fade_and_do_not_affect_alpha() {
        use EffectKind::*;
        let gray = |linear: f32| {
            let code = transfer().encode[(linear * 65535.).round() as usize];
            [code, code, code, 255]
        };
        let contrast = (Contrast, 0., true);
        let gain = (Exposure, 1., true);
        let render = |entries: &[_], amplitude| {
            let mut input = [RED, [0, 0, 255, 0], [255, 0, 0, 128]];
            process(
                &mut input,
                3,
                &Look {
                    effects: stack(entries),
                    ..Look::default()
                },
                amplitude,
            );
            input
        };
        assert_eq!(
            render(&[contrast, gain], 1.),
            [gray(0.36), BLACK, gray(0.36 * (128. / 255.))]
        );
        assert_eq!(render(&[gain, contrast], 1.)[0], gray(0.18));
        assert_eq!(render(&[contrast, gain, gain], 1.)[0], gray(0.72));
        assert_eq!(
            render(&[contrast, (Exposure, 1., false), gain], 1.)[0],
            gray(0.36)
        );
        assert_eq!(render(&[gain, contrast], 0.5)[0], gray(0.09));
        assert_eq!(render(&[contrast], 0.), [BLACK; 3]);
    }

    #[test]
    fn effects_share_one_result_for_monitor_export_and_layer_paths() -> Result<(), String> {
        use EffectKind::*;
        let mut p = Project::demo();
        p.format.width = 16;
        p.format.height = 16;
        p.titles.clear();
        let clip = p.clips[0].id;
        let mut controller = Controller::new(p)?;
        for (kind, amount) in [(Temperature, -0.7), (Saturation, 0.5), (Vignette, 0.65)] {
            controller.apply(Action::EditEffects(clip, EditEffects::Add(kind, amount)))?;
        }
        let pixels: Vec<Pixel> = (0..=255).map(|p| [p, !p, p / 2, 255]).collect();
        let bytes = pixels.as_flattened();
        for shift in [0., 0.5] {
            controller.apply(Action::Look(
                clip,
                Look {
                    pan_x: shift,
                    ..Look::default()
                },
            ))?;
            let mut plan = controller.project().plan(12)?;
            plan.synthetic = false;
            plan.video[0].synthetic = false;
            let monitor = crate::compose(&plan, Cow::Borrowed(bytes))?;
            let export = crate::compose(&plan, Cow::Owned(bytes.to_vec()))?;
            let mut layers = crate::LayerStack::new(&plan)?;
            layers.push(Some(Cow::Borrowed(bytes)))?;
            assert_ne!(monitor, bytes);
            assert_eq!(monitor, export);
            assert_eq!(monitor, layers.finish()?);
        }
        Ok(())
    }

    #[test]
    fn neutral_look_preserves_all_codes_and_inactive_fades() {
        let mut pixels: Vec<Pixel> = (0..=255).map(|p| [p, p ^ 0xff, p / 2, 255]).collect();
        let before = pixels.clone();
        let look = Look {
            rotation: -3600.,
            anchor_x: 0.,
            anchor_y: 1.,
            invert: true,
            fade_in: 5,
            fade_out: 5,
            start: 10,
            end: 60,
            ..Look::default()
        };
        process(&mut pixels, 16, &look, look.amplitude(30));
        assert_eq!(pixels, before);
    }

    #[test]
    fn a_single_translucent_source_composes_on_black_without_hidden_rgb() {
        let hidden = [255, 0, 0, 0];
        let mut pixels = [hidden, [255, 255, 255, 128], RED];
        process(&mut pixels, 3, &Look::default(), 1.);
        assert_eq!(pixels, [BLACK, [180, 180, 180, 255], RED]);
        let mut shifted = [RED, hidden, hidden];
        process(
            &mut shifted,
            3,
            &Look {
                pan_x: 0.5,
                ..Look::default()
            },
            1.,
        );
        assert_eq!(shifted, [[0, 0, 180, 255], [0, 0, 180, 255], BLACK]);
        // Le gain de deux sature le rouge droit avant de le composer.
        // Une correction sur les composantes associées rendrait ce rouge opaque.
        let mut graded = [[0, 0, 255, 128], hidden];
        process(
            &mut graded,
            2,
            &Look {
                exposure: 1.,
                ..Look::default()
            },
            1.,
        );
        assert_eq!(graded, [[0, 0, 180, 255], BLACK]);
    }

    #[test]
    fn checkerboard_rotates_clockwise_about_output_pivot() {
        let mut board = [WHITE, BLACK, RED, BLACK, WHITE, BLACK, WHITE, BLACK, WHITE];
        let before = board;
        process(
            &mut board,
            3,
            &Look {
                rotation: 90.,
                ..Look::default()
            },
            1.,
        );
        assert_eq!(
            board,
            [WHITE, BLACK, WHITE, BLACK, WHITE, BLACK, WHITE, BLACK, RED]
        );
        process(
            &mut board,
            3,
            &Look {
                rotation: -90.,
                ..Look::default()
            },
            1.,
        );
        assert_eq!(board, before);
        // Pivot sur le centre du premier pixel, puis translation après rotation.
        let pivot = Look {
            rotation: 90.,
            anchor_x: 1. / 6.,
            anchor_y: 1. / 6.,
            pan_x: 1.,
            ..Look::default()
        };
        process(&mut board, 3, &pivot, 1.);
        assert_eq!(board[1], WHITE);
        assert_eq!(board[7], RED);
        assert!(board.iter().skip(2).step_by(3).all(|p| *p == BLACK));
    }

    #[test]
    fn grade_balances_channels_and_mask_stays_on_output() {
        let mut warm = [[128, 128, 128, 255]];
        process(
            &mut warm,
            1,
            &Look {
                temperature: 1.,
                ..Look::default()
            },
            1.,
        );
        let [b, g, r, _] = warm[0];
        assert!(b < g && g < r && g == 128);
        let mut cold = [[128, 128, 128, 255]];
        process(
            &mut cold,
            1,
            &Look {
                temperature: -1.,
                ..Look::default()
            },
            1.,
        );
        assert_eq!(cold[0], [r, g, b, 255]);
        let mut flat = [WHITE, BLACK];
        process(
            &mut flat,
            2,
            &Look {
                contrast: 0.,
                ..Look::default()
            },
            1.,
        );
        assert_eq!(flat[0], flat[1]);
        assert_eq!(
            flat[0][0],
            transfer().encode[(0.18_f32 * 65535.).round() as usize]
        );
        let mut line = [RED, WHITE, WHITE, WHITE];
        let look = Look {
            pan_x: 1.,
            mask: MaskShape::Rectangle,
            mask_x: 0.375,
            mask_width: 0.1,
            ..Look::default()
        };
        process(&mut line, 4, &look, 1.);
        assert_eq!(line, [BLACK, RED, BLACK, BLACK]);
        let mut extreme = [WHITE; 4];
        process(
            &mut extreme,
            2,
            &Look {
                mask_width: 0.01,
                mask_height: 2.,
                rotation: 3600.,
                anchor_x: 1.,
                feather: 1.,
                contrast: 2.,
                temperature: -1.,
                blur: 32,
                ..look
            },
            1.,
        );
        assert_eq!(extreme, [BLACK; 4]);
    }

    #[test]
    fn validation_happens_before_writing() {
        let mut p = RED;
        assert!(apply(&mut p, usize::MAX, usize::MAX, &Look::default(), 1.).is_err());
        assert!(
            apply(
                &mut p,
                1,
                1,
                &Look {
                    zoom: f64::NAN,
                    ..Look::default()
                },
                1.
            )
            .is_err()
        );
        assert!(
            apply(
                &mut p,
                1,
                1,
                &Look {
                    blur: 33,
                    ..Look::default()
                },
                1.
            )
            .is_err()
        );
        assert!(apply(&mut p, 1, 1, &Look::default(), f32::INFINITY).is_err());
        assert_eq!(p, RED);
    }

    #[test]
    fn half_pixel_interpolates_in_linear_light_and_extends_black() {
        let half = [180, 180, 180, 255];
        let mut line = [WHITE, BLACK, WHITE, WHITE];
        process(
            &mut line,
            4,
            &Look {
                pan_x: 0.5,
                ..Look::default()
            },
            1.,
        );
        assert_eq!(line, [half, half, half, WHITE]);
        let mut column = [BLACK, WHITE, WHITE];
        process(
            &mut column,
            1,
            &Look {
                pan_y: -1.5,
                ..Look::default()
            },
            1.,
        );
        assert_eq!(column, [WHITE, half, BLACK]);
    }

    #[test]
    fn zoom_centres_and_pan_uses_output_pixels() {
        let mut p = [BLACK; 9];
        p[4] = WHITE;
        let look = Look {
            zoom: 2.,
            pan_x: 1.,
            ..Look::default()
        };
        process(&mut p, 3, &look, 1.);
        assert_eq!(p[5], WHITE);
        assert_eq!(p[3], BLACK);
        assert_eq!(p[4], [180, 180, 180, 255]);
        let mut shifted = [RED; 4];
        process(
            &mut shifted,
            2,
            &Look {
                pan_y: 1.,
                ..Look::default()
            },
            1.,
        );
        assert_eq!(shifted, [BLACK, BLACK, RED, RED]);
    }

    #[test]
    fn primaries_and_fade_are_linear() {
        let mut p = [WHITE, RED];
        process(
            &mut p,
            2,
            &Look {
                saturation: 0.,
                ..Look::default()
            },
            1.,
        );
        assert_eq!(p[0], WHITE);
        assert_eq!(p[1][0], p[1][1]);
        assert_eq!(p[1][1], p[1][2]);
        assert!((112..=116).contains(&p[1][0]));
        let mut fade = [WHITE];
        process(&mut fade, 1, &Look::default(), 0.5);
        let mut dark = [WHITE];
        process(
            &mut dark,
            1,
            &Look {
                exposure: -1.,
                ..Look::default()
            },
            1.,
        );
        assert_eq!(dark, fade);
        assert!((179..=181).contains(&dark[0][0]));
        process(&mut dark, 1, &Look::default(), 0.);
        assert_eq!(dark, [BLACK]);
    }

    #[test]
    fn feathered_oval_preserves_center() {
        let mut p = [WHITE; 99];
        process(
            &mut p,
            11,
            &Look {
                vignette: 1.,
                ..Look::default()
            },
            1.,
        );
        assert_eq!(p[0], BLACK);
        assert_eq!(p[49], WHITE);
        assert!((1..=254).contains(&p[44][0]));
        assert_eq!(p[44], p[54]);
    }

    #[test]
    fn sliding_blur_agrees_with_direct_linear_average() {
        let (w, h) = (13usize, 9usize);
        let input: Vec<Pixel> = (0..w * h)
            .map(|i| if (i * 37) % 11 < 4 { RED } else { BLACK })
            .collect();
        for r in [1, 3, 7, 32] {
            let mut actual = input.clone();
            process(
                &mut actual,
                w,
                &Look {
                    blur: r as u32,
                    ..Look::default()
                },
                1.,
            );
            for j in 0..h {
                for i in 0..w {
                    let mut count = 0;
                    let mut total = 0;
                    for y in j.saturating_sub(r)..=(j + r).min(h - 1) {
                        for x in i.saturating_sub(r)..=(i + r).min(w - 1) {
                            total += u32::from(input[y * w + x] == RED);
                            count += 1;
                        }
                    }
                    let linear = total as f32 / count as f32;
                    let expected = transfer().encode[(linear * 65535.).round() as usize];
                    let [b, g, red, a] = actual[j * w + i];
                    assert_eq!([b, g, a], [0, 0, 255]);
                    assert!(red.abs_diff(expected) <= 1, "rayon {r}, ({i},{j})");
                }
            }
        }
        let mut one = [RED];
        process(
            &mut one,
            1,
            &Look {
                blur: 32,
                zoom: 4.,
                ..Look::default()
            },
            1.,
        );
        assert_eq!(one, [RED]);
    }
}
