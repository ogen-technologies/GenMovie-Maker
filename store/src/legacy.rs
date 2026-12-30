//! Lecteurs des schémas 1 et 2, pour le manifeste comme pour chaque instantané GMJ1.
//! Seuls les champs qui diffèrent ont une conversion. Ces structures ne sont
//! jamais exposées au contrôleur et ne peuvent pas être sérialisées.
use gm_core::{
    Asset, Clip, ClipId, Composition, Format, Instance, Key, PROJECT_SCHEMA, Project, ProjectId,
    PropertyKind, SequenceId, Title, Track, TrackId,
};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "T: Deserialize<'de>"))]
struct Manifest<T> {
    schema: u32,
    id: ProjectId,
    sequence: SequenceId,
    name: String,
    revision: u64,
    next_id: u64,
    format: Format,
    assets: Vec<Asset>,
    clips: Vec<Clip>,
    titles: Vec<T>,
    #[serde(default)]
    compositions: Vec<Definition<T>>,
    #[serde(default)]
    instances: Vec<Instance>,
    locked: [bool; 3],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Definition<T> {
    id: SequenceId,
    name: String,
    frames: u64,
    titles: Vec<T>,
    instances: Vec<Instance>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TitleV1 {
    id: ClipId,
    text: String,
    start: u64,
    end: u64,
    y: f64,
    keys: Vec<Key>,
    x: f64,
    size: f64,
    opacity: f64,
}

fn upgrade(titles: Vec<TitleV1>) -> Result<Vec<Title>, String> {
    titles
        .into_iter()
        .map(|mut t| {
            let mut curves = BTreeMap::new();
            if !t.keys.is_empty() {
                for key in &mut t.keys {
                    // Dans une définition imbriquée, les temps v1 sont déjà dans
                    // la grille de cette définition. L'instance ne se projette pas ici.
                    if !(0..(1i64 << 53)).contains(&key.at) {
                        return Err("Temps de clé invalide dans le schéma 1".into());
                    }
                    key.at = i64::try_from(i128::from(key.at) - i128::from(t.start))
                        .map_err(|_| "Décalage de clé hors limites dans le schéma 1")?;
                }
                curves.insert(PropertyKind::Y, t.keys);
            }
            Ok(Title {
                graphic: Default::default(),
                id: t.id,
                text: t.text,
                start: t.start,
                end: t.end,
                y: t.y,
                curves,
                x: t.x,
                size: t.size,
                opacity: t.opacity,
            })
        })
        .collect()
}

// Les nouveaux attributs ont des valeurs par défaut pour les lecteurs du
// schéma 3. Une entrée ancienne ne doit pas activer les nouveaux effets.
fn compatible(clip: &Clip) -> bool {
    let l = clip.look;
    let old = gm_core::Look {
        zoom: l.zoom,
        pan_x: l.pan_x,
        pan_y: l.pan_y,
        exposure: l.exposure,
        saturation: l.saturation,
        vignette: l.vignette,
        blur: l.blur,
        fade_in: l.fade_in,
        fade_out: l.fade_out,
        audio_in: l.audio_in,
        audio_out: l.audio_out,
        start: l.start,
        end: l.end,
        ..Default::default()
    };
    clip.speed.is_empty()
        && l == old
        && clip.curves.keys().all(|kind| {
            matches!(
                kind,
                PropertyKind::Zoom | PropertyKind::PanX | PropertyKind::PanY
            )
        })
}

/// Les clés du schéma 2 sont déjà locales, y compris dans les définitions.
/// Décoder en structures typées préserve notamment le rejet des courbes
/// dupliquées, qui seraient écrasées par un passage via serde_json::Value.
fn convert<T: serde::de::DeserializeOwned>(
    bytes: &[u8],
    version: u32,
    titles: impl Fn(Vec<T>) -> Result<Vec<Title>, String>,
) -> Result<Project, String> {
    let source: Manifest<T> = serde_json::from_slice(bytes)
        .map_err(|e| format!("Projet de schéma {version} illisible · {e}"))?;
    if source.schema != version
        || source.clips.iter().any(|clip| {
            !compatible(clip)
                || clip.track != TrackId(1)
                || clip.transition != 0
                || clip.opacity != 1.0
                || clip.audio_offset != 0
                || (version == 1 && !clip.curves.is_empty())
        })
    {
        return Err(format!("Plan incompatible avec le schéma {version}"));
    }
    let compositions = source
        .compositions
        .into_iter()
        .map(|c| {
            Ok(Composition {
                id: c.id,
                name: c.name,
                frames: c.frames,
                tracks: Vec::new(),
                clips: Vec::new(),
                titles: titles(c.titles)?,
                instances: c.instances,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let track = Track {
        locked_video: source.locked[0],
        locked_audio: source.locked[1],
        ..Track::default()
    };
    Ok(Project {
        schema: PROJECT_SCHEMA,
        variants: Vec::new(),
        active_variant: None,
        id: source.id,
        sequence: source.sequence,
        name: source.name,
        revision: source.revision,
        next_id: source.next_id,
        format: source.format,
        assets: source.assets,
        clips: source.clips,
        tracks: vec![track],
        titles: titles(source.titles)?,
        compositions,
        instances: source.instances,
        locked: source.locked,
    })
}

pub(super) fn read(bytes: &[u8], version: u32) -> Result<Project, String> {
    match version {
        1 => convert(bytes, version, upgrade),
        2 => convert(bytes, version, |titles: Vec<Title>| {
            if titles
                .iter()
                .any(|t| t.graphic != gm_core::Graphic::default())
            {
                return Err("Calque graphique incompatible avec le schéma 2".into());
            }
            Ok(titles)
        }),
        _ => Err("Version de migration inconnue".into()),
    }
}
