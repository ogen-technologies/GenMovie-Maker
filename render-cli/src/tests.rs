//! Même parseur et même rédacteur que le binaire, sans variable de langue
//! globale, ni dépendance à Qt ou à une installation de FFmpeg.
use super::*;
use std::fs;

fn invoke(args: &[&str]) -> Result<String, String> {
    let mut buffer = Vec::new();
    run(args.iter().copied().map(OsString::from), &mut buffer)?;
    Ok(String::from_utf8(buffer).unwrap())
}

#[test]
fn language_applies_before_or_after_the_command_and_keeps_french_by_default() {
    let french = invoke(&[]).unwrap();
    assert!(french.contains("moteur sans fenêtre"));
    assert_eq!(invoke(&["--help", "--language", "fr"]).unwrap(), french);
    let english = invoke(&["--language", "en", "-h"]).unwrap();
    assert_eq!(invoke(&["--help", "--language", "en"]).unwrap(), english);
    assert!(english.contains("headless renderer"));
    for action in [
        "index", "timecode", "init", "inspect", "frame", "export", "captions", "verify",
    ] {
        assert!(english.contains(&format!("genmovie-render {action} ")));
    }
    assert_eq!(
        invoke(&["--language", "en", "--version"]).unwrap(),
        concat!("genmovie-render ", env!("CARGO_PKG_VERSION"), "\n")
    );
    assert!(invoke(&["--language"]).is_err());
    assert!(invoke(&["--language", "zz"]).is_err());
    assert!(
        invoke(&["--language", "en", "inspect", "--language", "fr"])
            .unwrap_err()
            .contains("only once")
    );
}

#[test]
fn drop_frame_conversions_are_round_trip_and_keep_inspection_unchanged() {
    let switches = ["timecode", "--fps", "30000/1001", "--mode", "df", "--json"];
    let labels = "00:00:59;29,00:01:00;02,00:10:00;00";
    let direct = invoke(&[&switches[..], &["--frames", "1799,1800,17982"]].concat()).unwrap();
    let inverse =
        invoke(&[&switches[..], &["--codes", labels, "--language", "en"]].concat()).unwrap();
    assert_eq!(direct, inverse);
    let got: serde_json::Value = serde_json::from_str(&direct).unwrap();
    assert_eq!(
        got["entries"][1],
        serde_json::json!({"frame":1800,"timecode":"00:01:00;02"})
    );
    assert_eq!(
        invoke(&["timecode", "--motion", "--frames", "50"]).unwrap(),
        "50  00:00:02:00\n"
    );
    for args in [
        "timecode --frames 1 --codes 00:00:00:00",
        "timecode --demo --fps 25/1 --frames 1",
        "timecode --mode df --frames 1",
        "timecode --fps 30000/1001 --mode df --codes 00:01:00;01",
        "timecode --fps 30000/1001 --mode ndf --codes 00:01:00;02",
        "timecode --fps 30000/1001 --mode ndf --frames 1 --output bad.mkv",
        "inspect --mode df",
    ] {
        assert!(invoke(&args.split_whitespace().collect::<Vec<_>>()).is_err());
    }
}

#[test]
fn language_never_changes_the_frame_plan_or_the_projects_own_text() {
    let french = invoke(&["inspect", "--portrait", "--frames", "50,100", "--json"]).unwrap();
    let english = invoke(&[
        "inspect",
        "--portrait",
        "--frames",
        "50,100",
        "--json",
        "--language",
        "en",
    ])
    .unwrap();
    assert_eq!(french.as_bytes(), english.as_bytes());
    let plans: Vec<FramePlan> = serde_json::from_str(&english).unwrap();
    assert_eq!((plans[0].frame, plans[1].frame), (50, 100));
    let english = invoke(&["inspect", "--motion", "--language", "en", "--frames", "50"]).unwrap();
    assert!(english.starts_with("Mouvement · 1920 × 1080 · 25/1 fps · 48000 Hz · revision "));
    assert!(english.contains("title (960.00, 567.00)"));
    let french = invoke(&["inspect", "--motion", "--frames", "50"]).unwrap();
    assert!(french.starts_with("Mouvement · 1920 × 1080 · 25/1 i/s · 48000 Hz · révision "));
    assert!(french.contains("titre (960.00, 567.00)"));
}

