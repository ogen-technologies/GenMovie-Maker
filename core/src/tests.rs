use crate::*;
use std::path::{Path, PathBuf};

type Test = Result<(), String>;

#[test]
fn navigation_skips_hidden_keys_but_interpolation_uses_them() {
    let keys = [-10_i64, 0, 8, 20, 32].map(|at| Key {
        id: KeyId((at + 11) as u64),
        at,
        value: at as f64 * 2.,
        mode: Mode::Linear,
    });
    let c = Curve {
        rest: 0.,
        keys: &keys,
    };
    assert_eq!(c.previous_key(8, 0..20), Some(&keys[1]));
    assert_eq!(c.next_key(0, 0..20), Some(&keys[2]));
    assert_eq!(c.previous_key(0, 0..20), None);
    assert_eq!(c.next_key(8, 0..20), None);
    assert_eq!(c.previous_key(i64::MAX, 1..20), Some(&keys[2]));
    assert_eq!(c.next_key(i64::MIN, 1..20), Some(&keys[2]));
    assert_eq!(c.previous_key(0, -10..20), Some(&keys[0]));
    assert_eq!(c.next_key(-11, -10..20), Some(&keys[0]));
    assert_eq!(c.next_key(-1, 0..0), None);
    assert_eq!(c.segment_at(-11), None);
    assert_eq!(c.segment_at(8), Some((&keys[2], &keys[3])));
    assert_eq!(c.segment_at(32), None);
    assert_eq!(c.value_at(19), 38.);
    assert_eq!(c.value_at(8), 16.);
}

#[test]
fn vector_speed_uses_both_components_and_resolves_coincident_handles() {
    let axis = |value, mode| {
        [
            Key {
                id: KeyId(1),
                at: 0,
                value: 0.,
                mode,
            },
            Key {
                id: KeyId(2),
                at: 25,
                value,
                mode: Mode::Hold,
            },
        ]
    };
    let bezier = |y1, x2, y2| Mode::Bezier { x1: 0., y1, x2, y2 };
    let x = axis(-3., Mode::Linear);
    let x = Curve { rest: 0., keys: &x };
    for (mode, slope) in [
        (Mode::Linear, Some(4.)),
        (bezier(0., 0.5, 0.25), Some(2.)),
        (bezier(0., 0., 0.), Some(4.)),
        (bezier(0.5, 0.5, 0.75), None),
        (bezier(0., 0., 0.25), None),
    ] {
        let y = axis(4., mode);
        let y = Curve { rest: 0., keys: &y };
        assert_eq!(y.velocity_at(0, [25, 1]), slope);
        assert_eq!(x.speed_at(&y, 0, [25, 1]), slope.map(|v| v.hypot(3.)));
        assert_eq!(x.speed_at(&y, 25, [25, 1]), Some(0.));
        assert_eq!(x.speed_at(&y, 0, [25, 0]), None);
    }
    let flat = axis(0., bezier(0.5, 0.5, 0.75));
    let flat = Curve {
        rest: 0.,
        keys: &flat,
    };
    assert_eq!(flat.velocity_at(0, [25, 1]), Some(0.));
}

#[test]
fn horizon_frame_plan_and_half_open_cut() -> Test {
    let p = Project::demo();
    let before = p.clone();
    p.validate()?;
    for (n, s, src, sample, y) in [
        (0, 1, 0, 0, 810.0),
        (25, 1, 25, 48_000, 810.0),
        (50, 1, 50, 96_000, 567.0),
        (75, 1, 75, 144_000, 324.0),
        (99, 1, 99, 190_080, 324.0),
        (100, 2, 10, 19_200, 324.0),
        (199, 2, 109, 209_280, 324.0),
    ] {
        let v = p.plan(n)?;
        assert_eq!(
            (v.asset, v.source_frame, v.source_sample),
            (Some(AssetId(s)), src, sample)
        );
        assert_eq!((v.audio_start, v.audio_end), (n * 1920, (n + 1) * 1920));
        assert_eq!(v.layers[0].y, y);
        assert!(v.synthetic);
    }
    assert!(p.plan(200).is_err());
    assert_eq!(before, p);
    Ok(())
}

#[test]
fn case_input_ignores_expected_and_refuses_invalid_paths() -> Test {
    let json = r#"{
        "schema":1,"project":"Essai", "expected":{"at50":-4000},
        "format":{"width":1280,"height":720,"fps":[25,1],"audioHz":48000,"frames":60,"space":"Rec.709 SDR"},
        "sources":[{"id":"s","path":"été 1.mkv","frames":95}],
        "clips":[{"id":"v","source":"s","start":10,"end":60,"sourceIn":20,"linkedAudio":"a"}],
        "title":{"id":"t","text":"Studio","start":10,"end":60,"property":"y","units":"px",
            "keys":[{"at":45,"value":10,"mode":"smooth"},{"at":55,"value":120,"mode":"hold"}]}
    }"#;
    let base = Path::new("tests");
    let p = Project::from_case(json, base)?;
    assert_eq!(p.assets[0].path, Some(base.join("été 1.mkv")));
    assert_eq!(p.plan(50)?.layers[0].y, 65.0);
    assert_eq!(p.plan(9)?.asset, None);
    assert_eq!(p.plan(10)?.source_frame, 20);
    assert!(!p.plan(10)?.synthetic);
    for invalid in [
        json.replace("été 1", "../secret"),
        json.replace("sourceIn\":20", "sourceIn\":50"),
        json.replace("linkedAudio\":\"a", "linkedAudio\":\"v"),
        json.replace("Rec.709 SDR", "HDR"),
    ] {
        assert!(Project::from_case(&invalid, base).is_err());
    }
    Ok(())
}

#[test]
fn exact_time_negative_boundaries_and_variable_pts() -> Test {
    let f = Format {
        fps: [30000, 1001],
        ..Format::default()
    };
    assert_eq!(f.time_at(30000)?.parts(), (1001, 1));
    let mut total = 0;
    for n in 0..30000 {
        total += f.sample_at(n + 1)? - f.sample_at(n)?;
    }
    assert_eq!(total, 48_048_000);
    assert_eq!(Time::new(-1, 3)?.samples(25)?, -9);
    assert_eq!(
        Time::new(1, 2)?.checked_sub(Time::new(5, 6)?)?,
        Time::new(-1, 3)?
    );
    assert_eq!(Time::new(i64::MIN, 2)?.parts(), (i64::MIN / 2, 1));
    assert!(
        Time::new(i64::MAX, 1)?
            .checked_add(Time::new(1, 1)?)
            .is_err()
    );
    assert!(Time::new(1, 0).is_err());
    assert!(f.sample_at(u64::MAX).is_err());
    let pts = [-20, 0, 34, 34, 90];
    assert_eq!(frame_at(&pts, 130, -21), None);
    assert_eq!(frame_at(&pts, 130, 89), Some(3));
    assert_eq!(frame_at(&pts, 130, 90), Some(4));
    assert_eq!(frame_at(&pts, 130, 130), None);
    Ok(())
}

