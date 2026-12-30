use crate::*;

type Test = Result<(), String>;

fn targeted(id: u64, action: Action) -> Action {
    Action::OnTrack(TrackId(id), Box::new(action))
}

fn change(c: &mut Controller, action: Action) -> Result<Applied, String> {
    c.submit(Submit {
        session: c.session(),
        command_id: c.project().revision + 1,
        base_revision: c.project().revision,
        action,
    })
}

#[test]
fn superposition_layers_audio_and_projection_at_the_join() -> Test {
    let p = Project::multitrack();
    let reference = Project::demo();
    p.validate()?;
    assert_eq!(p.schema, PROJECT_SCHEMA);
    assert_eq!(p.format.frames, 200);
    assert_eq!(p.track_clips(TrackId(2)).len(), 1);
    assert_eq!(p.clips[0].transition_range()?, 94..106);
    for f in 0..200 {
        let v = p.plan(f)?;
        let r = reference.plan(f)?;
        assert_eq!(
            (v.clip, v.source_frame, v.source_sample),
            (r.clip, r.source_frame, r.source_sample)
        );
        assert_eq!(v.audio[0], r.audio[0]);
        assert_eq!(v.layers, r.layers);
        assert_eq!(v.audio.len(), if (40..=140).contains(&f) { 2 } else { 1 });
        let extra = (40..140).contains(&f);
        let join = (94..106).contains(&f);
        assert_eq!(v.video.len(), 1 + usize::from(join) + usize::from(extra));
        if join {
            assert_eq!(v.video[0].source_frame, f);
            assert_eq!(v.video[1].source_frame, f - 90);
            assert_eq!(v.video[1].opacity, (f - 94) as f64 / 12.);
        }
        if extra {
            let top = v.video.last().unwrap();
            assert_eq!(
                (top.clip, top.track, top.source_frame, top.opacity),
                (ClipId(10), TrackId(2), f - 35, 0.45)
            );
        }
    }
    let head = p.plan(40)?.audio[1];
    let tail = p.plan(140)?.audio[1];
    assert_eq!(
        (head.start, head.end, head.source_sample, head.gain),
        (77040, 78720, 9600, 0.5)
    );
    assert_eq!(
        (tail.start, tail.end, tail.source_sample),
        (268800, 269040, 201360)
    );
    let json = serde_json::to_string(&p).unwrap();
    let copy: Project = serde_json::from_str(&json).unwrap();
    copy.validate()?;
    assert_eq!(p, copy);
    Ok(())
}

#[test]
fn fractional_linked_offset_preserves_every_sample_across_splits() -> Test {
    for delay in [-3100, -1, 1, 240, 2017] {
        let mut p = Project::multitrack();
        p.format.fps = [30_000, 1001];
        p.clips[2].audio_offset = delay;
        let mut c = Controller::new(p.clone())?;
        c.apply(Action::Split(ClipId(11), 80))?;
        let lane = c.project().track_clips(TrackId(2));
        let cut = p.format.sample_at(80)?.checked_add_signed(delay).unwrap();
        assert_eq!(lane[0].audio_range(&p.format)?.end, cut);
        assert_eq!(lane[1].audio_range(&p.format)?.start, cut);
        for n in 0..200 {
            let original = p.plan(n)?;
            let changed = c.project().plan(n)?;
            let second = |span: &&AudioSpan| span.track == TrackId(2);
            let mut pieces = changed.audio.iter().filter(second);
            if let Some(full) = original.audio.iter().find(second) {
                let mut cursor = full.start;
                for piece in pieces {
                    assert_eq!(piece.start, cursor);
                    assert_eq!(
                        piece.source_sample,
                        full.source_sample + cursor - full.start
                    );
                    assert_eq!(piece.gain, full.gain);
                    cursor = piece.end;
                }
                assert_eq!(cursor, full.end);
            } else {
                assert!(pieces.next().is_none());
            }
        }
        c.undo()?;
        assert_eq!(c.project().clips, p.clips);
    }
    Ok(())
}

