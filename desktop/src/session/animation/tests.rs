//! La même frontière JSON que QML, sans charger de fenêtre ni de médias.
use super::*;

fn send(s: &mut Session, name: &str, data: Value) -> Value {
    serde_json::from_str(&s.handle(name, &data.to_string())).unwrap()
}
fn ok(s: &mut Session, name: &str, data: Value) -> Value {
    let v = send(s, name, data);
    assert_eq!(v["error"], "", "{name} · {}", v["error"]);
    v
}

fn xy(frame: u64, x: f64, y: f64) -> Value {
    json!({"edits":[
        {"id":7,"property":"x","op":"set","frame":frame,"value":x},
        {"id":7,"property":"y","op":"set","frame":frame,"value":y}
    ]})
}

#[test]
fn gestures_project_both_axes_without_publishing_intermediate_keys() {
    let mut s = Session::new();
    ok(&mut s, "motion", json!({}));
    let next = s.snapshot.next_id;
    ok(&mut s, "beginGesture", json!({"id":7,"property":"x"}));
    for n in 1..=4 {
        let v = ok(&mut s, "previewGesture", xy(50, 960. + n as f64, 540.));
        assert_eq!(v["previewCurves"]["x"][1]["id"], next);
        assert_eq!(v["previewCurves"]["y"][1]["id"], next + 1);
        assert_eq!(v["values"]["x"], 960. + n as f64);
        assert_eq!(v["values"]["y"], 540.);
        assert!(v.get("clips").is_none());
        assert_eq!(s.snapshot.revision, 0);
        assert_eq!(s.snapshot.next_id, next);
        assert_eq!(s.presented_project().plan(50).unwrap().layers[0].y, 540.);
    }
    let v = ok(&mut s, "commitGesture", json!({}));
    assert_eq!(v["revision"], 1);
    assert_eq!(s.snapshot.next_id, next + 2);
    assert!(v["previewCurves"].is_null());
    let undo = ok(&mut s, "undo", json!({}));
    assert_eq!(undo["values"]["x"], 960.);
    assert_eq!(undo["values"]["y"], 567.);
    assert_eq!(undo["canUndo"], false);
    assert_eq!(ok(&mut s, "redo", json!({}))["values"]["x"], 964.);
}

#[test]
fn invalid_sample_cannot_commit_a_previous_preview_or_retarget_a_gesture() {
    let mut s = Session::new();
    ok(
        &mut s,
        "beginGesture",
        json!({"id":7,"property":"y","ids":[8]}),
    );
    let movement = |id, dt| json!({"id":7,"property":"y","op":"move","ids":[id],"delta":dt});
    let v = ok(&mut s, "previewGesture", movement(8, 5));
    assert_eq!(v["previewCurves"]["y"][0]["at"], 30);
    for invalid in [movement(9, 5), movement(8, 50), xy(50, 100., 100.)] {
        let v = send(&mut s, "previewGesture", invalid);
        assert_ne!(v["error"], "");
        assert_eq!(v["gesturing"], true);
        assert_eq!(v["values"]["y"], 567.);
        assert!(v["previewCurves"].is_null());
    }
    ok(&mut s, "commitGesture", json!({}));
    assert!(!s.controller.can_undo());
    for (cmd, arg) in [
        ("seek", json!({"frame":51})),
        ("selectClip", json!({"id":5})),
        ("motion", json!({})),
    ] {
        ok(&mut s, "beginGesture", json!({"id":7,"property":"y"}));
        let at = s.frame;
        ok(&mut s, "previewGesture", xy(at, 500., 550.));
        ok(&mut s, cmd, arg);
        assert_ne!(send(&mut s, "commitGesture", json!({}))["error"], "");
        assert_eq!(s.snapshot.revision, 0);
    }
}

