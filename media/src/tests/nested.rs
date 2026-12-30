//! Séquences audiovisuelles de schéma 5. Deux entrées FFV1/PCM locales,
//! mêmes pixels et mêmes trames que les montages à plat, sans film brut.
use super::*;
use gm_core::{Action::*, Controller, Key, KeyId, Mode, PropertyKind, SpeedKey};
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::ops::Range;

fn impulses(block: &[i16]) -> Vec<(usize, [i16; 2])> {
    block
        .as_chunks::<2>()
        .0
        .iter()
        .copied()
        .enumerate()
        .filter(|&(_, pair)| pair != [0, 0])
        .collect()
}

#[test]
fn nested_ntsc_shift_uses_absolute_phase_on_real_pcm() -> Result<(), String> {
    let dir = Temp::new();
    let (mut original, raw) = speed::ramp(&dir)?;
    original.clips[0].audio_offset = 17;
    let mut editor = Controller::new(original.clone())?;
    editor.apply(NestSequence)?;
    let first = editor.project().instances[0];
    editor.apply(Split(first.id, 8))?;
    let second = editor.project().instances[1];
    editor.apply(DuplicateInstance(second.id, 39))?;
    let p = editor.project();

    // L'instance débute à l'image 39 au temps local 8. À 30000/1001,
    // plancher(39 × 1601,6) − plancher(31 × 1601,6) vaut 12813.
    // Repartir du seul temps local donnerait 12812, une trame trop tôt.
    let start = 12_813usize - 17;
    let stop = 46 * 8008 / 5 - 31 * 8008 / 5 - 17;
    assert_eq!(p.plan(39)?.audio[0].source_sample, start as u64);
    let path = dir.0.join("phase.mkv");
    export(p, 39..46, &path, &RUNNING, |_| {})?;
    let pcm = decode(&path, &["-map", "0:a", "-f", "s16le"]);
    assert!(pcm == raw[start * 4..stop * 4]);
    let video = decode(
        &path,
        &[
            "-map",
            "0:v",
            "-fps_mode",
            "passthrough",
            "-pix_fmt",
            "bgra",
            "-f",
            "rawvideo",
        ],
    );
    let mut reference = Renderer::new();
    let size = pixel_bytes(&original.format)?;
    assert_eq!(video.len(), 7 * size);
    for (n, frame) in (8..15).enumerate() {
        let flat = reference.render(&original, &original.plan(frame)?)?;
        assert!(
            flat == video[n * size..(n + 1) * size],
            "temps local {frame}"
        );
    }
    Ok(())
}

