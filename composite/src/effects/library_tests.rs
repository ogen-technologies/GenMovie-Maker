//! Oracle commun aux chemins de rendu. La mire est fixe, seule la pile varie.
use super::{EffectKind, Look, MAX_EFFECTS, MaskShape, Pixel};
use crate::{LayerStack, compose, needs_stack};
use gm_core::{Action, ClipId, Controller, EditEffects, EffectId, FramePlan, Project};
use std::borrow::Cow;

const W: usize = 96;
const H: usize = 54;
const BLACK: Pixel = [0, 0, 0, 255];
const BACKGROUND: Pixel = [81, 113, 196, 255];

fn chart(hidden: Pixel) -> Vec<u8> {
    (0..W * H)
        .flat_map(|i| {
            let alpha = [0, 64, 128, 192, 255][i % 5];
            if alpha == 0 {
                hidden
            } else {
                [(i * 47) as u8, (i * 13) as u8, (i * 3) as u8, alpha]
            }
        })
        .collect()
}

fn scene(mut project: Project) -> Project {
    project.format.width = W as u32;
    project.format.height = H as u32;
    project.titles.clear();
    project
}

fn single(editor: &Controller, frame: u64) -> Result<FramePlan, String> {
    let mut plan = editor.project().plan(frame)?;
    assert!(!needs_stack(&plan));
    assert_eq!(plan.video.len(), 1);
    assert_eq!(plan.look, plan.video[0].look);
    assert_eq!(plan.source_frame, plan.video[0].source_frame);
    plan.synthetic = false;
    plan.video[0].synthetic = false;
    Ok(plan)
}

fn render(editor: &Controller, frame: u64, bytes: &[u8]) -> Result<Vec<u8>, String> {
    compose(&single(editor, frame)?, Cow::Borrowed(bytes))
}

// L’image source 37 tombe à 127 sur V1 de « Horizon » et à 72 sur V2 de
// « Superposition ». Le même indice doit piloter grain, poussière et lumière.
fn pair(look: Look, opacity: f64, bg: Pixel, fg: &[u8]) -> Result<Vec<u8>, String> {
    let mut plan = scene(Project::multitrack()).plan(72)?;
    assert!(needs_stack(&plan));
    assert_eq!(plan.video.len(), 2);
    for layer in &mut plan.video {
        layer.synthetic = false;
    }
    assert_eq!(plan.video[1].source_frame, 37);
    plan.video[1].look = look;
    plan.video[1].opacity = opacity;
    let mut stack = LayerStack::new(&plan)?;
    stack.push(Some(Cow::Owned(bg.repeat(W * H))))?;
    stack.push(Some(Cow::Borrowed(fg)))?;
    stack.finish()
}

fn add(
    editor: &mut Controller,
    clip: ClipId,
    kind: EffectKind,
    value: f64,
) -> Result<EffectId, String> {
    let receipt =
        editor.apply_with_receipt(Action::EditEffects(clip, EditEffects::Add(kind, value)))?;
    Ok(EffectId(receipt.ids.start))
}

#[test]
fn each_catalog_default_changes_its_image_and_both_bypasses_restore_it() -> Result<(), String> {
    let source = chart([255, 0, 0, 0]);
    let mut editor = Controller::new(scene(Project::demo()))?;
    let clip = editor.project().clips[1].id;
    let plain = render(&editor, 127, &source)?;
    for (kind, initial) in EffectKind::CATALOG {
        let id = add(&mut editor, clip, kind, initial)?;
        let plan = single(&editor, 127)?;
        assert_eq!(plan.source_frame, 37);
        let monitor = compose(&plan, Cow::Borrowed(&source))?;
        let export = compose(&plan, Cow::Owned(source.clone()))?;
        assert!(
            monitor != plain,
            "Effet sans réponse sur la mire · {kind:?}"
        );
        assert!(monitor == export, "Moniteur et export · {kind:?}");
        assert!(
            monitor == pair(plan.look, 1., BLACK, &source)?,
            "V1 et V2 · {kind:?}"
        );
        assert_eq!(&monitor[..4], &BLACK, "Pixel transparent · {kind:?}");

        for edit in [
            EditEffects::Enable(id, false),
            EditEffects::Set(id, kind.neutral()),
        ] {
            editor.apply(Action::EditEffects(clip, edit))?;
            let bypass = single(&editor, 127)?;
            assert!(!bypass.look.effects.is_active());
            assert!(
                compose(&bypass, Cow::Borrowed(&source))? == plain,
                "{kind:?}"
            );
            assert!(pair(bypass.look, 1., BLACK, &source)? == plain, "{kind:?}");
            editor.undo()?;
            assert!(render(&editor, 127, &source)? == monitor, "{kind:?}");
        }
        editor.apply(Action::EditEffects(clip, EditEffects::Remove(id)))?;
    }
    Ok(())
}

#[test]
fn transparent_rgb_cannot_leak_through_resampling_blur_or_mask() -> Result<(), String> {
    let source = chart([255, 0, 0, 0]);
    let alternate = chart([0, 255, 255, 0]);
    let background = BACKGROUND.repeat(W * H);
    let mut editor = Controller::new(scene(Project::demo()))?;
    let clip = editor.project().clips[1].id;
    editor.apply(Action::Look(
        clip,
        Look {
            pan_x: 0.5,
            blur: 1,
            mask: MaskShape::Ellipse,
            feather: 0.3,
            ..Look::default()
        },
    ))?;
    for (kind, initial) in EffectKind::CATALOG {
        let id = add(&mut editor, clip, kind, initial)?;
        let look = single(&editor, 127)?.look;
        let image = pair(look, 0.65, BACKGROUND, &source)?;
        assert!(image != background, "Calque invisible · {kind:?}");
        assert_eq!(&image[..4], &BACKGROUND, "Coin hors masque · {kind:?}");
        assert!(
            image == pair(look, 0.65, BACKGROUND, &alternate)?,
            "{kind:?}"
        );
        editor.apply(Action::EditEffects(clip, EditEffects::Remove(id)))?;
    }
    Ok(())
}

