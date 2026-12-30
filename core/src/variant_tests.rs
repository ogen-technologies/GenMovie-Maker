use crate::Action::*;
use crate::*;

type Test = Result<(), String>;
const PORTRAIT: Action = SelectVariant(Some([1080, 1920]));
const LEFT: Framing = Framing {
    x: 0.0,
    y: 1.0,
    zoom: 1.0,
};
const RIGHT: Framing = Framing {
    x: 1.0,
    y: 0.0,
    zoom: 4.0,
};

#[test]
fn portrait_keeps_every_source_layer_and_audio_span() -> Test {
    for fps in [[25, 1], [30_000, 1001]] {
        let mut source = Project::multitrack();
        source.format.fps = fps;
        let mut c = Controller::new(source.clone())?;
        assert_eq!(source.schema, PROJECT_SCHEMA);
        assert_eq!(source.output_format(), source.format);
        let output = Format {
            width: 1080,
            height: 1920,
            ..source.format
        };
        let receipt = c.submit(Submit {
            session: c.session(),
            base_revision: source.revision,
            command_id: 1,
            action: Group(vec![PORTRAIT, SetFraming(75, RIGHT), SetFraming(25, LEFT)]),
        })?;
        assert_eq!(
            receipt.changed_ranges.as_slice(),
            std::slice::from_ref(&(0..200))
        );
        assert_eq!(c.project().output_format(), output);
        let v = c.project().variant().unwrap();
        assert_eq!(v.source, source.sequence);
        assert_eq!(v.at(0), LEFT);
        assert_eq!(v.at(25), LEFT);
        assert_eq!(v.at(75), RIGHT);
        assert_eq!(v.at(199), RIGHT);
        assert_eq!(
            v.at(50),
            Framing {
                x: 0.5,
                y: 0.5,
                zoom: 2.5
            }
        );
        assert!((v.at(35).x - 0.104).abs() < 1e-14);
        for frame in 0..200 {
            let mut plan = c.project().plan(frame)?;
            assert_eq!(plan.output_format(), output);
            assert_eq!(plan.output.take().unwrap().pose, v.at(frame));
            assert_eq!(plan.output_format(), source.format);
            plan.revision = source.revision;
            assert_eq!(plan, source.plan(frame)?);
        }
        let selected = v.clone();
        c.apply(SelectVariant(None))?;
        assert!(c.project().plan(50)?.output.is_none());
        c.apply(Text(ClipId(7), "Nouvel horizon".into()))?;
        c.apply(PORTRAIT)?;
        let json = serde_json::to_string(c.project()).unwrap();
        let reopened: Project = serde_json::from_str(&json).unwrap();
        reopened.validate()?;
        assert_eq!(&reopened, c.project());
        assert_eq!(reopened.variant(), Some(&selected));
        assert_eq!(reopened.plan(50)?.layers[0].text, "Nouvel horizon");
    }
    Ok(())
}

#[test]
fn selection_key_updates_and_deletion_are_reversible() -> Test {
    let mut c = Controller::new(Project::empty())?;
    assert!(c.apply(DeleteVariant).is_err());
    assert!(c.apply(SetFraming(0, LEFT)).is_err());
    c.apply(SelectVariant(Some([1920, 1080])))?;
    let first = c.project().active_variant.unwrap();
    assert_ne!(first, c.project().sequence);
    assert_eq!(c.project().variant().unwrap().at(0), Framing::default());
    c.apply(SetFraming(12, RIGHT))?;
    let key_id = c.project().variant().unwrap().keys[0].id;
    c.apply(SetFraming(12, LEFT))?;
    let updated = c.project().variant().unwrap().keys[0];
    assert_eq!((updated.id, updated.pose), (key_id, LEFT));
    c.apply(ClearFraming(12))?;
    assert!(c.project().variant().unwrap().keys.is_empty());
    assert!(c.apply(ClearFraming(12)).is_err());
    c.undo()?;
    assert_eq!(c.project().variant().unwrap().keys, [updated]);
    c.apply(PORTRAIT)?;
    let last = c.project().clone();
    c.apply(PORTRAIT)?;
    assert_eq!(c.project(), &last);
    c.undo()?;
    assert_eq!(c.project().active_variant, Some(first));
    assert_eq!(c.project().variants.len(), 1);
    c.redo()?;
    c.apply(DeleteVariant)?;
    assert!(c.project().variant().is_none());
    assert_eq!(c.project().variants.len(), 1);
    c.undo()?;
    assert_eq!(c.project().variants, last.variants);
    assert_eq!(c.project().active_variant, last.active_variant);
    c.redo()?;
    c.apply(PORTRAIT)?;
    assert!(c.project().active_variant.unwrap().0 >= last.next_id);
    Ok(())
}

