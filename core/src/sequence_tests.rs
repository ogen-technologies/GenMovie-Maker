use crate::Action::*;
use crate::*;

type Test = Result<(), String>;

fn local(id: SequenceId, action: Action) -> Action {
    InSequence(id, Box::new(action))
}

// Les identifiants de lecture distinguent les occurrences. Tout le reste,
// jusqu'aux phases et aux tangentes de gain, doit être strictement identique.
fn content(mut p: FramePlan) -> FramePlan {
    p.revision = 0;
    p.clip = p.clip.map(|_| ClipId(0));
    for v in &mut p.video {
        v.clip = ClipId(0);
        v.track = TrackId(0);
    }
    for s in &mut p.audio {
        s.clip = ClipId(0);
        s.track = TrackId(0);
    }
    p
}

#[test]
fn wrapping_the_whole_program_preserves_every_layer_transition_and_sample() -> Test {
    let mut p = Project::portrait();
    p.format.fps = [30_000, 1001];
    let mut c = Controller::new(p)?;
    c.apply(Nest(vec![ClipId(7)]))?;
    let before = c.project().clone();
    c.apply(NestSequence)?;
    let wrapped = c.project().clone();
    assert_eq!(wrapped.schema, PROJECT_SCHEMA);
    assert_eq!(wrapped.tracks, [Track::default()]);
    assert!(wrapped.clips.is_empty() && wrapped.titles.is_empty());
    assert_eq!(wrapped.assets, before.assets);
    assert_eq!(wrapped.variants, before.variants);
    let item = wrapped.instances[0];
    let view = wrapped.sequence_view(item.composition).unwrap();
    assert_eq!(view.instances, before.instances);
    assert_eq!(view.tracks, before.tracks);
    assert_eq!(view.clips, before.clips);
    assert_eq!(view.format, before.format);
    assert_eq!(wrapped.all_clips().count(), 3);
    for frame in 0..200 {
        assert_eq!(content(wrapped.plan(frame)?), content(before.plan(frame)?));
    }
    c.apply(Split(item.id, 99))?;
    for frame in 0..200 {
        assert_eq!(
            content(c.project().plan(frame)?),
            content(before.plan(frame)?)
        );
    }
    c.undo()?;
    c.undo()?;
    assert_eq!(c.project().clips, before.clips);
    assert_eq!(c.project().instances, before.instances);
    c.redo()?;
    assert_eq!(c.project().instances, wrapped.instances);
    assert_eq!(c.project().compositions, wrapped.compositions);
    Ok(())
}