#[test]
fn instance_projects_hidden_keys_but_cannot_move_or_clear_them() {
    let mut s = Session::new();
    let v = ok(&mut s, "nest", json!({"ids":[7]}));
    let id = v["instances"][0]["id"].clone();
    ok(&mut s, "trim", json!({"id":id,"start":35,"end":175}));
    ok(&mut s, "move", json!({"id":id,"start":0}));
    let v = ok(&mut s, "openInstance", json!({"id":id}));
    assert_eq!(v["titles"][0]["curves"]["y"][0]["at"], -10);
    assert_eq!(v["titles"][0]["keys"][1]["at"], 40);
    ok(&mut s, "seek", json!({"frame":15}));
    for edit in [
        json!({"op":"clear","frame":15}),
        json!({"op":"remove","ids":[8]}),
        json!({"op":"mode","ids":[8],"mode":"linear"}),
        json!({"op":"move","ids":[9],"delta":-41}),
    ] {
        let mut data = edit;
        data["id"] = json!(7);
        data["property"] = json!("y");
        let v = send(&mut s, "editProperty", data);
        assert_ne!(v["error"], "");
        assert_eq!(v["values"]["y"], 567.);
    }
    let revision = s.snapshot.revision;
    ok(&mut s, "beginGesture", json!({"id":7,"property":"y"}));
    let v = ok(&mut s, "previewGesture", xy(15, 600., 375.));
    assert_eq!(v["previewCurves"]["y"][1]["at"], 15);
    let v = ok(&mut s, "commitGesture", json!({}));
    assert_eq!(v["revision"], revision + 1);
    let plan = s.snapshot.plan(15).unwrap();
    assert_eq!((plan.layers[0].x, plan.layers[0].y), (600., 375.));
}

#[test]
fn clip_split_rebases_keys_and_clears_an_obsolete_selection_on_undo() {
    let mut s = Session::new();
    ok(&mut s, "motion", json!({}));
    let v = ok(&mut s, "split", json!({"frame":50}));
    assert_eq!(v["clips"][1]["curves"]["zoom"][0]["at"], 25);
    let id = &v["selectedClip"];
    let left_key = &v["clips"][0]["curves"]["zoom"][1]["id"];
    let bad = send(
        &mut s,
        "editProperty",
        json!({"id":id,"property":"zoom","op":"remove","ids":[left_key]}),
    );
    assert_ne!(bad["error"], "");
    ok(&mut s, "undo", json!({}));
    assert_eq!(s.clip, ClipId(0));
    let stale = send(
        &mut s,
        "editProperty",
        json!({"id":3,"property":"zoom","op":"set","value":2,"frame":50}),
    );
    assert_ne!(stale["error"], "");
    ok(&mut s, "selectClip", json!({"id":3}));
    ok(&mut s, "lock", json!({"index":0,"locked":true}));
    let locked = send(&mut s, "beginGesture", json!({"id":3,"property":"pan_x"}));
    assert_eq!(locked["gesturing"], false);
    assert_ne!(locked["error"], "");
}

#[test]
fn clip_mix_keys_and_stretch_respect_local_time_and_separate_locks() {
    let mut s = Session::new();
    ok(&mut s, "multitrack", json!({}));
    ok(&mut s, "selectClip", json!({"id":10}));
    let v = ok(
        &mut s,
        "editProperty",
        json!({"id":10,"op":"insert","property":"gain","frame":50}),
    );
    let id = v["clips"][2]["curves"]["gain"][0]["id"].clone();
    assert_eq!(v["values"]["gain"], 0.5);
    assert_eq!(v["values"]["clip_opacity"], 0.45);
    let stretched = ok(
        &mut s,
        "editProperty",
        json!({"id":10,"property":"gain","op":"stretch","ids":[id],"frame":40,"num":2,"den":1}),
    );
    assert_eq!(stretched["clips"][2]["curves"]["gain"][0]["at"], 60);
    ok(
        &mut s,
        "setTrack",
        json!({"id":2,"patch":{"locked_audio":true}}),
    );
    let refused = send(
        &mut s,
        "editProperty",
        json!({"id":10,"property":"gain","op":"set","frame":50,"value":0.2}),
    );
    assert_ne!(refused["error"], "");
    ok(
        &mut s,
        "editProperty",
        json!({"id":10,"property":"clip_opacity","op":"set","frame":50,"value":0.35}),
    );
}

