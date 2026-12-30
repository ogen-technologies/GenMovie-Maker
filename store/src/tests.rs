use super::*;
use gm_core::{Action, Asset, AssetId, Controller};
use std::sync::atomic::{AtomicU64, Ordering};

type Test = Result<(), String>;

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let id = COUNT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("gm-store-écran {} {id}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn save_after_cut_undo_and_reopen_keeps_frame_plan() -> Test {
    let dir = Temp::new();
    let p = Project::demo();
    let mut editor = Controller::new(p.clone())?;
    let mut s = Store::create(&dir.0, &p)?;
    editor.apply(Action::Split(p.clips[0].id, 80))?;
    s.append(editor.project())?;
    editor.undo()?;
    s.append(editor.project())?;
    s.save(editor.project())?;
    assert_eq!(s.revision(), 2);
    drop(s);
    let (store, reopened) = Store::open(&dir.0)?;
    assert!(!store.read_only());
    assert_eq!(store.warning(), None);
    assert_eq!(&reopened, editor.project());
    for i in 0..200 {
        let mut before = p.plan(i)?;
        before.revision = reopened.revision;
        assert_eq!(reopened.plan(i)?, before);
    }
    Ok(())
}

#[test]
fn stable_lock_survives_manifest_replacement_and_is_released() -> Test {
    let dir = Temp::new();
    let mut p = Project::demo();
    let mut first = Store::create(&dir.0, &p)?;
    p.revision += 1;
    first.save(&p)?;
    assert!(Store::create(&dir.0, &p).is_err());
    let (mut second, loaded) = Store::open(&dir.0)?;
    assert_eq!(loaded, p);
    assert!(second.read_only());
    assert!(second.warning().unwrap().contains("Lecture seule"));
    assert!(second.save(&p).is_err());
    assert!(second.append(&p).is_err());
    drop(first);
    assert!(!Store::open(&dir.0)?.0.read_only());
    Ok(())
}

#[test]
fn interrupted_journal_stops_at_last_complete_record() -> Test {
    let dir = Temp::new();
    let mut p = Project::demo();
    let mut s = Store::create(&dir.0, &p)?;
    for r in 1..=3 {
        p.revision = r;
        p.name = format!("ancien {r}");
        s.append(&p)?;
    }
    drop(s);
    let path = entry(&dir.0, 2);
    File::options()
        .write(true)
        .open(&path)
        .map_err(io)?
        .set_len(64)
        .map_err(io)?;
    let (mut s, mut recovered) = Store::open(&dir.0)?;
    assert_eq!(recovered.revision, 1);
    assert_eq!(recovered.name, "ancien 1");
    assert!(s.warning().unwrap().contains("interrompu"));
    recovered.name = "nouvelle branche".into();
    recovered.revision = 2;
    s.append(&recovered)?;
    drop(s);
    let (mut s, current) = Store::open(&dir.0)?;
    assert_eq!(current, recovered);
    s.save(&current)?;
    assert_eq!(s.warning(), None);
    Ok(())
}

#[test]
fn previous_manifest_survives_primary_damage() -> Test {
    let dir = Temp::new();
    let mut p = Project::demo();
    let mut s = Store::create(&dir.0, &p)?;
    p.revision = 1;
    p.name = "Première".into();
    s.save(&p)?;
    let first = p.clone();
    p.revision = 2;
    p.name = "Deuxième".into();
    s.save(&p)?;
    drop(s);
    fs::write(dir.0.join(MANIFEST), b"{").map_err(io)?;
    // Le manifeste précédent reste utilisable même après la perte des
    // deux exemplaires de la révision courante.
    fs::write(dir.0.join(JOURNAL).join(CHECKPOINT), b"GMJ1").map_err(io)?;
    let (mut s, recovered) = Store::open(&dir.0)?;
    assert_eq!(recovered, first);
    assert!(s.warning().unwrap().contains("précédente"));
    s.save(&recovered)?;
    drop(s);
    assert_eq!(Store::open(&dir.0)?.1, first);
    Ok(())
}

#[test]
fn saved_checkpoint_bridges_previous_manifest_and_acknowledged_revision() -> Test {
    let d = Temp::new();
    let mut p = Project::portrait();
    let mut store = Store::create(&d.0, &p)?;
    let original = fs::read(d.0.join(MANIFEST)).map_err(io)?;
    p.revision = 1;
    p.name = "Révision sauvegardée".into();
    store.append(&p)?;
    store.save(&p)?;
    assert!(!store.needs_save());
    assert_eq!(fs::read(d.0.join(PREVIOUS)).map_err(io)?, original);
    assert!(!entry(&d.0, 1).exists());
    drop(store);

    let (mut store, saved) = Store::open(&d.0)?;
    assert_eq!(saved, p);
    assert!(!store.needs_save());
    assert_eq!(store.warning(), None);
    p.revision = 2;
    p.name = "Dernière révision acquittée".into();
    store.append(&p)?;
    drop(store);
    fs::write(d.0.join(MANIFEST), b"{").map_err(io)?;
    let (mut store, recovered) = Store::open(&d.0)?;
    assert_eq!(recovered, p);
    assert_eq!(store.revision(), 2);
    assert!(store.needs_save());
    assert!(store.warning().unwrap().contains("Révision 2 récupérée"));
    store.save(&recovered)?;
    drop(store);
    let (store, final_copy) = Store::open(&d.0)?;
    assert_eq!(final_copy, p);
    assert!(!store.needs_save());
    assert_eq!(store.warning(), None);
    Ok(())
}

#[test]
fn first_append_also_protects_the_initial_manifest() -> Test {
    let d = Temp::new();
    let mut p = Project::demo();
    let mut store = Store::create(&d.0, &p)?;
    p.revision = 1;
    store.append(&p)?;
    drop(store);
    assert!(!d.0.join(PREVIOUS).exists());
    let manifest = d.0.join(MANIFEST);
    fs::remove_file(&manifest).map_err(io)?;
    let (mut store, recovered) = Store::open(&d.0)?;
    assert_eq!(recovered, p);
    assert!(store.needs_save());
    // Une restauration externe intervenue après l'ouverture reste intacte.
    fs::write(&manifest, b"restauration externe").map_err(io)?;
    assert!(store.save(&p).is_err());
    assert_eq!(fs::read(&manifest).map_err(io)?, b"restauration externe");
    fs::remove_file(&manifest).map_err(io)?;
    store.save(&p)?;
    assert!(!store.needs_save());
    Ok(())
}

#[test]
fn newer_compatible_schema_is_never_written_back() -> Test {
    let dir = Temp::new();
    let p = Project::demo();
    drop(Store::create(&dir.0, &p)?);
    let mut json = serde_json::to_value(&p).unwrap();
    json["schema"] = (p.schema + 1).into();
    json["inconnu"] = true.into();
    let bytes = serde_json::to_vec(&json).unwrap();
    fs::write(dir.0.join(MANIFEST), &bytes).map_err(io)?;
    let (mut s, view) = Store::open(&dir.0)?;
    assert!(s.read_only());
    assert!(s.save(&view).is_err());
    assert_eq!(fs::read(dir.0.join(MANIFEST)).map_err(io)?, bytes);
    Ok(())
}