#[test]
fn fractional_linked_split_preserves_phase_for_every_sample_block() -> Test {
    let mut p = Project::demo();
    p.format.fps = [30_000, 1001];
    p.clips[0].end = 96;
    p.clips[1].start = 97;
    p.clips[1].source_in = 7;
    let old = p.clone();
    let id = p.clips[1].id;
    let mut editor = Controller::new(p)?;
    for cut in [98, 99, 102, 127, 189, 199] {
        let tail = editor.project().clips.last().unwrap().id;
        editor.apply(Action::Split(tail, cut))?;
        for n in 97..200 {
            let item = editor.project().plan(n)?;
            let previous = old.plan(n)?;
            assert_eq!(item.source_frame, previous.source_frame);
            assert_eq!(item.source_sample, previous.source_sample);
            if n > 97 {
                let left = editor.project().plan(n - 1)?;
                assert_eq!(
                    left.source_sample + (left.audio_end - left.audio_start),
                    item.source_sample
                );
            }
        }
    }
    assert_eq!(editor.project().clips[1].id, id);
    Ok(())
}

#[test]
fn locked_tracks_collisions_and_invalid_groups_are_atomic() -> Test {
    let mut c = Controller::new(Project::demo())?;
    let id = c.project().clips[0].id;
    c.apply(Action::Lock(1, true))?;
    let locked = c.project().clone();
    assert!(c.apply(Action::Split(id, 80)).is_err());
    assert_eq!(&locked, c.project());
    c.undo()?;
    let baseline = c.project().clone();
    for invalid in [
        Action::Group(vec![Action::Rename("Perdu".into()), Action::Split(id, 100)]),
        Action::Move(id, 10),
        Action::Move(id, u64::MAX),
        Action::Trim(id, 0, 121),
        Action::Lock(3, true),
        Action::Gain(id, f64::NAN),
        Action::SetFormat(u32::MAX, 1080),
        Action::SetKey(
            c.project().titles[0].id,
            50,
            0.0,
            Mode::Bezier {
                x1: 0.9,
                x2: 0.5,
                y1: 0.2,
                y2: 1.0,
            },
        ),
        (0..20).fold(Action::Remove(id, false), |a, _| Action::Group(vec![a])),
    ] {
        assert!(c.apply(invalid).is_err());
        assert_eq!(c.project(), &baseline);
    }
    c.redo()?;
    assert_eq!(c.project().locked, [false, true, false]);
    Ok(())
}

#[test]
fn split_and_undo_preserve_linked_frames_without_reusing_ids() -> Test {
    let p = Project::demo();
    let mut c = Controller::new(p.clone())?;
    c.apply(Action::Split(p.clips[0].linked_audio.unwrap(), 80))?;
    let saved = c.project().clone();
    assert_ne!(saved.clips[0].linked_audio, saved.clips[1].linked_audio);
    assert_eq!(saved.clips[1].source_in, 80);
    for n in 0..200 {
        let (a, b) = (p.plan(n)?, saved.plan(n)?);
        assert_eq!(
            (a.asset, a.source_frame, a.source_sample, a.layers),
            (b.asset, b.source_frame, b.source_sample, b.layers)
        );
    }
    c.undo()?;
    assert_eq!(c.project().clips, p.clips);
    assert_eq!(c.project().revision, 2);
    c.redo()?;
    assert_eq!(c.project().clips, saved.clips);
    c.undo()?;
    c.apply(Action::Split(p.clips[0].id, 60))?;
    assert!(c.project().clips[1].id.0 >= saved.next_id);
    assert!(!c.can_redo());
    Ok(())
}

#[test]
fn edits_and_redo_preserve_order_and_gaps() -> Test {
    let p = Project::demo();
    let (a, b) = (p.clips[0].id, p.clips[1].id);
    let mut c = Controller::new(p.clone())?;
    c.apply(Action::Move(a, 200))?;
    assert_eq!(c.project().clips[1].id, a);
    assert_eq!(c.project().plan(0)?.gain, 0.0);
    c.undo()?;
    assert_eq!(c.project().clips, p.clips);
    c.redo()?;
    c.undo()?;
    c.apply(Action::Group(vec![
        Action::Trim(a, 5, 92),
        Action::Gain(a, 0.5),
        Action::Slip(b, 5),
    ]))?;
    assert_eq!(c.project().plan(5)?.source_frame, 5);
    assert_eq!(c.project().plan(5)?.gain, 0.5);
    assert_eq!(c.project().plan(100)?.source_frame, 5);
    c.undo()?;
    c.apply(Action::RippleTrim(a, 10, 90))?;
    assert_eq!(c.project().plan(0)?.source_frame, 10);
    assert_eq!(c.project().plan(80)?.clip, Some(b));
    c.apply(Action::Remove(a, true))?;
    assert_eq!(c.project().plan(0)?.clip, Some(b));
    c.undo()?;
    c.undo()?;
    assert_eq!(c.project().clips, p.clips);
    c.apply(Action::Remove(a, false))?;
    assert_eq!(c.project().plan(99)?.asset, None);
    assert_eq!(c.project().plan(100)?.asset, Some(p.assets[1].id));
    Ok(())
}

#[test]
fn title_automation_split_trim_resize_and_undo() -> Test {
    let p = Project::demo();
    let id = p.titles[0].id;
    let mut c = Controller::new(p.clone())?;
    c.apply(Action::Trim(id, 40, 70))?;
    assert!(c.project().plan(39)?.layers.is_empty());
    assert_eq!(
        c.project().titles[0]
            .curve(PropertyKind::Y)
            .unwrap()
            .keys
            .len(),
        2
    );
    c.apply(Action::Trim(id, 0, 200))?;
    c.apply(Action::Split(id, 37))?;
    for n in 0..200 {
        assert_eq!(c.project().plan(n)?.layers[0].y, p.plan(n)?.layers[0].y);
    }
    c.undo()?;
    c.apply(Action::Move(id, 10))?;
    assert_eq!(
        c.project().titles[0].curve(PropertyKind::Y).unwrap().keys[0].at,
        25
    );
    c.apply(Action::SetFormat(960, 540))?;
    assert_eq!(c.project().plan(60)?.layers[0].y, 283.5);
    c.apply(Action::ClearKeys(id, 60))?;
    assert_eq!(c.project().titles[0].y, 283.5);
    assert!(
        c.project().titles[0]
            .curve(PropertyKind::Y)
            .unwrap()
            .keys
            .is_empty()
    );
    c.apply(Action::Remove(id, false))?;
    assert!(c.project().titles.is_empty());
    c.undo()?;
    assert_eq!(c.project().titles.len(), 1);
    Ok(())
}

#[test]
fn bezier_subdivision_does_not_change_the_curve() -> Test {
    for mode in [
        Mode::Hold,
        Mode::Linear,
        Mode::Smooth,
        Mode::Bezier {
            x1: 0.01,
            y1: -0.2,
            x2: 0.13,
            y2: 1.4,
        },
    ] {
        let p = Project::demo();
        let id = p.titles[0].id;
        let mut c = Controller::new(p)?;
        c.apply(Action::SetKey(id, 25, 810.0, mode))?;
        assert_eq!(
            c.project().titles[0]
                .curve(PropertyKind::Y)
                .unwrap()
                .keys
                .len(),
            2
        );
        let before = c.project().titles[0].clone();
        c.apply(Action::InsertKey(id, 46))?;
        for n in 0..200 {
            assert!(
                (before.value_at(n) - c.project().titles[0].value_at(n)).abs() < 1e-8,
                "{mode:?} à {n}"
            );
        }
        c.undo()?;
        assert_eq!(&c.project().titles[0], &before);
    }
    Ok(())
}

