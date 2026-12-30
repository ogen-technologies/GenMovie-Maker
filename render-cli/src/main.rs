//! CLI locale. Aucun besoin de Qt ou d'un périphérique audio.
#![forbid(unsafe_code)]
mod index;
mod language;
#[cfg(test)]
mod tests;
mod timecode;
mod verify;
use gm_core::{Action, Controller, FramePlan, Project};
use language::{Language, path_text};
use std::ffi::OsString;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;

macro_rules! line {
    ($writer:expr, $($arg:tt)*) => {
        writeln!($writer, $($arg)*).map_err(|e| e.to_string())?
    };
}

#[derive(Clone, Copy)]
enum View {
    Source,
    Linked([u32; 2]),
}
#[derive(Default)]
struct Args {
    language: Language,
    action: String,
    case: Option<PathBuf>,
    project: Option<PathBuf>,
    demo: bool,
    motion: bool,
    multitrack: bool,
    portrait: bool,
    view: Option<View>,
    output: Option<PathBuf>,
    input: Option<PathBuf>,
    json: bool,
    frames: Option<Vec<u64>>,
    fps: Option<[u32; 2]>,
    drop_frame: Option<bool>,
    codes: Option<String>,
    start: Option<u64>,
    end: Option<u64>,
}

fn read_args(raw: impl Iterator<Item = OsString>) -> Result<Args, String> {
    let (language, rest) = Language::extract(raw)?;
    let mut args = rest.into_iter();
    let Some(action) = args.next() else {
        return Ok(Args {
            language,
            ..Default::default()
        });
    };
    let mut a = Args {
        language,
        action: action
            .into_string()
            .map_err(|_| language.text("Commande non valide", "Invalid command"))?,
        ..Default::default()
    };
    while let Some(k) = args.next() {
        let key = k
            .to_str()
            .ok_or(language.text("Option invalide", "Invalid option"))?;
        let mut next = || {
            args.next().ok_or_else(|| {
                format!(
                    "{} {key}",
                    language.text("Valeur manquante pour", "Missing value for")
                )
            })
        };
        let number = |v: OsString| {
            v.to_str()
                .and_then(|s| s.parse::<u64>().ok())
                .ok_or(language.text(
                    "Indice d’image invalide",
                    "Invalid frame number. Enter a non-negative integer.",
                ))
        };
        match key {
            "--help" | "-h" => a.action = "--help".into(),
            "--version" => a.action = "--version".into(),
            "--case" => a.case = Some(next()?.into()),
            "--project" => a.project = Some(next()?.into()),
            "--output" => a.output = Some(next()?.into()),
            "--input" => a.input = Some(next()?.into()),
            "--demo" => a.demo = true,
            "--motion" => a.motion = true,
            "--multitrack" => a.multitrack = true,
            "--portrait" => a.portrait = true,
            "--variant"
                if !matches!(a.action.as_str(), "index" | "timecode") && a.view.is_none() =>
            {
                let v = next()?;
                let invalid = language.text(
                    "Cadrage attendu sous la forme largeurxhauteur ou source",
                    "Expected --variant WIDTHxHEIGHT or --variant source",
                );
                a.view = Some(if v == "source" {
                    View::Source
                } else {
                    let (w, h) = v.to_str().and_then(|v| v.split_once('x')).ok_or(invalid)?;
                    View::Linked([
                        w.parse().map_err(|_| invalid)?,
                        h.parse().map_err(|_| invalid)?,
                    ])
                });
            }
            "--json" => a.json = true,
            "--start" => a.start = Some(number(next()?)?),
            "--end" => a.end = Some(number(next()?)?),
            "--mode" if a.action == "timecode" && a.drop_frame.is_none() => {
                a.drop_frame = Some(match next()?.to_str() {
                    Some("ndf") => false,
                    Some("df") => true,
                    _ => {
                        return Err(language
                            .text("Choisir --mode ndf ou df", "Choose --mode ndf or df")
                            .into());
                    }
                });
            }
            "--codes" if a.action == "timecode" && a.codes.is_none() => {
                a.codes = Some(
                    next()?
                        .into_string()
                        .ok()
                        .filter(|s| s.len() <= 65536)
                        .ok_or(
                            language
                                .text("Liste de codes temporels invalide", "Invalid timecode list"),
                        )?,
                );
            }
            "--fps" if a.action == "index" || a.action == "timecode" && a.fps.is_none() => {
                let v = next()?;
                let (n, d) = v
                    .to_str()
                    .and_then(|v| v.split_once('/'))
                    .ok_or(language.text(
                        "Cadence N/D attendue",
                        "Expected --fps N/D, for example --fps 25/1",
                    ))?;
                a.fps = Some([
                    n.parse().map_err(|_| {
                        language.text("Numérateur invalide", "Invalid frame rate numerator")
                    })?,
                    d.parse().map_err(|_| {
                        language.text("Dénominateur invalide", "Invalid frame rate denominator")
                    })?,
                ]);
            }
            "--frames" if a.action != "timecode" || a.frames.is_none() => {
                let list = next()?;
                let list = list
                    .to_str()
                    .ok_or(language.text("Liste d’images invalide", "Invalid frame list"))?;
                if list.len() > 65536 {
                    return Err(language
                        .text("Trop d’images demandées", "Too many frames requested")
                        .into());
                }
                a.frames = Some(
                    list.split(',')
                        .map(|s| number(s.into()))
                        .collect::<Result<_, _>>()?,
                );
            }
            _ => {
                return Err(format!(
                    "{} {key}",
                    language.text("Option inconnue", "Unknown option")
                ));
            }
        }
    }
    if [
        a.demo,
        a.motion,
        a.multitrack,
        a.portrait,
        a.project.is_some(),
        a.case.is_some(),
    ]
    .into_iter()
    .filter(|v| *v)
    .count()
        > 1
    {
        return Err(language
            .text("Indiquer une seule source", "Choose only one source")
            .into());
    }
    Ok(a)
}
fn load(args: &Args) -> Result<Project, String> {
    let lang = args.language;
    let project = if let Some(file) = &args.case {
        let path = file.canonicalize().map_err(|e| match lang {
            Language::Fr => format!("Cas introuvable · {e}"),
            Language::En => lang.file("Could not locate case file", file, e.to_string()),
        })?;
        if !path.is_file() {
            return Err(match lang {
                Language::Fr => "Fichier de diagnostic attendu".into(),
                Language::En => format!("Expected a local case file at “{}”", path_text(file)),
            });
        }
        let mut data = String::new();
        File::open(&path)
            .and_then(|f| f.take(2 * 1024 * 1024 + 1).read_to_string(&mut data))
            .map_err(|e| lang.file("Could not read case file", file, e.to_string()))?;
        let parent = path
            .parent()
            .ok_or(lang.text("Dossier du cas manquant", "Missing case folder"))?;
        Project::from_case(&data, parent)
            .map_err(|e| lang.file("Invalid diagnostic case", file, e))?
    } else if let Some(dir) = &args.project {
        let (store, project) = gm_store::Store::open(dir)
            .map_err(|e| lang.file("Could not open project folder", dir, e))?;
        if let Some(w) = store.warning() {
            let warning = if store.needs_migration() {
                "Older project opened read-only. Use init with --output NEW_FOLDER to convert"
            } else if store.read_only() {
                "Project opened read-only"
            } else if store.needs_save() {
                "Recovered project. Use init with --output NEW_FOLDER to save a copy of"
            } else {
                "Project warning for"
            };
            eprintln!("{}", lang.file(warning, dir, w.to_owned()));
        }
        project
    } else if args.portrait {
        Project::portrait()
    } else if args.multitrack {
        Project::multitrack()
    } else if args.motion {
        Project::motion()
    } else {
        Project::demo()
    };
    project
        .validate()
        .map_err(|e| lang.engine("Project validation failed", e))?;
    if let Some(view) = args.view {
        let target = match view {
            View::Source => None,
            View::Linked(wh) => Some(wh),
        };
        if project.variant().map(|v| [v.width, v.height]) != target {
            let mut editor = Controller::new(project)
                .map_err(|e| lang.engine("Could not load the project for reframing", e))?;
            editor
                .apply(Action::SelectVariant(target))
                .map_err(|e| lang.engine("Could not select the requested variant", e))?;
            return Ok(editor.project().clone());
        }
    }
    Ok(project)
}