#[test]
fn nested_real_media_split_shared_edits_and_independent_copy_export() -> Result<(), String> {
    let dir = Temp::new();
    let mut flat = reduced(Project::multitrack());
    attach_media(&mut flat, &dir)?;
    let title = flat.titles[0].id;
    let audio = flat.clips[1].linked_audio.unwrap();
    let mut editor = Controller::new(flat.clone())?;
    editor.apply(NestSequence)?;
    let original = editor.project().instances[0];
    editor.apply(Split(original.id, 100))?;
    let right = editor.project().instances[1];
    assert_eq!(right.source_in, 100);
    assert_eq!(right.composition, original.composition);

    // Deux occurrences au même instant, chacune à une phase distincte du
    // même fichier. À 45, celle en surimpression est à l'image locale 100.
    editor.apply(DuplicateInstance(right.id, 45))?;
    let overlay = editor.project().instances[2];
    editor.apply(Gain(overlay.id, 0.5))?;
    {
        let project = editor.project();
        let plan = project.plan(45)?;
        assert_eq!(plan.video.len(), 5);
        assert_eq!(plan.video[0].source_frame, 45);
        assert_eq!(plan.video[2].source_frame, 100);
        assert_eq!(
            plan.video
                .iter()
                .map(|v| v.clip)
                .collect::<HashSet<_>>()
                .len(),
            5
        );
        assert_eq!(
            plan.audio
                .iter()
                .map(|s| s.track)
                .collect::<HashSet<_>>()
                .len(),
            4
        );
        let mut monitor = Renderer::new();
        monitor.render(project, &plan)?;
        let mixed = monitor.audio(project, &plan)?;
        assert_eq!(impulses(&mixed), [(0, [4096, -4096]), (240, [4096, -4096])]);
        assert_eq!((monitor.pictures.len(), monitor.sounds.len()), (5, 4));
    }
    editor.undo()?;
    editor.undo()?;
    editor.apply(DuplicateInstance(right.id, 200))?;
    let copy = editor.project().instances[2];
    editor.apply(Gain(copy.id, 0.5))?;
    let local = |action| InSequence(original.composition, Box::new(action));
    editor.apply(local(Group(vec![
        Gain(audio, 0.5),
        Text(title, "LIÉ".into()),
    ])))?;
    {
        let project = editor.project();
        let mut monitor = Renderer::new();
        let a = project.plan(100)?;
        let b = project.plan(200)?;
        assert!(monitor.render(project, &a)? == monitor.render(project, &b)?);
        assert_eq!(impulses(&monitor.audio(project, &a)?), [(0, [4096, -4096])]);
        assert_eq!(impulses(&monitor.audio(project, &b)?), [(0, [2048, -2048])]);
    }

    editor.apply(MakeIndependent(copy.id))?;
    editor.apply(local(Group(vec![
        Gain(audio, 1.),
        Text(title, flat.titles[0].text.clone()),
    ])))?;
    let bytes = serde_json::to_vec(editor.project()).unwrap();
    let project: Project = serde_json::from_slice(&bytes).unwrap();
    project.validate()?;
    assert_eq!(project.schema, gm_core::PROJECT_SCHEMA);
    assert_ne!(project.instances[2].composition, original.composition);
    assert_eq!(project.plan(200)?.layers[0].text, "LIÉ");

    // L'oracle de la copie est un deuxième montage à plat construit à
    // partir de la source initiale, sans appeler le parcours des instances.
    let mut detached = flat.clone();
    detached.titles[0].text = "LIÉ".into();
    detached.clips[1].gain = 0.5;
    for clip in &mut detached.clips {
        clip.gain *= 0.5;
    }
    detached.validate()?;
    let path = dir.0.join("séquences.mkv");
    let range = 44..205;
    preflight(&project, &path, range.clone(), &RUNNING)?;
    assert!(!path.exists());
    export(&project, range.clone(), &path, &RUNNING, |_| {})?;
    let sound = decode(&path, &["-map", "0:a", "-f", "s16le"]);
    assert_eq!(sound.len(), (range.end - range.start) as usize * 1920 * 4);
    let mut cmd = ffmpeg();
    local_input(&mut cmd, fs::File::open(&path).unwrap());
    cmd.args([
        "-map",
        "0:v",
        "-fps_mode",
        "passthrough",
        "-pix_fmt",
        "bgra",
        "-f",
        "rawvideo",
        "pipe:1",
    ]);
    let mut frames = Process::reader(&mut cmd, "Contrôle FFV1 des séquences")?;
    let mut pixels = vec![0; pixel_bytes(&flat.format)?];
    let mut reference = Renderer::new();
    for (offset, frame) in range.enumerate() {
        let (source, local) = if frame < 200 {
            (&flat, frame)
        } else {
            (&detached, frame - 100)
        };
        let plan = source.plan(local)?;
        frames.exact(&mut pixels, &RUNNING)?;
        assert!(pixels == reference.render(source, &plan)?, "image {frame}");
        let pcm = reference.audio(source, &plan)?;
        let start = offset * 1920 * 4;
        assert!(
            pcm.iter()
                .flat_map(|x| x.to_le_bytes())
                .eq(sound[start..start + 1920 * 4].iter().copied()),
            "PCM {frame}"
        );
        match frame {
            45 => assert_eq!(impulses(&pcm), [(240, [4096, -4096])]),
            100 => assert_eq!(impulses(&pcm), [(0, [8192, -8192])]),
            200 => assert_eq!(impulses(&pcm), [(0, [2048, -2048])]),
            _ => assert!(impulses(&pcm).is_empty()),
        }
    }
    assert_eq!(frames.read(&mut [0u8], &RUNNING)?, 0);
    frames.finish(&RUNNING)
}

fn files(dir: &Path) -> BTreeSet<OsString> {
    fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect()
}

fn reject_export(project: &Project, path: &Path, range: Range<u64>, detail: &str) -> String {
    let dir = path.parent().unwrap();
    let entries = files(dir);
    let refusal = preflight(project, path, range.clone(), &RUNNING).unwrap_err();
    assert!(refusal.contains(detail), "{refusal}");
    assert_eq!(files(dir), entries);
    let mut started = false;
    let error = export(project, range, path, &RUNNING, |_| started = true).unwrap_err();
    assert_eq!(error, refusal);
    assert!(!started && !path.exists());
    assert_eq!(files(dir), entries, "aucun fichier partiel attendu");
    refusal
}