#[test]
fn mask_position_gesture_and_rotation_preserve_the_other_track() {
    let mut s = Session::new();
    ok(&mut s, "multitrack", json!({}));
    ok(&mut s, "selectClip", json!({"id":10}));
    ok(&mut s, "seek", json!({"frame":80}));
    let v = ok(
        &mut s,
        "look",
        json!({"id":10,"look":{"mask":"ellipse","blend":"screen","feather":0.2,"anchor_x":0.25}}),
    );
    assert_eq!(v["values"]["mask_x"], 0.5);
    assert_eq!(v["clips"][2]["look"]["blend"], "screen");
    ok(&mut s, "beginGesture", json!({"id":10,"property":"mask_x"}));
    let preview = ok(
        &mut s,
        "previewGesture",
        json!({"edits":[
            {"id":10,"op":"set","property":"mask_x","frame":80,"value":0.6},
            {"id":10,"op":"set","property":"mask_y","frame":80,"value":0.3}
        ]}),
    );
    assert_eq!(preview["values"]["mask_y"], 0.3);
    let done = ok(&mut s, "commitGesture", json!({}));
    assert_eq!(done["values"]["mask_x"], 0.6);
    assert_eq!(done["clips"][0]["look"]["mask"], "none");
    let undo = ok(&mut s, "undo", json!({}));
    assert_eq!(undo["values"]["mask_x"], 0.5);
    assert_eq!(undo["values"]["mask_y"], 0.5);
    ok(
        &mut s,
        "editProperty",
        json!({"id":10,"property":"rotation","op":"insert","frame":80}),
    );
    let turned = ok(
        &mut s,
        "editProperty",
        json!({"id":10,"property":"rotation","op":"set","frame":80,"value":725.0}),
    );
    assert_eq!(turned["values"]["rotation"], 725.0);
    assert_eq!(turned["clips"][2]["curves"]["rotation"][0]["at"], 80);
}

#[test]
fn nested_shape_uses_local_time_and_survives_an_independent_copy() {
    let mut s = Session::new();
    let v = ok(&mut s, "nest", json!({"ids":[7]}));
    let instance = v["instances"][0]["id"].clone();
    ok(&mut s, "trim", json!({"id":instance,"start":35,"end":175}));
    ok(&mut s, "move", json!({"id":instance,"start":0}));
    ok(&mut s, "openInstance", json!({"id":instance}));
    ok(&mut s, "seek", json!({"frame":15}));
    let v = ok(&mut s, "addShape", json!({"kind":"bezier","text":"Courbe"}));
    let id = v["selectedTitle"].clone();
    assert_eq!(v["titles"][1]["graphic"]["kind"], "bezier");
    assert_eq!(v["titles"][1]["start"], 15);
    assert_eq!(v["titles"][1]["end"], 140);
    let mut style = v["titles"][1]["graphic"].clone();
    style["fill"] = json!([8, 90, 120]);
    style["aspect"] = json!(1.7);
    style["path"][1] = json!([0.3, 0.2]);
    ok(&mut s, "graphic", json!({"id":id,"graphic":style}));
    let v = ok(
        &mut s,
        "editProperty",
        json!({"id":id,"property":"size","op":"insert","frame":20}),
    );
    assert_eq!(v["titles"][1]["curves"]["size"][0]["at"], 20);
    assert_eq!(
        s.snapshot.plan(15).unwrap().layers[1].graphic.fill,
        [8, 90, 120]
    );
    ok(&mut s, "up", json!({}));
    let v = ok(
        &mut s,
        "duplicateInstance",
        json!({"id":instance,"start":25}),
    );
    let other = v["instances"][1]["id"].clone();
    ok(&mut s, "independent", json!({"id":other}));
    let v = ok(&mut s, "openInstance", json!({"id":other}));
    assert_eq!(v["titles"][1]["graphic"], style);
    assert_eq!(v["titles"][1]["start"], 40);
}