#[test]
fn overlapping_instances_match_flat_clips_at_fractional_rate_with_gain_and_reverse() -> Test {
    let mut p = Project::demo();
    p.format.fps = [30_000, 1001];
    p.format.frames = 100;
    p.titles[0].end = 100;
    p.clips.truncate(1);
    p.clips[0].audio_offset = 241;
    p.clips[0].speed = vec![
        SpeedKey { at: 0, rate: 65 },
        SpeedKey { at: 11, rate: -50 },
        SpeedKey { at: 17, rate: 0 },
        SpeedKey { at: 22, rate: 80 },
    ];
    let gain = PropertyRef {
        owner: ClipId(3),
        kind: PropertyKind::Gain,
    };
    let mut c = Controller::new(p)?;
    for (at, value) in [(0, 0.25), (22, 1.5), (99, 0.5)] {
        c.apply(Action::EditProperty(
            gain,
            crate::EditProperty::Set(at, value, Mode::Smooth),
        ))?;
    }
    let a = c.project().clone();
    // Oracle indépendant pour la deuxième occurrence, décalée de sept images.
    let mut b = a.clone();
    b.format.frames = 107;
    b.tracks[0].gain = 0.5;
    b.clips[0].start = 7;
    b.clips[0].end = 107;
    b.titles[0].start = 7;
    b.titles[0].end = 107;
    b.validate()?;
    c.apply(NestSequence)?;
    let first = c.project().instances[0];
    c.apply(DuplicateInstance(first.id, 7))?;
    let second = c.project().instances[1];
    c.apply(Gain(second.id, 0.5))?;
    let nested = c.project();
    let first_reader = nested.plan(0)?.video[0];
    let second_reader = nested.plan(106)?.video[0];
    assert_ne!(first_reader.clip, second_reader.clip);
    assert_ne!(first_reader.track, second_reader.track);
    for frame in 0..107 {
        let plan = nested.plan(frame)?;
        let mut voices = Vec::new();
        let mut pictures = Vec::new();
        let mut layers = Vec::new();
        for (reference, reader) in [(&a, first_reader), (&b, second_reader)] {
            if frame >= reference.format.frames {
                continue;
            }
            let expected = reference.plan(frame)?;
            for mut voice in expected.audio {
                voice.clip = reader.clip;
                voice.track = reader.track;
                voices.push(voice);
            }
            for mut picture in expected.video {
                picture.clip = reader.clip;
                picture.track = reader.track;
                pictures.push(picture);
            }
            layers.extend(expected.layers);
        }
        assert_eq!(plan.video, pictures, "image {frame}");
        assert_eq!(plan.audio, voices, "son {frame}");
        assert_eq!(plan.layers, layers, "titres {frame}");
    }
    let mut visited = Vec::new();
    nested.visit_sequences(90..105, |v, range, gain| {
        if v.offset == 7 {
            let clip = &v.track_clips(TrackId(1))[0];
            assert_eq!(v.plan_clip_id(clip), second_reader.clip);
            let samples = nested.format.sample_at(90)?..nested.format.sample_at(105)?;
            assert_eq!(v.samples(range.clone())?, samples);
            assert_eq!(
                v.audio_range(clip)?.start,
                nested.format.sample_at(7)? + 241
            );
        }
        visited.push((v.id, range, gain));
        Ok(())
    })?;
    assert_eq!(
        visited,
        [
            (nested.sequence, 90..105, 1.),
            (first.composition, 90..100, 1.),
            (first.composition, 83..98, 0.5),
        ]
    );
    assert!(
        nested
            .visit_sequences(0..1, |_, _, _| Err("arrêt".into()))
            .is_err()
    );
    assert!(nested.visit_sequences(0..108, |_, _, _| Ok(())).is_err());
    Ok(())
}

#[test]
fn trimmed_instances_keep_signed_origin_and_nested_gains() -> Test {
    let mut p = Project::demo();
    p.format.fps = [30_000, 1001];
    let mut c = Controller::new(p)?;
    c.apply(NestSequence)?;
    let first = c.project().instances[0];
    c.apply(Group(vec![
        Trim(first.id, 67, 170),
        Move(first.id, 0),
        Gain(first.id, 0.5),
    ]))?;
    c.apply(NestSequence)?;
    let parent = c.project().instances[0];
    c.apply(Gain(parent.id, 0.25))?;
    let plan = c.project().plan(0)?;
    assert_eq!(plan.video[0].source_frame, 67);
    // floor(-67 * 1601,6) = -107308.
    assert_eq!(plan.audio[0].source_sample, 107308);
    assert_eq!(plan.audio[0].gain, 0.125);
    assert!(c.project().plan(103)?.audio.is_empty());
    c.apply(Gain(parent.id, 0.))?;
    let silent = c.project().plan(0)?;
    assert!(silent.audio.is_empty());
    assert_eq!(silent.gain, 0.);
    assert_eq!(silent.video, plan.video);
    Ok(())
}