fn reject_missing_sound(project: &Project, path: &Path, detail: &str) {
    let refusal = reject_export(project, path, 250..251, detail);
    assert!(refusal.contains(&project.assets[1].name), "{refusal}");
}

fn checked_export(project: &Project, path: &Path, range: Range<u64>) -> Result<(), String> {
    let dir = path.parent().unwrap();
    let entries = files(dir);
    let count = range.end - range.start;
    preflight(project, path, range.clone(), &RUNNING)?;
    assert_eq!(files(dir), entries);
    let mut sent = 0;
    export(project, range, path, &RUNNING, |n| sent = n)?;
    assert_eq!(sent, count);
    assert!(path.is_file());
    Ok(())
}

fn hold(id: u64, at: i64, value: f64) -> Key {
    Key {
        id: KeyId(id),
        at,
        value,
        mode: Mode::Hold,
    }
}

#[test]
fn nested_glyph_requires_both_matte_time_and_visible_title() -> Result<(), String> {
    let dir = Temp::new();
    let mut p = compact();
    let mut mask = p.titles[0].clone();
    mask.id = ClipId(10);
    mask.graphic.kind = gm_core::GraphicKind::Rectangle;
    mask.curves.clear();
    mask.start = 10;
    mask.end = 14;
    let target = &mut p.titles[0];
    target.graphic.matte = Some(mask.id);
    target.text = "\u{10ffff}".into();
    target.curves.insert(
        PropertyKind::Opacity,
        vec![hold(11, 0, 1.), hold(12, 10, 0.), hold(13, 12, 1.)],
    );
    p.next_id = 14;
    p.titles.push(mask);
    let mut editor = Controller::new(p)?;
    editor.apply(NestSequence)?;
    editor.apply(Split(editor.project().instances[0].id, 8))?;
    editor.apply(DuplicateInstance(editor.project().instances[1].id, 250))?;
    let p = editor.project();
    // Le temps local de la copie démarre à 8. Son cache agit de 252 à
    // 256 (exclu), mais l'opacité ne redevient positive qu'à 254.
    assert!(p.plan(251)?.layers.is_empty());
    assert_eq!(p.plan(252)?.layers[0].opacity, 0.);
    assert_eq!(p.plan(254)?.layers[0].opacity, 1.);
    assert!(p.plan(256)?.layers.is_empty());
    checked_export(p, &dir.0.join("avant.mkv"), 251..254)?;
    reject_export(p, &dir.0.join("glyphe.mkv"), 254..255, "Glyphe absent");
    checked_export(p, &dir.0.join("après.mkv"), 256..257)
}

#[test]
fn hidden_offline_picture_only_requires_pcm_after_freeze_and_zero_gain() -> Result<(), String> {
    let dir = Temp::new();
    let mut p = compact();
    p.clips.truncate(1);
    p.tracks[0].hidden = true;
    p.assets[0].path = Some(dir.0.join("original.mkv"));
    let c = &mut p.clips[0];
    c.audio_offset = 240;
    c.speed = vec![SpeedKey { at: 0, rate: 0 }, SpeedKey { at: 4, rate: 100 }];
    c.curves.insert(
        PropertyKind::Gain,
        vec![hold(10, 0, 1.), hold(11, 4, 0.), hold(12, 6, 1.)],
    );
    p.next_id = 13;
    let mut editor = Controller::new(p)?;
    editor.apply(NestSequence)?;
    let p = editor.project();
    assert!(p.plan(3)?.audio.is_empty());
    assert_eq!(p.plan(5)?.audio[0].gain, 0.);
    let resumed = p.plan(6)?;
    let audible = resumed.audio.iter().find(|s| s.gain > 0.).unwrap();
    assert_eq!(audible.start, resumed.audio_start + 240);
    let output = dir.0.join("silence.mkv");
    checked_export(p, &output, 0..6)?;
    let pcm = decode(&output, &["-map", "0:a", "-f", "s16le"]);
    assert_eq!(pcm.len(), 6 * 1920 * 4);
    assert!(pcm.iter().all(|sample| *sample == 0));
    reject_export(p, &dir.0.join("reprise.mkv"), 6..7, "indisponible");
    Ok(())
}