#[test]
fn audio_edges_clamp_and_ambiguity_is_refused_even_when_muted() -> Test {
    let mut c = Controller::new(Project::demo())?;
    let (a, b) = (ClipId(3), ClipId(5));
    let before = c.project().clone();
    for bad in [
        Action::AudioOffset(a, 1),
        Action::AudioOffset(b, -1),
        Action::AudioOffset(a, i64::MIN),
        Action::AudioOffset(b, MAX_AUDIO_OFFSET + 1),
        Action::Group(vec![
            Action::SetTrack(Track {
                muted: true,
                ..Default::default()
            }),
            Action::AudioOffset(a, 3),
        ]),
    ] {
        assert!(c.apply(bad).is_err());
        assert_eq!(c.project(), &before);
    }
    c.apply(Action::AudioOffset(a, -1))?;
    c.apply(Action::AudioOffset(b, 1))?;
    assert_eq!(c.project().plan(0)?.audio[0].source_sample, 1);
    assert_eq!(c.project().plan(99)?.audio[0].end, 191999);
    let at = c.project().plan(100)?;
    assert_eq!(
        (at.audio[0].start, at.audio[0].source_sample, at.gain),
        (192001, 19200, 0.)
    );
    assert_eq!(c.project().plan(199)?.audio[0].end, 384000);
    assert_eq!(c.project().format.frames, 200);
    c.apply(Action::Group(vec![
        Action::AudioOffset(a, 1),
        Action::AudioOffset(b, 1),
    ]))?;
    let (join_left, join_right) = (
        c.project().plan(100)?.audio[0],
        c.project().plan(100)?.audio[1],
    );
    assert_eq!(
        (join_left.start, join_left.end, join_right.start),
        (192000, 192001, 192001)
    );
    assert_eq!(
        (join_left.source_sample, join_right.source_sample),
        (191999, 19200)
    );
    Ok(())
}

#[test]
fn track_controls_separate_visibility_solo_mute_gain_and_locks() -> Test {
    let p = Project::multitrack();
    let mut c = Controller::new(p.clone())?;
    let (base, top) = (p.tracks[0], p.tracks[1]);
    let solo = Track {
        solo: true,
        hidden: true,
        gain: 2.,
        ..top
    };
    let receipt = change(&mut c, Action::SetTrack(solo))?;
    assert_eq!(receipt.changed_ranges.first(), Some(&(0..200)));
    let q = c.project().plan(71)?;
    assert_eq!(q.video.len(), 1);
    assert_eq!(q.audio.len(), 1);
    assert_eq!(
        (q.audio[0].track, q.audio[0].gain, q.gain),
        (top.id, 1., 0.)
    );
    c.apply(Action::SetTrack(Track {
        muted: true,
        ..solo
    }))?;
    assert!(c.project().plan(71)?.audio.is_empty());
    c.apply(Action::SetTrack(Track {
        hidden: true,
        ..base
    }))?;
    let q = c.project().plan(71)?;
    assert!(q.video.is_empty() && q.asset.is_none() && !q.layers.is_empty());
    c.undo()?;
    c.undo()?;
    c.undo()?;
    assert_eq!(c.project().tracks, p.tracks);
    c.apply(Action::SetTrack(Track {
        locked_audio: true,
        ..top
    }))?;
    let saved = c.project().clone();
    for bad in [
        Action::Gain(ClipId(11), 1.),
        Action::AudioOffset(ClipId(10), 0),
        Action::Move(ClipId(10), 60),
        Action::Split(ClipId(10), 71),
        Action::SetTrack(Track { gain: 3., ..top }),
    ] {
        assert!(c.apply(bad).is_err());
        assert_eq!(c.project(), &saved);
    }
    c.apply(Action::Opacity(ClipId(10), 0.25))?;
    c.apply(Action::SetTrack(Track {
        locked_video: true,
        ..top
    }))?;
    c.apply(Action::Gain(ClipId(11), 2.))?;
    assert!(c.apply(Action::Opacity(ClipId(10), 1.)).is_err());
    c.apply(Action::SetTrack(Track {
        locked_video: true,
        ..base
    }))?;
    assert!(c.project().locked[0]);
    c.apply(Action::Lock(0, false))?;
    assert!(!c.project().tracks[0].locked_video);
    Ok(())
}