#[test]
fn journal_detects_checksum_error_and_refuses_stale_revisions() -> Test {
    let dir = Temp::new();
    let mut p = Project::demo();
    let mut s = Store::create(&dir.0, &p)?;
    assert!(s.append(&Project::demo()).is_err());
    p.revision = 2;
    assert!(s.append(&p).is_err());
    p.revision = 1;
    s.append(&p)?;
    p.revision = 0;
    assert!(s.save(&p).is_err());
    drop(s);
    let path = entry(&dir.0, 1);
    let mut bytes = fs::read(&path).map_err(io)?;
    bytes[8] ^= 0x80;
    fs::write(&path, bytes).map_err(io)?;
    let (s, recovered) = Store::open(&dir.0)?;
    assert_eq!(recovered, p);
    assert!(s.warning().unwrap().contains("interrompu"));
    Ok(())
}

#[test]
fn moved_folder_retains_relative_media_undo_never_deletes_the_source() -> Test {
    let tmp = Temp::new();
    let dir = tmp.0.join("Un dossier");
    let mut editor = Controller::new(Project::empty())?;
    let mut s = Store::create(&dir, editor.project())?;
    let path = dir.join("été ' vidéo ; 你好.mkv");
    fs::write(&path, b"source").map_err(io)?;
    editor.apply(Action::Import(Asset {
        id: AssetId(0),
        name: "Essai".into(),
        path: Some(path.clone()),
        frames: 30,
        has_audio: false,
        hdr: false,
        fingerprint: None,
    }))?;
    editor.undo()?;
    assert_eq!(fs::read(&path).map_err(io)?, b"source");
    editor.redo()?;
    s.save(editor.project())?;
    let json = fs::read_to_string(dir.join(MANIFEST)).map_err(io)?;
    assert!(!json.contains(dir.to_str().unwrap()));
    drop(s);
    let moved = tmp.0.join("Nouveau dossier");
    fs::rename(&dir, &moved).map_err(io)?;
    let (_, loaded) = Store::open(&moved)?;
    assert_eq!(
        loaded.assets[0].path,
        Some(moved.join(path.file_name().unwrap()))
    );
    Ok(())
}

#[cfg(unix)]
#[test]
fn non_utf8_native_paths_are_reversible() -> Test {
    use std::{ffi::OsString, os::unix::ffi::OsStringExt};
    let d = Temp::new();
    let mut p = Project::demo();
    p.assets[0].path = Some(d.0.join(OsString::from_vec(b"plan-\xff.mkv".to_vec())));
    p.assets[1].path = Some(d.0.join("@gm-native/real"));
    drop(Store::create(&d.0, &p)?);
    assert_eq!(Store::open(&d.0)?.1, p);
    Ok(())
}

#[test]
fn gap_never_resurrects_a_former_branch() -> Test {
    let dir = Temp::new();
    let mut p = Project::demo();
    let mut s = Store::create(&dir.0, &p)?;
    for r in 1..=4 {
        p.revision = r;
        s.append(&p)?;
    }
    drop(s);
    fs::remove_file(entry(&dir.0, 2)).map_err(io)?;
    let (mut s, mut recovered) = Store::open(&dir.0)?;
    assert_eq!(recovered.revision, 1);
    assert!(s.warning().unwrap().contains("interrompu"));
    recovered.name = "nouvelle branche".into();
    assert!(s.save(&recovered).is_err());
    recovered.revision = 2;
    s.append(&recovered)?;
    drop(s);
    assert_eq!(Store::open(&dir.0)?.1, recovered);
    Ok(())
}

#[test]
fn bounded_journal_keeps_explicit_save_separate() -> Test {
    let dir = Temp::new();
    let mut p = Project::demo();
    let mut s = Store::create(&dir.0, &p)?;
    assert!(!s.needs_save());
    let original = fs::read(dir.0.join(MANIFEST)).map_err(io)?;
    for r in 1..=MAX_ENTRIES + 3 {
        p.revision = r as u64;
        s.append(&p)?;
    }
    assert!(s.needs_save());
    assert_eq!(fs::read(dir.0.join(MANIFEST)).map_err(io)?, original);
    assert!(fs::read_dir(dir.0.join(JOURNAL)).map_err(io)?.count() < 10);
    drop(s);
    let (mut s, recovered) = Store::open(&dir.0)?;
    assert_eq!(recovered, p);
    assert!(s.needs_save());
    s.save(&recovered)?;
    assert!(!s.needs_save());
    let journal = dir.0.join(JOURNAL);
    assert_eq!(fs::read_dir(&journal).map_err(io)?.count(), 1);
    let (checkpoint, size, _) = read_entry(&journal.join(CHECKPOINT), &dir.0, PROJECT_SCHEMA)
        .map_err(|_| "Point durable invalide")?;
    assert_eq!(checkpoint, recovered);
    assert_eq!(s.journal_bytes, size);
    drop(s);
    let (s, reloaded) = Store::open(&dir.0)?;
    assert_eq!(reloaded, recovered);
    assert!(!s.needs_save());
    assert_eq!(s.journal_bytes, size);
    Ok(())
}

#[test]
fn damaged_manifests_recover_checkpoint_and_more_recent_entries() -> Test {
    let d = Temp::new();
    let mut project = Project::motion();
    let mut store = Store::create(&d.0, &project)?;
    project.revision += 1;
    project.name = "Point de reprise".into();
    store.save(&project)?;
    project.revision += 1;
    project.name = "Après le point de reprise".into();
    store.append(&project)?;
    drop(store);
    fs::write(d.0.join(MANIFEST), b"{").map_err(io)?;
    fs::write(d.0.join(PREVIOUS), b"").map_err(io)?;
    let (mut store, current) = Store::open(&d.0)?;
    assert_eq!(current, project);
    assert!(store.needs_save() && !store.read_only());
    assert!(store.warning().unwrap().contains("Base du journal"));
    assert_eq!(fs::read(d.0.join(MANIFEST)).map_err(io)?, b"{");
    assert_eq!(fs::read(d.0.join(PREVIOUS)).map_err(io)?, b"");
    store.save(&current)?;
    drop(store);
    let (store, reloaded) = Store::open(&d.0)?;
    assert_eq!(reloaded, project);
    assert!(!store.needs_save());
    Ok(())
}

#[test]
fn checkpoint_never_overrides_another_identity_or_newer_schema() -> Test {
    let d = Temp::new();
    let mut project = Project::demo();
    let mut store = Store::create(&d.0, &project)?;
    project.revision = 1;
    store.save(&project)?;
    drop(store);
    let checkpoint = d.0.join(JOURNAL).join(CHECKPOINT);
    let original = fs::read(&checkpoint).map_err(io)?;
    fs::write(d.0.join(MANIFEST), b"{").map_err(io)?;
    for (schema, id) in [
        (PROJECT_SCHEMA, project.id.0 + 1),
        (PROJECT_SCHEMA + 1, project.id.0),
    ] {
        let bytes = serde_json::to_vec(&serde_json::json!({"schema":schema, "id":id})).unwrap();
        fs::write(d.0.join(PREVIOUS), &bytes).map_err(io)?;
        assert!(Store::open(&d.0).is_err());
        assert_eq!(fs::read(d.0.join(PREVIOUS)).map_err(io)?, bytes);
        assert_eq!(fs::read(&checkpoint).map_err(io)?, original);
    }
    Ok(())
}

