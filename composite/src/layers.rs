//! Un seul accumulateur sur fond noir opaque. Pendant un fondu uniquement,
//! garder la gauche jusqu'à connaître la couverture réelle de droite.
use super::{dimensions, effects, scenery, titles, transfer};
use gm_core::{BlendMode, FramePlan, MAX_TRACKS, MaskShape};
use std::borrow::Cow;
use std::cell::RefCell;

pub fn needs_stack(plan: &FramePlan) -> bool {
    match plan.video.as_slice() {
        [] => false,
        [layer] => layer.opacity != 1. || Some(layer.clip) != plan.clip,
        _ => true,
    }
}

// Une seule opacité mémorisée par fil, sans dépendance au projet ni aux
// dimensions. La table code exactement les mêmes opérations que la pile f32.
const CODES: usize = 256 * 256;
thread_local! {
    static PAIR: RefCell<(Option<u32>,Vec<u8>)> = const { RefCell::new((None,Vec::new())) };
}

fn pair_allowed(plan: &FramePlan, count: usize) -> bool {
    let [bottom, top] = plan.video.as_slice() else {
        return false;
    };
    count >= CODES
        && bottom.opacity == 1.
        && top.opacity > 0.
        && plan.video.iter().all(|l| {
            l.look.mask == MaskShape::None
                && l.look.blend == BlendMode::Normal
                && effects::neutral(&l.look, l.look.amplitude(l.source_frame))
        })
}

fn blend_pair(dst: &mut [u8], source: &[u8], opacity: f32, dissolve: bool) -> Result<(), String> {
    let lut = transfer();
    let code = |bg: f32, fg: f32, a: f32| {
        let c = bg + (fg - bg) * a;
        lut.encode[(c.clamp(0., 1.) * 65535.).round() as usize]
    };
    PAIR.with_borrow_mut(|(key, table)| {
        if *key != Some(opacity.to_bits()) {
            table.resize(CODES, 0);
            for (row, &bg) in table.as_chunks_mut::<256>().0.iter_mut().zip(&lut.decode) {
                for (out, &fg) in row.iter_mut().zip(&lut.decode) {
                    *out = code(bg, fg, opacity);
                }
            }
            *key = Some(opacity.to_bits());
        }
        let bytes = table
            .first_chunk::<CODES>()
            .ok_or("Table de fusion incomplète.")?;
        for (bg, fg) in dst
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(source.as_chunks::<4>().0)
        {
            if bg[3] == 255 && fg[3] == 255 {
                for i in 0..3 {
                    bg[i] = bytes[u16::from_be_bytes([bg[i], fg[i]]) as usize];
                }
            } else {
                // Une source comportant un canal alpha conserve sa couverture
                // propre, le fond de la composition étant noir opaque.
                let coverage = f32::from(fg[3]) / 255.;
                let mut a = f32::from(bg[3]) / 255.;
                if dissolve {
                    a *= effects::dissolve_factor(opacity, coverage);
                }
                let b = opacity * coverage;
                for i in 0..3 {
                    bg[i] = code(
                        lut.decode[bg[i] as usize] * a,
                        lut.decode[fg[i] as usize],
                        b,
                    );
                }
                bg[3] = 255;
            }
        }
        Ok(())
    })
}

enum Buffer {
    Linear(Vec<[f32; 3]>),
    Pair(Vec<u8>),
}

pub struct LayerStack<'a> {
    plan: &'a FramePlan,
    buffer: Buffer,
    next: usize,
    outgoing: Option<Vec<u8>>,
}

impl<'a> LayerStack<'a> {
    pub fn new(plan: &'a FramePlan) -> Result<Self, String> {
        Self::allocate(plan, true)
    }