#[test]
fn reverse_then_reset_only_the_right_fragment_keeps_its_material() {
    let mut s = Session::new();
    ok(&mut s, "multitrack", json!({}));
    ok(
        &mut s,
        "speed",
        json!({"id":10,"keys":[{"at":0,"rate":-100}],"reverseFromEnd":true}),
    );
    ok(&mut s, "split", json!({"frame":80,"track":2}));
    let clips = s.snapshot.track_clips(gm_core::TrackId(2));
    assert_eq!(clips.len(), 2);
    let id = clips[1].id;
    let before = clips[1].picture_at(139).unwrap();
    let left = clips[0].clone();
    assert_eq!(before, 5);
    ok(
        &mut s,
        "speed",
        json!({"id":id,"keys":[],"restoreFromEnd":true}),
    );
    let clips = s.snapshot.track_clips(gm_core::TrackId(2));
    assert_eq!(clips[0], left);
    assert_eq!(clips[1].picture_at(80).unwrap(), before);
    assert_eq!(clips[1].picture_at(139).unwrap(), 64);
    ok(&mut s, "undo", json!({}));
    assert_eq!(
        s.snapshot.track_clips(gm_core::TrackId(2))[1]
            .picture_at(80)
            .unwrap(),
        64
    );
}

#[test]
fn variant_commands_are_durable_and_reject_outdated_frames() {
    let mut s = Session::new();
    let screen = ok(&mut s, "multitrack", json!({}));
    let select = json!({"width":1080,"height":1920});
    let view = ok(&mut s, "selectVariant", select.clone());
    assert_eq!(view["format"], screen["format"]);
    assert_eq!(view["outputFormat"]["height"], 1920);
    assert_eq!(view["variant"]["keys"], json!([]));
    let stamp = json!({"frame":50,"x":0.2,"y":0.7,"zoom":1.2,
                       "baseRevision":view["revision"],"baseSession":view["session"]});
    let keyed = ok(&mut s, "setFraming", stamp.clone());
    assert_eq!(keyed["framing"]["x"], 0.2);
    assert_ne!(send(&mut s, "setFraming", stamp)["error"], "");
    assert_ne!(
        send(&mut s, "selectVariant", json!({"width":4}))["error"],
        ""
    );
    let cleared = ok(&mut s, "clearFraming", json!({"frame":50}));
    assert_eq!(cleared["framing"]["zoom"], 1.);
    ok(&mut s, "undo", json!({}));
    let source = ok(&mut s, "selectVariant", json!({}));
    assert!(source["variant"].is_null());
    assert_eq!(source["variants"].as_array().unwrap().len(), 1);
    assert_eq!(
        ok(&mut s, "selectVariant", select)["variant"],
        keyed["variant"]
    );
    assert_eq!(
        ok(&mut s, "deleteVariant", json!({}))["variants"],
        json!([])
    );
    assert_eq!(ok(&mut s, "undo", json!({}))["variant"], keyed["variant"]);
}