#[test]
fn idempotent_receipt_and_stale_session() -> Test {
    let mut c = Controller::new(Project::demo())?;
    let cmd = Submit {
        session: c.session(),
        base_revision: c.project().revision,
        command_id: 7,
        action: Action::Split(c.project().clips[0].id, 80),
    };
    let receipt = c.submit(cmd.clone())?;
    assert_eq!(receipt.changed_ranges.first(), Some(&(0..100)));
    assert_eq!(c.submit(cmd.clone())?, receipt);
    assert!(
        c.submit(Submit {
            action: Action::Rename("X".into()),
            ..cmd.clone()
        })
        .is_err()
    );
    assert!(
        c.submit(Submit {
            command_id: 8,
            ..cmd.clone()
        })
        .is_err()
    );
    let mut other = Controller::new(c.project().clone())?;
    assert!(other.submit(cmd).is_err());
    Ok(())
}

/// Chaque image hors des plages annoncées doit être rigoureusement identique
/// pour la projection, les couches vidéo, les voix et les titres.
fn verified_change(c: &mut Controller, action: Action) -> Result<Applied, String> {
    fn verify(p: &Project, q: &Project, receipt: &Applied) -> Test {
        assert_eq!(q.revision, receipt.revision);
        assert!(receipt.changed_ranges.iter().all(|r| !r.is_empty()));
        assert!(
            receipt
                .changed_ranges
                .windows(2)
                .all(|pair| pair[0].end < pair[1].start)
        );
        for frame in 0..p.format.frames.max(q.format.frames) {
            if !receipt.affects(frame) {
                let mut a = p.plan(frame)?;
                let b = q.plan(frame)?;
                a.revision = b.revision;
                assert_eq!(a, b, "Image {frame} hors des plages invalidées");
            }
        }
        Ok(())
    }
    let before = c.project().clone();
    let receipt = c.apply_with_receipt(action)?;
    let after = c.project().clone();
    verify(&before, &after, &receipt)?;
    let undo = c.undo_with_receipt()?;
    assert!(undo.ids.is_empty());
    assert_eq!(undo.changed_ranges, receipt.changed_ranges);
    verify(&after, c.project(), &undo)?;
    let redo = c.redo_with_receipt()?;
    assert!(redo.ids.is_empty());
    assert_eq!(redo.changed_ranges, receipt.changed_ranges);
    verify(&before, c.project(), &redo)?;
    Ok(receipt)
}

#[test]
fn local_receipts_cover_fades_offsets_muting_format_and_metadata() -> Test {
    let mut c = Controller::new(Project::multitrack())?;
    let label = Action::Rename("Séquence d’essai".into());
    assert!(
        verified_change(&mut c, label.clone())?
            .changed_ranges
            .is_empty()
    );
    let unchanged = c.apply_with_receipt(label)?;
    assert!(unchanged.changed_ranges.is_empty() && unchanged.ids.is_empty());
    assert_eq!(unchanged.revision, 3);
    let effect = Action::EditEffects(ClipId(5), EditEffects::Add(EffectKind::Exposure, 0.25));
    let graded = verified_change(&mut c, effect)?;
    assert!(!graded.affects(93) && graded.affects(94) && graded.affects(199));
    assert!(!graded.affects(200) && !graded.affects(u64::MAX));
    let mix = verified_change(&mut c, Action::AudioOffset(ClipId(10), 5_800))?;
    assert!(mix.affects(143) && !mix.affects(144));
    verified_change(&mut c, Action::Transition(ClipId(3), 0))?;
    let track = Track {
        hidden: true,
        muted: true,
        ..c.project().tracks[1]
    };
    verified_change(&mut c, Action::SetTrack(track))?;
    let resized = verified_change(&mut c, Action::SetFormat(1280, 720))?;
    assert!(resized.affects(0) && resized.affects(199));
    let portrait = verified_change(&mut c, Action::SelectVariant(Some([720, 1280])))?;
    assert!(portrait.affects(0) && portrait.affects(199));
    Ok(())
}

#[test]
fn receipts_follow_held_parents_shared_sequences_and_renumbered_readers() -> Test {
    let mut p = Project::demo();
    p.titles[0].end = 50;
    let parent = p.titles[0].id;
    let mut child = Title::new(ClipId(p.next_id), "Enfant".into(), 90, 130, p.format);
    child.graphic.parent = Some(parent);
    p.next_id += 1;
    p.titles.push(child);
    let mut c = Controller::new(p)?;
    let held = verified_change(&mut c, Action::Style(parent, 930., 40., 1.))?;
    assert_eq!(held.changed_ranges, vec![0..50, 90..130]);
    c.apply(Action::NestSequence)?;
    let first = c.project().instances[0];
    c.apply(Action::DuplicateInstance(first.id, 250))?;
    let local = Action::InSequence(first.composition, Box::new(Action::Gain(ClipId(3), 0.5)));
    let shared = verified_change(&mut c, local)?;
    assert_eq!(shared.changed_ranges, vec![0..200, 250..450]);
    let removed = verified_change(&mut c, Action::Remove(first.id, false))?;
    assert!(removed.affects(300));
    Ok(())
}

#[test]
fn media_relink_invalidates_every_visible_occurrence_of_its_definition() -> Test {
    let mut p = Project::demo();
    p.assets[0].path = Some(PathBuf::from("avant.mkv"));
    p.assets[0].fingerprint = Some("même média".into());
    let mut replacement = p.assets[0].clone();
    replacement.path = Some(PathBuf::from("après.mkv"));
    let mut c = Controller::new(p)?;
    c.apply(Action::NestSequence)?;
    let first = c.project().instances[0];
    c.apply(Action::DuplicateInstance(first.id, 250))?;
    let receipt = verified_change(&mut c, Action::Relink(replacement.id, replacement))?;
    assert_eq!(receipt.changed_ranges, vec![0..200, 250..450]);
    assert!(!receipt.affects(230));
    Ok(())
}

#[test]
fn import_insert_and_relink_compare_identity() -> Test {
    let mut c = Controller::new(Project::empty())?;
    let id = AssetId(c.project().next_id);
    let mut a = Asset {
        id: AssetId(0),
        name: "Clip".into(),
        path: Some(PathBuf::from("média.mp4")),
        frames: 50,
        has_audio: true,
        hdr: false,
        fingerprint: Some("empreinte".into()),
    };
    c.apply(Action::Group(vec![
        Action::Import(a.clone()),
        Action::Insert(id, 0, 5, 45),
    ]))?;
    assert_eq!(c.project().format.frames, 45);
    assert!(c.project().clips[0].linked_audio.is_some());
    a.path = Some("déplacé.mp4".into());
    c.apply(Action::Relink(id, a.clone()))?;
    assert_eq!(c.project().assets[0].path, a.path);
    a.fingerprint = Some("différent".into());
    assert!(c.apply(Action::Relink(id, a)).is_err());
    c.undo()?;
    c.undo()?;
    assert!(c.project().assets.is_empty());
    c.redo()?;
    assert_eq!(c.project().format.frames, 45);
    Ok(())
}

#[test]
fn validate_cycles_depth_and_overflows() {
    let (a, b, c) = (SequenceId(1), SequenceId(2), SequenceId(3));
    assert!(validate_dag(&[(a, b), (b, c), (a, c)], 3).is_ok());
    assert!(validate_dag(&[(a, b), (b, c), (a, c)], 2).is_err());
    assert!(validate_dag(&[(a, b), (b, a)], 10).is_err());
    let mut p = Project::demo();
    p.clips[0].source_in = u64::MAX;
    assert!(p.validate().is_err());
    assert!(p.plan(1).is_err());
}