#[test]
fn discard_retires_only_the_draft_and_never_resurrects_it() -> Test {
    for edits in [3, MAX_ENTRIES + 1, MAX_ENTRIES + 3] {
        let d = Temp::new();
        let mut p = Project::demo();
        let mut store = Store::create(&d.0, &p)?;
        let original = d.0.join("original partagé.mkv");
        fs::write(&original, b"source").map_err(io)?;
        let unrelated = d.0.join(JOURNAL).join("note.txt");
        fs::write(&unrelated, b"autre fichier").map_err(io)?;
        p.name = "État enregistré".into();
        p.revision = 1;
        store.save(&p)?;
        let saved = p.clone();
        let manifest = fs::read(d.0.join(MANIFEST)).map_err(io)?;
        let previous = fs::read(d.0.join(PREVIOUS)).map_err(io)?;
        p.assets[0].path = Some(original.clone());
        for n in 1..=edits {
            p.revision += 1;
            p.name = format!("Brouillon {n}");
            store.append(&p)?;
        }
        store.discard(&p)?;
        assert!(store.read_only());
        assert!(store.append(&p).is_err());
        assert!(store.save(&p).is_err());
        assert_eq!(fs::read(d.0.join(MANIFEST)).map_err(io)?, manifest);
        assert_eq!(fs::read(d.0.join(PREVIOUS)).map_err(io)?, previous);
        assert_eq!(fs::read(original).map_err(io)?, b"source");
        assert_eq!(fs::read(unrelated).map_err(io)?, b"autre fichier");
        let (mut next, mut serial) = Store::open(&d.0)?;
        assert_eq!(saved, serial);
        assert!(!next.read_only() && !next.needs_save());
        serial.revision += 1;
        serial.name = "Nouvelle branche".into();
        next.append(&serial)?;
        drop(next);
        assert_eq!(Store::open(&d.0)?.1, serial);
    }
    Ok(())
}

#[test]
fn discard_preserves_recovery_when_both_manifests_are_unreadable() -> Test {
    let d = Temp::new();
    let mut p = Project::demo();
    let mut store = Store::create(&d.0, &p)?;
    p.revision = 1;
    store.save(&p)?;
    p.revision = 2;
    p.name = "Seule reprise disponible".into();
    store.append(&p)?;
    drop(store);
    fs::write(d.0.join(MANIFEST), b"illisible").map_err(io)?;
    fs::write(d.0.join(PREVIOUS), b"{").map_err(io)?;
    for edits in [1, MAX_ENTRIES + 2] {
        let (mut store, mut current) = Store::open(&d.0)?;
        assert_eq!(current, p);
        current.name = "Modification après reprise".into();
        for _ in 0..edits {
            current.revision += 1;
            store.append(&current)?;
        }
        store.discard(&current)?;
        let (reopened, recovered) = Store::open(&d.0)?;
        assert!(reopened.needs_save());
        assert_eq!(recovered, p);
        assert_eq!(fs::read(d.0.join(MANIFEST)).map_err(io)?, b"illisible");
        assert_eq!(fs::read(d.0.join(PREVIOUS)).map_err(io)?, b"{");
    }
    Ok(())
}

#[test]
fn discard_checks_writer_revision_and_external_changes_before_cutting() -> Test {
    let d = Temp::new();
    let mut draft = Project::demo();
    let saved = draft.clone();
    let mut store = Store::create(&d.0, &draft)?;
    for n in 1..=3 {
        draft.revision = n;
        draft.name = format!("Édition {n}");
        store.append(&draft)?;
    }
    let (mut reader, _) = Store::open(&d.0)?;
    assert!(reader.discard(&draft).is_err());
    assert!(store.discard(&saved).is_err());
    assert!(store.discard(&Project::motion()).is_err());
    let mut other = draft.clone();
    other.name = "Divergence".into();
    assert!(store.discard(&other).is_err());
    let external = entry(&d.0, 3);
    let before = fs::read(&external).map_err(io)?;
    write_entry(&external, &encode(&other, &d.0)?, true)?;
    assert!(store.discard(&draft).is_err());
    assert!(entry(&d.0, 1).is_file());
    assert_eq!(Store::open(&d.0)?.1, other);
    fs::write(&external, before).map_err(io)?;
    fs::write(d.0.join(MANIFEST), b"modification externe").map_err(io)?;
    assert!(store.discard(&draft).is_err());
    assert!(entry(&d.0, 1).is_file());
    assert_eq!(
        fs::read(d.0.join(MANIFEST)).map_err(io)?,
        b"modification externe"
    );
    Ok(())
}

#[cfg(unix)]
#[test]
fn replaced_writer_lock_invalidates_old_generation() -> Test {
    let d = Temp::new();
    let mut p = Project::demo();
    let mut old = Store::create(&d.0, &p)?;
    p.revision = 1;
    old.append(&p)?;
    fs::remove_file(d.0.join(".writer.lock")).map_err(io)?;
    let (writer, view) = Store::open(&d.0)?;
    assert!(!writer.read_only() && view == p);
    assert!(old.discard(&p).is_err());
    assert!(old.save(&p).is_err());
    p.revision += 1;
    assert!(old.append(&p).is_err());
    assert!(entry(&d.0, 1).is_file());
    Ok(())
}

fn copy_sources(directory: &Path) -> Result<Project, String> {
    let mut p = Project::demo();
    for (i, asset) in p.assets.iter_mut().enumerate() {
        let parent = directory.join(format!("Originaux {i}"));
        fs::create_dir(&parent).map_err(io)?;
        let path = parent.join("été plan A ; '.mkv");
        let body = format!("source locale {i}").into_bytes();
        fs::write(&path, &body).map_err(io)?;
        asset.path = Some(path);
        if i == 0 {
            use sha2::{Digest, Sha256};
            asset.fingerprint = Some(format!("{:x}", Sha256::digest(&body)));
        }
    }
    Ok(p)
}

#[test]
fn portable_copy_resolves_name_collisions_rehashes_and_reopens_elsewhere() -> Test {
    use std::sync::atomic::AtomicBool;
    let temp = Temp::new();
    let p = copy_sources(&temp.0)?;
    let frozen = p.clone();
    let target = temp.0.join("Copie autonome");
    copy_portable(&target, &p, &AtomicBool::new(false))?;
    assert_eq!(frozen, p);
    let json = fs::read_to_string(target.join(MANIFEST)).map_err(io)?;
    assert!(!json.contains(temp.0.to_str().unwrap()));
    assert_eq!(json.matches("\"path\":\"media/").count(), 2);
    let moved = temp.0.join("Autre emplacement");
    fs::rename(&target, &moved).map_err(io)?;
    let (store, portable) = Store::open(&moved)?;
    assert!(!store.read_only());
    assert_eq!(portable.clips, p.clips);
    assert_eq!(portable.titles, p.titles);
    assert_ne!(portable.assets[0].path, portable.assets[1].path);
    for (new, original) in portable.assets.iter().zip(p.assets.iter()) {
        let path = new.path.as_ref().unwrap();
        assert!(path.starts_with(moved.join("media")));
        assert_eq!(new.fingerprint.as_ref().unwrap().len(), 64);
        assert_eq!(
            fs::read(path).map_err(io)?,
            fs::read(original.path.as_ref().unwrap()).map_err(io)?
        );
    }
    Ok(())
}