#[test]
fn track_ids_and_intertrack_moves_are_stable_across_history() -> Test {
    let p = Project::motion();
    let mut c = Controller::new(p.clone())?;
    let id = p.clips[0].id;
    let new = TrackId(p.next_id);
    c.apply(Action::AddTrack)?;
    assert_eq!(c.project().tracks[1].id, new);
    let paired = p.clips[0].linked_audio.unwrap();
    c.apply(targeted(new.0, Action::Lock(1, true)))?;
    assert!(c.apply(Action::MoveToTrack(paired, new, 60)).is_err());
    c.undo()?;
    c.apply(Action::MoveToTrack(paired, new, 60))?;
    let changed = c.project().clone();
    assert_eq!(changed.track_clips(new)[0].id, id);
    assert_eq!(changed.track_clips(new)[0].linked_audio, Some(paired));
    assert_eq!(changed.plan(110)?.video[1].look, p.plan(50)?.look);
    assert_eq!(
        changed.plan(110)?.audio[1].source_sample,
        p.plan(50)?.source_sample
    );
    assert!(c.apply(Action::RemoveTrack(new)).is_err());
    assert!(c.apply(Action::MoveToTrack(id, TrackId(1), 60)).is_err());
    assert_eq!(c.project(), &changed);
    c.undo()?;
    assert_eq!(c.project().clips, p.clips);
    c.redo()?;
    assert_eq!(c.project().clips, changed.clips);
    c.apply(Action::MoveToTrack(id, TrackId(1), 0))?;
    c.apply(Action::RemoveTrack(new))?;
    c.undo()?;
    assert_eq!(c.project().tracks[1].id, new);
    c.redo()?;
    c.apply(Action::AddTrack)?;
    assert_ne!(c.project().tracks[1].id, new);
    Ok(())
}

#[test]
fn insert_replace_propagate_and_edit_neighbors_on_the_selected_pair_only() -> Test {
    let p = Project::demo();
    let mut c = Controller::new(p.clone())?;
    c.apply(Action::AddTrack)?;
    let id = c.project().tracks[1].id;
    let target = |a| targeted(id.0, a);
    let action = target(Action::Group(vec![
        Action::Insert(AssetId(1), 0, 0, 100),
        Action::Insert(AssetId(2), 100, 10, 100),
    ]));
    c.apply(action)?;
    let row = c.project().track_clips(id);
    let first = row[0].id;
    c.apply(Action::Roll(first, 95))?;
    assert_eq!(c.project().track_clips(id)[1].source_in, 5);
    c.apply(target(Action::Overwrite(AssetId(2), 40, 10, 25)))?;
    let mid = c.project().track_clips(id)[1].id;
    c.apply(Action::Slide(mid, 45))?;
    c.apply(target(Action::RippleInsert(AssetId(1), 45, 0, 10)))?;
    assert_eq!(c.project().format.frames, 210);
    assert_eq!(c.project().track_clips(id)[2].start, 55);
    c.apply(Action::RippleTrim(mid, 60, 78))?;
    assert_eq!(c.project().format.frames, 203);
    c.apply(target(Action::Remove(mid, true)))?;
    assert_eq!(c.project().format.frames, 200);
    assert_eq!(c.project().track_clips(TrackId(1)), p.clips);
    assert_eq!(c.project().titles, p.titles);
    let saved = c.project().clone();
    assert!(c.apply(target(Action::Remove(ClipId(3), true))).is_err());
    assert!(
        c.apply(target(Action::Insert(AssetId(1), 0, 0, 20)))
            .is_err()
    );
    assert_eq!(c.project(), &saved);
    Ok(())
}