#[test]
fn shared_local_edit_independent_copy_and_track_locks_are_transactional() -> Test {
    let mut c = Controller::new(Project::multitrack())?;
    c.apply(NestSequence)?;
    let first = c.project().instances[0];
    let seq = first.composition;
    c.apply(DuplicateInstance(first.id, 250))?;
    let second = c.project().instances[1];
    let property = PropertyRef {
        owner: ClipId(10),
        kind: PropertyKind::PanX,
    };
    let edit = Action::EditProperty(property, crate::EditProperty::Set(2, 24., Mode::Smooth));
    let result = c.submit(Submit {
        session: c.session(),
        command_id: 1,
        base_revision: c.project().revision,
        action: local(
            seq,
            Group(vec![
                OnTrack(TrackId(2), Box::new(edit)),
                Text(ClipId(7), "Partagé".into()),
                Gain(ClipId(4), 0.25),
                Split(ClipId(3), 50),
            ]),
        ),
    })?;
    assert_eq!(result.changed_ranges, vec![0..200, 250..450]);
    for frame in [42, 292] {
        let plan = c.project().plan(frame)?;
        assert_eq!(plan.video[1].look.pan_x, 24.);
        assert_eq!(plan.layers[0].text, "Partagé");
        assert_eq!(plan.audio[0].gain, 0.25);
    }
    c.apply(local(seq, Lock(0, true)))?;
    assert!(!c.project().locked[0]);
    let prior = c.project().clone();
    for action in [
        local(seq, Split(ClipId(3), 10)),
        local(seq, AddTitle("Trop loin".into(), 199, 201)),
        local(seq, SetFormat(720, 1280)),
        local(seq, Remove(first.id, false)),
        local(seq, InSequence(seq, Box::new(Lock(0, false)))),
        Gain(first.id, f64::NAN),
        Gain(first.id, 1.1),
    ] {
        assert!(c.apply(action).is_err());
        assert_eq!(c.project(), &prior);
    }
    c.apply(local(seq, Lock(0, false)))?;
    c.apply(MakeIndependent(second.id))?;
    let independent = c.project().instances[1].composition;
    assert_ne!(seq, independent);
    let left = c.project().sequence_view(seq).unwrap();
    let right = c.project().sequence_view(independent).unwrap();
    assert_eq!(right.clips.len(), left.clips.len());
    assert_ne!(right.tracks[1].id, left.tracks[1].id);
    for (a, b) in left.clips.iter().zip(right.clips) {
        assert_ne!(a.id, b.id);
        assert_ne!(a.linked_audio, b.linked_audio);
        assert_eq!(a.asset, b.asset);
        if let Some(keys) = a.curves.get(&PropertyKind::PanX) {
            assert_ne!(keys[0].id, b.curves[&PropertyKind::PanX][0].id);
        }
    }
    c.apply(local(seq, Gain(ClipId(3), 0.75)))?;
    assert_eq!(c.project().plan(0)?.audio[0].gain, 0.75);
    assert_eq!(c.project().plan(250)?.audio[0].gain, 0.25);
    c.apply(SetFormat(960, 540))?;
    assert_eq!(c.project().plan(292)?.video[1].look.pan_x, 12.);
    Ok(())
}

#[test]
fn projected_limits_reject_a_ninth_pair_and_one_sample_overlap() -> Test {
    let mut c = Controller::new(Project::multitrack())?;
    c.apply(Lock(1, true))?;
    assert!(c.apply(NestSequence).is_err());
    c.apply(Lock(1, false))?;
    c.apply(NestSequence)?;
    let id = c.project().instances[0].id;
    c.apply(Group(vec![DuplicateInstance(id, 0); 3]))?;
    assert_eq!(c.project().plan(50)?.audio.len(), 8);
    let previous = c.project().clone();
    assert!(c.apply(DuplicateInstance(id, 199)).is_err());
    assert_eq!(c.project(), &previous);
    c.apply(DuplicateInstance(id, 200))?;
    let mut bad = c.project().clone();
    bad.compositions[0].clips[0].id = id;
    assert!(bad.validate().is_err());
    let mut p = Project::demo();
    p.format.fps = [30_000, 1001];
    p.clips[0].end = 1;
    p.clips[0].audio_offset = 1602;
    p.clips[1].start = 2;
    p.clips[1].end = 101;
    let mut c = Controller::new(p)?;
    c.apply(NestSequence)?;
    let item = c.project().instances[0];
    // Le trou d'une image mesure 1 602 trames à l'origine et 1 601
    // trames après déplacement. Le retard ne tient plus dans ce trou.
    assert!(c.apply(Move(item.id, 1)).is_err());
    assert_eq!(c.project().instances[0], item);
    Ok(())
}