    fn allocate(plan: &'a FramePlan, allow_pair: bool) -> Result<Self, String> {
        plan.format.validate()?;
        if plan.video.is_empty() || plan.video.len() > MAX_TRACKS * 2 {
            return Err("Nombre de couches vidéo hors limites.".into());
        }
        for layer in &plan.video {
            layer.look.validate()?;
            if !(0.0..=1.).contains(&layer.opacity) {
                return Err("Opacité de couche hors limites.".into());
            }
        }
        let count = plan.format.width as usize * plan.format.height as usize;
        let buffer = if allow_pair && pair_allowed(plan, count) {
            Buffer::Pair(Vec::new())
        } else {
            let mut linear = Vec::new();
            linear
                .try_reserve_exact(count)
                .map_err(|_| "Mémoire insuffisante pour la fusion.")?;
            linear.resize(count, [0.; 3]);
            Buffer::Linear(linear)
        };
        Ok(Self {
            plan,
            buffer,
            next: 0,
            outgoing: None,
        })
    }

    /// Ajouter dans l'ordre du FramePlan. Une couche synthétique ou
    /// entièrement transparente ne réclame aucun décodage extérieur.
    pub fn push(&mut self, decoded: Option<Cow<'_, [u8]>>) -> Result<(), String> {
        let layer = self
            .plan
            .video
            .get(self.next)
            .ok_or("Couche vidéo imprévue.")?;
        if layer.opacity == 0. {
            self.next += 1;
            return Ok(());
        }
        let pixels = if layer.synthetic {
            let mut image =
                vec![0; self.plan.format.width as usize * self.plan.format.height as usize * 4];
            scenery::paint(
                self.plan.format,
                Some(layer.asset),
                layer.source_frame,
                &mut image,
            );
            Cow::Owned(image)
        } else {
            decoded.ok_or("Image absente pour une couche vidéo.")?
        };
        let (w, h) = dimensions(self.plan, &pixels)?;
        match &mut self.buffer {
            Buffer::Linear(linear) => {
                if let Some(left) = self.outgoing.take() {
                    effects::accumulate(
                        &left,
                        linear,
                        w,
                        h,
                        &self.plan.video[self.next - 1],
                        Some((layer, &pixels)),
                    )?;
                }
                if self
                    .plan
                    .video
                    .get(self.next + 1)
                    .is_some_and(|right| right.track == layer.track && right.opacity > 0.)
                {
                    // Déplacement sans copie pour l'export. Au moniteur le
                    // bloc emprunté au décodeur doit être libéré avant la
                    // lecture de droite. Au plus un plan en attente, 64 Mio.
                    self.outgoing = Some(match pixels {
                        Cow::Owned(bytes) => bytes,
                        Cow::Borrowed(bytes) => {
                            let mut owned = Vec::new();
                            owned
                                .try_reserve_exact(bytes.len())
                                .map_err(|_| "Mémoire insuffisante pour le raccord.")?;
                            owned.extend_from_slice(bytes);
                            owned
                        }
                    });
                } else {
                    effects::accumulate(&pixels, linear, w, h, layer, None)?;
                }
            }
            Buffer::Pair(bgra) if self.next == 0 => *bgra = pixels.into_owned(),
            Buffer::Pair(bgra) => blend_pair(
                bgra,
                &pixels,
                layer.opacity as f32,
                layer.track == self.plan.video[0].track,
            )?,
        }
        self.next += 1;
        Ok(())
    }

    fn complete(&self) -> Result<(), String> {
        if self.next != self.plan.video.len() || self.outgoing.is_some() {
            return Err("Image incomplète, une couche est absente.".into());
        }
        Ok(())
    }

    fn write(self, pixels: &mut [u8]) -> Result<(), String> {
        self.complete()?;
        let (w, h) = dimensions(self.plan, pixels)?;
        match self.buffer {
            Buffer::Pair(bgra) => pixels.copy_from_slice(&bgra),
            Buffer::Linear(linear) => {
                let lut = &transfer().encode;
                super::bands::render(pixels.as_chunks_mut::<4>().0, w, |rows, band| {
                    let colors = &linear[rows.start * w..rows.end * w];
                    for (pixel, color) in band.iter_mut().zip(colors) {
                        for c in 0..3 {
                            pixel[c] = lut[(color[c].clamp(0., 1.) * 65535.).round() as usize];
                        }
                        pixel[3] = 255;
                    }
                });
            }
        }
        titles(self.plan, w, h, pixels)
    }