#[test]
fn nested_tracks_route_keys_and_cuts_to_the_selected_occurrence() {
    let mut s = Session::new();
    ok(&mut s, "motion", json!({}));
    let group = ok(&mut s, "nestSequence", json!({}));
    assert_eq!(group["clips"], json!([]));
    let first = &group["instances"][0];
    assert_eq!(first["audiovisual"], true);
    let linked = ok(
        &mut s,
        "duplicateInstance",
        json!({"id":first["id"], "start":120}),
    );
    let second = &linked["instances"][1];
    let id = second["id"].as_u64().unwrap();
    assert_eq!(second["count"], 2);
    ok(&mut s, "gain", json!({"id":id, "gain":0.5}));
    ok(&mut s, "seek", json!({"frame":170}));
    let child = ok(&mut s, "openInstance", json!({"id":id}));
    assert_eq!(child["localFrame"], 50);
    assert_eq!(child["clips"][0]["start"], 120);
    assert_eq!(child["clips"][0]["end"], 220);
    assert_eq!(child["values"]["zoom"], 1.1);
    assert_eq!(child["tracks"].as_array().unwrap().len(), 1);
    let clip = child["clips"][0]["id"].clone();
    ok(&mut s, "selectClip", json!({"id":clip}));
    ok(
        &mut s,
        "editProperty",
        json!({"id":clip,"op":"set","property":"zoom","frame":170,"value":1.3}),
    );
    for n in [50, 170] {
        let plan = s.snapshot.plan(n).unwrap();
        assert_eq!(plan.video.last().unwrap().look.zoom, 1.3);
    }
    let cut = ok(&mut s, "split", json!({"frame":180,"track":1}));
    assert_eq!(cut["clips"][1]["start"], 180);
    let root = ok(&mut s, "up", json!({}));
    assert_eq!(root["clips"], json!([]));
    assert_eq!(root["instances"][1]["gain"], 0.5);
    ok(&mut s, "independent", json!({"id":id}));
    let child = ok(&mut s, "openInstance", json!({"id":id}));
    let other = &child["clips"][0]["id"];
    assert_ne!(other, &clip);
    ok(&mut s, "selectClip", json!({"id":other}));
    ok(
        &mut s,
        "editProperty",
        json!({"id":other,"op":"set","property":"zoom","frame":170,"value":1.7}),
    );
    assert_eq!(s.snapshot.plan(50).unwrap().video[0].look.zoom, 1.3);
    assert_eq!(
        s.snapshot
            .plan(170)
            .unwrap()
            .video
            .last()
            .unwrap()
            .look
            .zoom,
        1.7
    );
    ok(&mut s, "undo", json!({}));
    assert_eq!(
        s.snapshot
            .plan(170)
            .unwrap()
            .video
            .last()
            .unwrap()
            .look
            .zoom,
        1.3
    );
}

#[test]
fn split_instance_projects_hidden_frames_without_retiming_audio() {
    let mut s = Session::new();
    ok(&mut s, "multitrack", json!({}));
    let base = s.snapshot.plan(80).unwrap();
    let v = ok(&mut s, "nestSequence", json!({}));
    let cut = ok(
        &mut s,
        "splitInstance",
        json!({"id":v["instances"][0]["id"],"frame":60}),
    );
    let id = cut["instances"][1]["id"].clone();
    let right = ok(&mut s, "openInstance", json!({"id":id}));
    assert_eq!(right["clips"][0]["start"], 60);
    assert_eq!(right["clips"][0]["source_in"], 60);
    assert_eq!(right["clips"][2]["start"], 60);
    let now = s.snapshot.plan(80).unwrap();
    assert_eq!(now.audio.len(), base.audio.len());
    for (a, b) in now.audio.iter().zip(&base.audio) {
        assert_eq!(
            (a.start, a.end, a.source_sample),
            (b.start, b.end, b.source_sample)
        );
    }
    let top = &right["clips"][2];
    assert_eq!(top["hidden_head"], 20);
    assert_eq!(top["source_in"], 25);
    assert_ne!(
        send(&mut s, "slip", json!({"id":10,"sourceIn":19}))["error"],
        ""
    );
    let edited = ok(&mut s, "slip", json!({"id":10,"sourceIn":26}));
    assert_eq!(edited["clips"][2]["source_in"], 26);
    assert_eq!(s.scope().clips[2].source_in, 6);
    ok(&mut s, "undo", json!({}));
    let reversed = ok(
        &mut s,
        "speed",
        json!({"id":10,"reverseFromEnd":true,"keys":[{"at":0,"rate":-100}]}),
    );
    assert_eq!(reversed["clips"][2]["speed"][0]["at"], -20);
    assert_eq!(s.scope().clips[2].picture_at(60).unwrap(), 84);
    ok(
        &mut s,
        "speed",
        json!({"id":10,"restoreFromEnd":true,"keys":[]}),
    );
    assert_eq!(s.scope().clips[2].picture_at(60).unwrap(), 25);
    ok(&mut s, "split", json!({"frame":80,"track":2}));
    let sequence = s.scope();
    assert_eq!(
        sequence
            .clips
            .iter()
            .filter(|c| c.track == TrackId(2))
            .count(),
        2
    );
    assert!(s.snapshot.clips.is_empty());
    assert_ne!(
        send(&mut s, "split", json!({"frame":55,"track":1}))["error"],
        ""
    );
}

