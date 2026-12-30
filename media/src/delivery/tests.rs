use super::*;
use crate::process::RUNNING;
use crate::tests::Temp;
use std::fs;

#[test]
fn absent_encoder_is_reported_without_touching_the_environment_of_other_jobs() {
    let temp = Temp::new();
    let mut missing = ffmpeg();
    missing.env("PATH", &temp.0);
    let problem = Profile::WebM
        .check_encoders(&mut missing, &RUNNING)
        .unwrap_err();
    assert!(problem.contains("ffmpeg") && problem.contains("encodeurs"));
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 0);
}

#[test]
fn full_volume_refuses_before_reservation_in_queue_preflight_and_direct_export() {
    let temp = Temp::new();
    let path = temp.0.join("immense.mkv");
    let mut project = Project::empty();
    // Demander plus de PCM que la capacité du volume sans rien allouer.
    // Une large marge couvre la fin d'un autre essai en parallèle.
    let volume = check_output_space(&project, &path, 0..1).unwrap();
    project.format.width = 64;
    project.format.height = 36;
    project.format.frames =
        volume.available_bytes.saturating_add(1 << 40) / volume.minimum_bytes + 1;
    let range = 0..project.format.frames;
    let cancel = AtomicBool::new(false);
    let refused = [
        check_output_space(&project, &path, range.clone()).unwrap_err(),
        preflight(&project, &path, range.clone(), &cancel).unwrap_err(),
        export(&project, range, &path, &cancel, |_| {
            cancel.store(true, Ordering::Release)
        })
        .unwrap_err(),
    ];
    assert!(
        refused.iter().all(|err| err.contains("insuffisant")),
        "{refused:?}"
    );
    assert!(!cancel.load(Ordering::Acquire));
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 0);
}

#[test]
fn cancelled_publication_discards_only_its_own_partial_file() {
    let temp = Temp::new();
    let path = temp.0.join("annulé.mkv");
    let pending = Pending::new(&path).unwrap();
    let partial = pending.name.clone();
    let cancelled = AtomicBool::new(true);
    assert!(
        pending
            .publish(&path, &cancelled)
            .unwrap_err()
            .contains("annulé")
    );
    drop(pending);
    assert!(!partial.exists() && !path.exists());

    let pending = Pending::new(&path).unwrap();
    let partial = pending.name.clone();
    fs::remove_file(&partial).unwrap();
    fs::write(&partial, "tiers").unwrap();
    assert!(pending.publish(&path, &RUNNING).is_err());
    drop(pending);
    assert_eq!(fs::read_to_string(partial).unwrap(), "tiers");
    assert!(!path.exists());
}

#[test]
fn occupied_during_encoding_preserves_the_other_file_and_allows_retry() {
    let temp = Temp::new();
    let path = temp.0.join("réservé.mkv");
    let mut project = Project::demo();
    project.format.width = 160;
    project.format.height = 90;
    project.titles.clear();
    let result = export(&project, 0..2, &path, &RUNNING, |n| {
        if n == 1 {
            File::create_new(&path)
                .unwrap()
                .write_all(b"tiers")
                .unwrap();
        }
    });
    assert!(result.unwrap_err().contains("sans écrasement"));
    assert_eq!(fs::read(&path).unwrap(), b"tiers");
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 1);
    let retry = temp.0.join("réessai.mkv");
    let report = export_with_report(&project, 0..2, &retry, &RUNNING, |_| {}).unwrap();
    assert_eq!(report.frames, 2);
    assert_eq!(report.audio.unwrap().pcm_frames, 3840);
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 2);
}
