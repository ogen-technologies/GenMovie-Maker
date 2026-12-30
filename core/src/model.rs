use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf};
macro_rules! id {
    ($($name:ident),+) => {$(
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub u64);
    )+};
}
id!(
    ProjectId, SequenceId, AssetId, ClipId, PropertyId, KeyId, EffectId
);

pub const MAX_TRACKS: usize = 8;
pub const MAX_AUDIO_OFFSET: i64 = 480_000;
pub const MAX_TRACK_GAIN: f64 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TrackId(pub u64);

impl Default for TrackId {
    fn default() -> Self {
        Self(1)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Track {
    pub id: TrackId,
    pub hidden: bool,
    pub muted: bool,
    pub solo: bool,
    pub gain: f64,
    pub locked_video: bool,
    pub locked_audio: bool,
}

impl Default for Track {
    fn default() -> Self {
        Self {
            id: TrackId(1),
            hidden: false,
            muted: false,
            solo: false,
            gain: 1.0,
            locked_video: false,
            locked_audio: false,
        }
    }
}

fn normal_rate() -> i32 {
    100
}

fn one() -> f64 {
    1.0
}

fn first_track() -> Vec<Track> {
    vec![Track::default()]
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Copy)]
pub struct Format {
    pub width: u32,
    pub height: u32,
    pub fps: [u32; 2],
    pub audio_hz: u32,
    pub frames: u64,
}
impl Default for Format {
    fn default() -> Self {
        Self {
            width: 1920,
            height: 1080,
            fps: [25, 1],
            audio_hz: 48000,
            frames: 200,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Asset {
    pub id: AssetId,
    pub name: String,
    pub path: Option<PathBuf>,
    pub frames: u64,
    pub has_audio: bool,
    pub hdr: bool,
    pub fingerprint: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Clip {
    pub id: ClipId,
    #[serde(default)]
    pub track: TrackId,
    #[serde(default = "one")]
    pub opacity: f64,
    /// Retard du son lié, en trames stéréo à 48 kHz.
    #[serde(default)]
    pub audio_offset: i64,
    /// Durée en images du fondu enchaîné vers le plan contigu de droite.
    #[serde(default)]
    pub transition: u64,
    pub asset: AssetId,
    pub start: u64,
    pub end: u64,
    /// Ancre linéaire avant application des changements de vitesse.
    pub source_in: u64,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::speed::read_keys"
    )]
    pub speed: Vec<crate::SpeedKey>,
    pub linked_audio: Option<ClipId>,
    pub gain: f64,
    #[serde(default)]
    pub look: crate::Look,
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "crate::property::read_curves"
    )]
    pub curves: BTreeMap<PropertyKind, Vec<Key>>,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Hold,
    Linear,
    Smooth,
    Bezier { x1: f64, y1: f64, x2: f64, y2: f64 },
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Key {
    pub id: KeyId,
    /// Image relative au début de la pose. Une clé masquée peut être négative.
    pub at: i64,
    pub value: f64,
    pub mode: Mode,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Title {
    pub id: ClipId,
    pub text: String,
    #[serde(default)]
    pub graphic: crate::Graphic,
    pub start: u64,
    pub end: u64,
    pub y: f64,
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "crate::property::read_curves"
    )]
    pub curves: BTreeMap<PropertyKind, Vec<Key>>,
    pub x: f64,
    pub size: f64,
    pub opacity: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Project {
    pub schema: u32,
    pub id: ProjectId,
    pub sequence: SequenceId,
    pub name: String,
    pub revision: u64,
    pub next_id: u64,
    pub format: Format,
    #[serde(default, deserialize_with = "crate::variant::read_variants")]
    pub variants: Vec<crate::Variant>,
    #[serde(default)]
    pub active_variant: Option<SequenceId>,
    pub assets: Vec<Asset>,
    #[serde(default = "first_track")]
    pub tracks: Vec<Track>,
    pub clips: Vec<Clip>,
    pub titles: Vec<Title>,
    #[serde(default)]
    pub compositions: Vec<crate::Composition>,
    #[serde(default)]
    pub instances: Vec<crate::Instance>,
    pub locked: [bool; 3],
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Layer {
    pub id: ClipId,
    pub text: String,
    #[serde(default)]
    pub graphic: crate::Graphic,
    /// Forme de cache résolue dans la même composition, sans autre cache.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matte: Option<Box<Layer>>,
    /// Base locale vers monde, dans l'ordre des lignes. X/Y intègrent l'ancre.
    #[serde(default = "crate::geometry::identity")]
    pub basis: [f64; 4],
    pub x: f64,
    pub y: f64,
    pub size: f64,
    pub opacity: f64,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct VideoLayer {
    pub track: TrackId,
    pub clip: ClipId,
    pub asset: AssetId,
    pub synthetic: bool,
    pub source_frame: u64,
    pub look: crate::Look,
    pub opacity: f64,
}

/// Segment de gain exprimé en trames absolues de sortie. Les temps peuvent
/// déborder de la séquence après un rognage, sans tronquer la courbe.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct GainSegment {
    pub start: i128,
    pub end: i128,
    pub from: f64,
    pub to: f64,
    pub mode: Mode,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct AudioSpan {
    pub track: TrackId,
    /// Identifiant du plan auquel le son est lié.
    pub clip: ClipId,
    pub asset: AssetId,
    pub synthetic: bool,
    /// Première trame de la source correspondant à start.
    pub source_sample: u64,
    /// Pas de lecture, en centièmes de trame stéréo.
    #[serde(default = "normal_rate")]
    pub rate: i32,
    /// Reste euclidien de la position de départ dans la même unité.
    #[serde(default)]
    pub phase: u8,
    pub start: u64,
    pub end: u64,
    /// Gain total de la première trame, avant fondus en coordonnées source.
    pub gain: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automation: Option<GainSegment>,
    pub look: crate::Look,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FramePlan {
    /// Dimensions de la composition avant recadrage de sortie.
    pub format: Format,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<crate::OutputView>,
    pub revision: u64,
    pub frame: u64,
    pub clip: Option<ClipId>,
    pub asset: Option<AssetId>,
    pub synthetic: bool,
    pub source_frame: u64,
    pub audio_start: u64,
    pub audio_end: u64,
    pub source_sample: u64,
    pub gain: f64,
    #[serde(default)]
    pub look: crate::Look,
    #[serde(default)]
    pub video: Vec<VideoLayer>,
    #[serde(default)]
    pub audio: Vec<AudioSpan>,
    pub layers: Vec<Layer>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PropertyKind {
    X,
    Y,
    Size,
    Opacity,
    PanX,
    PanY,
    Zoom,
    ClipOpacity,
    Gain,
    Rotation,
    MaskX,
    MaskY,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PropertyRef {
    pub owner: ClipId,
    pub kind: PropertyKind,
}

/// Vue sans copie. Le repos reste stocké une seule fois dans le titre ou le plan.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Curve<'a> {
    pub rest: f64,
    pub keys: &'a [Key],
}

#[derive(Clone, Debug, PartialEq)]
pub enum EditProperty {
    Rest(f64),
    Set(i64, f64, Mode),
    Insert(i64),
    Clear(i64),
    Remove(Vec<KeyId>),
    Move(Vec<KeyId>, i64, f64),
    Duplicate(Vec<KeyId>, i64),
    /// Pivot local, numérateur et dénominateur d'un rapport strictement positif.
    Stretch(Vec<KeyId>, i64, u32, u32),
    Reverse(Vec<KeyId>),
    SetMode(Vec<KeyId>, Mode),
}