#[test]
fn roll_linked_neighbors_only_and_refuse_invalid_handles() -> Test {
    let p = Project::demo();
    let a = p.clips[0].id;
    let mut c = Controller::new(p.clone())?;
    for at in [0, 89, 126, 200, u64::MAX] {
        assert!(c.apply(Action::Roll(a, at)).is_err());
        assert_eq!(c.project(), &p);
    }
    c.apply(Action::Roll(a, 90))?;
    assert_eq!(c.project().clips[1].source_in, 0);
    assert_eq!(c.project().plan(90)?.source_sample, 0);
    assert_eq!(c.project().plan(100)?.source_sample, 19_200);
    c.apply(Action::Roll(a, 125))?;
    assert_eq!(c.project().clips[1].start, 125);
    assert_eq!(c.project().clips[1].source_in, 35);
    assert_eq!(c.project().plan(124)?.source_frame, 124);
    assert_eq!(c.project().plan(125)?.source_frame, 35);
    assert_eq!(c.project().format.frames, 200);
    c.undo()?;
    c.undo()?;
    assert_eq!(c.project().clips, p.clips);
    c.apply(Action::Trim(a, 0, 95))?;
    assert!(c.apply(Action::Roll(a, 96)).is_err());
    Ok(())
}

#[test]
fn slide_maintains_middle_clip_duration_source_and_neighbor_phase() -> Test {
    let mut p = Project::demo();
    p.format.fps = [30_000, 1001];
    let mut c = Controller::new(p.clone())?;
    c.apply(Action::Split(p.clips[0].id, 50))?;
    let before = c.project().clone();
    let middle = &before.clips[1];
    for start in [0, 39, 126, u64::MAX] {
        assert!(c.apply(Action::Slide(middle.id, start)).is_err());
        assert_eq!(c.project(), &before);
    }
    c.apply(Action::Slide(middle.linked_audio.unwrap(), 60))?;
    let clips = &c.project().clips;
    assert_eq!(clips[0].end, 60);
    assert_eq!(
        (clips[1].start, clips[1].end, clips[1].source_in),
        (60, 110, 50)
    );
    assert_eq!((clips[2].start, clips[2].source_in), (110, 20));
    assert_eq!(
        c.project().plan(110)?.source_sample,
        before.plan(110)?.source_sample
    );
    c.undo()?;
    assert_eq!(c.project().clips, before.clips);
    assert!(c.apply(Action::Slide(before.clips[0].id, 1)).is_err());
    assert!(c.apply(Action::Slide(before.clips[2].id, 101)).is_err());
    // Même avec un centre silencieux les voisins liés restent protégés.
    let mut test = before;
    test.clips[1].linked_audio = None;
    test.locked[1] = true;
    let mut c = Controller::new(test.clone())?;
    assert!(c.apply(Action::Slide(test.clips[1].id, 60)).is_err());
    assert!(c.apply(Action::Roll(test.clips[1].id, 110)).is_err());
    assert_eq!(c.project(), &test);
    Ok(())
}

#[test]
fn look_is_validated_once_and_keeps_source_phase_when_split() -> Test {
    let p = Project::demo();
    let id = p.clips[1].id;
    let look = Look {
        zoom: 1.8,
        start: 10,
        end: 110,
        fade_in: 25,
        fade_out: 15,
        ..Look::default()
    };
    let mut c = Controller::new(p)?;
    c.apply(Action::Look(id, look))?;
    c.apply(Action::Split(id, 114))?;
    for n in 100..200 {
        let v = c.project().plan(n)?;
        assert_eq!(v.look, look);
        assert_eq!(
            v.look.amplitude(v.source_frame),
            look.amplitude(10 + n - 100)
        );
    }
    assert!(
        c.apply(Action::Look(
            id,
            Look {
                zoom: f64::NAN,
                ..look
            }
        ))
        .is_err()
    );
    c.apply(Action::Lock(0, true))?;
    assert!(c.apply(Action::Look(id, Look::default())).is_err());
    Ok(())
}

#[test]
fn nested_titles_retain_rendering_local_time_and_hidden_keys() -> Test {
    let p = Project::demo();
    let title = p.titles[0].id;
    let mut c = Controller::new(p)?;
    c.apply(Action::Trim(title, 50, 110))?;
    let before = c.project().clone();
    c.apply(Action::Nest(vec![title]))?;
    let item = c.project().instances[0];
    assert_eq!((item.start, item.end, item.source_in), (50, 110, 25));
    assert_eq!(item.local_frame(50), Some(25));
    assert_eq!(item.local_frame(49), None);
    assert_eq!(item.local_frame(110), None);
    assert_eq!(item.parent_frame(24), None);
    assert_eq!(item.parent_frame(25), Some(50));
    assert_eq!(item.parent_frame(85), None);
    assert_eq!(
        c.project().compositions[0].titles[0]
            .curve(PropertyKind::Y)
            .unwrap()
            .keys[0]
            .at,
        -25
    );
    for n in 0..200 {
        assert_eq!(c.project().plan(n)?.layers, before.plan(n)?.layers);
    }
    c.apply(Action::Move(item.id, 100))?;
    assert_eq!(c.project().plan(100)?.layers, before.plan(50)?.layers);
    c.apply(Action::Trim(item.id, 105, 155))?;
    assert_eq!(c.project().plan(105)?.layers, before.plan(55)?.layers);
    c.apply(Action::Split(item.id, 125))?;
    for n in 105..155 {
        assert_eq!(c.project().plan(n)?.layers, before.plan(n - 50)?.layers);
    }
    c.apply(Action::Remove(item.id, false))?;
    assert!(c.project().plan(105)?.layers.is_empty());
    assert_eq!(c.project().instance_count(item.composition), 1);
    for _ in 0..5 {
        c.undo()?;
    }
    assert_eq!(c.project().titles, before.titles);
    assert!(c.project().instances.is_empty() && c.project().compositions.is_empty());
    c.redo()?;
    assert_eq!(c.project().instances[0], item);
    Ok(())
}

#[test]
fn shared_edits_invalidate_each_parent_and_copy_remaps_the_subtree() -> Test {
    let p = Project::demo();
    let title = p.titles[0].id;
    let mut c = Controller::new(p)?;
    c.apply(Action::Nest(vec![title]))?;
    let child = c.project().instances[0];
    c.apply(Action::Nest(vec![child.id]))?;
    let parent = c.project().instances[0];
    c.apply(Action::DuplicateInstance(parent.id, 250))?;
    let second = c.project().instances[1];
    assert_eq!(c.project().instance_count(parent.composition), 2);
    assert_eq!(c.project().instance_count(child.composition), 2);
    let response = c.submit(Submit {
        command_id: 42,
        session: c.session(),
        base_revision: c.project().revision,
        action: Action::InSequence(
            child.composition,
            Box::new(Action::Text(title, "LIÉ".into())),
        ),
    })?;
    assert_eq!(response.changed_ranges, vec![0..200, 250..450]);
    assert_eq!(c.project().plan(50)?.layers, c.project().plan(300)?.layers);
    assert_eq!(c.project().plan(50)?.layers[0].text, "LIÉ");
    c.apply(Action::MakeIndependent(second.id))?;
    let independent = c.project().instances[1];
    assert_eq!(independent.id, second.id);
    assert_ne!(independent.composition, parent.composition);
    let copied_parent = c.project().composition(independent.composition).unwrap();
    let copied_child = copied_parent.instances[0];
    assert_ne!(copied_child.composition, child.composition);
    assert_ne!(copied_child.id, child.id);
    let copy = &c
        .project()
        .composition(copied_child.composition)
        .unwrap()
        .titles[0];
    assert_ne!(copy.id, title);
    assert_ne!(
        copy.curve(PropertyKind::Y).unwrap().keys[0].id,
        c.project().composition(child.composition).unwrap().titles[0]
            .curve(PropertyKind::Y)
            .unwrap()
            .keys[0]
            .id
    );
    assert_eq!(
        c.project().plan(50)?.layers[0].y,
        c.project().plan(300)?.layers[0].y
    );
    assert_eq!(c.project().instance_count(child.composition), 1);
    c.apply(Action::InSequence(
        child.composition,
        Box::new(Action::SetKey(title, 50, 640.0, Mode::Smooth)),
    ))?;
    assert_eq!(c.project().plan(50)?.layers[0].y, 640.0);
    assert_eq!(c.project().plan(300)?.layers[0].y, 567.0);
    c.undo()?;
    c.undo()?;
    assert_eq!(c.project().instance_count(child.composition), 2);
    assert_eq!(c.project().compositions.len(), 2);
    c.redo()?;
    assert_eq!(c.project().instances[1], independent);
    Ok(())
}