#[test]
fn transition_uses_reserves_keeps_outgoing_join_after_a_cut_and_rejects_overlap() -> Test {
    let p = Project::multitrack();
    let mut c = Controller::new(p.clone())?;
    let a = ClipId(3);
    for invalid in [
        Action::Transition(a, u64::MAX),
        Action::Transition(a, 22),
        Action::Transition(ClipId(5), 6),
        Action::Slip(ClipId(5), 0),
        Action::Split(a, 97),
        Action::Split(ClipId(5), 103),
    ] {
        assert!(c.apply(invalid).is_err());
        assert_eq!(c.project(), &p);
    }
    c.apply(Action::Split(a, 80))?;
    assert_eq!(c.project().clips[0].transition, 0);
    assert_eq!(c.project().clips[1].transition, 12);
    for n in 0..200 {
        let (q, r) = (c.project().plan(n)?, p.plan(n)?);
        assert_eq!(q.video.len(), r.video.len());
        for (now, old) in q.video.iter().zip(&r.video) {
            assert_eq!(
                (now.source_frame, now.opacity, now.look),
                (old.source_frame, old.opacity, old.look)
            );
        }
    }
    assert!(
        c.apply(Action::Transition(a, 30))
            .unwrap_err()
            .contains("chevauch")
    );
    c.apply(Action::Transition(a, 28))?;
    let shifted = c.project().plan(94)?;
    assert_eq!(shifted.video[1].clip, ClipId(5));
    c.apply(Action::Transition(a, 0))?;
    assert_eq!(c.project().plan(80)?.video.len(), 2);
    c.undo()?;
    c.undo()?;
    c.undo()?;
    assert_eq!(c.project().clips, p.clips);
    Ok(())
}

#[test]
fn limits_and_dirty_ranges_include_offscreen_audio_and_both_transition_handles() -> Test {
    let mut c = Controller::new(Project::multitrack())?;
    let receipt = change(&mut c, Action::Gain(ClipId(10), 0.7))?;
    assert_eq!(receipt.changed_ranges.first(), Some(&(40..141)));
    let receipt = change(&mut c, Action::Opacity(ClipId(5), 0.9))?;
    assert_eq!(receipt.changed_ranges.first(), Some(&(94..200)));
    let receipt = change(&mut c, Action::Transition(ClipId(3), 0))?;
    assert_eq!(receipt.changed_ranges.first(), Some(&(0..106)));
    for _ in 2..MAX_TRACKS {
        c.apply(Action::AddTrack)?;
    }
    let before = c.project().clone();
    for invalid in [
        Action::AddTrack,
        Action::RemoveTrack(TrackId(1)),
        Action::SetTrack(Track {
            gain: f64::NAN,
            ..Default::default()
        }),
        Action::Opacity(ClipId(3), 1.01),
        targeted(90, Action::Insert(AssetId(1), 0, 0, 1)),
    ] {
        assert!(c.apply(invalid).is_err());
        assert_eq!(c.project(), &before);
    }
    let mut bad = before.clone();
    bad.tracks[1].id = TrackId(1);
    assert!(bad.validate().is_err());
    let mut bad = before;
    bad.clips[2].track = TrackId(9_000_000);
    assert!(bad.validate().is_err());
    Ok(())
}

fn edit(owner: ClipId, kind: PropertyKind, edit: EditProperty) -> Action {
    Action::EditProperty(PropertyRef { owner, kind }, edit)
}