#[test]
fn english_errors_identify_the_command_argument_or_operation() {
    for (command, phrase) in [
        ("bad-command", "Unknown command"),
        ("inspect --bad", "Unknown option --bad"),
        ("inspect --frames x", "Invalid frame number"),
        ("inspect --frames 200", "Could not inspect frame 200"),
        ("inspect --project", "Missing value for --project"),
        ("inspect --variant 360", "WIDTHxHEIGHT"),
        ("inspect --variant 301x200", "must be even"),
        ("inspect --motion --portrait", "only one source"),
        ("index --input example --fps 0/1", "Invalid --fps"),
        ("index --input example --fps 25", "Expected --fps"),
        ("verify", "with --input"),
        ("captions", "with --output"),
        ("export --start 20 --end 10", "Invalid frame range"),
        ("export --output movie.wav", "Use a .mkv, .mp4 or .webm"),
    ] {
        let error = run(
            ["--language", "en"]
                .into_iter()
                .chain(command.split_whitespace())
                .map(OsString::from),
            &mut Vec::new(),
        )
        .unwrap_err();
        assert!(error.contains(phrase), "{command} → {error}");
    }
    assert_eq!(
        invoke(&["export"]).unwrap_err(),
        "Indiquer une destination avec --output"
    );
}

#[test]
fn paths_and_technical_details_are_never_translated_as_sentences() {
    let args = read_args(
        ["inspect", "--project", "--language", "--language", "en"]
            .into_iter()
            .map(OsString::from),
    )
    .unwrap();
    assert_eq!(args.project.as_deref(), Some(Path::new("--language")));
    let detail = "« La destination existe déjà. » · Source « été »\nFFmpeg error 12";
    let message = Language::En.file(
        "Export failed for",
        Path::new("révision • {n}.mkv"),
        detail.into(),
    );
    assert!(message.contains("révision • {n}.mkv") && message.ends_with(detail));

    struct Scratch(PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let folder = std::env::temp_dir().join(format!("gm-cli-{}-Projet été", std::process::id()));
    fs::create_dir(&folder).unwrap();
    let _scratch = Scratch(folder.clone());
    let file = folder.join("La destination existe déjà.mkv");
    fs::write(&file, b"original").unwrap();
    let missing = folder.join("fichier absent.mkv");
    for (command, key, path, diagnostic) in [
        (
            "inspect",
            "--project",
            &folder,
            "Could not open project folder",
        ),
        ("inspect", "--case", &missing, "Could not locate case file"),
        ("verify", "--input", &missing, "Verification failed"),
        ("export", "--output", &file, "already exists"),
    ] {
        let args = ["--language", "en", command, key]
            .into_iter()
            .map(OsString::from)
            .chain(std::iter::once(path.clone().into_os_string()));
        let error = run(args, &mut Vec::new()).unwrap_err();
        assert!(error.contains(diagnostic), "{error}");
        assert!(error.contains(path_text(path).as_ref()), "{error}");
    }
    assert_eq!(fs::read(&file).unwrap(), b"original");
}

#[cfg(unix)]
#[test]
fn non_utf8_operands_reach_file_operations_without_lossy_round_trip() {
    use std::os::unix::ffi::OsStringExt;
    let raw = OsString::from_vec(b"project-\xff".to_vec());
    let args = ["--language", "en", "verify", "--input"]
        .into_iter()
        .map(OsString::from)
        .chain(std::iter::once(raw.clone()));
    let parsed = read_args(args.clone()).unwrap();
    assert_eq!(parsed.input.unwrap().into_os_string(), raw);
    let error = run(args, &mut Vec::new()).unwrap_err();
    assert!(!error.contains('\u{fffd}'));
    assert!(error.to_ascii_lowercase().contains("\\xff"), "{error}");
}
