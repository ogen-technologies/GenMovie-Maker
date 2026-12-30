use super::{Args, load};
use gm_core::Timecode;
use serde_json::json;
use std::io::Write;

pub(super) fn run(args: &Args, stdout: &mut dyn Write) -> Result<(), String> {
    let lang = args.language;
    let has_source = args.demo
        || args.motion
        || args.multitrack
        || args.portrait
        || args.case.is_some()
        || args.project.is_some();
    if args.input.is_some()
        || args.output.is_some()
        || args.start.is_some()
        || args.end.is_some()
        || has_source && args.fps.is_some()
        || args.frames.is_some() == args.codes.is_some()
    {
        return Err(lang
            .text(
                "Choisir --frames ou --codes et une seule cadence issue de --fps ou du projet.",
                "Choose --frames or --codes and one frame rate from --fps or a project.",
            )
            .into());
    }
    let fps = if has_source {
        load(args)?.format.fps
    } else {
        args.fps.unwrap_or([25, 1])
    };
    let drop_frame = args.drop_frame.unwrap_or(false);
    let clock = Timecode::new(fps, drop_frame).ok_or(lang.text(
        "Cadence attendue de 1 à 240 i/s. Utiliser 30000/1001 ou 60000/1001 en mode df.",
        "Expected 1 to 240 fps. Use 30000/1001 or 60000/1001 in df mode.",
    ))?;
    let mode = if drop_frame { "df" } else { "ndf" };
    // Vérifier la liste entière avant d'écrire la première correspondance.
    let frames = if let Some(codes) = &args.codes {
        codes
            .split(',')
            .enumerate()
            .map(|(index, code)| {
                clock.parse(code).ok_or_else(|| {
                    format!(
                        "{} {} ({mode})",
                        lang.text(
                            "Code temporel invalide au rang",
                            "Invalid timecode at position"
                        ),
                        index + 1
                    )
                })
            })
            .collect::<Result<Vec<_>, _>>()?
    } else {
        args.frames.clone().unwrap_or_default()
    };
    if args.json {
        let entries = frames
            .iter()
            .map(|&frame| json!({"frame":frame, "timecode":clock.format(frame)}))
            .collect::<Vec<_>>();
        writeln!(
            stdout,
            "{}",
            json!({"fps":fps, "mode":mode, "entries":entries})
        )
        .map_err(|e| e.to_string())?;
    } else {
        for frame in frames {
            writeln!(stdout, "{frame}  {}", clock.format(frame)).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