#[test]
fn shorter_source_hides_keys_without_changing_the_visible_curve() -> Test {
    let mut c = Controller::new(Project::demo())?;
    c.apply(Group(vec![
        Remove(ClipId(7), false),
        PORTRAIT,
        SetFraming(50, LEFT),
        SetFraming(150, RIGHT),
    ]))?;
    let original = c.project().variant().unwrap().clone();
    c.apply(RippleTrim(ClipId(5), 100, 125))?;
    assert_eq!(c.project().output_format().frames, 125);
    assert_eq!(c.project().variant(), Some(&original));
    assert_eq!(
        c.project().plan(100)?.output.unwrap().pose,
        original.at(100)
    );
    assert!(c.apply(SetFraming(125, RIGHT)).is_err());
    assert!(c.apply(SetFraming(150, LEFT)).is_err());
    assert!(c.apply(ClearFraming(150)).is_err());
    assert!(c.project().plan(125).is_err());
    c.apply(Insert(AssetId(1), 125, 0, 75))?;
    assert_eq!(c.project().output_format().frames, 200);
    assert_eq!(c.project().plan(150)?.output.unwrap().pose, RIGHT);
    c.undo()?;
    c.undo()?;
    assert_eq!(c.project().variant(), Some(&original));
    assert_eq!(c.project().format.frames, 200);
    Ok(())
}

#[test]
fn invalid_output_is_refused_without_allocating_or_retargeting() -> Test {
    let mut c = Controller::new(Project::demo())?;
    c.apply(Nest(vec![ClipId(7)]))?;
    let initial = c.project().clone();
    let local = initial.compositions[0].id;
    for size in [
        [0, 2],
        [1, 2],
        [2, 101],
        [8194, 2],
        [8192, 2050],
        [u32::MAX; 2],
    ] {
        assert!(c.apply(SelectVariant(Some(size))).is_err());
    }
    for pose in [
        Framing {
            x: f64::NAN,
            ..LEFT
        },
        Framing { y: -0.01, ..LEFT },
        Framing { zoom: 0.9, ..LEFT },
        Framing { zoom: 4.01, ..LEFT },
    ] {
        assert!(c.apply(Group(vec![PORTRAIT, SetFraming(0, pose)])).is_err());
    }
    assert!(c.apply(InSequence(local, Box::new(PORTRAIT))).is_err());
    assert!(c.apply(OnTrack(TrackId(1), Box::new(PORTRAIT))).is_err());
    assert_eq!(c.project(), &initial);
    c.apply(Group(vec![
        PORTRAIT,
        SetFraming(0, LEFT),
        SetFraming(1, RIGHT),
        SelectVariant(Some([2, 2])),
    ]))?;
    let reject = |edit: fn(&mut Project)| {
        let mut broken = c.project().clone();
        edit(&mut broken);
        assert!(broken.validate().is_err());
    };
    reject(|p| p.active_variant = Some(p.sequence));
    reject(|p| p.variants[0].source = p.variants[1].id);
    reject(|p| p.variants[0].source = p.variants[0].id);
    reject(|p| p.variants[0].id = p.sequence);
    reject(|p| p.variants[0].id = p.compositions[0].id);
    reject(|p| p.variants[0].id = p.variants[1].id);
    reject(|p| {
        p.variants[1].width = 1080;
        p.variants[1].height = 1920;
    });
    reject(|p| p.variants[0].width = 1001);
    reject(|p| p.variants[0].keys[0].id = KeyId(8));
    reject(|p| p.variants[0].keys[0].frame = 1);
    reject(|p| p.variants[0].keys[1].frame = u64::MAX);
    reject(|p| p.variants[0].keys[1].pose.zoom = f64::INFINITY);
    Ok(())
}

#[test]
fn quotas_hold_at_deserialization_validation_and_edit_time() -> Test {
    let mut p = Project::empty();
    p.format.frames = 10_000;
    let mut c = Controller::new(p)?;
    for i in 1..=MAX_VARIANTS {
        c.apply(SelectVariant(Some([8192, 256 * i as u32])))?;
    }
    assert!(c.apply(PORTRAIT).is_err());
    c.apply(SelectVariant(Some([8192, 256])))?;
    let mut p = c.project().clone();
    let json = |p: &Project| serde_json::from_str::<Project>(&serde_json::to_string(p).unwrap());
    p.variants.push(p.variants[0].clone());
    assert!(json(&p).is_err());
    assert!(p.validate().is_err());
    p.variants.pop();
    for frame in 0..MAX_CROP_KEYS as u64 {
        let id = KeyId(p.allocate()?);
        p.variants[0].keys.push(CropKey {
            id,
            frame,
            pose: LEFT,
        });
    }
    let mut c = Controller::new(json(&p).unwrap())?;
    assert!(c.apply(SetFraming(MAX_CROP_KEYS as u64, RIGHT)).is_err());
    c.apply(SetFraming(0, RIGHT))?;
    assert_eq!(c.project().next_id, p.next_id);
    let last = CropKey {
        id: KeyId(p.allocate()?),
        frame: MAX_CROP_KEYS as u64,
        pose: RIGHT,
    };
    p.variants[0].keys.push(last);
    assert!(json(&p).is_err());
    assert!(p.validate().is_err());
    Ok(())
}