#[test]
fn portable_copy_never_publishes_a_partial_or_overwrites_a_folder() -> Test {
    use std::sync::atomic::AtomicBool;
    let temp = Temp::new();
    let mut p = copy_sources(&temp.0)?;
    let target = temp.0.join("Projet");
    fs::create_dir(&target).map_err(io)?;
    assert!(copy_portable(&target, &p, &AtomicBool::new(false)).is_err());
    assert!(target.is_dir());
    fs::remove_dir(&target).map_err(io)?;
    assert!(copy_portable(&target, &p, &AtomicBool::new(true)).is_err());
    assert!(!target.exists());
    p.assets[1].fingerprint = Some("00".repeat(32));
    let err = copy_portable(&target, &p, &AtomicBool::new(false)).unwrap_err();
    assert!(err.contains("Empreinte"));
    assert!(!target.exists());
    for (i, src) in p.assets.iter().enumerate() {
        assert_eq!(
            fs::read(src.path.as_ref().unwrap()).map_err(io)?,
            format!("source locale {i}").as_bytes()
        );
    }
    p.assets[1].path = Some(temp.0.join("absent"));
    assert!(copy_portable(&target, &p, &AtomicBool::new(false)).is_err());
    assert!(!target.exists());
    Ok(())
}

#[test]
fn portable_copy_reuses_same_original_and_preserves_synthetic_assets() -> Test {
    use std::sync::atomic::AtomicBool;
    let temp = Temp::new();
    let mut p = copy_sources(&temp.0)?;
    p.assets[1].path = p.assets[0].path.clone();
    let target = temp.0.join("Doublon");
    copy_portable(&target, &p, &AtomicBool::new(false))?;
    let (_, duplicate) = Store::open(&target)?;
    assert_eq!(duplicate.assets[0].path, duplicate.assets[1].path);
    assert_eq!(fs::read_dir(target.join("media")).map_err(io)?.count(), 1);
    let target = temp.0.join("Synthèse");
    let demo = Project::demo();
    copy_portable(&target, &demo, &AtomicBool::new(false))?;
    assert_eq!(Store::open(&target)?.1, demo);
    Ok(())
}

#[test]
fn nested_composition_recovers_and_roundtrips_with_look() -> Test {
    let dir = Temp::new();
    let p = Project::demo();
    let id = p.titles[0].id;
    let mut c = Controller::new(p.clone())?;
    let mut s = Store::create(&dir.0, &p)?;
    c.apply(Action::Group(vec![
        Action::Nest(vec![id]),
        Action::Look(
            p.clips[0].id,
            gm_core::Look {
                exposure: 1.0,
                ..Default::default()
            },
        ),
    ]))?;
    s.append(c.project())?;
    drop(s);
    let (mut s, recovered) = Store::open(&dir.0)?;
    assert_eq!(&recovered, c.project());
    s.save(&recovered)?;
    drop(s);
    let (_, loaded) = Store::open(&dir.0)?;
    assert_eq!(&loaded, c.project());
    assert_eq!(loaded.plan(50)?.layers, p.plan(50)?.layers);
    assert_eq!(loaded.plan(50)?.look.exposure, 1.0);
    Ok(())
}

#[test]
fn external_manifest_edit_does_not_get_overwritten() -> Test {
    let d = Temp::new();
    let mut p = Project::demo();
    let mut store = Store::create(&d.0, &p)?;
    p.revision += 1;
    let manifest = d.0.join(MANIFEST);
    fs::write(&manifest, b"edition externe").map_err(io)?;
    assert!(store.save(&p).is_err());
    assert_eq!(fs::read(manifest).map_err(io)?, b"edition externe");
    Ok(())
}

#[test]
fn failed_save_preserves_previous_manifest_and_durable_journal() -> Test {
    let d = Temp::new();
    let mut p = Project::demo();
    let mut store = Store::create(&d.0, &p)?;
    let before = fs::read(d.0.join(MANIFEST)).map_err(io)?;
    p.revision += 1;
    p.name = "Changement journalisé".into();
    store.append(&p)?;
    fs::create_dir(d.0.join(PREVIOUS)).map_err(io)?;
    assert!(store.save(&p).is_err());
    assert_eq!(fs::read(d.0.join(MANIFEST)).map_err(io)?, before);
    drop(store);
    assert_eq!(Store::open(&d.0)?.1, p);
    Ok(())
}

#[test]
fn checkpoint_io_error_never_purges_the_last_acknowledged_record() -> Test {
    let d = Temp::new();
    let mut p = Project::demo();
    let mut store = Store::create(&d.0, &p)?;
    let before = fs::read(d.0.join(MANIFEST)).map_err(io)?;
    p.revision = 1;
    store.append(&p)?;
    let journal = d.0.join(JOURNAL);
    let checkpoint = journal.join(CHECKPOINT);
    let backup = journal.join("point.sauve");
    fs::rename(&checkpoint, &backup).map_err(io)?;
    fs::create_dir(&checkpoint).map_err(io)?;
    assert!(store.save(&p).is_err());
    assert!(store.needs_save());
    assert!(entry(&d.0, 1).is_file());
    assert_eq!(fs::read(d.0.join(MANIFEST)).map_err(io)?, before);
    fs::remove_dir(&checkpoint).map_err(io)?;
    fs::rename(backup, &checkpoint).map_err(io)?;
    drop(store);
    let (mut store, recovered) = Store::open(&d.0)?;
    assert_eq!(recovered, p);
    store.save(&p)?;
    assert!(!store.needs_save());
    Ok(())
}

#[test]
fn interrupted_publication_recovers_the_checkpoint_before_manifest_switch() -> Test {
    let d = Temp::new();
    let mut p = Project::demo();
    let mut store = Store::create(&d.0, &p)?;
    p.revision = 1;
    store.append(&p)?;
    let bytes = encode(&p, store.directory())?;
    store.publish_checkpoint(&d.0.join(JOURNAL), p.revision, &bytes)?;
    assert!(store.needs_save());
    assert!(!entry(&d.0, 1).exists());
    drop(store);
    let (mut store, recovered) = Store::open(&d.0)?;
    assert_eq!(recovered, p);
    assert!(store.needs_save());
    store.save(&recovered)?;
    assert!(!store.needs_save());
    Ok(())
}