#[test]
fn transformed_parent_maps_handles_and_inverse_to_the_same_frame_plan() {
    let mut s = Session::new();
    ok(&mut s, "motion", json!({}));
    ok(
        &mut s,
        "graphic",
        json!({"id":7,"graphic":{"kind":"null","scale_x":2.,"rotation":90.}}),
    );
    ok(
        &mut s,
        "addShape",
        json!({"kind":"rectangle","text":"Repère"}),
    );
    let id = s.title;
    let v = ok(
        &mut s,
        "graphic",
        json!({"id":id, "graphic":{"kind":"rectangle","parent":7,"anchor_x":25.,"rotation":30.}}),
    );
    let values = &v["values"];
    let frame = s.snapshot.plan(50).unwrap();
    let layer = frame.layers.iter().find(|l| l.id == id).unwrap();
    assert_eq!(
        v["bounds"],
        json!(gm_composite::title_bounds(layer, frame.format.width).unwrap())
    );
    assert_eq!(values["world_x"], layer.x);
    assert_eq!(values["world_y"], layer.y);
    assert!((values["pivot_x"].as_f64().unwrap() - layer.x - 25. * layer.basis[0]).abs() < 1e-8);
    let inverse = &values["parent_inverse"];
    for (i, want) in [0., 0.5, -1., 0.].iter().enumerate() {
        assert!((inverse[i].as_f64().unwrap() - want).abs() < 1e-9);
    }
    let y = values["y"].as_f64().unwrap();
    let moved = ok(
        &mut s,
        "editProperty",
        json!({"id":id,"op":"set","property":"y","value":y-20.,"frame":50}),
    );
    assert!((moved["values"]["world_x"].as_f64().unwrap() - layer.x - 20.).abs() < 1e-6);
    assert!((moved["values"]["world_y"].as_f64().unwrap() - layer.y).abs() < 1e-6);
}

fn open_cut(s: &mut Session, frame: u64, right: bool) -> Value {
    let v = ok(s, "nestSequence", json!({}));
    let v = ok(
        s,
        "splitInstance",
        json!({"id":v["instances"][0]["id"],"frame":frame}),
    );
    ok(
        s,
        "openInstance",
        json!({"id":v["instances"][usize::from(right)]["id"]}),
    )
}

#[test]
fn ripple_only_consumes_the_visible_part_and_is_undone_in_one_step() {
    let mut s = Session::new();
    ok(&mut s, "demo", json!({}));
    let visible = open_cut(&mut s, 60, true);
    assert_eq!(visible["scopeStart"], 60);
    assert_eq!(visible["clips"][0]["ripple_count"], 1);
    let initial = s.scope().clips.to_vec();
    let before = s.snapshot.revision;
    let left = s.snapshot.plan(59).unwrap();
    ok(&mut s, "remove", json!({"id":3,"ripple":true}));
    assert_eq!(s.snapshot.revision, before + 1);
    let scope = s.scope();
    assert_eq!(scope.clips.len(), 2);
    assert_eq!((scope.clips[0].start, scope.clips[0].end), (0, 60));
    assert_eq!((scope.clips[1].start, scope.clips[1].end), (60, 160));
    assert_eq!(s.snapshot.plan(59).unwrap().audio, left.audio);
    assert_eq!(s.snapshot.plan(60).unwrap().video[0].asset, AssetId(2));
    ok(&mut s, "undo", json!({}));
    assert_eq!(s.scope().clips, initial);
    ok(
        &mut s,
        "trim",
        json!({"id":3,"start":65,"end":100,"ripple":true}),
    );
    let scope = s.scope();
    assert_eq!(scope.clips.len(), 3);
    assert_eq!(
        (
            scope.clips[1].start,
            scope.clips[1].end,
            scope.clips[1].source_in
        ),
        (60, 95, 65)
    );
    assert_eq!(scope.clips[2].start, 95);
    assert_eq!(s.snapshot.plan(59).unwrap().audio, left.audio);
    ok(&mut s, "undo", json!({}));
    assert_eq!(s.scope().clips, initial);
}