#[test]
fn grade_and_light_follow_user_order_even_in_the_last_slot() -> Result<(), String> {
    use EffectKind::*;
    let mut editor = Controller::new(scene(Project::demo()))?;
    let clip = editor.project().clips[0].id;
    let source = chart([0; 4]);
    for kind in [Vibrance, Shadows, Grain, BlackPoint, Hue, Dust] {
        add(&mut editor, clip, kind, 0.3)?;
    }
    let silver = add(&mut editor, clip, Silver, 1.)?;
    add(&mut editor, clip, LightLeak, 0.75)?;
    let tinted = render(&editor, 37, &source)?;
    let gray = |bytes: &[u8]| {
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| p[0] == p[1] && p[1] == p[2])
    };
    assert!(!gray(&tinted));
    editor.apply(Action::EditEffects(
        clip,
        EditEffects::Move(silver, MAX_EFFECTS - 1),
    ))?;
    let mono = render(&editor, 37, &source)?;
    assert!(gray(&mono));
    assert!(mono.as_chunks::<4>().0.iter().any(|p| p[0] > 0));
    editor.undo()?;
    assert!(render(&editor, 37, &source)? == tinted);
    editor.redo()?;
    assert!(render(&editor, 37, &source)? == mono);
    Ok(())
}

#[test]
fn temporal_finishes_follow_source_through_split_seek_and_slip() -> Result<(), String> {
    use EffectKind::*;
    let source = [71, 117, 153, 255].repeat(W * H);
    let frames = [112, 136, 137, 138, 183];
    for kind in [Grain, Dust, LightLeak, Flare] {
        let mut editor = Controller::new(scene(Project::demo()))?;
        let clip = editor.project().clips[1].id;
        add(&mut editor, clip, kind, 0.75)?;
        editor.apply(Action::Look(
            clip,
            Look {
                pan_x: 0.5,
                ..Look::default()
            },
        ))?;
        let before = frames
            .iter()
            .map(|&f| render(&editor, f, &source))
            .collect::<Result<Vec<_>, _>>()?;
        assert!(before[0] != before[4], "Texture immobile · {kind:?}");
        editor.apply(Action::Split(clip, 137))?;
        let right = editor.project().clips[2].id;
        for i in [4, 2, 0, 1, 3, 2] {
            let mut in_place = source.clone();
            crate::paint(&single(&editor, frames[i])?, &mut in_place)?;
            assert!(in_place == before[i], "{kind:?} · image {}", frames[i]);
        }
        // Le fragment droit commençait à 47. Après glissement, cette
        // même image source est affichée deux images plus tard.
        editor.apply(Action::Slip(right, 45))?;
        assert_eq!(single(&editor, 139)?.source_frame, 47);
        assert!(render(&editor, 139, &source)? == before[2], "{kind:?}");
    }
    Ok(())
}

/// Même trame opaque à chaque rendu, hors décodage, encodage et présentation.
/// L'ordre alterne par paire. Les deux chemins incluent la copie de l'entrée.
#[test]
#[ignore = "mesure des 35 entrées de la bibliothèque en 1080p"]
fn measure_library_1080p() -> Result<(), String> {
    use gm_core::MotionPreset;
    use std::{hint::black_box, time::Instant};
    let mut p = Project::demo();
    p.titles.clear();
    let clip = p.clips[0].id;
    let mut pixels = vec![0; 1920 * 1080 * 4];
    crate::paint(&p.plan(37)?, &mut pixels)?;
    let plain = Controller::new(p.clone())?;
    let reference = single(&plain, 37)?;
    let measure = |plan: &FramePlan| -> Result<(u128, Vec<u8>), String> {
        let start = Instant::now();
        let image = compose(plan, Cow::Borrowed(&pixels))?;
        let elapsed = start.elapsed().as_micros();
        Ok((elapsed, black_box(image)))
    };
    measure(&reference)?;
    let mut blank = [0; 5];
    for sample in &mut blank {
        *sample = measure(&reference)?.0;
    }
    eprintln!("GM_PLAIN {blank:?}");
    let run = |label: String, action: Action| -> Result<(), String> {
        let editor = Controller::new(plain.preview(&action)?)?;
        let mut plan = editor.project().plan(37)?;
        plan.synthetic = false;
        plan.video[0].synthetic = false;
        super::bands::serial(|| measure(&plan))?;
        measure(&plan)?;
        let mut baseline = [0; 5];
        let mut active = [0; 5];
        for i in 0..5 {
            let serial = || super::bands::serial(|| measure(&plan));
            let (a, b) = if i % 2 == 0 {
                (serial()?, measure(&plan)?)
            } else {
                let b = measure(&plan)?;
                (serial()?, b)
            };
            assert!(a.1 == b.1, "Divergence {label}, passage {i}");
            baseline[i] = a.0;
            active[i] = b.0;
        }
        eprintln!("GM_COST {label} {baseline:?} {active:?}");
        Ok(())
    };
    for (kind, amount) in EffectKind::CATALOG {
        run(
            format!("{kind:?}"),
            Action::EditEffects(clip, EditEffects::Add(kind, amount)),
        )?;
    }
    for preset in MotionPreset::ALL {
        let (movement, _) =
            p.sequence_view(p.sequence)
                .unwrap()
                .motion_preset(clip, preset, 0..100, 0, false)?;
        run(format!("{preset:?}"), movement)?;
    }
    Ok(())
}
