//! Adaptateur en lecture seule du cas de diagnostic. Les valeurs attendues
//! ne sont jamais désérialisées dans le modèle.
use crate::{Asset, AssetId, Clip, ClipId, Format, Key, KeyId, Mode, Project, PropertyKind, Title};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path};

#[derive(Deserialize)]
struct Case {
    schema: u32,
    project: String,
    format: CaseFormat,
    sources: Vec<Source>,
    clips: Vec<Pose>,
    title: CaseTitle,
}

#[derive(Deserialize)]
struct CaseFormat {
    width: u32,
    height: u32,
    fps: [u32; 2],
    #[serde(rename = "audioHz")]
    audio_hz: u32,
    frames: u64,
    space: String,
}

#[derive(Deserialize)]
struct Source {
    id: String,
    path: String,
    frames: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pose {
    id: String,
    source: String,
    start: u64,
    end: u64,
    source_in: u64,
    linked_audio: Option<String>,
}

#[derive(Deserialize)]
struct CaseTitle {
    id: String,
    start: u64,
    end: u64,
    text: String,
    property: String,
    units: String,
    keys: Vec<CaseKey>,
}

#[derive(Deserialize)]
struct CaseKey {
    at: u64,
    value: f64,
    mode: Mode,
}

fn remember(ids: &mut BTreeSet<String>, id: String) -> Result<(), String> {
    if id.trim().is_empty() || !ids.insert(id) {
        return Err("Identifiant vide ou dupliqué dans le cas".into());
    }
    Ok(())
}

impl Project {
    pub fn from_case(json: &str, base: &Path) -> Result<Self, String> {
        if json.len() > 2 * 1024 * 1024 {
            return Err("Cas de diagnostic trop volumineux".into());
        }
        let case: Case = serde_json::from_str(json).map_err(|e| format!("Cas illisible · {e}"))?;
        let f = case.format;
        if case.schema != 1
            || f.space != "Rec.709 SDR"
            || case.title.property != "y"
            || case.title.units != "px"
        {
            return Err("Version, espace ou unité du cas non pris en charge".into());
        }
        let format = Format {
            width: f.width,
            height: f.height,
            fps: f.fps,
            audio_hz: f.audio_hz,
            frames: f.frames,
        };
        format.validate()?;
        let mut project = Self {
            name: case.project,
            format,
            ..Self::empty()
        };
        let mut ids = BTreeSet::new();
        let mut assets = BTreeMap::new();
        for src in case.sources {
            let path = Path::new(&src.path);
            if path
                .components()
                .any(|c| !matches!(c, Component::Normal(_)))
            {
                return Err("Chemin de source extérieur au dossier du cas".into());
            }
            let name = path
                .file_name()
                .ok_or("Fichier du cas absent")?
                .to_string_lossy()
                .to_string();
            let id = AssetId(project.allocate()?);
            remember(&mut ids, src.id.clone())?;
            assets.insert(src.id, id);
            project.assets.push(Asset {
                id,
                name,
                path: Some(base.join(path)),
                frames: src.frames,
                has_audio: true,
                hdr: false,
                fingerprint: None,
            });
        }
        for c in case.clips {
            remember(&mut ids, c.id)?;
            let id = ClipId(project.allocate()?);
            let linked_audio = if let Some(audio) = c.linked_audio {
                remember(&mut ids, audio)?;
                Some(ClipId(project.allocate()?))
            } else {
                None
            };
            project.clips.push(Clip {
                speed: Vec::new(),
                track: crate::TrackId(1),
                opacity: 1.0,
                audio_offset: 0,
                transition: 0,
                id,
                asset: *assets.get(&c.source).ok_or("Source du cas inconnue")?,
                start: c.start,
                end: c.end,
                source_in: c.source_in,
                linked_audio,
                gain: 1.0,
                look: Default::default(),
                curves: BTreeMap::new(),
            });
        }
        project.clips.sort_by_key(|c| c.start);
        let t = case.title;
        remember(&mut ids, t.id)?;
        let mut title = Title::new(ClipId(project.allocate()?), t.text, t.start, t.end, format);
        for k in t.keys {
            if k.at > crate::project::MAX_EXACT {
                return Err("Temps de clé du cas hors limites".into());
            }
            title.curves.entry(PropertyKind::Y).or_default().push(Key {
                id: KeyId(project.allocate()?),
                at: i64::try_from(i128::from(k.at) - i128::from(t.start))
                    .map_err(|_| "Temps local du cas hors limites")?,
                value: k.value,
                mode: k.mode,
            });
        }
        project.titles.push(title);
        project.validate()?;
        Ok(project)
    }
}
