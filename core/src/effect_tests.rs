use crate::EditEffects::*;
use crate::EffectKind::*;
use crate::*;

type Test = Result<(), String>;

fn stack(editor: &Controller) -> &[Effect] {
    editor.project().clips[0].look.effects.as_slice()
}

#[test]
fn effect_identity_survives_moves_undo_and_render_plans() -> Test {
    let mut c = Controller::new(Project::demo())?;
    let clip = c.project().clips[0].id;
    let action = |edit| Action::EditEffects(clip, edit);
    let first = EffectId(c.project().next_id);
    let request = Submit {
        session: c.session(),
        command_id: 1,
        base_revision: 0,
        action: action(Add(Exposure, 0.75)),
    };
    let preview = c.preview(&request.action)?;
    assert!(stack(&c).is_empty());
    let receipt = c.submit(request.clone())?;
    assert_eq!(receipt.ids, first.0..first.0 + 1);
    assert_eq!(receipt, c.submit(request)?);
    assert!(receipt.changed_ranges.iter().any(|r| r.contains(&50)));
    assert_eq!(preview.clips, c.project().clips);
    c.apply(action(Add(Contrast, 1.4)))?;
    c.apply(action(Duplicate(first)))?;
    let second = stack(&c)[1].id;
    let contrast = stack(&c)[2].id;
    assert_ne!(first, second);
    assert_eq!(stack(&c)[1].amount, 0.75);
    c.apply(Action::Group(vec![
        action(Enable(second, false)),
        action(Set(second, -0.5)),
        action(Move(second, 2)),
        action(Move(contrast, 0)),
    ]))?;
    let plan = c.project().plan(50)?;
    let effects = plan.look.effects;
    assert_eq!(effects, plan.video[0].look.effects);
    assert_eq!(effects.as_slice(), stack(&c));
    assert_eq!(stack(&c)[0].id, contrast);
    assert_eq!(stack(&c)[1].id, first);
    assert_eq!(stack(&c)[2].id, second);
    assert_eq!(stack(&c)[2].amount, -0.5);
    assert!(!stack(&c)[2].enabled);
    assert!(effects.is_active());
    c.undo()?;
    assert_eq!(stack(&c)[1].id, second);
    assert!(stack(&c)[1].enabled);
    c.redo()?;
    assert_eq!(stack(&c), effects.as_slice());
    let revision = c.project().revision;
    c.apply(action(Move(first, 1)))?;
    c.apply(action(Replace(effects)))?;
    assert_eq!(c.project().revision, revision);
    c.apply(action(Remove(first)))?;
    assert_eq!(stack(&c), [effects.as_slice()[0], effects.as_slice()[2]]);
    c.apply(action(Replace(EffectStack::default())))?;
    assert!(stack(&c).is_empty());
    c.undo()?;
    c.apply(action(Duplicate(second)))?;
    assert!(stack(&c)[2].id.0 > second.0);
    assert!(!c.can_redo());
    Ok(())
}

#[test]
fn copied_split_and_nested_effects_are_independent() -> Test {
    let mut c = Controller::new(Project::demo())?;
    let a = c.project().clips[0].id;
    let b = c.project().clips[1].id;
    c.apply(Action::EditEffects(a, Add(Temperature, 0.75)))?;
    let original = c.project().clips[0].look;
    let id = stack(&c)[0].id;
    c.apply(Action::Look(b, original))?;
    assert_ne!(c.project().clips[1].look.effects.as_slice()[0].id, id);
    c.apply(Action::Look(a, Look::default()))?;
    assert_eq!(stack(&c)[0].id, id);
    c.apply(Action::EditEffects(b, Replace(original.effects)))?;
    c.apply(Action::Split(a, 50))?;
    let other = c.project().clips[1].id;
    let right = c.project().clips[1].look.effects.as_slice()[0];
    assert_eq!(right.amount, 0.75);
    assert_ne!(right.id, id);
    assert!(c.apply(Action::EditEffects(other, Remove(id))).is_err());
    c.apply(Action::NestSequence)?;
    let first_instance = c.project().instances[0];
    c.apply(Action::DuplicateInstance(first_instance.id, 0))?;
    let copy = c.project().instances[1].id;
    c.apply(Action::MakeIndependent(copy))?;
    c.apply(Action::InSequence(
        first_instance.composition,
        Box::new(Action::EditEffects(a, Set(id, -0.5))),
    ))?;
    let p = c.project();
    let projected = p.plan(20)?;
    assert_eq!(projected.video.len(), 2);
    let [l, r] = [&projected.video[0], &projected.video[1]];
    let first_effect = l.look.effects.as_slice()[0];
    let copied_effect = r.look.effects.as_slice()[0];
    assert_ne!(first_effect.id, copied_effect.id);
    assert_ne!(first_effect.amount, copied_effect.amount);
    let mut broken = p.clone();
    broken.compositions[0].clips[1].look.effects = original.effects;
    assert!(broken.validate().is_err());
    Ok(())
}

