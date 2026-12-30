use std::process::Command;

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_genmovie-render"))
}
#[test]
fn cli_uses_the_same_frame_and_sample_bounds() {
    let output = cli()
        .args([
            "inspect",
            "--demo",
            "--frames",
            "0,25,50,75,99,100,199",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let plans: Vec<gm_core::FramePlan> = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(plans.len(), 7);
    assert_eq!(
        [
            plans[1].layers[0].y,
            plans[2].layers[0].y,
            plans[3].layers[0].y
        ],
        [810., 567., 324.]
    );
    assert_eq!(plans[4].source_frame, 99);
    assert_ne!(plans[4].asset, plans[5].asset);
    assert_eq!(plans[5].source_frame, 10);
    assert_eq!(plans[4].audio_end, 192_000);
    assert_eq!(plans[5].audio_start, 192_000);
    assert_eq!(plans[5].source_sample, 19_200);
    assert_eq!(plans[6].audio_end, 384_000);
}
#[test]
fn refuses_a_bad_range_multiple_sources_and_unknown_options() {
    for argv in [
        &["inspect", "--demo", "--frames", "200"][..],
        &["inspect", "--demo", "--project", "test"],
        &["export", "--start", "100", "--end", "100"],
        &["export", "--start", "-1"],
        &["inspect", "--fake"],
    ] {
        let output = cli().args(argv).output().unwrap();
        assert!(!output.status.success());
        assert!(!output.stderr.is_empty());
    }
}
