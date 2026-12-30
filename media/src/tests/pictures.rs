use super::*;
use gm_core::{Action, Controller};

fn active_pid(r: &Renderer) -> u32 {
    let active = r.pictures.values().next().unwrap();
    active.stream.as_ref().unwrap().process.id()
}

#[test]
fn distant_cues_share_two_live_streams_and_one_byte_budget() -> Result<(), String> {
    let dir = Temp::new();
    let path = dir.0.join("allers-retours.mkv");
    fixture(&path, false);
    let p = single_video(&path, false)?;
    let mut r = Renderer::new();
    let mut pids = [0; 2];
    for offset in 0..18 {
        for (i, start) in [5, 85].into_iter().enumerate() {
            let plan = p.plan(start + offset)?;
            let actual = r.video(&p, &plan)?;
            if offset == 0 || offset == 17 {
                assert!(actual == Renderer::new().video(&p, &plan)?);
            }
            if offset == 0 {
                pids[i] = active_pid(&r);
            }
            assert_eq!(active_pid(&r), pids[i]);
            assert!(r.video_processes().count() <= 2);
            let windows = r.pictures.values().chain(r.spare.iter());
            let bytes: usize = windows
                .flat_map(|reader| &reader.window)
                .map(|(_, pixels)| pixels.capacity())
                .sum();
            assert!(bytes <= WINDOW_BYTES);
            assert!(bytes <= 24 * pixel_bytes(&plan.format)?);
        }
    }
    assert_ne!(pids[0], pids[1]);
    let third = p.plan(55)?;
    assert!(r.video(&p, &third)? == Renderer::new().video(&p, &third)?);
    assert!(!pids.contains(&active_pid(&r)));
    assert_eq!(r.video_processes().count(), 2);

    let mut resized = p.clone();
    resized.format.width = 120;
    let target = resized.plan(56)?;
    assert!(r.video(&resized, &target)? == Renderer::new().video(&resized, &target)?);
    assert_eq!(r.video_processes().count(), 1);
    Ok(())
}

#[test]
fn adjacent_split_reuses_stream_and_recovers_after_decoder_failure() -> Result<(), String> {
    let dir = Temp::new();
    let path = dir.0.join("coupe.mkv");
    fixture(&path, false);
    let original = single_video(&path, false)?;
    let id = original.clips[0].id;
    let mut editor = Controller::new(original.clone())?;
    editor.apply(Action::Split(id, 50))?;
    let p = editor.project();
    let mut r = Renderer::new();
    r.video(p, &p.plan(49)?)?;
    let before = active_pid(&r);
    assert!(r.video(p, &p.plan(50)?)? == Renderer::new().video(&original, &original.plan(50)?)?);
    assert_eq!(before, active_pid(&r));

    let cancel = AtomicBool::new(true);
    assert!(r.render_cancelable(p, &p.plan(51)?, &cancel).is_err());
    assert_eq!(before, active_pid(&r));
    let reader = r.pictures.values_mut().next().unwrap();
    reader.stream.as_mut().unwrap().process.abort();
    assert!(r.video(p, &p.plan(51)?).is_err());
    let expected = Renderer::new().video(&original, &original.plan(51)?)?;
    assert!(r.video(p, &p.plan(51)?)? == expected);
    assert_ne!(before, active_pid(&r));
    Ok(())
}

#[test]
fn unblended_pair_matches_cpu_stack_and_refuses_incompatible_plans() -> Result<(), String> {
    let dir = Temp::new();
    let mut p = reduced(Project::multitrack());
    let mut r = Renderer::new();
    assert!(r.decode_pair(&p, &p.plan(50)?, &RUNNING)?.is_none());
    attach_media(&mut p, &dir)?;
    let mut reference = Renderer::new();
    for frame in [50, 51, 52, 48] {
        let plan = p.plan(frame)?;
        let pair = r
            .decode_pair(&p, &plan, &RUNNING)?
            .ok_or("Deux couches attendues")?;
        let mut stack = gm_composite::LayerStack::new(&plan)?;
        for pixels in pair {
            assert_eq!(pixels.len(), pixel_bytes(&plan.format)?);
            stack.push(Some(Cow::Owned(pixels)))?;
        }
        assert!(stack.finish()? == reference.render(&p, &plan)?);
        assert!(r.pictures.values().all(|reader| reader.window.is_empty()));
    }
    let mut plan = p.plan(50)?;
    assert!(r.decode_pair(&p, &plan, &AtomicBool::new(true)).is_err());
    let effect = gm_core::Effect {
        id: gm_core::EffectId(99),
        kind: gm_core::EffectKind::Exposure,
        amount: 0.5,
        enabled: true,
    };
    plan.video[1].look.effects = gm_core::EffectStack::new(&[effect])?;
    assert!(r.decode_pair(&p, &plan, &RUNNING)?.is_none());
    plan.video[1].look.effects = gm_core::EffectStack::new(&[gm_core::Effect {
        enabled: false,
        ..effect
    }])?;
    assert!(r.decode_pair(&p, &plan, &RUNNING)?.is_some());
    plan.video[1].look.blur = 2;
    assert!(r.decode_pair(&p, &plan, &RUNNING)?.is_none());
    assert!(r.decode_pair(&p, &p.plan(99)?, &RUNNING)?.is_none());
    assert!(r.decode_pair(&p, &p.plan(0)?, &RUNNING)?.is_none());
    Ok(())
}

#[test]
fn simultaneous_multitrack_split_keeps_both_decoders() -> Result<(), String> {
    let dir = Temp::new();
    let mut original = reduced(Project::multitrack());
    original.clips[0].transition = 0;
    attach_media(&mut original, &dir)?;
    let mut editor = Controller::new(original.clone())?;
    editor.apply(Action::Group(vec![
        Action::Split(original.clips[0].id, 50),
        Action::Split(original.clips[2].id, 50),
    ]))?;
    let split = editor.project();
    let mut reference = Renderer::new();
    for sequential in [false, true] {
        let mut r = Renderer {
            sequential,
            ..Renderer::new()
        };
        let mut previous = Vec::new();
        for frame in [49, 50, 51] {
            let plan = split.plan(frame)?;
            let expected = reference.render(&original, &original.plan(frame)?)?;
            assert!(r.render(split, &plan)? == expected);
            let current: Vec<_> = plan
                .video
                .iter()
                .map(|layer| {
                    r.pictures[&layer.clip]
                        .stream
                        .as_ref()
                        .unwrap()
                        .process
                        .id()
                })
                .collect();
            assert_eq!(current.len(), 2);
            assert_ne!(current[0], current[1]);
            if !previous.is_empty() {
                assert_eq!(current, previous);
            }
            previous = current;
        }
    }
    Ok(())
}