#[test]
fn bounded_deserialization_refuses_invalid_or_duplicate_effects() -> Test {
    let mut effects = (1..=MAX_EFFECTS)
        .map(|n| Effect {
            id: EffectId(n as u64),
            kind: Vignette,
            amount: 0.3,
            enabled: false,
        })
        .collect::<Vec<_>>();
    let full = EffectStack::new(&effects)?;
    assert!(!full.is_active());
    let json = serde_json::to_string(&full).unwrap();
    assert_eq!(serde_json::from_str::<EffectStack>(&json).unwrap(), full);
    assert!(
        !serde_json::to_string(&Look::default())
            .unwrap()
            .contains("effects")
    );
    let invalid = |e: &[Effect]| {
        assert!(EffectStack::new(e).is_err());
        assert!(serde_json::from_slice::<EffectStack>(&serde_json::to_vec(e).unwrap()).is_err());
    };
    effects.push(Effect {
        id: EffectId(99),
        ..effects[0]
    });
    invalid(&effects);
    invalid(&[effects[0], effects[0]]);
    invalid(&[Effect {
        id: EffectId(0),
        ..effects[0]
    }]);
    for (kind, amount) in [
        (Exposure, 3.1),
        (Contrast, 2.1),
        (Saturation, -0.1),
        (Vignette, 1.1),
        (Temperature, -1.1),
        (Temperature, f64::NAN),
    ] {
        invalid(&[Effect {
            kind,
            amount,
            ..effects[0]
        }]);
    }
    let mut p = Project::demo();
    p.clips[0].look.effects = EffectStack::new(&[Effect {
        id: EffectId(p.next_id),
        ..effects[0]
    }])?;
    assert!(p.validate().is_err());
    Ok(())
}

#[test]
fn failed_edit_is_atomic_and_obeys_video_locks_and_capacity() -> Test {
    let mut c = Controller::new(Project::multitrack())?;
    let clip = c.project().clips[0].id;
    let action = |edit| Action::EditEffects(clip, edit);
    let add = action(Add(Saturation, 1.));
    c.apply(Action::Lock(0, true))?;
    assert!(c.apply(add.clone()).is_err());
    c.apply(Action::Lock(0, false))?;
    c.apply(Action::Lock(1, true))?;
    c.apply(add.clone())?;
    assert!(!c.project().clips[0].look.effects.is_active());
    let id = stack(&c)[0].id;
    let before = c.project().clone();
    for edit in [
        Action::OnTrack(TrackId(2), Box::new(add.clone())),
        action(Set(id, f64::INFINITY)),
        action(Enable(EffectId(u64::MAX), true)),
        action(Move(id, usize::MAX)),
        Action::Group(vec![add.clone(), action(Add(Exposure, -10.))]),
    ] {
        assert!(c.apply(edit).is_err());
        assert_eq!(c.project(), &before);
    }
    for _ in 1..MAX_EFFECTS {
        c.apply(action(Duplicate(id)))?;
    }
    assert!(c.apply(add).is_err());
    assert_eq!(stack(&c).len(), MAX_EFFECTS);
    Ok(())
}