    pub fn finish(self) -> Result<Vec<u8>, String> {
        self.complete()?;
        if let Buffer::Pair(mut pixels) = self.buffer {
            let (w, h) = dimensions(self.plan, &pixels)?;
            titles(self.plan, w, h, &mut pixels)?;
            return Ok(pixels);
        }
        let mut pixels =
            vec![0; self.plan.format.width as usize * self.plan.format.height as usize * 4];
        self.write(&mut pixels)?;
        Ok(pixels)
    }
}

/// paint dispose d'une seule entrée réelle. Le moteur fournit les entrées
/// distinctes avec push. Une entrée manquante ne doit jamais dupliquer V1.
pub(super) fn paint_stack(plan: &FramePlan, bgra: &mut [u8]) -> Result<(), String> {
    let mut stack = LayerStack::new(plan)?;
    for layer in &plan.video {
        let input = (Some(layer.clip) == plan.clip).then_some(Cow::Borrowed(&*bgra));
        stack.push(input)?;
    }
    stack.write(bgra)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gm_core::{Look, Project};

    type Pixel = [u8; 4];
    const HIDDEN_BLUE: Pixel = [255, 0, 0, 0];
    const WHITE: Pixel = [255; 4];
    const BLACK: Pixel = [0, 0, 0, 255];
    const RED: Pixel = [0, 0, 255, 255];

    fn stack_on(
        bg: Pixel,
        fg: &[Pixel],
        w: usize,
        look: Look,
        opacity: f64,
    ) -> Result<Vec<u8>, String> {
        let mut p = Project::multitrack();
        p.format.width = w as u32;
        p.format.height = (fg.len() / w) as u32;
        p.titles.clear();
        let mut plan = p.plan(60)?;
        for layer in &mut plan.video {
            layer.synthetic = false;
        }
        plan.video[1].look = look;
        plan.video[1].opacity = opacity;
        let mut stack = LayerStack::new(&plan)?;
        stack.push(Some(Cow::Owned(bg.repeat(fg.len()))))?;
        stack.push(Some(Cow::Borrowed(fg.as_flattened())))?;
        stack.finish()
    }

    #[test]
    fn transformed_edges_use_premultiplied_color_and_coverage() -> Result<(), String> {
        let look = Look {
            pan_x: 0.5,
            ..Look::default()
        };
        for (bg, edge) in [(WHITE, [180, 180, 255, 255]), (BLACK, [0, 0, 180, 255])] {
            let pixels = stack_on(bg, &[RED, HIDDEN_BLUE, HIDDEN_BLUE], 3, look, 1.)?;
            assert_eq!(pixels, [edge, edge, bg].as_flattened());
        }
        let rotated = stack_on(
            WHITE,
            &[HIDDEN_BLUE, RED, HIDDEN_BLUE, HIDDEN_BLUE],
            2,
            Look {
                rotation: 90.,
                ..Look::default()
            },
            1.,
        )?;
        assert_eq!(rotated, [WHITE, WHITE, WHITE, RED].as_flattened());
        // Une source entièrement opaque conserve l'extension noire historique.
        let opaque = stack_on(WHITE, &[RED; 3], 3, look, 1.)?;
        assert_eq!(opaque, [[0, 0, 180, 255], RED, RED].as_flattened());
        Ok(())
    }

    #[test]
    fn blur_carries_alpha_over_light_and_dark_backgrounds() -> Result<(), String> {
        let look = Look {
            blur: 1,
            ..Look::default()
        };
        let source = [RED, HIDDEN_BLUE, HIDDEN_BLUE];
        let dark = stack_on(BLACK, &source, 3, look, 1.)?;
        let light = stack_on(WHITE, &source, 1, look, 1.)?;
        assert_eq!(
            dark,
            [[0, 0, 180, 255], [0, 0, 146, 255], BLACK].as_flattened()
        );
        assert_eq!(
            light,
            [[180, 180, 255, 255], [208, 208, 255, 255], WHITE].as_flattened()
        );
        let mut island = [HIDDEN_BLUE; 9];
        island[4] = RED;
        let actual = stack_on(WHITE, &island, 3, look, 1.)?;
        let clean = island.map(|p| if p[3] == 0 { [0; 4] } else { p });
        assert_eq!(actual, stack_on(WHITE, &clean, 3, look, 1.)?);
        assert_eq!(&actual[..4], &[221, 221, 255, 255]);
        Ok(())
    }

    #[test]
    fn feather_and_opacity_multiply_filtered_coverage_once() -> Result<(), String> {
        let look = Look {
            blur: 1,
            mask: MaskShape::Rectangle,
            mask_width: 8. / 9.,
            mask_height: 1.,
            feather: 0.5,
            ..Look::default()
        };
        let actual = stack_on(BLACK, &[[0, 0, 255, 128]; 9], 9, look, 0.5)?;
        assert_eq!(&actual[..4], &BLACK);
        assert_eq!(&actual[4..8], &[0, 0, 85, 255]);
        assert_eq!(&actual[16..20], &[0, 0, 125, 255]);
        Ok(())
    }

    fn dissolve() -> Result<FramePlan, String> {
        let mut p = Project::multitrack();
        p.format.width = 1;
        p.format.height = 1;
        p.titles.clear();
        p.tracks[1].hidden = true;
        let mut plan = p.plan(100)?;
        assert_eq!(plan.video.len(), 2);
        for layer in &mut plan.video {
            layer.synthetic = false;
        }
        Ok(plan)
    }

    #[test]
    fn dissolve_is_linear_and_preserves_opaque_output() -> Result<(), String> {
        let mut plan = dissolve()?;
        let black = [0, 0, 0, 255];
        let white = [255; 4];
        let mut stack = LayerStack::new(&plan)?;
        stack.push(Some(Cow::Borrowed(&black)))?;
        stack.push(Some(Cow::Borrowed(&white)))?;
        assert_eq!(stack.finish()?, [180, 180, 180, 255]);
        // Le fond est noir opaque même lorsque la première couche est vide.
        plan.video[0].opacity = 0.;
        let mut stack = LayerStack::new(&plan)?;
        stack.push(None)?;
        stack.push(Some(Cow::Borrowed(&white)))?;
        assert_eq!(stack.finish()?, [180, 180, 180, 255]);
        // Une seule conversion finale, également quand la couche est translucide.
        plan.video[1].opacity = 1.;
        let mut stack = LayerStack::new(&plan)?;
        stack.push(None)?;
        stack.push(Some(Cow::Borrowed(&[255, 255, 255, 128])))?;
        assert_eq!(stack.finish()?, [180, 180, 180, 255]);
        Ok(())
    }

    #[test]
    fn rejects_missing_frames_instead_of_duplicating_primary() -> Result<(), String> {
        let mut plan = dissolve()?;
        let mut stack = LayerStack::new(&plan)?;
        assert!(stack.push(None).is_err());
        assert!(stack.push(Some(Cow::Borrowed(&[0; 3]))).is_err());
        assert!(stack.finish().is_err());
        assert!(super::super::paint(&plan, &mut [0; 4]).is_err());
        plan.video[1].opacity = f64::NAN;
        assert!(LayerStack::new(&plan).is_err());
        plan.video.clear();
        assert!(LayerStack::new(&plan).is_err());
        Ok(())
    }

    #[test]
    fn masked_dissolve_keeps_left_weight_outside_incoming_mask() -> Result<(), String> {
        let mut plan = dissolve()?;
        plan.format.width = 2;
        let right = &mut plan.video[1].look;
        right.mask = gm_core::MaskShape::Rectangle;
        right.mask_x = 0.25;
        right.mask_width = 0.5;
        let white = [255; 8];
        let black = [0, 0, 0, 255, 0, 0, 0, 255];
        let mut stack = LayerStack::new(&plan)?;
        stack.push(Some(Cow::Borrowed(&white)))?;
        stack.push(Some(Cow::Borrowed(&black)))?;
        assert_eq!(stack.finish()?, [180, 180, 180, 255, 180, 180, 180, 255]);
        Ok(())
    }

    #[test]
    fn dissolve_keeps_the_left_weight_under_moving_source_alpha() -> Result<(), String> {
        let mut plan = dissolve()?;
        plan.format.width = 3;
        // À mi-fondu le rouge sortant conserve exactement 50 % sur tous
        // les pixels. Le bleu entrant transparent n'apporte aucune lumière.
        let incoming = [BLACK, HIDDEN_BLUE, HIDDEN_BLUE];
        for look in [
            Look::default(),
            Look {
                pan_x: 0.5,
                ..Look::default()
            },
            Look {
                blur: 1,
                ..Look::default()
            },
        ] {
            plan.video[1].look = look;
            let mut stack = LayerStack::new(&plan)?;
            stack.push(Some(Cow::Owned(RED.repeat(3))))?;
            stack.push(Some(Cow::Borrowed(incoming.as_flattened())))?;
            assert_eq!(stack.finish()?, [0, 0, 180, 255].repeat(3));
        }
        Ok(())
    }

    #[test]
    fn titles_are_drawn_once_after_all_layers() -> Result<(), String> {
        let mut p = Project::multitrack();
        p.format.width = 160;
        p.format.height = 90;
        let mut plan = p.plan(100)?;
        let title = &mut plan.layers[0];
        title.x = 80.;
        title.y = 45.;
        title.size = 18.;
        title.opacity = 0.6;
        let mut actual = vec![0; 160 * 90 * 4];
        super::super::paint(&plan, &mut actual)?;
        let titles = std::mem::take(&mut plan.layers);
        let mut expected = vec![0; actual.len()];
        super::super::paint(&plan, &mut expected)?;
        assert!(actual != expected);
        plan.layers = titles;
        super::titles(&plan, 160, 90, &mut expected)?;
        assert!(actual == expected);
        Ok(())
    }
}