#[test]
fn stretch_uses_signed_rational_pivots_and_rejects_collisions_atomically() -> Test {
    use EditProperty::*;
    use PropertyKind::*;
    assert_eq!(stretch_at(7, 10, 1, 2)?, 8);
    assert_eq!(stretch_at(13, 10, 1, 2)?, 12);
    assert_eq!(stretch_at(0, -10, 3, 2)?, 5);
    assert!(stretch_at(i64::MAX, 0, 1, 2).is_err());
    let p = Project::motion();
    let t = p.titles[0].id;
    let ids = p.titles[0].curves[&X]
        .iter()
        .map(|k| k.id)
        .collect::<Vec<_>>();
    let mut c = Controller::new(p.clone())?;
    for (n, d) in [(0, 1), (1, 0), (1, 100), (3, 1), (u32::MAX, 1)] {
        assert!(c.apply(edit(t, X, Stretch(ids.clone(), 50, n, d))).is_err());
        assert_eq!(c.project(), &p);
    }
    let copy = Mode::Bezier {
        x1: 0.2,
        y1: 0.,
        x2: 0.6,
        y2: 1.,
    };
    let y_id = p.titles[0].curves[&Y][0].id;
    c.apply(Action::Group(vec![
        edit(t, X, Stretch(ids.clone(), 50, 2, 1)),
        edit(t, X, SetMode(vec![ids[0]], copy)),
        edit(t, Y, SetMode(vec![y_id], copy)),
    ]))?;
    let t = &c.project().titles[0];
    assert_eq!((t.curves[&X][0].at, t.curves[&X][1].at), (0, 100));
    for n in 0..=50 {
        let x = t.curve(X).unwrap().value_at(2 * n);
        let y = t.curve(Y).unwrap().value_at(25 + n);
        assert!(((x - 720.) / 480. - (810. - y) / 486.).abs() < 1e-12);
    }
    c.undo()?;
    assert_eq!(c.project().titles, p.titles);
    Ok(())
}

#[test]
fn needs_audio_matches_the_projected_spans_at_each_sample_boundary() -> Test {
    let mut p = Project::demo();
    p.format.fps = [30_000, 1001];
    p.clips.truncate(1);
    p.clips[0].audio_offset = 241;
    p.clips[0].gain = 0.;
    p.clips[0].speed = vec![
        SpeedKey { at: 10, rate: 0 },
        SpeedKey { at: 20, rate: 100 },
        SpeedKey { at: 50, rate: 0 },
        SpeedKey { at: 60, rate: -100 },
        SpeedKey { at: 70, rate: 100 },
    ];
    let clip = p.clips[0].id;
    let mut c = Controller::new(p)?;
    let gain = |at, value, mode| edit(clip, PropertyKind::Gain, EditProperty::Set(at, value, mode));
    c.apply(Action::Group(vec![
        gain(0, 1., Mode::Hold),
        gain(30, 0., Mode::Hold),
        gain(40, 0., Mode::Linear),
        gain(50, 1., Mode::Hold),
        gain(70, 0., Mode::Hold),
        gain(90, 1., Mode::Hold),
    ]))?;
    for offset in [0_u64, 7] {
        if offset != 0 {
            c.apply(Action::NestSequence)?;
            let id = c.project().instances[0].id;
            c.apply(Action::Move(id, offset))?;
            c.apply(Action::Gain(id, 0.5))?;
        }
        let p = c.project();
        let mut visited = 0;
        p.visit_sequences(0..p.format.frames, |view, local, _| {
            let Some(clip) = view.clips.first() else {
                return Ok(());
            };
            visited += 1;
            assert_eq!(view.offset, i128::from(offset));
            let tick = |at: u64| p.format.sample_at(offset + at).map(|s| s + 241);
            assert!(view.needs_audio(clip, view.samples(local)?)?);
            assert!(!view.needs_audio(clip, tick(0)?..tick(0)?)?);
            assert!(!view.needs_audio(clip, tick(10)?..tick(20)?)?);
            assert!(view.needs_audio(clip, tick(10)?..tick(20)? + 1)?);
            assert!(!view.needs_audio(clip, tick(30)?..tick(40)?)?);
            assert!(view.needs_audio(clip, tick(30)?..tick(40)? + 1)?);
            for (at, before, after) in [
                (0, false, true),
                (10, true, false),
                (20, false, true),
                (30, true, false),
                (40, false, true),
                (50, true, false),
                (60, false, true),
                (70, true, false),
                (90, false, true),
                (100, true, false),
            ] {
                let edge = tick(at)?;
                let plan = p.plan(offset + at)?;
                if at == 40 {
                    let ramp = plan.audio.iter().find(|s| s.start == edge).unwrap();
                    assert_eq!(ramp.gain, 0.);
                    assert!(ramp.automation.is_some());
                }
                for (q, expected) in [(edge - 1, before), (edge, after)] {
                    let projected = plan.audio.iter().any(|s| {
                        s.clip == view.plan_clip_id(clip)
                            && (s.start..s.end).contains(&q)
                            && (s.gain != 0. || s.automation.is_some())
                    });
                    assert_eq!(projected, expected, "image {at}, trame {q}");
                    assert_eq!(view.needs_audio(clip, q..q + 1)?, projected);
                }
            }
            Ok(())
        })?;
        assert_eq!(visited, 1);
    }
    Ok(())
}