fn inspect(p: &Project, args: &Args, out: &mut dyn Write) -> Result<(), String> {
    let lang = args.language;
    let frames = args.frames.clone().unwrap_or_else(|| {
        let mut list = vec![0, 25, 50, 75, 99, 100, 199, p.format.frames - 1];
        list.retain(|n| *n < p.format.frames);
        list.sort_unstable();
        list.dedup();
        list
    });
    let plans: Vec<FramePlan> = frames
        .into_iter()
        .map(|n| {
            p.plan(n)
                .map_err(|e| lang.engine(&format!("Could not inspect frame {n}"), e))
        })
        .collect::<Result<_, _>>()?;
    if args.json {
        line!(
            out,
            "{}",
            serde_json::to_string(&plans).map_err(|e| e.to_string())?
        );
    } else {
        line!(
            out,
            "{} · {} × {} · {}/{} {} · {} Hz · {} {}",
            p.name,
            p.output_format().width,
            p.output_format().height,
            p.format.fps[0],
            p.format.fps[1],
            lang.text("i/s", "fps"),
            p.format.audio_hz,
            lang.text("révision", "revision"),
            p.revision
        );
        if let Some(variant) = p.variant() {
            line!(
                out,
                "{} {} {} {} · {} {} × {}",
                lang.text("Variante", "Variant"),
                variant.id.0,
                lang.text("liée à la séquence", "linked to sequence"),
                variant.source.0,
                lang.text(
                    "positions dans le cadre source",
                    "positions in source frame"
                ),
                p.format.width,
                p.format.height
            );
        }
        line!(
            out,
            "{}",
            lang.text(
                "image     temps    média   source   trames stéréo      origine     Y (px)",
                "frame      time    media   source   stereo samples     origin      Y (px)"
            )
        );
        for plan in plans {
            let (n, d) = p
                .format
                .time_at(plan.frame)
                .map_err(|e| lang.engine("Could not compute the presentation time", e))?
                .parts();
            let y = plan
                .layers
                .first()
                .map_or_else(|| "—".into(), |l| format!("{:.3}", l.y));
            let src = plan
                .asset
                .map_or_else(|| "—".into(), |id| format!("s{}", id.0));
            line!(
                out,
                "{:5}  {:>8}  {:>6}   {:6}   [{:6},{:6}[  {:7}    {:>8}",
                plan.frame,
                format!("{n}/{d}"),
                src,
                plan.source_frame,
                plan.audio_start,
                plan.audio_end,
                plan.source_sample,
                y
            );
            if p.tracks.len() > 1 {
                for layer in &plan.video {
                    line!(
                        out,
                        "       V{} · {} {} · s{} {} {} · {} {:.1} %",
                        layer.track.0,
                        lang.text("plan", "clip"),
                        layer.clip.0,
                        layer.asset.0,
                        lang.text("image", "frame"),
                        layer.source_frame,
                        lang.text("opacité", "opacity"),
                        layer.opacity * 100.
                    );
                }
                for span in &plan.audio {
                    line!(
                        out,
                        "       A{} · [{}..{}[ · {} {} · gain {:.3}",
                        span.track.0,
                        span.start,
                        span.end,
                        lang.text("origine", "origin"),
                        span.source_sample,
                        span.gain
                    );
                }
            }
            if args.motion
                && let Some(l) = plan.layers.first()
            {
                line!(
                    out,
                    "       {} ({:.2}, {:.2}) px · {:.2} px · {:.2} %    {} ({:.2}, {:.2}) px · {:.2} %",
                    lang.text("titre", "title"),
                    l.x,
                    l.y,
                    l.size,
                    l.opacity * 100.,
                    lang.text("plan", "clip"),
                    plan.look.pan_x,
                    plan.look.pan_y,
                    plan.look.zoom * 100.
                );
            }
        }
    }
    Ok(())
}
fn frame(p: &Project, n: u64, path: &Path) -> Result<(), String> {
    let plan = p.plan(n)?;
    let pixels = gm_media::Renderer::new().render(p, &plan)?;
    let mut out = File::create_new(path).map_err(|e| e.to_string())?;
    let format = plan.output_format();
    let header = format!("P6\n{} {}\n255\n", format.width, format.height);
    out.write_all(header.as_bytes())
        .map_err(|e| e.to_string())?;
    let mut rgb = Vec::with_capacity(format.width as usize * 3);
    for row in pixels.chunks_exact(4 * format.width as usize) {
        rgb.clear();
        for b in row.as_chunks::<4>().0 {
            rgb.extend_from_slice(&[b[2], b[1], b[0]]);
        }
        out.write_all(&rgb).map_err(|e| e.to_string())?;
    }
    out.sync_all().map_err(|e| e.to_string())
}
fn run(raw: impl Iterator<Item = OsString>, stdout: &mut dyn Write) -> Result<(), String> {
    let args = read_args(raw)?;
    let lang = args.language;
    match args.action.as_str() {
        "" | "-h" | "--help" => {
            line!(stdout, "{}", lang.help());
            return Ok(());
        }
        "--version" => {
            line!(stdout, "genmovie-render {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        "index" => return index::run(&args, stdout),
        "timecode" => return timecode::run(&args, stdout),
        "inspect" | "init" | "frame" | "export" | "captions" | "verify" => {}
        _ => {
            return Err(match lang {
                Language::Fr => format!("Commande inconnue.\n{}", lang.help()),
                Language::En => format!("Unknown command “{}”.\n{}", args.action, lang.help()),
            });
        }
    }
    let p = load(&args)?;
    let range = args.start.unwrap_or(0)..args.end.unwrap_or(p.format.frames);
    if range.is_empty() || range.end > p.format.frames {
        return Err(match lang {
            Language::Fr => "Plage hors de la séquence".into(),
            Language::En => format!(
                "Invalid frame range. Expected 0 <= --start < --end <= {}. Received {}..{}.",
                p.format.frames, range.start, range.end
            ),
        });
    }
    let out = || {
        args.output.as_deref().ok_or(lang.text(
            "Indiquer une destination avec --output",
            "Specify an output destination with --output",
        ))
    };
    match args.action.as_str() {
        "inspect" => inspect(&p, &args, stdout),
        "init" => {
            let path = out()?;
            gm_store::Store::create(path, &p)
                .map_err(|e| lang.file("Could not create project folder", path, e))?;
            Ok(())
        }
        "frame" => {
            let path = out()?;
            frame(&p, range.start, path).map_err(|e| {
                lang.file(
                    &format!("Could not render frame {} to", range.start),
                    path,
                    e,
                )
            })
        }
        "export" => {
            let total = range.end - range.start;
            let (start, end) = (range.start, range.end);
            let path = out()?;
            let report =
                gm_media::export_with_report(&p, range, path, &AtomicBool::new(false), |n| {
                    if n % 50 == 0 || n == total {
                        eprintln!("{n}/{total} {}", lang.text("images", "frames"));
                    }
                })
                .map_err(|e| lang.file("Export failed for", path, e))?;
            if args.json {
                let receipt = serde_json::json!({"project":p.id,"revision":p.revision,
                    "start":start,"end":end,"format":p.output_format(),"report":report});
                line!(stdout, "{}", receipt);
            } else {
                line!(
                    stdout,
                    "{} · {} {} {:.2} s · {:.2} {}",
                    path_text(path),
                    total,
                    lang.text("images en", "frames in"),
                    report.elapsed_us as f64 / 1e6,
                    report.render_fps,
                    lang.text("i/s", "fps")
                );
            }
            Ok(())
        }
        "captions" => {
            let path = out()?;
            gm_store::subtitles::export(path, &p)
                .map_err(|e| lang.file("Could not export captions to", path, e))
        }
        "verify" => {
            let path = args.input.as_deref().ok_or(lang.text(
                "Indiquer le fichier sans perte avec --input",
                "Specify the lossless Matroska file with --input",
            ))?;
            let summary = verify::compare(&p, range, path, lang)
                .map_err(|e| lang.file("Verification failed for", path, e))?;
            line!(stdout, "{summary}");
            Ok(())
        }
        _ => unreachable!("command validated above"),
    }
}
fn main() -> ExitCode {
    match run(std::env::args_os().skip(1), &mut std::io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("GenMovie · {e}");
            ExitCode::FAILURE
        }
    }
}

#[test]
fn motion_is_an_independent_source() {
    let parse = |s: &str| read_args(s.split_ascii_whitespace().map(OsString::from));
    for other in [
        "--demo",
        "--project dossier",
        "--case projet.json",
        "--multitrack",
        "--portrait",
    ] {
        assert!(parse(&format!("inspect --motion {other}")).is_err());
    }
    let project = load(&parse("inspect --motion").unwrap()).unwrap();
    let frame = project.plan(50).unwrap();
    assert_eq!((frame.layers[0].x, frame.layers[0].y), (960., 567.));
    assert!((frame.look.zoom - 1.1).abs() < 1e-10);
    assert_eq!(frame.audio_start, 96_000);
}

#[test]
fn superposition_exposes_each_spatial_and_temporal_contribution() {
    let args = read_args(["inspect", "--multitrack"].into_iter().map(OsString::from)).unwrap();
    let project = load(&args).unwrap();
    let frame = project.plan(100).unwrap();
    assert_eq!(frame.video.len(), 3);
    assert_eq!(frame.audio.len(), 2);
    assert_eq!(frame.video[1].opacity, 0.5);
    assert_eq!(frame.audio_start, 192_000);
    assert_eq!(frame.layers.len(), 1);
}

#[test]
fn command_line_reframes_without_changing_the_edit() {
    let parse = |s: &str| read_args(s.split_ascii_whitespace().map(OsString::from));
    let portrait = load(&parse("inspect --multitrack --variant 1080x1920").unwrap()).unwrap();
    let source = Project::multitrack();
    assert_eq!(portrait.format, source.format);
    let frame = portrait.plan(50).unwrap();
    assert_eq!(frame.output_format().height, 1920);
    assert_eq!(frame.audio, source.plan(50).unwrap().audio);
    assert_eq!(frame.layers, source.plan(50).unwrap().layers);
    assert!(parse("init --variant 640").is_err());
    assert!(parse("inspect --variant source --variant 720x720").is_err());
    assert!(load(&parse("init --variant 0x720").unwrap()).is_err());
    assert!(
        load(&parse("inspect --variant source").unwrap())
            .unwrap()
            .variant()
            .is_none()
    );
}
