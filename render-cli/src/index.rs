use super::{Args, AtomicBool};
use serde_json::json;
use std::io::Write;

pub(super) fn run(args: &Args, stdout: &mut dyn Write) -> Result<(), String> {
    let lang = args.language;
    let input = args.input.as_deref().ok_or(lang.text(
        "Indiquer un média avec --input",
        "Specify an input video with --input",
    ))?;
    if args.demo
        || args.motion
        || args.multitrack
        || args.portrait
        || args.case.is_some()
        || args.project.is_some()
        || args.output.is_some()
        || args.start.is_some()
        || args.end.is_some()
    {
        return Err(lang
            .text(
                "Indiquer uniquement le chemin de la source, la cadence et les images à examiner",
                "The index command only accepts --input, --fps, --frames and --json.",
            )
            .into());
    }
    let fps = args.fps.unwrap_or([25, 1]);
    gm_core::Format {
        fps,
        ..Default::default()
    }
    .validate()
    .map_err(|e| lang.engine("Invalid --fps value", e))?;
    let dir = gm_media::index::directory()
        .map_err(|e| lang.engine("Could not locate the video index cache", e))?;
    let index = gm_media::index::prepare(input, &dir, &AtomicBool::new(false))
        .map_err(|e| lang.file("Could not index video", input, e))?;
    let frames = args.frames.as_deref().unwrap_or(&[0]);
    let hits = frames
        .iter()
        .map(|&frame| {
            let hit = index
                .at(frame, fps)
                .map_err(|e| lang.file(&format!("Could not find frame {frame} in"), input, e))?;
            Ok(json!({"frame":frame,"source":hit}))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let result = json!({"fps":fps,"index":index,"hits":hits});
    writeln!(
        stdout,
        "{}",
        if args.json {
            result.to_string()
        } else {
            serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?
        }
    )
    .map_err(|e| e.to_string())
}