#[test]
fn needs_audio_ignores_silence_and_leaves_track_filtering_to_the_caller() -> Test {
    let mut p = Project::demo();
    p.clips[0].gain = 0.;
    p.clips[1].linked_audio = None;
    p.validate()?;
    let all = 0..p.format.sample_at(p.format.frames)?;
    for clip in &p.clips {
        assert!(!p.root_view().needs_audio(clip, all.clone())?);
    }
    p.clips[0].gain = 1.;
    p.clips[0].speed = vec![SpeedKey { at: 0, rate: 0 }];
    p.validate()?;
    assert!(!p.root_view().needs_audio(&p.clips[0], all.clone())?);
    p.clips[0].speed.clear();
    p.tracks[0].muted = true;
    assert!(p.root_view().needs_audio(&p.clips[0], all)?);
    assert!(p.plan(0)?.audio.is_empty());
    Ok(())
}

#[test]
fn delayed_gain_uses_absolute_samples_even_at_fractional_cuts() -> Test {
    use EditProperty::*;
    let mut p = Project::demo();
    p.format.fps = [30_000, 1001];
    p.tracks[0].gain = 1.5;
    for clip in &mut p.clips {
        clip.audio_offset = 127;
    }
    p.clips[0].gain = 0.;
    let mut c = Controller::new(p)?;
    let gain = |e| edit(ClipId(3), PropertyKind::Gain, e);
    let ease = Mode::Bezier {
        x1: 0.2,
        y1: 0.3,
        x2: 0.8,
        y2: 1.,
    };
    c.apply(Action::Group(vec![
        gain(Set(0, 0., Mode::Linear)),
        gain(Set(25, 1., ease)),
        gain(Set(75, 0.5, Mode::Hold)),
    ]))?;
    let reference = c.project().clone();
    let first = reference.plan(0)?.audio[0];
    assert_eq!(first.start, 127);
    assert_eq!(first.gain, 0.);
    assert!(first.automation.is_some());
    assert!(first.gain_at(128) > 0.);
    let at = reference.plan(25)?;
    let middle = reference.format.sample_at(25)? + 127;
    let last = reference.format.sample_at(75)? + 127;
    assert_eq!(at.audio.len(), 2);
    assert_eq!(at.audio[0].end, middle);
    assert_eq!(at.audio[1].start, middle);
    assert_eq!(at.audio[1].gain_at(middle), 1.5);
    let json = serde_json::to_string(&at).unwrap();
    assert_eq!(serde_json::from_str::<FramePlan>(&json).unwrap(), at);
    c.apply(Action::Split(ClipId(3), 43))?;
    assert_eq!(c.project().plan(43)?.audio.len(), 2);
    let mut cursor = first.start;
    for n in 0..100 {
        let split = c.project().plan(n)?;
        assert!(split.audio.len() <= 2);
        for span in split.audio {
            assert_eq!(span.start, cursor);
            for q in span.start..span.end {
                let expected = if q < middle {
                    1.5 * ((q - 127) as f64 / (middle - 127) as f64)
                } else if q < last {
                    1.5 - 0.75 * ease.progress((q - middle) as f64 / (last - middle) as f64)
                } else {
                    0.75
                };
                assert!((span.gain_at(q) - expected).abs() < 1e-12);
            }
            cursor = span.end;
        }
    }
    assert_eq!(cursor, reference.format.sample_at(100)?);
    c.undo()?;
    assert_eq!(c.project().clips, reference.clips);
    Ok(())
}