#[test]
fn escaped_text_over_the_json_limit_is_refused_before_commit() -> Test {
    let d = Temp::new();
    let initial = Project::empty();
    let mut c = Controller::new(initial.clone())?;
    c.set_validator(|p| validate_serialization(p, None));
    // Chaque caractère de contrôle prend six octets dans le JSON. La taille
    // du texte et du modèle Rust reste largement sous les budgets du domaine.
    let huge = Action::Group(vec![Action::AddTitle("\u{1}".repeat(8192), 0, 1); 350]);
    let preview = c.preview(&huge)?;
    let destination = d.0.join("projet");
    assert!(
        Store::create(&destination, &preview)
            .unwrap_err()
            .contains("16 Mio")
    );
    assert!(!destination.exists());
    assert!(c.apply(huge).unwrap_err().contains("16 Mio"));
    assert_eq!(c.project(), &initial);
    assert!(!c.can_undo() && !c.can_redo());
    c.apply(Action::AddTitle("Titre".into(), 0, 1))?;
    assert_eq!(c.project().revision, 1);
    assert_eq!(c.project().titles[0].id.0, initial.next_id);
    Ok(())
}

#[test]
fn exact_path_validation_is_atomic_for_submit_undo_and_redo() -> Test {
    use gm_core::Submit;
    let d = Temp::new();
    let p = Project::demo();
    let store = Store::create(&d.0, &p)?;
    let root = store.directory().to_owned();
    let mut c = Controller::new(p.clone())?;
    let mut media = p.assets[0].clone();
    media.path = Some(root.join(MANIFEST));
    let request = Submit {
        session: c.session(),
        command_id: 17,
        base_revision: p.revision,
        action: Action::Import(media),
    };
    let bound = move |p: &Project| validate_serialization(p, Some(&root));
    let unbound = |p: &Project| validate_serialization(p, None);
    c.set_validator(bound.clone());
    assert!(c.submit(request.clone()).is_err());
    assert_eq!(c.project(), &p);
    c.set_validator(unbound);
    let applied = c.submit(request.clone())?;
    assert_eq!(c.submit(request)?, applied);
    let imported = c.project().clone();
    c.undo()?;
    let reverted = c.project().clone();
    c.set_validator(bound.clone());
    assert!(c.redo().is_err());
    assert!(c.can_redo() && !c.can_undo());
    assert_eq!(c.project(), &reverted);
    c.set_validator(unbound);
    c.redo()?;
    assert_eq!(c.project().assets, imported.assets);
    let mut moved = c.project().assets.last().unwrap().clone();
    moved.path = Some(store.directory().join("extrait.mkv"));
    c.apply(Action::Relink(moved.id, moved))?;
    let valid = c.project().clone();
    c.set_validator(bound);
    assert!(c.undo().is_err());
    assert!(c.can_undo() && !c.can_redo());
    assert_eq!(c.project(), &valid);
    c.set_validator(unbound);
    c.undo()?;
    assert_eq!(c.project().assets, imported.assets);
    Ok(())
}

// Instantané produit par la commande de création de projet de la version 0.1.0.
// Le conserver indépendant du sérialiseur courant permet de tester la compatibilité.
const HORIZON_V1: &str = include_str!("../tests/horizon-v1.json");

#[test]
fn legacy_horizon_opens_without_a_lock_and_only_migrates_on_save_as() -> Test {
    let source = Temp::new();
    let destination = Temp::new();
    let manifest = source.0.join(MANIFEST);
    fs::write(&manifest, HORIZON_V1).map_err(io)?;
    let (mut original, p) = Store::open(&source.0)?;
    assert!(original.read_only() && original.needs_migration());
    assert!(original.warning().unwrap().contains("Enregistrer sous"));
    assert_eq!(p.schema, PROJECT_SCHEMA);
    assert_eq!(p.next_id, 10);
    let demo = Project::demo();
    for frame in 0..200 {
        assert_eq!(p.plan(frame)?, demo.plan(frame)?);
    }
    assert!(original.append(&p).is_err());
    assert!(original.save(&p).is_err());
    assert!(Store::create(&source.0, &p).is_err());
    drop(Store::create(&destination.0, &p)?);
    let (s, q) = Store::open(&destination.0)?;
    assert_eq!(p, q);
    assert!(!s.needs_migration() && !s.read_only());
    assert_eq!(fs::read_dir(&source.0).map_err(io)?.count(), 1);
    assert_eq!(fs::read_to_string(manifest).map_err(io)?, HORIZON_V1);
    Ok(())
}

#[test]
fn legacy_recovery_migrates_previous_checkpoint_and_nested_signed_keys_without_writes() -> Test {
    use gm_core::PropertyKind;
    use serde_json::json;
    let input = Temp::new();
    let out = Temp::new();
    let dir = &input.0;
    let journal = dir.join(JOURNAL);
    fs::create_dir(&journal).map_err(io)?;
    fs::write(dir.join(MANIFEST), b"{").map_err(io)?;
    fs::write(dir.join(PREVIOUS), HORIZON_V1).map_err(io)?;
    let mut v: serde_json::Value = serde_json::from_str(HORIZON_V1).unwrap();
    v["assets"][0]["path"] = json!("vacances été.mkv");
    let source = dir.join("vacances été.mkv");
    fs::write(&source, b"original").map_err(io)?;
    let mut title = v["titles"][0].take();
    title["start"] = json!(40);
    title["end"] = json!(120);
    v["titles"] = json!([]);
    v["compositions"] = json!([{
        "id":10, "name":"Titre", "frames":120, "titles":[title], "instances":[]
    }]);
    v["instances"] = json!([{"id":11,"composition":10,"start":30,"end":110,"source_in":40}]);
    v["next_id"] = json!(12);
    v["revision"] = json!(8);
    write_entry(
        &journal.join(CHECKPOINT),
        &serde_json::to_vec(&v).unwrap(),
        false,
    )?;
    v["revision"] = json!(9);
    v["name"] = json!("Projet récupéré");
    write_entry(&entry(dir, 9), &serde_json::to_vec(&v).unwrap(), false)?;
    fs::write(entry(dir, 10), b"GMJ1").map_err(io)?;
    v["revision"] = json!(11);
    write_entry(&entry(dir, 11), &serde_json::to_vec(&v).unwrap(), false)?;
    let contents = || -> Result<_, String> {
        let mut files = std::collections::BTreeMap::new();
        for folder in [dir, &journal] {
            for file in fs::read_dir(folder).map_err(io)? {
                let path = file.map_err(io)?.path();
                if path.is_file() {
                    files.insert(path.clone(), fs::read(&path).map_err(io)?);
                }
            }
        }
        Ok(files)
    };
    let before = contents()?;
    let (mut s, p) = Store::open(dir)?;
    assert!(s.needs_migration() && s.read_only() && s.needs_save());
    let note = s.warning().unwrap();
    assert!(note.contains("précédente") && note.contains("interrompu"));
    assert_eq!(p.name, "Projet récupéré");
    assert_eq!(p.revision, 9);
    assert_eq!(p.next_id, 12);
    let y = &p.compositions[0].titles[0].curves[&PropertyKind::Y];
    assert_eq!((y[0].id.0, y[0].at, y[1].at), (8, -15, 35));
    assert_eq!(p.plan(40)?.layers[0].y, 567.);
    assert!(s.save(&p).is_err());
    drop(Store::create(&out.0, &p)?);
    let (_, copy) = Store::open(&out.0)?;
    assert_eq!(copy, p);
    assert_eq!(copy.assets[0].path.as_deref(), Some(source.as_path()));
    assert!(!out.0.join("vacances été.mkv").exists());
    assert_eq!(contents()?, before);
    Ok(())
}