#[test]
fn nested_order_lock_and_local_scope_are_atomic() -> Test {
    let p = Project::demo();
    let id = p.titles[0].id;
    let clip = p.clips[0].id;
    let foreground = ClipId(p.next_id);
    let mut c = Controller::new(p)?;
    c.apply(Action::AddTitle("Devant".into(), 10, 150))?;
    let two = c.project().clone();
    assert!(c.apply(Action::Nest(vec![foreground])).is_err());
    assert_eq!(&two, c.project());
    c.apply(Action::Nest(vec![foreground, id]))?;
    assert_eq!(c.project().plan(55)?.layers, two.plan(55)?.layers);
    let nested = c.project().clone();
    let group = nested.instances[0];
    for cmd in [
        Action::Rename("Non".into()),
        Action::Move(clip, 40),
        Action::SetFormat(100, 50),
        Action::AddTitle("Dépassement".into(), 190, 250),
        Action::Lock(2, false),
    ] {
        assert!(
            c.apply(Action::InSequence(group.composition, Box::new(cmd)))
                .is_err()
        );
        assert_eq!(&nested, c.project());
    }
    c.apply(Action::InSequence(
        group.composition,
        Box::new(Action::Nest(vec![id])),
    ))?;
    assert_eq!(c.project().plan(55)?.layers, two.plan(55)?.layers);
    c.apply(Action::SetFormat(960, 540))?;
    assert_eq!(c.project().plan(50)?.layers[0].y, 283.5);
    c.apply(Action::Lock(2, true))?;
    assert!(c.apply(Action::Remove(group.id, false)).is_err());
    assert!(c.apply(Action::DuplicateInstance(group.id, 210)).is_err());
    assert!(
        c.apply(Action::InSequence(
            group.composition,
            Box::new(Action::Text(foreground, "X".into()))
        ))
        .is_err()
    );
    Ok(())
}

#[test]
fn invalid_nested_graphs_and_exponential_fanout_are_rejected() -> Test {
    let mut c = Controller::new(Project::demo())?;
    c.apply(Action::Nest(vec![c.project().titles[0].id]))?;
    let p = c.project().clone();
    let mut bad = p.clone();
    bad.instances[0].composition = SequenceId(u64::MAX);
    assert!(bad.validate().is_err());
    let mut bad = p.clone();
    let cycle = Instance {
        id: ClipId(bad.allocate()?),
        ..bad.instances[0]
    };
    bad.compositions[0].instances.push(cycle);
    assert!(bad.validate().unwrap_err().contains("Cycle"));
    assert!(bad.plan(0).is_err());
    let mut bad = p.clone();
    bad.instances[0].source_in = 1;
    assert!(bad.validate().is_err());
    let mut bad = p.clone();
    bad.compositions[0].titles[0].id = bad.instances[0].id;
    assert!(bad.validate().is_err());
    for depth in 1..=10 {
        let id = c.project().instances[0].id;
        let before = c.project().clone();
        let duplicates = (0..3).map(|_| Action::DuplicateInstance(id, 0)).collect();
        if c.apply(Action::Group(duplicates)).is_err() {
            assert_eq!(c.project(), &before);
            assert!(depth < 10);
            return Ok(());
        }
        let ids = c.project().instances.iter().map(|v| v.id).collect();
        c.apply(Action::Nest(ids))?;
    }
    Err("Développement exponentiel non borné".into())
}

#[test]
fn project_from_first_build_defaults_optional_extensions() -> Test {
    let p = Project::demo();
    let mut old = serde_json::to_value(&p).unwrap();
    let object = old.as_object_mut().unwrap();
    object.remove("compositions");
    object.remove("instances");
    for clip in object["clips"].as_array_mut().unwrap() {
        clip.as_object_mut().unwrap().remove("look");
    }
    let restored: Project = serde_json::from_value(old).unwrap();
    assert_eq!(restored, p);
    restored.validate()
}

#[test]
fn preview_uses_same_transaction_without_consuming_an_id_or_revision() -> Test {
    let p = Project::demo();
    let mut c = Controller::new(p.clone())?;
    let action = Action::Nest(vec![p.titles[0].id]);
    let staged = c.preview(&action)?;
    assert_eq!(staged.revision, p.revision);
    assert_eq!(c.project(), &p);
    assert!(!c.can_undo());
    c.apply(action)?;
    assert_eq!(staged.instances, c.project().instances);
    assert_eq!(staged.compositions, c.project().compositions);
    assert_eq!(staged.next_id, c.project().next_id);
    Ok(())
}

#[test]
fn lock_protects_audio_fades_but_keeps_color_editable() -> Test {
    let p = Project::demo();
    let mut c = Controller::new(p.clone())?;
    let id = p.clips[0].id;
    let look = Look {
        start: 0,
        end: 100,
        audio_in: 4,
        audio_out: 6,
        ..Look::default()
    };
    c.apply(Action::Look(id, look))?;
    c.apply(Action::Lock(1, true))?;
    c.apply(Action::Look(id, Look { zoom: 2.0, ..look }))?;
    assert!(c.apply(Action::Look(id, Look::default())).is_err());
    assert!(c.apply(Action::Look(id, Look { end: 80, ..look })).is_err());
    assert!(
        c.apply(Action::Look(
            id,
            Look {
                audio_out: 10,
                ..look
            }
        ))
        .is_err()
    );
    Ok(())
}