#[test]
fn animated_opacity_multiplies_dissolve_and_gain_uses_audio_lock() -> Test {
    use EditProperty::*;
    use PropertyKind::*;
    let p = Project::multitrack();
    let mut c = Controller::new(p)?;
    let a = ClipId(3);
    let b = ClipId(5);
    let right = |e| edit(b, ClipOpacity, e);
    c.apply(Action::Group(vec![
        Action::Opacity(b, 0.),
        edit(a, ClipOpacity, Set(0, 0.8, Mode::Hold)),
        right(Set(0, 0.5, Mode::Linear)),
        right(Set(10, 1., Mode::Hold)),
    ]))?;
    let cut = c.project().plan(100)?;
    assert_eq!(cut.video[1].opacity, 0.25);
    assert!((cut.video[0].opacity * (1. - cut.video[1].opacity) - 0.4).abs() < 1e-12);
    assert_eq!(c.project().plan(106)?.video[0].opacity, 0.8);
    c.apply(Action::Lock(0, true))?;
    c.apply(edit(b, Gain, Set(0, 0.5, Mode::Smooth)))?;
    assert_eq!(c.project().plan(100)?.audio[0].gain, 0.5);
    assert!(c.apply(right(Insert(12))).is_err());
    c.apply(Action::Group(vec![
        Action::Lock(0, false),
        Action::Lock(1, true),
    ]))?;
    assert!(c.apply(edit(b, Gain, Insert(9))).is_err());
    c.apply(right(Insert(12)))?;
    let mut invalid = c.project().clone();
    invalid.clips[1].linked_audio = None;
    assert!(invalid.validate().is_err());
    Ok(())
}

#[test]
fn hidden_gain_keys_before_zero_survive_trim_move_and_output_resize() -> Test {
    use EditProperty::*;
    use PropertyKind::*;
    let a = ClipId(3);
    let mut c = Controller::new(Project::demo())?;
    c.apply(Action::Group(vec![
        edit(a, Gain, Set(0, 0., Mode::Linear)),
        edit(a, Gain, Set(25, 1., Mode::Smooth)),
        edit(a, ClipOpacity, Set(0, 0.75, Mode::Smooth)),
        Action::Trim(a, 10, 90),
        Action::Move(a, 0),
        Action::SetFormat(640, 360),
    ]))?;
    let plan = c.project().plan(0)?;
    let s = plan.audio[0];
    assert_eq!(s.automation.unwrap().start, -19200);
    assert_eq!(s.gain_at(0), 0.4);
    assert_eq!(plan.video[0].opacity, 0.75);
    assert_eq!(s.source_sample, 19200);
    Ok(())
}

