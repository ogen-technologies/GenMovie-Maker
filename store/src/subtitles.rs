use gm_core::{Action, ClipId, Graphic, GraphicKind, Instance, Project, Title};
use std::io::Read;
use std::path::Path;

/// Premier indice dont le temps est supérieur ou égal à la borne SRT.
fn stamp(raw: &str, fps: [u32; 2]) -> Result<u64, String> {
    let vals = raw
        .trim()
        .split([':', ',', '.'])
        .map(|s| s.parse::<u64>().map_err(|_| "Horodatage SRT illisible"))
        .collect::<Result<Vec<_>, _>>()?;
    let [h, m, s, ms] = vals.as_slice() else {
        return Err("Borne SRT attendue au format HH:MM:SS,mmm".into());
    };
    if *h > 999 || *m >= 60 || *s >= 60 || *ms >= 1000 {
        return Err("Horodatage SRT hors limites".into());
    }
    let ticks = ((h * 60 + m) * 60 + s) * 1000 + ms;
    let index = (u128::from(ticks) * u128::from(fps[0])).div_ceil(1000 * u128::from(fps[1]));
    u64::try_from(index).map_err(|_| "Durée SRT hors limites".into())
}

pub fn import(path: &Path, project: &Project) -> Result<Action, String> {
    if !path.is_file() {
        return Err("Choisir un fichier SRT local".into());
    }
    let mut raw = String::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(2_097_153).read_to_string(&mut raw))
        .map_err(|e| format!("Sous-titres UTF-8 illisibles · {e}"))?;
    if raw.len() > 2_097_152 {
        return Err("Fichier SRT supérieur à 2 Mio".into());
    }
    parse(&raw, project)
}
fn parse(raw: &str, project: &Project) -> Result<Action, String> {
    let f = project.format;
    let mut next = project.next_id;
    let mut actions = vec![];
    for block in raw
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .split("\n\n")
    {
        let mut lines = block.trim().lines();
        let Some(index) = lines.next() else {
            continue;
        };
        let line = if index.contains("-->") {
            index
        } else {
            lines.next().ok_or("Borne de sous-titre manquante")?
        };
        let (a, b) = line.split_once("-->").ok_or("Séparateur SRT manquant")?;
        let (from, to) = (stamp(a, f.fps)?, stamp(b, f.fps)?);
        if from >= to || to > f.frames {
            return Err(format!("Sous-titre vide ou hors séquence · {line}"));
        }
        let text = lines.collect::<Vec<_>>().join("\n");
        if text.is_empty() || text.chars().count() > 500 || text.lines().count() > 4 {
            return Err("Sous-titre vide ou trop long".into());
        }
        let h = f64::from(f.height);
        actions.push(Action::AddTitle(text, from, to));
        let id = ClipId(next);
        actions.push(Action::Graphic(
            id,
            Graphic {
                kind: GraphicKind::Caption,
                ..Graphic::default()
            },
        ));
        actions.push(Action::Style(
            id,
            f64::from(f.width) * 0.5,
            (h * 0.05).max(1.),
            1.,
        ));
        actions.push(Action::SetY(id, h * 0.86));
        next += 1;
        if actions.len() > 40_000 {
            return Err("Plus de 10 000 sous-titres".into());
        }
    }
    if actions.is_empty() {
        return Err("Fichier SRT vide".into());
    }
    Ok(Action::Group(actions))
}
/// Le milliseconde arrondie vers le bas est l'inverse de l'arrondi supérieur
/// à l'import, y compris à 30000/1001. Aucun cumul d'erreur entre les blocs.
fn timestamp(n: u64, fps: [u32; 2]) -> Result<String, String> {
    let ms = u128::from(n) * 1000 * u128::from(fps[1]) / u128::from(fps[0]);
    if ms >= 3_600_000_000 {
        return Err("Horodatage SRT hors limites".into());
    }
    Ok(format!(
        "{:02}:{:02}:{:02},{:03}",
        ms / 3_600_000,
        ms / 60_000 % 60,
        ms / 1000 % 60,
        ms % 1000
    ))
}

