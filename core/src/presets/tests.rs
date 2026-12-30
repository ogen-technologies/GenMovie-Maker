use super::*;
use crate::{Controller, Project};

type Test = Result<(), String>;

#[test]
fn all_presets_produce_editable_visible_curves_and_one_history_step() -> Test {
    for preset in MotionPreset::ALL {
        let json = serde_json::to_string(&preset).unwrap();
        assert_eq!(serde_json::from_str::<MotionPreset>(&json).unwrap(), preset);
        for graphic in [None, Some(GraphicKind::Text), Some(GraphicKind::Rectangle)] {
            let mut before = Project::demo();
            let id = if let Some(kind) = graphic {
                let t = &mut before.titles[0];
                t.graphic.kind = kind;
                t.start = 100;
                t.curves.clear();
                t.id
            } else {
                before.clips[1].id
            };
            let mut c = Controller::new(before.clone())?;
            let (action, main) =
                before
                    .root_view()
                    .motion_preset(id, preset, 100..200, 30, false)?;
            let properties = preset.properties(graphic.is_some());
            assert_eq!(main, properties[0]);
            c.apply(action)?;
            let after = c.project().clone();
            assert_eq!(after.revision, before.revision + 1);
            let start = if preset == MotionPreset::SlideOut {
                70
            } else {
                0
            };
            let curves = if graphic.is_some() {
                &after.titles[0].curves
            } else {
                &after.clips[1].curves
            };
            assert_eq!(curves.len(), properties.len());
            for kind in properties {
                let keys = &curves[kind];
                assert_eq!(keys.len() as u64, preset.min_frames());
                assert_eq!(keys[0].at, start);
                assert_eq!(keys.last().unwrap().at, start + 29);
                assert!(keys.windows(2).all(|pair| pair[0].at < pair[1].at));
            }
            let mut changed = false;
            for frame in 100..200 {
                let a = before.plan(frame)?;
                let b = after.plan(frame)?;
                assert_eq!(a.source_frame, b.source_frame);
                assert_eq!((a.audio_start, a.audio_end), (b.audio_start, b.audio_end));
                if graphic.is_some() {
                    changed |= a.layers != b.layers;
                    assert_eq!(a.video, b.video);
                } else {
                    changed |= a.video != b.video;
                    assert_eq!(a.layers, b.layers);
                    // Aucun bord découvert pour le plan avec réglages d’origine.
                    let look = b.video[0].look;
                    let margin = (look.zoom - 1.) * 0.5;
                    assert!(look.pan_x.abs() <= 1920. * margin + 1e-8);
                    assert!(look.pan_y.abs() <= 1080. * margin + 1e-8);
                }
            }
            assert!(changed, "{preset:?} sans effet sur {graphic:?}");
            c.undo()?;
            assert_eq!(c.project().clips, before.clips);
            assert_eq!(c.project().titles, before.titles);
            c.redo()?;
            assert_eq!(c.project().clips, after.clips);
            assert_eq!(c.project().titles, after.titles);
        }
    }
    Ok(())
}

#[test]
fn every_short_motion_keeps_distinct_keys_or_fails_before_application() -> Test {
    let p = Project::demo();
    let view = p.root_view();
    let id = p.clips[1].id;
    for preset in MotionPreset::ALL {
        let n = preset.min_frames();
        assert!(
            view.motion_preset(id, preset, 110..135, n - 1, false)
                .is_err()
        );
        for frames in [0, n, u64::MAX] {
            let (action, kind) = view.motion_preset(id, preset, 110..110 + n, frames, false)?;
            let after = Controller::new(p.clone())?.preview(&action)?;
            let keys = &after.clips[1].curves[&kind];
            assert!(keys.iter().map(|k| k.at).eq(10..10 + n as i64));
        }
    }
    Ok(())
}

#[test]
fn replacement_preserves_rest_and_other_curves_and_protects_hidden_keys() -> Test {
    use MotionPreset::*;
    use PropertyKind::*;
    let p = Project::motion();
    let title = &p.titles[0];
    let motion = |window, replace| {
        p.root_view()
            .motion_preset(title.id, Rise, window, 20, replace)
    };
    assert!(motion(0..200, false).is_err());
    assert!(motion(26..200, true).is_err());
    assert!(motion(0..75, true).is_err());
    let c = Controller::new(p.clone())?;
    let after = c.preview(&motion(0..200, true)?.0)?;
    let changed = &after.titles[0];
    assert_eq!(title.y, changed.y);
    assert_eq!(title.opacity, changed.opacity);
    assert_eq!(changed.curves[&Y].last().unwrap().value, title.y);
    assert_eq!(
        changed.curves[&Opacity].last().unwrap().value,
        title.opacity
    );
    assert_eq!(changed.curves[&X], title.curves[&X]);
    assert_eq!(changed.curves[&Size], title.curves[&Size]);
    assert_eq!(after.clips, p.clips);
    Ok(())
}

#[test]
fn nested_motion_uses_the_occurrence_window_and_the_local_clip_origin() -> Test {
    let mut c = Controller::new(Project::demo())?;
    c.apply(Action::NestSequence)?;
    let instance = c.project().instances[0];
    c.apply(Action::Trim(instance.id, 0, 170))?;
    let view = c.project().sequence_view(instance.composition).unwrap();
    let (action, kind) = view.motion_preset(
        view.clips[1].id,
        MotionPreset::SlideOut,
        100..170,
        15,
        false,
    )?;
    c.apply(Action::InSequence(instance.composition, Box::new(action)))?;
    let after = c.project().sequence_view(instance.composition).unwrap();
    let keys = &after.clips[1].curves[&kind];
    assert_eq!((keys[0].at, keys[1].at), (55, 69));
    assert_eq!(c.project().plan(155)?.video[0].opacity, 1.);
    assert_eq!(c.project().plan(169)?.video[0].opacity, 0.);
    assert!(c.project().clips.is_empty());
    Ok(())
}

#[test]
fn invalid_targets_parameters_and_lock_conflicts_leave_the_document_intact() -> Test {
    use MotionPreset::*;
    let mut p = Project::demo();
    p.clips[0].look.zoom = 4.;
    p.titles[0].graphic.kind = GraphicKind::Null;
    let view = p.root_view();
    assert!(
        view.motion_preset(ClipId(999), Drift, 0..10, 0, false)
            .is_err()
    );
    assert!(
        view.motion_preset(ClipId(3), PushIn, 0..100, 0, false)
            .is_err()
    );
    assert!(
        view.motion_preset(ClipId(7), Pulse, 0..200, 0, false)
            .is_err()
    );
    for window in [0..200, 100..100, 100..201, 111..u64::MAX] {
        assert!(
            view.motion_preset(ClipId(5), Drift, window, 0, false)
                .is_err()
        );
    }
    for (lock, id, range) in [(0, ClipId(5), 100..200), (2, ClipId(7), 0..200)] {
        let mut c = Controller::new(p.clone())?;
        let (action, _) = view.motion_preset(id, Drift, range, 0, false)?;
        c.apply(Action::Lock(lock, true))?;
        let before = c.project().clone();
        assert!(c.apply(action).is_err());
        assert_eq!(c.project(), &before);
    }
    Ok(())
}