#[test]
fn overwrite_splits_inside_and_preserves_every_uncovered_source_block() -> Test {
    let mut p = Project::demo();
    p.format.fps = [30_000, 1001];
    p.locked[2] = true;
    p.clips[1].gain = 0.25;
    p.clips[1].look = Look {
        start: 10,
        end: 110,
        fade_in: 25,
        audio_out: 12,
        zoom: 1.75,
        ..Look::default()
    };
    let mut c = Controller::new(p.clone())?;
    let action = Action::Overwrite(p.assets[0].id, 113, 41, 23);
    let preview = c.preview(&action)?;
    c.apply(action)?;
    assert_eq!(c.project().clips, preview.clips);
    let q = c.project();
    assert_eq!(q.revision, p.revision + 1);
    assert_eq!(q.format, p.format);
    assert_eq!(q.titles, p.titles);
    assert_eq!(q.clips.len(), 4);
    let (left, added, right) = (&q.clips[1], &q.clips[2], &q.clips[3]);
    assert_eq!(
        (left.id, left.linked_audio),
        (p.clips[1].id, p.clips[1].linked_audio)
    );
    assert_ne!(right.id, left.id);
    assert_ne!(right.linked_audio, left.linked_audio);
    assert!(right.linked_audio.is_some());
    assert_eq!((right.start, right.source_in), (136, 46));
    assert_eq!(
        (added.id, added.source_in, added.end),
        (ClipId(p.next_id), 41, 136)
    );
    assert_eq!(added.look, Look::default());
    for n in 0..200 {
        let v = q.plan(n)?;
        if (113..136).contains(&n) {
            assert_eq!(v.asset, Some(p.assets[0].id));
            assert_eq!(v.source_frame, n - 113 + 41);
        } else {
            let old = p.plan(n)?;
            assert_eq!(
                (v.asset, v.gain, v.source_frame, v.source_sample, v.look),
                (
                    old.asset,
                    old.gain,
                    old.source_frame,
                    old.source_sample,
                    old.look
                )
            );
        }
    }
    c.undo()?;
    assert_eq!(c.project().clips, p.clips);
    assert!(!c.can_undo());
    c.redo()?;
    assert_eq!(c.project().clips, preview.clips);
    Ok(())
}

#[test]
fn overwrite_covers_middle_plans_and_trims_neighbors_at_exclusive_edges() -> Test {
    let mut c = Controller::new(Project::demo())?;
    c.apply(Action::Split(c.project().clips[0].id, 80))?;
    c.apply(Action::Split(c.project().clips[2].id, 120))?;
    let before = c.project().clone();
    c.apply(Action::Overwrite(AssetId(1), 70, 25, 60))?;
    let q = c.project();
    assert_eq!(q.clips.len(), 3);
    assert_eq!(q.clips[0].end, 70);
    assert_eq!(
        (q.clips[2].id, q.clips[2].linked_audio),
        (before.clips[3].id, before.clips[3].linked_audio)
    );
    assert_eq!(q.plan(69)?.source_frame, 69);
    assert_eq!(q.plan(70)?.source_frame, 25);
    assert_eq!(q.plan(129)?.source_frame, 84);
    assert_eq!(q.plan(130)?.source_frame, 40);
    c.undo()?;
    assert_eq!(c.project().clips, before.clips);
    c.apply(Action::Overwrite(AssetId(2), 80, 0, 40))?;
    assert_eq!(c.project().clips[0], before.clips[0]);
    assert_eq!(c.project().clips[2], before.clips[3]);
    Ok(())
}

#[test]
fn ripple_insert_splits_and_translates_video_only_with_linked_audio() -> Test {
    let mut p = Project::demo();
    p.clips[0].look = Look {
        start: 0,
        end: 100,
        fade_in: 15,
        audio_out: 12,
        vignette: 0.2,
        ..Look::default()
    };
    p.clips[0].gain = 0.375;
    p.locked[2] = true;
    let mut c = Controller::new(p.clone())?;
    c.apply(Action::RippleInsert(AssetId(2), 27, 33, 17))?;
    let q = c.project();
    assert_eq!(q.revision, 1);
    assert_eq!(q.format.frames, 217);
    assert_eq!(q.titles, p.titles);
    assert_eq!(q.clips.len(), 4);
    assert_eq!(q.clips[0].id, p.clips[0].id);
    assert_eq!(q.clips[1].id, ClipId(p.next_id));
    assert_eq!(q.clips[1].source_in, 33);
    assert_ne!(q.clips[0].linked_audio, q.clips[2].linked_audio);
    assert_eq!(q.clips[3].linked_audio, p.clips[1].linked_audio);
    assert_eq!(q.plan(43)?.source_frame, 49);
    for n in 0..200 {
        let before = p.plan(n)?;
        let after = q.plan(if n < 27 { n } else { n + 17 })?;
        assert_eq!(
            (
                after.asset,
                after.source_frame,
                after.source_sample,
                after.look,
                after.gain
            ),
            (
                before.asset,
                before.source_frame,
                before.source_sample,
                before.look,
                before.gain
            )
        );
        assert_eq!(q.plan(n)?.layers, before.layers);
    }
    assert!(q.plan(200)?.layers.is_empty());
    c.undo()?;
    assert_eq!(c.project().clips, p.clips);
    assert_eq!(c.project().format, p.format);
    assert!(!c.can_undo());
    Ok(())
}

#[test]
fn ripple_and_overwrite_preserve_gaps_and_refuse_locked_or_invalid_ranges() -> Test {
    let mut p = Project::demo();
    p.clips[0].end = 80;
    p.assets[0].has_audio = false;
    p.clips[0].linked_audio = None;
    let silent = AssetId(1);
    let mut c = Controller::new(p.clone())?;
    c.apply(Action::RippleInsert(silent, 90, 10, 5))?;
    assert_eq!(c.project().plan(89)?.asset, None);
    assert_eq!(c.project().plan(95)?.asset, None);
    assert_eq!(c.project().plan(104)?.asset, None);
    assert_eq!(c.project().plan(105)?.clip, Some(p.clips[1].id));
    c.undo()?;
    c.apply(Action::Lock(1, true))?;
    let before = c.project().clone();
    for invalid in [
        Action::RippleInsert(silent, 90, 0, 5),
        Action::Overwrite(silent, 90, 0, 11),
        Action::Overwrite(AssetId(2), 0, 1, 4),
        Action::Overwrite(silent, 0, 101, 25),
        Action::RippleInsert(silent, 210, 0, 0),
        Action::Overwrite(silent, u64::MAX, 0, 1),
        Action::RippleInsert(silent, 200, u64::MAX, 1),
        Action::Overwrite(AssetId(99), 0, 0, 5),
    ] {
        assert!(c.apply(invalid).is_err());
        assert_eq!(c.project(), &before);
    }
    // A1 est verrouillée mais aucune trame n'est modifiée sur cette piste.
    c.apply(Action::Overwrite(silent, 70, 0, 30))?;
    assert_eq!(c.project().clips.last(), p.clips.last());
    c.apply(Action::RippleInsert(silent, 200, 0, 5))?;
    assert_eq!(c.project().format.frames, 205);
    c.apply(Action::Lock(0, true))?;
    assert!(c.apply(Action::Overwrite(silent, 0, 0, 10)).is_err());
    assert!(c.apply(Action::RippleInsert(silent, 205, 0, 5)).is_err());
    Ok(())
}

fn edit(owner: ClipId, kind: PropertyKind, edit: EditProperty) -> Action {
    Action::EditProperty(PropertyRef { owner, kind }, edit)
}