fn collect<'a>(
    project: &'a Project,
    titles: &'a [Title],
    instances: &'a [Instance],
    local: std::ops::Range<u64>,
    base: u64,
    out: &mut Vec<(u64, u64, &'a str)>,
) -> Result<(), String> {
    for t in titles
        .iter()
        .filter(|t| t.graphic.kind == GraphicKind::Caption)
    {
        let start = local.start.max(t.start);
        let end = local.end.min(t.end);
        if start >= end {
            continue;
        }
        if out.len() >= 10_000
            || t.text.trim().is_empty()
            || t.text.chars().count() > 500
            || t.text.contains('\r')
            || t.text.lines().count() > 4
            || t.text.lines().any(|line| line.trim().is_empty())
        {
            return Err("Sous-titre vide, trop long ou contenant une ligne vide".into());
        }
        out.push((
            base + (start - local.start),
            base + (end - local.start),
            t.text.as_str(),
        ));
    }
    for i in instances {
        let start = local.start.max(i.start);
        let end = local.end.min(i.end);
        if start >= end {
            continue;
        }
        let def = project
            .composition(i.composition)
            .ok_or("Composition de sous-titres absente")?;
        let from = i.source_in + (start - i.start);
        collect(
            project,
            &def.titles,
            &def.instances,
            from..from + (end - start),
            base + (start - local.start),
            out,
        )?;
    }
    Ok(())
}

pub fn encode(project: &Project) -> Result<String, String> {
    use std::fmt::Write;
    project.validate()?;
    let mut cues = Vec::new();
    collect(
        project,
        &project.titles,
        &project.instances,
        0..project.format.frames,
        0,
        &mut cues,
    )?;
    if cues.is_empty() {
        return Err("Aucun sous-titre à exporter".into());
    }
    cues.sort_by_key(|&(start, end, _)| (start, end));
    let mut text = String::new();
    for (i, (start, end, line)) in cues.into_iter().enumerate() {
        let fps = project.format.fps;
        writeln!(
            &mut text,
            "{}\n{} --> {}\n{}\n",
            i + 1,
            timestamp(start, fps)?,
            timestamp(end, fps)?,
            line
        )
        .map_err(|e| e.to_string())?;
        if text.len() > 2_097_152 {
            return Err("Fichier SRT supérieur à 2 Mio".into());
        }
    }
    Ok(text)
}

pub fn export(path: &Path, project: &Project) -> Result<(), String> {
    if !path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("srt"))
    {
        return Err("Choisir un nouveau fichier .srt".into());
    }
    let text = encode(project)?;
    let dest = std::path::absolute(path).map_err(crate::io)?;
    crate::disk::write_atomic(&dest, text.as_bytes(), false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gm_core::Controller;
    #[test]
    fn captions_survive_fractional_grid_and_nested_timeline() -> Result<(), String> {
        let mut p = Project::demo();
        p.format.fps = [30000, 1001];
        let mut editor = Controller::new(p)?;
        let id = ClipId(editor.project().next_id);
        editor.apply(parse(
            "1\n00:00:00,534 --> 00:00:02,034\nÀ bientôt\nMerci",
            editor.project(),
        )?)?;
        let baseline = encode(editor.project())?;
        assert!(!baseline.contains("HORIZON"));
        editor.apply(Action::Nest(vec![editor.project().titles[0].id, id]))?;
        assert_eq!(encode(editor.project())?, baseline);
        let mut dest = Project::empty();
        dest.format.fps = [30000, 1001];
        dest.format.frames = 200;
        let mut copy = Controller::new(dest)?;
        copy.apply(parse(&baseline, copy.project())?)?;
        assert_eq!(encode(copy.project())?, baseline);
        Ok(())
    }
    #[test]
    fn exact_end_and_multiline() {
        let mut c = Controller::new(Project::empty()).unwrap();
        let action = parse(
            "\u{feff}1\r\n00:00:00,500 --> 00:00:01,000\r\nSalut\r\nà vous\r\n",
            c.project(),
        )
        .unwrap();
        c.apply(action).unwrap();
        assert_eq!(c.project().titles[0].start, 13);
        assert_eq!(
            c.project().plan(24).unwrap().layers[0].text,
            "Salut\nà vous"
        );
        assert!(c.project().plan(25).unwrap().layers.is_empty());
        c.undo().unwrap();
        assert!(c.project().titles.is_empty());
        assert!(parse("1\n00:00:09,000 --> 00:00:10,000\nx", c.project()).is_err());
    }
}