#[test]
fn all_clip_curves_survive_a_split_and_mask_coordinates_survive_resizing() -> Test {
    use EditProperty::*;
    use PropertyKind::*;
    let mut c = Controller::new(Project::motion())?;
    let id = ClipId(3);
    let look = Look {
        mask: MaskShape::Ellipse,
        blend: BlendMode::Multiply,
        anchor_x: 0.25,
        contrast: 0.5,
        temperature: 0.25,
        feather: 0.5,
        invert: true,
        ..Look::default()
    };
    c.apply(Action::Group(vec![
        Action::Look(id, look),
        edit(id, Rotation, Set(10, 0., Mode::Linear)),
        edit(id, Rotation, Set(50, 720., Mode::Smooth)),
        edit(id, MaskX, Set(10, 0., Mode::Linear)),
        edit(id, MaskX, Set(50, 1., Mode::Smooth)),
        edit(id, MaskY, Set(10, 1., Mode::Linear)),
        edit(id, MaskY, Set(50, 0., Mode::Hold)),
        edit(id, ClipOpacity, Set(10, 0.75, Mode::Hold)),
        edit(id, Gain, Set(10, 0.5, Mode::Hold)),
    ]))?;
    let reference = c.project().clone();
    assert_eq!(reference.clips[0].curves.len(), 8);
    let at = reference.plan(20)?;
    assert_eq!(at.video[0].look, at.look);
    assert_eq!(
        at.look,
        Look {
            rotation: 180.,
            mask_x: 0.25,
            mask_y: 0.75,
            pan_x: -48.,
            pan_y: 24.,
            ..look
        }
    );
    assert_eq!((at.video[0].opacity, at.audio[0].gain), (0.75, 0.5));
    let json = serde_json::to_value(&reference).unwrap();
    assert!(json["clips"][0]["curves"]["mask_x"].is_array());
    assert_eq!(serde_json::from_value::<Project>(json).unwrap(), reference);
    c.apply(Action::Split(id, 30))?;
    assert_eq!(c.project().clips[1].curves[&Rotation][0].at, -20);
    for frame in 0..100 {
        assert_eq!(c.project().plan(frame)?.look, reference.plan(frame)?.look);
    }
    c.apply(Action::SetFormat(960, 540))?;
    for frame in 0..100 {
        let before = reference.plan(frame)?.look;
        let after = c.project().plan(frame)?.look;
        assert_eq!(
            after,
            Look {
                pan_x: before.pan_x / 2.,
                pan_y: before.pan_y / 2.,
                ..before
            }
        );
    }
    c.undo()?;
    c.undo()?;
    assert_eq!(c.project().clips, reference.clips);
    Ok(())
}

#[test]
fn visual_properties_respect_video_lock_ranges_and_bezier_extrema() -> Test {
    use EditProperty::*;
    use PropertyKind::*;
    let mut c = Controller::new(Project::demo())?;
    let id = ClipId(3);
    c.apply(Action::Lock(0, true))?;
    for kind in [Rotation, MaskX, MaskY] {
        assert!(c.apply(edit(id, kind, Insert(5))).is_err());
    }
    c.undo()?;
    c.apply(Action::Lock(1, true))?;
    c.apply(Action::Group(vec![
        edit(id, Rotation, Rest(3600.)),
        edit(id, MaskX, Rest(1.)),
        edit(id, MaskY, Rest(0.)),
    ]))?;
    let before = c.project().clone();
    let look = before.plan(0)?.look;
    assert_eq!((look.rotation, look.mask_x, look.mask_y), (3600., 1., 0.));
    let overshoot = Mode::Bezier {
        x1: 0.25,
        x2: 0.75,
        y1: 2.,
        y2: 2.,
    };
    for action in [
        edit(id, Rotation, Rest(3600.1)),
        edit(id, MaskX, Set(10, -0.01, Mode::Linear)),
        edit(id, MaskY, Set(20, 1.01, Mode::Linear)),
        edit(ClipId(7), Rotation, Insert(30)),
        Action::Group(vec![
            edit(id, MaskX, Set(0, 0., overshoot)),
            edit(id, MaskX, Set(10, 1., Mode::Smooth)),
        ]),
    ] {
        assert!(c.apply(action).is_err());
        assert_eq!(c.project(), &before);
    }
    Ok(())
}