#[test]
fn muted_offline_picture_respects_opacity_in_signed_dissolve_handles() -> Result<(), String> {
    let dir = Temp::new();
    let mut p = compact();
    p.assets[1].path = Some(dir.0.join("manquant.mkv"));
    p.tracks[0].muted = true;
    p.clips[0].transition = 12;
    p.clips[1].curves.insert(
        PropertyKind::ClipOpacity,
        vec![
            hold(10, -6, 1.),
            hold(11, -5, 0.),
            hold(12, -3, 1.),
            hold(13, 0, 0.),
        ],
    );
    p.next_id = 14;
    p.validate()?;
    // À 94, le poids du raccord est nul. À 95 et 96, seule la courbe
    // annule la contribution. À 97, la source précède encore son entrée.
    for frame in 94..97 {
        assert_eq!(p.plan(frame)?.video[1].opacity, 0.);
    }
    assert_eq!(p.plan(97)?.video[1].opacity, 0.25);
    checked_export(&p, &dir.0.join("entrée.mkv"), 94..97)?;
    reject_export(&p, &dir.0.join("réserve.mkv"), 97..98, "indisponible");
    for key in p.clips[1]
        .curves
        .get_mut(&PropertyKind::ClipOpacity)
        .unwrap()
    {
        key.value = 0.;
    }
    // Le repos reste à 1. Ni le raccord ni la portion où le second plan
    // est seul ne doivent ouvrir cet original.
    assert_eq!(p.clips[1].opacity, 1.);
    checked_export(&p, &dir.0.join("transparent.mkv"), 94..108)
}

#[test]
fn nested_preflight_rechecks_hidden_video_when_linked_audio_is_required() -> Result<(), String> {
    let dir = Temp::new();
    let mut flat = compact();
    attach_media(&mut flat, &dir)?;
    let replacement = flat.assets[0].path.clone().unwrap();
    let original = flat.assets[1].path.clone().unwrap();
    flat.clips.remove(0);
    flat.clips[0].audio_offset = 240;
    flat.titles.clear();
    let mut hidden = flat.tracks[0];
    hidden.hidden = true;
    let mut editor = Controller::new(flat)?;
    editor.apply(NestSequence)?;
    let root = editor.project().instances[0];
    editor.apply(InSequence(root.composition, Box::new(SetTrack(hidden))))?;
    editor.apply(Split(root.id, 100))?;
    let right = editor.project().instances[1];
    editor.apply(DuplicateInstance(right.id, 250))?;
    let copy = editor.project().instances[2];
    editor.apply(Gain(copy.id, 0.5))?;
    editor.apply(NestSequence)?;
    let container = editor.project().instances[0];
    let p = editor.project();
    let plan = p.plan(250)?;
    assert!(plan.video.is_empty() && plan.asset.is_none());
    assert_eq!(plan.audio.len(), 1);
    assert_eq!(
        impulses(&Renderer::new().audio(p, &plan)?),
        [(240, [4096, -4096])]
    );

    let path = dir.0.join("dépendance.mkv");
    let initial = files(&dir.0);
    preflight(p, &path, 250..251, &RUNNING)?;
    assert_eq!(files(&dir.0), initial);
    let saved = dir.0.join("original préservé.mkv");
    fs::rename(&original, &saved).unwrap();
    // Deux FFV1/PCM décodables de mêmes dimensions, seule l'identité change.
    fs::copy(&replacement, &original).unwrap();
    reject_missing_sound(p, &path, "correspond");
    fs::remove_file(&original).unwrap();
    reject_missing_sound(p, &path, "indisponible");

    // Le même média absent est hors plage juste avant l'occurrence. Un
    // ancêtre à gain nul exclut sa branche sonore, la vidéo étant masquée.
    preflight(p, &path, 249..250, &RUNNING)?;
    editor.apply(Gain(container.id, 0.))?;
    preflight(editor.project(), &path, 250..251, &RUNNING)?;
    assert!(!path.exists());
    editor.undo()?;
    fs::rename(saved, &original).unwrap();
    preflight(editor.project(), &path, 250..251, &RUNNING)?;
    assert_eq!(files(&dir.0), initial);
    export(editor.project(), 250..251, &path, &RUNNING, |_| {})?;
    let sound = decode(&path, &["-map", "0:a", "-f", "s16le"]);
    assert_eq!(sound.len(), 1920 * 4);
    assert_eq!(&sound[240 * 4..241 * 4], &[0, 16, 0, 240]);
    Ok(())
}