#[test]
fn motion_evaluates_seven_curves_without_changing_the_cut_or_audio() -> Test {
    use PropertyKind::*;
    let p = Project::motion();
    let reference = Project::demo();
    p.validate()?;
    assert_eq!(p.schema, PROJECT_SCHEMA);
    assert_eq!(p.next_id, 22);
    assert_eq!(p.assets, reference.assets);
    for (n, x, y, size, opacity, zoom, dx, dy) in [
        (25, 720., 810., 100., 0.6, 1., -48., 24.),
        (50, 960., 567., 130., 0.8, 1.1, 0., 0.),
        (75, 1200., 324., 160., 1., 1.2, 48., -24.),
    ] {
        let v = p.plan(n)?;
        let t = &v.layers[0];
        assert_eq!((t.x, t.y, t.size, t.opacity), (x, y, size, opacity));
        assert_eq!((v.look.zoom, v.look.pan_x, v.look.pan_y), (zoom, dx, dy));
    }
    for n in 0..200 {
        let (a, b) = (p.plan(n)?, reference.plan(n)?);
        assert_eq!(
            (a.clip, a.asset, a.source_frame, a.gain),
            (b.clip, b.asset, b.source_frame, b.gain)
        );
        assert_eq!(
            (a.audio_start, a.audio_end, a.source_sample),
            (b.audio_start, b.audio_end, b.source_sample)
        );
    }
    let y = p.titles[0].curve(Y).unwrap();
    assert_eq!(y.value_at(-50), 810.);
    assert_eq!(y.velocity_at(50, [25, 1]), Some(-364.5));
    assert_eq!(y.velocity_at(75, [25, 1]), Some(0.));
    assert_eq!(y.velocity_at(50, [0, 1]), None);
    assert!(p.clips[0].curve(X).is_none());
    assert!(p.titles[0].curve(Zoom).is_none());
    assert_eq!(p.clips[1].curve(Zoom).unwrap().value_at(0), 1.);
    let json = serde_json::to_string(&p).unwrap();
    assert!(json.contains("\"pan_x\":["));
    assert_eq!(serde_json::from_str::<Project>(&json).unwrap(), p);
    Ok(())
}

#[test]
fn property_edits_reverse_intervals_duplicate_and_keep_ids_on_move() -> Test {
    use EditProperty::*;
    let p = Project::demo();
    let id = p.titles[0].id;
    let x = PropertyKind::X;
    let mut c = Controller::new(p)?;
    let cmd = |e| edit(id, x, e);
    let curve = |c: &Controller| c.project().titles[0].curves[&x].clone();
    c.apply(Action::Group(vec![cmd(Rest(340.)), cmd(Insert(10))]))?;
    let first = curve(&c)[0].clone();
    assert_eq!((first.value, first.mode), (340., Mode::Smooth));
    let mode = Mode::Bezier {
        x1: 0.2,
        y1: -0.2,
        x2: 0.75,
        y2: 0.8,
    };
    c.apply(Action::Group(vec![
        cmd(Set(10, 330., mode)),
        cmd(Set(30, 610., Mode::Linear)),
        cmd(Set(80, 230., Mode::Hold)),
    ]))?;
    let keys = curve(&c);
    assert_eq!(keys[0].id, first.id);
    let ids = keys.iter().map(|k| k.id).collect::<Vec<_>>();
    let before = c.project().clone();
    c.apply(cmd(Reverse(ids.clone())))?;
    let reversed = curve(&c);
    assert_eq!(
        reversed.iter().map(|k| k.at).collect::<Vec<_>>(),
        [10, 60, 80]
    );
    assert_eq!(reversed[2].mode, Mode::Hold);
    assert_eq!(reversed[2].id, first.id);
    for n in 10..=80 {
        assert!((c.project().plan(n)?.layers[0].x - before.plan(90 - n)?.layers[0].x).abs() < 1e-8);
    }
    c.undo()?;
    assert_eq!(curve(&c), keys);
    c.apply(cmd(Duplicate(ids.clone(), 100)))?;
    let doubled = curve(&c);
    assert_eq!(doubled.len(), 6);
    let copies = doubled[3..].iter().map(|k| k.id).collect::<Vec<_>>();
    assert!(copies.iter().all(|id| !ids.contains(id)));
    c.apply(cmd(Move(copies.clone(), 5, 10.)))?;
    assert_eq!(c.project().plan(115)?.layers[0].x, 340.);
    assert_eq!(curve(&c)[3].id, copies[0]);
    c.apply(cmd(SetMode(copies.clone(), Mode::Smooth)))?;
    assert!(curve(&c)[3..].iter().all(|k| k.mode == Mode::Smooth));
    c.apply(cmd(Remove(copies)))?;
    assert_eq!(curve(&c), keys);
    c.apply(cmd(Clear(30)))?;
    assert!(c.project().titles[0].curve(x).unwrap().keys.is_empty());
    assert_eq!(c.project().titles[0].x, 610.);
    c.undo()?;
    assert_eq!(curve(&c), keys);
    Ok(())
}

#[test]
fn wrong_kind_locked_tracks_and_invalid_selections_leave_revision_unchanged() -> Test {
    use EditProperty::*;
    use PropertyKind::*;
    let mut c = Controller::new(Project::motion())?;
    let a = c.project().clips[0].id;
    let t = c.project().titles[0].id;
    c.apply(edit(t, Y, Set(50, 567., Mode::Hold)))?;
    let keys = &c.project().titles[0].curves[&Y];
    let (a0, a1, a2) = (keys[0].id, keys[1].id, keys[2].id);
    let before = c.project().clone();
    let y = |e| edit(t, Y, e);
    for bad in [
        edit(a, X, Rest(4.)),
        edit(t, PanX, Rest(4.)),
        edit(ClipId(4), Zoom, Insert(0)),
        y(Insert(25)),
        y(Set(200, 20., Mode::Linear)),
        y(Move(vec![a0], 25, 0.)),
        y(Move(vec![a0], i64::MAX, 0.)),
        y(Move(vec![a0], -26, 1.)),
        y(Move(vec![a0], 1, f64::NAN)),
        y(Duplicate(vec![a1], -25)),
        y(Remove(vec![a0, a0])),
        y(SetMode(vec![KeyId(400)], Mode::Smooth)),
        y(Reverse(vec![a0, a2])),
        y(Reverse(vec![a1, a2])),
        y(Remove(Vec::new())),
        Action::Group(vec![
            y(Set(40, 20., Mode::Linear)),
            edit(t, Opacity, Rest(1.1)),
        ]),
    ] {
        assert!(c.apply(bad).is_err());
        assert_eq!(c.project(), &before);
    }
    c.apply(Action::Lock(1, true))?;
    c.apply(edit(a, Zoom, Insert(20)))?;
    c.apply(Action::Group(vec![
        Action::Lock(0, true),
        Action::Lock(2, true),
    ]))?;
    assert!(c.apply(edit(a, PanX, Rest(1.))).is_err());
    assert!(c.apply(edit(t, X, Rest(1.))).is_err());
    Ok(())
}

#[test]
fn bezier_extrema_are_validated_between_frames_and_across_hidden_spans() -> Test {
    use EditProperty::*;
    use PropertyKind::*;
    let mut c = Controller::new(Project::motion())?;
    let t = c.project().titles[0].id;
    let a = c.project().clips[0].id;
    let cubic = |y1, y2| Mode::Bezier {
        x1: 0.2,
        y1,
        x2: 0.85,
        y2,
    };
    let before = c.project().clone();
    let bad = Action::Group(vec![
        edit(t, Opacity, Set(1, 0., cubic(1.8, 1.5))),
        edit(t, Opacity, Set(2, 1., Mode::Linear)),
        Action::Trim(t, 5, 199),
    ]);
    assert!(c.apply(bad).unwrap_err().contains("Bézier"));
    assert_eq!(c.project(), &before);
    assert!(
        c.apply(edit(a, Zoom, Set(25, 1., cubic(-0.2, 0.8))))
            .is_err()
    );
    // Une poignée en dehors de [0,1] peut conserver des extrema admissibles.
    c.apply(edit(t, Opacity, Set(25, 0.6, cubic(1.1, 0.4))))?;
    let p = c.project().clone();
    c.apply(edit(t, Opacity, Insert(39)))?;
    for n in 0..200 {
        assert!(
            (p.plan(n)?.layers[0].opacity - c.project().plan(n)?.layers[0].opacity).abs() < 1e-10
        );
    }
    Ok(())
}