#[test]
fn mixed_journal_versions_and_invalid_v1_keys_never_overwrite_an_original() -> Test {
    let dir = Temp::new();
    let mut v: serde_json::Value = serde_json::from_str(HORIZON_V1).unwrap();
    v["titles"][0]["keys"][0]["at"] = (-5).into();
    let bytes = serde_json::to_vec(&v).unwrap();
    fs::write(dir.0.join(MANIFEST), &bytes).map_err(io)?;
    assert!(Store::open(&dir.0).is_err());
    assert_eq!(fs::read(dir.0.join(MANIFEST)).map_err(io)?, bytes);
    assert!(!dir.0.join(".writer.lock").exists());
    let dest = Temp::new();
    let p = Project::motion();
    drop(Store::create(&dest.0, &p)?);
    let path = entry(&dest.0, 1);
    let mut newer = serde_json::to_value(&p).unwrap();
    newer["schema"] = (PROJECT_SCHEMA + 1).into();
    newer["revision"] = 1.into();
    write_entry(&path, &serde_json::to_vec(&newer).unwrap(), false)?;
    let before = fs::read(&path).map_err(io)?;
    let (mut s, saved) = Store::open(&dest.0)?;
    assert!(s.read_only() && !s.needs_migration());
    assert_eq!(saved, p);
    assert!(s.save(&saved).is_err());
    assert_eq!(fs::read(path).map_err(io)?, before);
    Ok(())
}

#[test]
fn motion_reopens_hidden_curves_and_recovers_the_last_durable_revision() -> Test {
    let dir = Temp::new();
    let p = Project::motion();
    let mut editor = Controller::new(p.clone())?;
    let t = p.titles[0].id;
    let mut s = Store::create(&dir.0, &p)?;
    editor.apply(Action::Group(vec![
        Action::Trim(t, 40, 130),
        Action::Move(t, 0),
        Action::Split(p.clips[0].id, 46),
    ]))?;
    s.append(editor.project())?;
    drop(s);
    let (mut s, q) = Store::open(&dir.0)?;
    assert!(!s.read_only() && !s.needs_migration() && s.needs_save());
    assert_eq!(&q, editor.project());
    s.save(&q)?;
    drop(s);
    let (s, r) = Store::open(&dir.0)?;
    assert!(!s.needs_save());
    assert_eq!(r, q);
    Ok(())
}

const MOTION_V2: &[u8] = include_bytes!("../tests/mouvement-v2.json");

#[test]
fn v2_keeps_local_curves_and_locks_and_recovers_without_touching_source() -> Test {
    let src = Temp::new();
    let dst = Temp::new();
    let dir = &src.0;
    fs::write(dir.join(MANIFEST), MOTION_V2).map_err(io)?;
    let (store, motion) = Store::open(dir)?;
    assert!(store.needs_migration() && store.read_only());
    let reference = Project::motion();
    for frame in 0..motion.format.frames {
        assert_eq!(motion.plan(frame)?, reference.plan(frame)?);
    }
    let mut revision: serde_json::Value = serde_json::from_slice(MOTION_V2).unwrap();
    revision["locked"] = serde_json::json!([true, false, true]);
    revision["revision"] = 1.into();
    fs::create_dir(dir.join(JOURNAL)).map_err(io)?;
    write_entry(
        &entry(dir, 1),
        &serde_json::to_vec(&revision).unwrap(),
        false,
    )?;
    let before = fs::read(entry(dir, 1)).map_err(io)?;
    let (mut original, p) = Store::open(dir)?;
    assert_eq!(p.revision, 1);
    assert_eq!(p.locked, [true, false, true]);
    assert!(p.tracks[0].locked_video && !p.tracks[0].locked_audio);
    assert_eq!(Store::open(dir)?.1, p);
    assert!(original.save(&p).is_err());
    drop(Store::create(&dst.0, &p)?);
    let (store, saved) = Store::open(&dst.0)?;
    assert!(!store.needs_migration() && !store.read_only());
    assert_eq!(saved, p);
    assert_eq!(fs::read(dir.join(MANIFEST)).map_err(io)?, MOTION_V2);
    assert_eq!(fs::read(entry(dir, 1)).map_err(io)?, before);
    assert!(!dir.join(".writer.lock").exists());
    Ok(())
}

#[test]
fn older_schema_cannot_smuggle_in_new_track_settings() -> Test {
    let dir = Temp::new();
    let mut v: serde_json::Value = serde_json::from_slice(MOTION_V2).unwrap();
    let invalid = |value: &serde_json::Value| -> Test {
        let bytes = serde_json::to_vec(value).unwrap();
        fs::write(dir.0.join(MANIFEST), &bytes).map_err(io)?;
        assert!(Store::open(&dir.0).is_err());
        assert!(!dir.0.join(".writer.lock").exists());
        assert_eq!(fs::read(dir.0.join(MANIFEST)).map_err(io)?, bytes);
        Ok(())
    };
    v["clips"][0]["opacity"] = 0.3.into();
    invalid(&v)?;
    v["clips"][0]["opacity"] = 1.0.into();
    v["clips"][0]["speed"] = serde_json::json!([{"at":0,"rate":50}]);
    invalid(&v)?;
    v["clips"][0]["speed"] = serde_json::json!([]);
    v["clips"][0]["look"]["rotation"] = 22.into();
    invalid(&v)?;
    v["clips"][0]["look"]["rotation"] = 0.into();
    v["titles"][0]["graphic"] = serde_json::json!({"kind":"ellipse"});
    invalid(&v)?;
    Ok(())
}

#[test]
fn multitrack_history_roundtrips_with_sample_offsets() -> Test {
    let dir = Temp::new();
    let p = Project::multitrack();
    let mut c = Controller::new(p.clone())?;
    let mut store = Store::create(&dir.0, &p)?;
    let clip = p.clips.last().unwrap().id;
    c.apply(Action::Group(vec![
        Action::AudioOffset(clip, -241),
        Action::Opacity(clip, 0.65),
    ]))?;
    store.append(c.project())?;
    drop(store);
    let (mut store, recovered) = Store::open(&dir.0)?;
    assert_eq!(&recovered, c.project());
    assert!(store.needs_save());
    store.save(&recovered)?;
    drop(store);
    let (_, saved) = Store::open(&dir.0)?;
    for frame in 0..p.format.frames {
        assert_eq!(saved.plan(frame)?, c.project().plan(frame)?);
    }
    Ok(())
}

#[test]
fn renders_are_frozen_exclusively_owned_and_recovered_without_overwrite() -> Test {
    use crate::renders::Job;
    let dir = Temp::new();
    let queue = dir.0.join("file");
    let output = dir.0.join("sortie à vérifier.mkv");
    let mut p = Project::motion();
    let job = Job::submit(&queue, &p, &output, 23..77)?;
    let original = p.clone();
    p.name = "autre projet".into();
    assert_eq!(job.project()?, original);
    assert!(Job::recover(&queue)?.0.is_empty());
    drop(job);
    let (mut jobs, damaged) = Job::recover(&queue)?;
    assert_eq!((jobs.len(), damaged), (1, 0));
    let job = jobs.remove(0);
    assert_eq!(job.output, output);
    assert_eq!(job.range, 23..77);
    assert_eq!(job.project()?, original);
    fs::write(&output, b"fichier a conserver").map_err(io)?;
    assert!(Job::submit(&queue, &p, &output, 0..10).is_err());
    job.discard()?;
    assert_eq!(fs::read(output).map_err(io)?, b"fichier a conserver");
    fs::write(queue.join("broken.gmr"), b"GMR1").map_err(io)?;
    let (jobs, damaged) = Job::recover(&queue)?;
    assert!(jobs.is_empty());
    assert_eq!(damaged, 1);
    assert!(queue.join("broken.gmr").is_file());
    Ok(())
}