#[test]
fn overwrite_cannot_cross_the_instance_end_and_delete_preserves_the_hidden_tail() {
    let mut s = Session::new();
    ok(&mut s, "demo", json!({}));
    let view = open_cut(&mut s, 60, false);
    assert_eq!(view["scopeEnd"], 60);
    assert_eq!(view["clips"][0]["ripple_count"], 2);
    let before = s.snapshot.clone();
    for mode in ["free", "ripple", "overwrite"] {
        let v = send(
            &mut s,
            "insert",
            json!({"mode":mode,"id":2,"start":50,"sourceIn":0,"duration":20}),
        );
        assert!(v["error"].as_str().unwrap().contains("instance"));
        assert_eq!(s.snapshot, before);
    }
    ok(&mut s, "remove", json!({"id":3,"ripple":false}));
    assert!(s.snapshot.plan(59).unwrap().video.is_empty());
    assert_eq!(s.snapshot.plan(60).unwrap().video[0].source_frame, 60);
    assert_eq!(
        s.snapshot.plan(60).unwrap().audio[0].source_sample,
        60 * 1920
    );
    ok(&mut s, "undo", json!({}));
    ok(
        &mut s,
        "insert",
        json!({"mode":"overwrite","id":2,"start":50,"sourceIn":0,"duration":10}),
    );
    assert_eq!(s.snapshot.plan(59).unwrap().video[0].asset, AssetId(2));
    assert_eq!(s.snapshot.plan(60).unwrap().video[0].source_frame, 60);
}

#[test]
fn nested_audio_and_transition_visuals_follow_the_uncropped_clip() {
    let mut s = Session::new();
    ok(&mut s, "multitrack", json!({}));
    ok(&mut s, "audioOffset", json!({"id":10,"samples":19200}));
    let right = open_cut(&mut s, 60, true);
    let top = &right["clips"][2];
    assert_eq!(top["audio_start"], 60.);
    assert_eq!(top["audio_end"], 150.);
    assert_eq!(top["sound_in"], 15.);
    ok(&mut s, "up", json!({}));
    let nested = s.snapshot.instances[1].id;
    let v = ok(&mut s, "splitInstance", json!({"id":nested,"frame":142}));
    let v = ok(
        &mut s,
        "openInstance",
        json!({"id":v["instances"][2]["id"]}),
    );
    assert_eq!(
        v["audioOnly"],
        json!([{"asset":2,"track":2,"start":142.,"end":150.}])
    );
    assert!(
        s.snapshot
            .plan(142)
            .unwrap()
            .audio
            .iter()
            .any(|a| a.source_sample == 97 * 1920)
    );
    ok(&mut s, "multitrack", json!({}));
    let tail = open_cut(&mut s, 104, true);
    assert_eq!(tail["clips"][0]["transition_in"], 12);
    assert_eq!(tail["clips"][0]["hidden_head"], 4);
    ok(&mut s, "demo", json!({}));
    ok(
        &mut s,
        "speed",
        json!({"id":3,"keys":[{"at":50,"rate":-100}]}),
    );
    let v = open_cut(&mut s, 60, true);
    assert_eq!(v["clips"][0]["speed"][0]["at"], -10);
    assert_eq!(v["clips"][0]["reverse_from_end"], false);
    ok(&mut s, "speed", json!({"id":3,"keys":[]}));
    assert_eq!(s.scope().clips[0].picture_at(60).unwrap(), 60);
}