#[test]
fn hidden_keys_survive_left_trim_move_to_zero_and_slip() -> Test {
    use EditProperty::*;
    use PropertyKind::*;
    let p = Project::motion();
    let (t, a) = (p.titles[0].id, p.clips[0].id);
    let mut c = Controller::new(p.clone())?;
    c.apply(Action::Group(vec![
        Action::Trim(t, 40, 90),
        Action::Move(t, 0),
        Action::Trim(a, 40, 90),
        Action::Move(a, 0),
    ]))?;
    for n in 0..50 {
        assert_eq!(c.project().plan(n)?.layers, p.plan(n + 40)?.layers);
        assert_eq!(c.project().plan(n)?.look, p.plan(n + 40)?.look);
    }
    let hidden = &c.project().titles[0].curves[&X][0];
    assert_eq!(hidden.at, -15);
    let first = hidden.id;
    let before = c.project().clone();
    for bad in [
        Set(-15, 12., Mode::Hold),
        Insert(5),
        Clear(5),
        Move(vec![first], 20, 0.),
        Duplicate(vec![first], 30),
        Remove(vec![first]),
        SetMode(vec![first], Mode::Linear),
    ] {
        assert!(c.apply(edit(t, X, bad)).is_err());
        assert_eq!(c.project(), &before);
    }
    c.apply(Action::Slip(a, 15))?;
    assert_eq!(c.project().plan(0)?.source_frame, 15);
    assert_eq!(c.project().clips[0].curves, before.clips[0].curves);
    assert_eq!(c.project().plan(0)?.look, before.plan(0)?.look);
    c.apply(Action::Move(t, 40))?;
    c.apply(Action::Trim(t, 0, 200))?;
    assert_eq!(c.project().titles[0], p.titles[0]);
    Ok(())
}

#[test]
fn clip_curves_keep_phase_across_split_roll_slide_and_ripple_trim() -> Test {
    let p = Project::motion();
    let a = p.clips[0].id;
    let mut c = Controller::new(p.clone())?;
    c.apply(Action::Split(a, 30))?;
    let middle = c.project().clips[1].id;
    c.apply(Action::Split(middle, 65))?;
    c.apply(Action::Roll(a, 38))?;
    for n in 0..100 {
        let q = c.project().plan(n)?;
        let r = p.plan(n)?;
        assert_eq!((q.look, q.source_sample), (r.look, r.source_sample));
    }
    let before = c.project().clips[1].curves.clone();
    c.apply(Action::Slide(middle, 43))?;
    assert_eq!(before, c.project().clips[1].curves);
    for n in 0..100 {
        let q = c.project().plan(n)?;
        let r = p.plan(if (43..70).contains(&n) { n - 5 } else { n })?;
        assert_eq!((q.look, q.source_sample), (r.look, r.source_sample));
    }
    c.apply(Action::RippleTrim(middle, 46, 68))?;
    for n in 0..95 {
        let q = c.project().plan(n)?;
        let r = p.plan(match n {
            0..43 => n,
            43..65 => n - 2,
            _ => n + 5,
        })?;
        assert_eq!((q.look, q.source_sample), (r.look, r.source_sample));
    }
    Ok(())
}

#[test]
fn animated_insert_modes_preserve_every_uncovered_pose() -> Test {
    let p = Project::motion();
    let mut c = Controller::new(p.clone())?;
    let b = p.clips[1].asset;
    c.apply(Action::Overwrite(b, 33, 0, 19))?;
    for n in 0..100 {
        if !(33..52).contains(&n) {
            assert_eq!(c.project().plan(n)?.look, p.plan(n)?.look);
        }
    }
    c.undo()?;
    c.apply(Action::RippleInsert(b, 33, 0, 19))?;
    for n in 0..100 {
        let out = if n < 33 { n } else { n + 19 };
        assert_eq!(c.project().plan(out)?.look, p.plan(n)?.look);
        assert_eq!(c.project().plan(n)?.layers, p.plan(n)?.layers);
    }
    Ok(())
}

#[test]
fn shared_xy_gesture_reprojects_each_instance_and_resizes_each_definition_once() -> Test {
    use EditProperty::*;
    use PropertyKind::*;
    let p = Project::motion();
    let t = p.titles[0].id;
    let mut c = Controller::new(p)?;
    c.apply(Action::Nest(vec![t]))?;
    let item = c.project().instances[0];
    c.apply(Action::DuplicateInstance(item.id, 200))?;
    let gesture = Action::InSequence(
        item.composition,
        Box::new(Action::Group(vec![
            edit(t, X, Set(50, 900., Mode::Smooth)),
            edit(t, Y, Set(50, 500., Mode::Smooth)),
        ])),
    );
    let preview = c.preview(&gesture)?;
    let receipt = c.submit(Submit {
        session: c.session(),
        command_id: 2,
        base_revision: c.project().revision,
        action: gesture,
    })?;
    assert_eq!(receipt.changed_ranges, vec![0..400]);
    assert_eq!(receipt.ids.end - receipt.ids.start, 2);
    assert_eq!(c.project().plan(250)?.layers, preview.plan(50)?.layers);
    c.undo()?;
    assert_eq!(c.project().plan(250)?.layers[0].x, 960.);
    c.redo()?;
    c.apply(Action::SetFormat(960, 270))?;
    let q = c.project().plan(250)?;
    let layer = &q.layers[0];
    assert_eq!(
        (layer.x, layer.y, layer.size, layer.opacity),
        (450., 125., 32.5, 0.8)
    );
    let look = c.project().plan(75)?.look;
    assert_eq!((look.pan_x, look.pan_y, look.zoom), (24., -6., 1.2));
    c.apply(Action::MakeIndependent(c.project().instances[1].id))?;
    let orig = &c.project().compositions[0].titles[0];
    let copy = &c.project().compositions[1].titles[0];
    for (&kind, keys) in &orig.curves {
        for (old, new) in keys.iter().zip(&copy.curves[&kind]) {
            assert_ne!(old.id, new.id);
            assert_eq!((old.at, old.value, old.mode), (new.at, new.value, new.mode));
        }
    }
    Ok(())
}

#[test]
fn curve_model_rejects_mixed_kinds_duplicates_and_unrepresentable_times() {
    use PropertyKind::*;
    let p = Project::motion();
    let mut bad = p.clone();
    bad.titles[0].curves.insert(Zoom, vec![]);
    assert!(bad.validate().is_err());
    let mut bad = p.clone();
    bad.clips[0].curves.get_mut(&Zoom).unwrap()[0].id = p.titles[0].curves[&X][0].id;
    assert!(bad.validate().is_err());
    let mut bad = p.clone();
    bad.titles[0].curves.get_mut(&X).unwrap()[0].at = i64::MIN;
    assert!(bad.validate().is_err());
    let json =
        serde_json::to_string(&p)
            .unwrap()
            .replacen("\"curves\":{", "\"curves\":{\"pan_x\":[],", 1);
    assert!(serde_json::from_str::<Project>(&json).is_err());
}