#[test]
fn schema_three_converts_on_copy_and_keeps_linked_output_through_recovery() -> Test {
    let source = Temp::new();
    let fixture = include_bytes!("../tests/superposition-v3.json");
    fs::write(source.0.join(MANIFEST), fixture).map_err(io)?;
    let (mut original, p) = Store::open(&source.0)?;
    assert!(original.read_only() && original.needs_migration());
    assert_eq!(p.schema, PROJECT_SCHEMA);
    assert!(p.variant().is_none());
    assert_eq!(p.plan(50)?, Project::multitrack().plan(50)?);
    let mut editor = Controller::new(p.clone())?;
    let copy = Temp::new();
    let mut store = Store::create(&copy.0, &p)?;
    editor.apply(Action::SelectVariant(Some([1080, 1920])))?;
    assert!(original.save(editor.project()).is_err());
    store.append(editor.project())?;
    editor.apply(Action::SetFraming(
        25,
        gm_core::Framing {
            x: 0.25,
            y: 0.5,
            zoom: 1.5,
        },
    ))?;
    store.append(editor.project())?;
    drop(store);
    let (mut recovered, next) = Store::open(&copy.0)?;
    assert!(recovered.needs_save() && !recovered.read_only());
    assert_eq!(&next, editor.project());
    assert_eq!(next.plan(50)?.audio, p.plan(50)?.audio);
    assert_eq!(next.output_format().width, 1080);
    recovered.save(&next)?;
    drop(recovered);
    assert_eq!(Store::open(&copy.0)?.1, next);
    assert_eq!(fs::read(source.0.join(MANIFEST)).map_err(io)?, fixture);
    assert_eq!(fs::read_dir(&source.0).map_err(io)?.count(), 1);
    let mut downgraded = next.clone();
    downgraded.schema = 3;
    assert!(decode(&encode(&downgraded, &copy.0)?, &copy.0).is_err());
    Ok(())
}

#[test]
fn queued_variant_survives_restart_and_a_later_reframe() -> Test {
    let dir = Temp::new();
    let mut editor = Controller::new(Project::multitrack())?;
    editor.apply(Action::SelectVariant(Some([720, 1280])))?;
    editor.apply(Action::SetFraming(
        42,
        gm_core::Framing {
            x: 0.1,
            y: 1.,
            zoom: 2.0,
        },
    ))?;
    let frozen = editor.project().clone();
    let queue = dir.0.join("file");
    let path = dir.0.join("portrait.mkv");
    drop(renders::Job::submit(&queue, &frozen, &path, 25..80)?);
    editor.apply(Action::DeleteVariant)?;
    let (jobs, failures) = renders::Job::recover(&queue)?;
    assert_eq!((jobs.len(), failures), (1, 0));
    assert_eq!(jobs[0].project()?, frozen);
    assert_ne!(
        jobs[0].project()?.plan(42)?.output,
        editor.project().plan(42)?.output
    );
    jobs[0].discard()?;
    assert!(!path.exists());
    Ok(())
}

const PORTRAIT_V4: &[u8] = include_bytes!("../tests/portrait-v4.json");

#[test]
fn v5_migrates_on_copy_only_and_replays_its_checkpoint_after_manifest_loss() -> Test {
    let source = Temp::new();
    let mut c = Controller::new(Project::portrait())?;
    let old_bytes = |p: &Project| {
        let mut old = p.clone();
        old.schema = 5;
        encode(&old, &source.0)
    };
    let manifest = source.0.join(MANIFEST);
    let initial = old_bytes(c.project())?;
    fs::write(&manifest, &initial).map_err(io)?;
    c.apply(Action::NestSequence)?;
    let journal = source.0.join(JOURNAL);
    fs::create_dir(&journal).map_err(io)?;
    let checkpoint = journal.join(CHECKPOINT);
    write_entry(&checkpoint, &old_bytes(c.project())?, false)?;
    let before = fs::read(&checkpoint).map_err(io)?;
    c.apply(Action::Rename("Projet de la version précédente".into()))?;
    let record = entry(&source.0, c.project().revision);
    write_entry(&record, &old_bytes(c.project())?, false)?;
    let last = fs::read(&record).map_err(io)?;
    let (mut original, loaded) = Store::open(&source.0)?;
    assert!(original.read_only() && original.needs_migration() && original.needs_save());
    assert!(original.save(&loaded).is_err());
    assert!(original.append(&loaded).is_err());
    assert!(original.discard(&loaded).is_err());
    assert_eq!(&loaded, c.project());
    assert_eq!(loaded.schema, PROJECT_SCHEMA);
    assert!(loaded.all_clips().all(|clip| clip.look.effects.is_empty()));
    assert_eq!(loaded.plan(52)?, c.project().plan(52)?);
    let destination = Temp::new();
    let mut copy = Store::create(&destination.0, &loaded)?;
    let sequence = loaded.instances[0].composition;
    let clip = loaded.compositions[0].clips[0].id;
    c.apply(Action::InSequence(
        sequence,
        Box::new(Action::EditEffects(
            clip,
            gm_core::EditEffects::Add(gm_core::EffectKind::Exposure, 0.8),
        )),
    ))?;
    copy.append(c.project())?;
    let downgrade = old_bytes(c.project())?;
    assert!(
        decode(&downgrade, &source.0)
            .unwrap_err()
            .contains("Pile d’effets")
    );
    drop(copy);
    let (mut copy, recovered) = Store::open(&destination.0)?;
    assert_eq!(&recovered, c.project());
    assert!(recovered.plan(52)?.video[0].look.effects.is_active());
    copy.save(&recovered)?;
    drop(copy);
    let (copy, saved) = Store::open(&destination.0)?;
    assert!(!copy.needs_migration() && !copy.needs_save() && !copy.read_only());
    assert_eq!(saved, recovered);
    assert_eq!(fs::read(&manifest).map_err(io)?, initial);
    assert_eq!(fs::read(&checkpoint).map_err(io)?, before);
    assert_eq!(fs::read(&record).map_err(io)?, last);
    assert!(!source.0.join(".writer.lock").exists());
    drop(original);

    fs::write(&manifest, b"{").map_err(io)?;
    fs::write(source.0.join(PREVIOUS), b"").map_err(io)?;
    let (old, from_checkpoint) = Store::open(&source.0)?;
    assert!(old.read_only() && old.needs_migration());
    assert_eq!(from_checkpoint, loaded);
    assert_eq!(fs::read(&checkpoint).map_err(io)?, before);
    assert_eq!(fs::read(&record).map_err(io)?, last);
    assert!(!source.0.join(".writer.lock").exists());
    Ok(())
}