#[cfg(test)]
mod pair_tests {
    use super::*;
    use gm_core::Project;

    fn run(
        plan: &FramePlan,
        allow_pair: bool,
        sources: [Option<&[u8]>; 2],
    ) -> Result<Vec<u8>, String> {
        let mut stack = LayerStack::allocate(plan, allow_pair)?;
        assert_eq!(matches!(stack.buffer, Buffer::Pair(_)), allow_pair);
        for source in sources {
            stack.push(source.map(Cow::Borrowed))?;
        }
        stack.finish()
    }

    #[test]
    fn pair_matches_float_for_every_code_and_mixed_alpha() -> Result<(), String> {
        let mut p = Project::multitrack();
        p.format.width = 256;
        p.format.height = 256;
        p.titles.clear();
        let mut plan = p.plan(60)?;
        for l in &mut plan.video {
            l.synthetic = false;
        }
        let mut back = Vec::with_capacity(CODES * 4);
        let mut top = Vec::with_capacity(CODES * 4);
        for value in 0..=u16::MAX {
            let [a, b] = value.to_be_bytes();
            back.extend([a, b, 255 - a, 255]);
            top.extend([b, a, 255 - b, 255]);
        }
        for opacity in [0.45, 0.5, 1., 0.001, 0.45] {
            plan.video[1].opacity = opacity;
            let source = [Some(back.as_slice()), Some(top.as_slice())];
            assert!(
                run(&plan, true, source)? == run(&plan, false, source)?,
                "opacité {opacity}"
            );
        }
        for (i, pixel) in back.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            pixel[3] = i as u8;
            top[i * 4 + 3] = (i >> 8) as u8;
        }
        let source = [Some(back.as_slice()), Some(top.as_slice())];
        assert!(run(&plan, true, source)? == run(&plan, false, source)?);
        plan.video[1].track = plan.video[0].track;
        plan.video[1].opacity = 0.5;
        assert!(run(&plan, true, source)? == run(&plan, false, source)?);
        Ok(())
    }

    #[test]
    fn pair_exact_with_titles_and_rejects_non_neutral_plans() -> Result<(), String> {
        let mut p = Project::multitrack();
        p.format.width = 384;
        p.format.height = 216;
        p.titles[0].size = 28.;
        p.titles[0].x = 192.;
        p.titles[0].curves.clear();
        p.titles[0].y = 108.;
        let mut plan = p.plan(52)?;
        let pixels = run(&plan, false, [None, None])?;
        assert!(pixels == run(&plan, true, [None, None])?);
        let mut dst = vec![0; pixels.len()];
        super::super::paint(&plan, &mut dst)?;
        assert!(pixels == dst);
        let fast =
            |plan: &FramePlan| matches!(LayerStack::new(plan).unwrap().buffer, Buffer::Pair(_));
        assert!(fast(&plan));
        let base = plan.video[0];
        let top = plan.video[1];
        plan.video[0].opacity = 0.9;
        assert!(!fast(&plan));
        plan.video[0] = base;
        plan.video[1].look.mask = MaskShape::Rectangle;
        assert!(!fast(&plan));
        plan.video[1] = top;
        plan.video[1].look.blend = BlendMode::Screen;
        assert!(!fast(&plan));
        plan.video[1] = top;
        plan.video[1].look.exposure = 0.01;
        assert!(!fast(&plan));
        plan.video[1] = top;
        for (amount, enabled, expected) in [(1., true, false), (1., false, true), (0., true, true)]
        {
            plan.video[1].look.effects = gm_core::EffectStack::new(&[gm_core::Effect {
                id: gm_core::EffectId(1),
                kind: gm_core::EffectKind::Exposure,
                amount,
                enabled,
            }])?;
            assert_eq!(fast(&plan), expected);
            if expected {
                assert!(pixels == run(&plan, true, [None, None])?);
            }
        }
        plan.video[1] = top;
        plan.video[1].look.fade_in = 90;
        plan.video[1].look.end = 100;
        assert!(!fast(&plan));
        Ok(())
    }

    #[test]
    #[ignore = "mesure A/B 1080p en mode release, hors décodeurs, Qt et écran"]
    fn measure_normal_pair_1080p() -> Result<(), String> {
        use std::time::Instant;
        let p = Project::multitrack();
        let measure = |plan: &FramePlan, fast: bool| -> Result<_, String> {
            let now = Instant::now();
            let image = run(plan, fast, [None, None])?;
            Ok((now.elapsed().as_micros(), image))
        };
        for frame in 48..50 {
            let plan = p.plan(frame)?;
            assert!(run(&plan, true, [None, None])? == run(&plan, false, [None, None])?);
        }
        let mut samples = [Vec::new(), Vec::new()];
        for pass in 0..5 {
            let mut us = [Vec::new(), Vec::new()];
            for frame in 50 + pass * 5..55 + pass * 5 {
                let plan = p.plan(frame)?;
                let first = pass % 2 != 0;
                let (a, img) = measure(&plan, first)?;
                let (b, other) = measure(&plan, !first)?;
                assert!(img == other, "BGRA différent à l'image {frame}");
                us[usize::from(first)].push(a);
                us[usize::from(!first)].push(b);
            }
            eprintln!("passe {} · A {:?} µs · B {:?} µs", pass + 1, us[0], us[1]);
            for (total, values) in samples.iter_mut().zip(us) {
                total.extend(values);
            }
        }
        for (name, mut values) in ["A f32", "B table"].into_iter().zip(samples) {
            values.sort_unstable();
            eprintln!("{name} · médiane {} µs · p95 {} µs", values[12], values[23]);
        }
        Ok(())
    }
}