#[test]
fn transformed_graphics_round_trip_and_refuse_a_downgrade() -> Test {
    let dir = Temp::new();
    let mut c = Controller::new(Project::demo())?;
    let title = &c.project().titles[0];
    let id = title.id;
    let graphic = gm_core::Graphic {
        rotation: 17.,
        scale_x: 1.25,
        scale_y: 0.75,
        anchor_x: 12.,
        anchor_y: -24.,
        ..title.graphic
    };
    let mut store = Store::create(&dir.0, c.project())?;
    c.apply(Action::Graphic(id, graphic))?;
    store.append(c.project())?;
    for nested in [false, true] {
        if nested {
            c.apply(Action::Nest(vec![id]))?;
            store.append(c.project())?;
        }
        let mut old = c.project().clone();
        for version in [3, 4] {
            old.schema = version;
            let bytes = encode(&old, &dir.0)?;
            assert!(
                decode(&bytes, &dir.0)
                    .unwrap_err()
                    .contains("Transformation graphique")
            );
        }
    }
    drop(store);
    let (mut store, loaded) = Store::open(&dir.0)?;
    assert!(store.needs_save() && !store.needs_migration());
    assert_eq!(loaded.compositions[0].titles[0].graphic, graphic);
    assert_eq!(loaded.plan(50)?, c.project().plan(50)?);
    store.save(&loaded)?;
    drop(store);
    let (store, saved) = Store::open(&dir.0)?;
    assert!(!store.needs_save());
    assert_eq!(&saved, c.project());
    Ok(())
}

#[test]
fn v4_opens_and_replays_read_only_then_nested_sequence_recovers_on_a_copy() -> Test {
    let source = Temp::new();
    let manifest = source.0.join(MANIFEST);
    fs::write(&manifest, PORTRAIT_V4).map_err(io)?;
    let (store, p) = Store::open(&source.0)?;
    assert!(store.read_only() && store.needs_migration());
    let reference = Project::portrait();
    assert_eq!(p.schema, PROJECT_SCHEMA);
    for frame in 0..200 {
        assert_eq!(p.plan(frame)?, reference.plan(frame)?);
    }

    // Une ancienne instance de titres ne porte ni pistes ni gain.
    let mut editor = Controller::new(p)?;
    editor.apply(Action::Nest(vec![gm_core::ClipId(7)]))?;
    let mut legacy = serde_json::to_value(editor.project()).unwrap();
    legacy["schema"] = 4.into();
    legacy["instances"][0]
        .as_object_mut()
        .unwrap()
        .remove("gain");
    let bytes = serde_json::to_vec(&legacy).unwrap();
    fs::create_dir(source.0.join(JOURNAL)).map_err(io)?;
    let record = entry(&source.0, 1);
    write_entry(&record, &bytes, false)?;
    let original = fs::read(&record).map_err(io)?;
    let (mut old, recovered) = Store::open(&source.0)?;
    assert!(old.read_only() && old.needs_migration() && old.needs_save());
    assert_eq!(&recovered, editor.project());
    assert!(old.save(&recovered).is_err());
    legacy["instances"][0]["gain"] = 0.4.into();
    assert!(decode(&serde_json::to_vec(&legacy).unwrap(), &source.0).is_err());

    let destination = Temp::new();
    let mut copy = Store::create(&destination.0, &recovered)?;
    editor.apply(Action::NestSequence)?;
    copy.append(editor.project())?;
    let id = editor.project().instances[0].id;
    editor.apply(Action::DuplicateInstance(id, 17))?;
    copy.append(editor.project())?;
    let second = editor.project().instances[1];
    editor.apply(Action::Gain(second.id, 0.5))?;
    copy.append(editor.project())?;
    drop(copy);
    let (mut copy, loaded) = Store::open(&destination.0)?;
    assert!(!copy.read_only() && !copy.needs_migration() && copy.needs_save());
    assert_eq!(&loaded, editor.project());
    assert_eq!(loaded.plan(50)?.audio.len(), 3);
    copy.save(&loaded)?;
    drop(copy);
    let (copy, saved) = Store::open(&destination.0)?;
    assert!(!copy.needs_save());
    assert_eq!(saved, loaded);
    let mut downgrade = saved.clone();
    downgrade.instances[1].gain = 1.;
    downgrade.schema = 4;
    assert!(decode(&encode(&downgrade, &destination.0)?, &destination.0).is_err());
    assert_eq!(fs::read(manifest).map_err(io)?, PORTRAIT_V4);
    assert_eq!(fs::read(record).map_err(io)?, original);
    assert!(!source.0.join(".writer.lock").exists());
    Ok(())
}

#[test]
fn render_recovery_keeps_raw_v3_v4_and_nested_snapshots_frozen() -> Test {
    let d = Temp::new();
    let queue = d.0.join("file");
    fs::create_dir(&queue).map_err(io)?;
    let mut old = Project::portrait();
    old.schema = 5;
    let v5 = encode(&old, &d.0)?;
    for (schema, payload) in [
        (
            3,
            include_bytes!("../tests/superposition-v3.json").as_slice(),
        ),
        (4, PORTRAIT_V4),
        (5, v5.as_slice()),
    ] {
        let meta = serde_json::to_vec(&serde_json::json!({
            "output":format!("sortie-{schema}.mkv"),"range":{"start":25,"end":75},"revision":0
        }))
        .unwrap();
        let mut content = (meta.len() as u32).to_le_bytes().to_vec();
        content.extend(meta);
        content.extend_from_slice(payload);
        let mut bytes = b"GMR1".to_vec();
        bytes.extend(disk::fingerprint(&content));
        bytes.extend(content);
        let file = queue.join("ancien.gmr");
        fs::write(&file, &bytes).map_err(io)?;
        let (jobs, failures) = renders::Job::recover(&queue)?;
        assert_eq!((jobs.len(), failures), (1, 0));
        let p = jobs[0].project()?;
        assert_eq!(p.schema, PROJECT_SCHEMA);
        assert_eq!(p.variant().is_some(), schema >= 4);
        assert_eq!(fs::read(&file).map_err(io)?, bytes);
        jobs[0].discard()?;
    }
    let mut editor = Controller::new(Project::portrait())?;
    let clip = editor.project().clips[0].id;
    editor.apply(Action::EditEffects(
        clip,
        gm_core::EditEffects::Add(gm_core::EffectKind::Contrast, 0.7),
    ))?;
    editor.apply(Action::NestSequence)?;
    let instance = editor.project().instances[0];
    let before = editor.project().clone();
    drop(renders::Job::submit(
        &queue,
        &before,
        &d.0.join("imbriqué.mkv"),
        25..75,
    )?);
    editor.apply(Action::Gain(instance.id, 0.1))?;
    let (jobs, failures) = renders::Job::recover(&queue)?;
    assert_eq!((jobs.len(), failures), (1, 0));
    let frozen = jobs[0].project()?;
    assert_eq!(frozen, before);
    assert_ne!(frozen.plan(50)?.audio, editor.project().plan(50)?.audio);
    jobs[0].discard()?;
    Ok(())
}
