use crate::process::{Process, RUNNING, Stop, check, local_input};
use gm_core::{Asset, AssetId, Format};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::fs::{File, Metadata, OpenOptions};
use std::io::{Read, Seek};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::sync::{Condvar, Mutex};
use std::time::Duration;

mod color;
pub(crate) use color::Color;

/// Seule la détection explicite du transfert PQ/HLG autorise l'interface
/// à proposer une conversion. Un chemin ou un message peut contenir « HDR ».
#[derive(Debug, PartialEq, Eq)]
pub enum ImportError {
    ConvertHdr,
    Other(String),
}

impl std::fmt::Display for ImportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::ConvertHdr => {
                "Vidéo HDR. Confirmer la conversion en SDR Rec.709 pour l’importer."
            }
            Self::Other(message) => message,
        })
    }
}

impl std::error::Error for ImportError {}

impl From<&str> for ImportError {
    fn from(message: &str) -> Self {
        Self::Other(message.into())
    }
}

impl From<String> for ImportError {
    fn from(message: String) -> Self {
        Self::Other(message)
    }
}

impl From<ImportError> for String {
    fn from(error: ImportError) -> Self {
        error.to_string()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Stamp {
    dev: u64,
    ino: u64,
    len: u64,
    changed: (i64, i64),
}

impl From<Metadata> for Stamp {
    fn from(m: Metadata) -> Self {
        Self {
            dev: m.dev(),
            ino: m.ino(),
            len: m.len(),
            changed: (m.ctime(), m.ctime_nsec()),
        }
    }
}

pub(crate) fn stamp(path: &Path) -> Result<Stamp, String> {
    path.metadata().map(Stamp::from).map_err(|e| {
        format!(
            "Média indisponible « {} » : {e}. Retrouver l’original.",
            path.display()
        )
    })
}

fn open(path: &Path) -> Result<(File, Stamp), String> {
    // O_NONBLOCK empêche l'import d'un tube nommé de suspendre l'interface.
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(path)
        .map_err(|e| format!("Ouverture impossible « {} » : {e}", path.display()))?;
    let m = f.metadata().map_err(|e| e.to_string())?;
    if !m.is_file() || m.len() == 0 {
        return Err("Choisir un fichier vidéo local non vide.".into());
    }
    Ok((f, Stamp::from(m)))
}

struct Digests {
    state: Mutex<DigestState>,
    changed: Condvar,
}
struct DigestState {
    ready: VecDeque<(Stamp, String)>,
    computing: Vec<Stamp>,
}

// La place est libérée même si le premier lecteur est annulé, échoue ou
// remonte une panique. Les autres lecteurs peuvent alors reprendre le calcul
// avec leur propre descripteur et leur propre demande d'annulation.
struct Computing<'a>(&'a Digests, Stamp);
impl Drop for Computing<'_> {
    fn drop(&mut self) {
        let cache = self.0;
        if let Ok(mut state) = cache.state.lock() {
            state.computing.retain(|key| *key != self.1);
        }
        cache.changed.notify_all();
    }
}

impl Digests {
    const LIMIT: usize = 256;
    const fn new() -> Self {
        Self {
            state: Mutex::new(DigestState {
                ready: VecDeque::new(),
                computing: Vec::new(),
            }),
            changed: Condvar::new(),
        }
    }

    fn get(
        &self,
        stamp: Stamp,
        cancel: &dyn Stop,
        compute: impl FnOnce() -> Result<String, String>,
    ) -> Result<String, String> {
        const ERROR: &str = "Cache d’empreintes indisponible.";
        let mut state = self.state.lock().map_err(|_| ERROR)?;
        loop {
            check(cancel)?;
            if let Some((_, hex)) = state.ready.iter().find(|(s, _)| *s == stamp) {
                return Ok(hex.clone());
            }
            if state.computing.len() < Self::LIMIT && !state.computing.contains(&stamp) {
                state.computing.push(stamp);
                break;
            }
            state = self
                .changed
                .wait_timeout(state, Duration::from_millis(25))
                .map_err(|_| ERROR)?
                .0;
        }
        drop(state);
        let _claim = Computing(self, stamp);
        // Ne pas sérialiser les lectures de fichiers distincts.
        let value = compute()?;
        let mut state = self.state.lock().map_err(|_| ERROR)?;
        if state.ready.len() >= Self::LIMIT {
            state.ready.pop_front();
        }
        state.ready.push_back((stamp, value.clone()));
        Ok(value)
    }
}

fn hash(file: &mut File, original: Stamp, cancel: &dyn Stop) -> Result<String, String> {
    static DIGESTS: Digests = Digests::new();
    DIGESTS.get(original, cancel, || hash_original(file, original, cancel))
}

/// Contrôle hors du fil Qt. Évite de lancer un décodeur pour chaque entrée
/// du chutier. Les anciens projets sans empreinte conservent leur chemin.
pub fn check_original(asset: &Asset, cancel: &AtomicBool) -> Result<(), String> {
    let Some(path) = asset.path.as_deref() else {
        return Ok(());
    };
    let (mut file, original) = open(path)?;
    if let Some(expected) = &asset.fingerprint
        && (&hash(&mut file, original, cancel)? != expected || stamp(path)? != original)
    {
        return Err("Original remplacé ou modifié.".into());
    }
    Ok(())
}

fn hash_original(file: &mut File, original: Stamp, cancel: &dyn Stop) -> Result<String, String> {
    let mut buffer = vec![0; 256 * 1024];
    let mut hash = Sha256::new();
    loop {
        check(cancel)?;
        let n = file
            .read(&mut buffer)
            .map_err(|e| format!("Lecture de l’original : {e}"))?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    file.rewind()
        .map_err(|e| format!("Retour au début de la source : {e}"))?;
    let digest = format!("{:x}", hash.finalize());
    if original != Stamp::from(file.metadata().map_err(|e| e.to_string())?) {
        return Err("Média modifié pendant le calcul de l’empreinte.".into());
    }
    Ok(digest)
}

pub(crate) fn inspect(file: File, output: bool, cancel: &dyn Stop) -> Result<Value, String> {
    check(cancel)?;
    let mut cmd = Command::new("ffprobe");
    cmd.args([
        "-v",
        "error",
        "-max_alloc",
        "268435456",
        "-threads",
        "2",
        "-of",
        "json",
    ]);
    if output {
        cmd.arg("-count_packets");
    }
    cmd.args(["-show_entries",
        "stream=index,codec_type,codec_name,width,height,sample_aspect_ratio,avg_frame_rate,r_frame_rate,time_base,start_pts,duration_ts,duration,sample_rate,channels,pix_fmt,color_transfer,color_space,color_range,color_primaries,nb_read_packets:stream_disposition=attached_pic:stream_tags=DURATION,alpha_mode:stream_side_data=rotation:format=duration,format_name,start_time",
    ]);
    local_input(&mut cmd, file);
    Process::reader(&mut cmd, "Analyse du média")?.metadata(cancel)
}

pub(crate) fn number(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

pub(crate) fn ratio(text: &Value) -> Option<[u32; 2]> {
    let (a, b) = text.as_str()?.split_once('/')?;
    let a = a.parse().ok()?;
    let b = b.parse().ok()?;
    (a != 0 && b != 0).then_some([a, b])
}

pub(crate) fn micros(text: &Value) -> Option<u64> {
    let s = text.as_str()?;
    let (seconds, fraction) = s.split_once('.').unwrap_or((s, ""));
    let fraction = fraction.as_bytes();
    if fraction.len() > 6 || !fraction.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let digits = fraction
        .iter()
        .fold(0u64, |a, b| a * 10 + u64::from(*b - b'0'));
    seconds
        .parse::<u64>()
        .ok()?
        .checked_mul(1_000_000)?
        .checked_add(digits * 10u64.pow(6 - fraction.len() as u32))
}

fn duration_frames(
    video: &Value,
    info: &Value,
    format: &Format,
    time_base: [u32; 2],
) -> Result<u64, String> {
    let (n, d) = if let Some(ticks) = number(&video["duration_ts"]).filter(|n| *n > 0) {
        (
            u128::from(ticks) * u128::from(time_base[0]),
            u128::from(time_base[1]),
        )
    } else {
        let us = micros(&video["duration"])
            .or_else(|| micros(&info["format"]["duration"]))
            .ok_or("Durée vidéo inconnue. Vérifier la source.")?;
        (u128::from(us), 1_000_000)
    };
    if n == 0 || n > d * 86_400 {
        return Err("Durée vidéo hors limites (maximum 24 h).".into());
    }
    let [num, den] = format.fps;
    if num == 0 || den == 0 {
        return Err("Cadence de séquence invalide.".into());
    }
    let scaled = n * u128::from(num);
    let base = d * u128::from(den);
    // Le conteneur Matroska arrondit souvent le dernier PTS à la milliseconde.
    // Ne pas créer une image fantôme pour cet arrondi.
    let rem = scaled % base;
    let frames = if rem * 1000 <= d * u128::from(num) {
        scaled / base
    } else {
        scaled.div_ceil(base)
    };
    u64::try_from(frames.max(1)).map_err(|_| "Média trop long.".into())
}

// AVC 4:2:0 n'a pas d'alpha. Un canal déclaré suffit à refuser cette voie,
// même si le premier plan est opaque. Matroska peut signaler une couche
// auxiliaire dans les métadonnées plutôt que dans le nom du format vidéo.
fn carries_alpha(video: &Value) -> bool {
    let pixel = video["pix_fmt"].as_str().unwrap_or_default();
    pixel.is_empty()
        || [
            "rgba", "bgra", "argb", "abgr", "yuva", "gbrap", "ya8", "ya16", "ayuv", "vuya", "pal8",
            "yaf",
        ]
        .iter()
        .any(|prefix| pixel.starts_with(prefix))
        || video["tags"].as_object().is_some_and(|tags| {
            tags.iter().any(|(key, value)| {
                key.eq_ignore_ascii_case("alpha_mode")
                    && !matches!(value.as_str(), Some("0" | "none"))
                    && value.as_i64() != Some(0)
            })
        })
}

// Corriger le pas horizontal avant la rotation. Les formats anamorphiques
// sont arrondis au nombre pair de pixels le plus proche pour les sorties
// 4:2:0. Une suggestion impossible laisse le choix des préréglages au studio.
fn display_size(width: u64, height: u64, sar: Option<&str>, rotation: i64) -> Option<[u32; 2]> {
    if rotation % 90 != 0 {
        return None;
    }
    let width = match sar {
        None | Some("N/A" | "0:1" | "1:1") => width,
        Some(text) => {
            let (n, d) = text.split_once(':')?;
            let (n, d) = (
                u64::from(n.parse::<u32>().ok()?),
                u64::from(d.parse::<u32>().ok()?),
            );
            let scaled = width.checked_mul(n)?;
            if d == 0 || !(2 * d..=8192 * d).contains(&scaled) {
                return None;
            }
            (scaled + d) / (2 * d) * 2
        }
    };
    if !width.is_multiple_of(2) || !height.is_multiple_of(2) {
        return None;
    }
    let (width, height) = (u32::try_from(width).ok()?, u32::try_from(height).ok()?);
    Format {
        width,
        height,
        ..Format::default()
    }
    .validate()
    .ok()?;
    Some(if rotation.rem_euclid(180) == 90 {
        [height, width]
    } else {
        [width, height]
    })
}

#[derive(Clone)]
pub(crate) struct Source {
    pub(crate) stamp: Stamp,
    pub(crate) fingerprint: Option<String>,
    pub(crate) video: u64,
    pub(crate) display_size: Option<[u32; 2]>,
    pub(crate) anamorphic: bool,
    pub(crate) audio: Option<u64>,
    pub(crate) frames: u64,
    pub(crate) video_pts: i64,
    pub(crate) audio_origin: i64,
    pub(crate) hdr: bool,
    pub(crate) has_alpha: bool,
    pub(crate) coarse_cfr: bool,
    pub(crate) short_preroll: bool,
    pub(crate) color: Color,
}

impl Source {
    pub(crate) fn read(
        path: &Path,
        format: &Format,
        allow_hdr: bool,
        with_hash: bool,
        cancel: &dyn Stop,
    ) -> Result<Self, ImportError> {
        format.validate()?;
        let (mut file, original) = open(path)?;
        let fingerprint = with_hash
            .then(|| hash(&mut file, original, cancel))
            .transpose()?;
        let info = inspect(file, false, cancel)?;
        if stamp(path)? != original {
            return Err("La source a changé pendant l’analyse.".into());
        }
        let streams = info["streams"].as_array().ok_or("Aucune piste média.")?;
        let v = streams
            .iter()
            .find(|s| s["codec_type"] == "video" && s["disposition"]["attached_pic"] != 1)
            .ok_or("Aucune piste vidéo décodable.")?;
        let video = number(&v["index"]).ok_or("Index de piste vidéo absent.")?;
        let audio = streams
            .iter()
            .find(|s| s["codec_type"] == "audio")
            .and_then(|s| number(&s["index"]));
        let height = number(&v["height"]).unwrap_or(0);
        let width = number(&v["width"]).unwrap_or(0);
        if !(1..=8192).contains(&width)
            || !(1..=8192).contains(&height)
            || width * height > 35_389_440
        {
            return Err("Définition source invalide ou supérieure à 8K.".into());
        }
        let hdr = matches!(
            v["color_transfer"].as_str(),
            Some("smpte2084" | "arib-std-b67")
        );
        if hdr && !allow_hdr {
            return Err(ImportError::ConvertHdr);
        }
        let tb = ratio(&v["time_base"]).ok_or("Base de temps vidéo absente.")?;
        let video_pts = v["start_pts"].as_i64().unwrap_or(0);
        let audio_origin = i64::try_from(
            (i128::from(video_pts) * i128::from(tb[0]) * i128::from(format.audio_hz))
                .div_euclid(i128::from(tb[1])),
        )
        .map_err(|_| "Origine audio hors limites.")?;
        let frames = duration_frames(v, &info, format, tb)?;
        // À 30000/1001, Matroska inscrit 67 ms à l'image 2. Un arrondi
        // systématiquement supérieur la repousserait à la troisième image.
        let [n, d] = format.fps;
        let coarse_cfr = ratio(&v["avg_frame_rate"]) == Some(format.fps)
            && ratio(&v["r_frame_rate"]) == Some(format.fps)
            && !(u64::from(tb[1]) * u64::from(d)).is_multiple_of(u64::from(tb[0]) * u64::from(n));
        let rotation = v["side_data_list"]
            .as_array()
            .and_then(|list| list.iter().find_map(|data| data["rotation"].as_i64()))
            .unwrap_or(0);
        let sar = v["sample_aspect_ratio"].as_str();
        let display_size = display_size(width, height, sar, rotation);
        Ok(Self {
            display_size,
            anamorphic: !matches!(sar, None | Some("N/A" | "0:1" | "1:1")),
            stamp: original,
            fingerprint,
            video,
            audio,
            frames,
            video_pts,
            audio_origin,
            hdr,
            has_alpha: carries_alpha(v),
            color: Color::read(v, width, height, rotation)?,
            coarse_cfr,
            // Le point de recherche du conteneur et la première image
            // H.264 partagent le même zéro. Exiger les deux métadonnées.
            short_preroll: !coarse_cfr
                && v["codec_name"] == "h264"
                && v["start_pts"].as_i64() == Some(0)
                && micros(&info["format"]["start_time"]) == Some(0)
                && info["format"]["format_name"].as_str().is_some_and(|names| {
                    names
                        .split(',')
                        .any(|name| matches!(name, "mov" | "matroska"))
                }),
        })
    }

    pub(crate) fn reopen(&self, path: &Path) -> Result<File, String> {
        let (file, current) = open(path)?;
        if current != self.stamp {
            return Err("Média modifié, retrouver ou réimporter l’original.".into());
        }
        Ok(file)
    }
}

/// Inspecte une source locale. Le consentement ne s'applique qu'à ce média.
pub fn probe(path: &Path, format: &Format, allow_hdr: bool) -> Result<Asset, String> {
    probe_cancelable(path, format, allow_hdr, &RUNNING)
}

pub fn probe_cancelable(
    path: &Path,
    format: &Format,
    allow_hdr: bool,
    cancel: &AtomicBool,
) -> Result<Asset, String> {
    probe_for_import(path, format, allow_hdr, cancel).map_err(Into::into)
}

pub fn probe_for_import(
    path: &Path,
    format: &Format,
    allow_hdr: bool,
    cancel: &AtomicBool,
) -> Result<Asset, ImportError> {
    probe_with_size(path, format, allow_hdr, cancel).map(|(asset, _)| asset)
}

/// Les dimensions de présentation sont une suggestion de format lors de la
/// première insertion. Elles ne deviennent jamais une seconde source de temps.
pub fn probe_with_size(
    path: &Path,
    format: &Format,
    allow_hdr: bool,
    cancel: &AtomicBool,
) -> Result<(Asset, Option<[u32; 2]>), ImportError> {
    check(cancel)?;
    let source = Source::read(path, format, allow_hdr, true, cancel)?;
    Ok((
        Asset {
            id: AssetId(0),
            name: path
                .file_name()
                .ok_or("Nom de média absent.")?
                .to_string_lossy()
                .into_owned(),
            path: Some(path.to_owned()),
            frames: source.frames,
            has_audio: source.audio.is_some(),
            hdr: source.hdr,
            fingerprint: source.fingerprint,
        },
        source.display_size,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Barrier;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;

    #[test]
    fn square_pixel_suggestion_applies_rotation_last_and_obeys_output_limits() {
        let size = |sar, rotation| display_size(720, 576, sar, rotation);
        assert_eq!(size(Some("16:15"), 0), Some([768, 576]));
        assert_eq!(size(Some("16:15"), -90), Some([576, 768]));
        assert_eq!(size(Some("64:45"), 270), Some([576, 1024]));
        assert_eq!(display_size(720, 480, Some("32:27"), 0), Some([854, 480]));
        assert_eq!(size(None, 180), Some([720, 576]));
        assert_eq!(size(Some("0:1"), 90), Some([576, 720]));
        assert_eq!(size(Some("1:1"), 45), None);
        for sar in ["1:0", "0:0", "0:7", "4294967295:1", "1:5000", "2/1"] {
            assert_eq!(size(Some(sar), 0), None, "{sar}");
        }
        assert_eq!(display_size(4096, 4096, Some("2:1"), 0), None);
        assert_eq!(display_size(720, 575, Some("16:15"), 0), None);
    }

    #[test]
    fn unsupported_color_tags_are_not_interpreted_as_ffmpeg_options() {
        let tags = [
            serde_json::json!({"color_primaries":"unknown,trim"}),
            serde_json::json!({"color_transfer":"log100"}),
            serde_json::json!({"color_space":"ictcp"}),
            serde_json::json!({"color_range":"tv","pix_fmt":"rgb24"}),
        ];
        for video in tags {
            assert!(Color::read(&video, 160, 90, 0).is_err());
        }
    }

    #[test]
    fn alpha_is_detected_on_packed_planar_and_auxiliary_streams() {
        for fmt in [
            "bgra",
            "rgba64le",
            "gbrapf32le",
            "yuva420p10le",
            "ya8",
            "pal8",
        ] {
            assert!(carries_alpha(&serde_json::json!({"pix_fmt":fmt})));
        }
        assert!(carries_alpha(
            &serde_json::json!({"pix_fmt":"yuv420p","tags":{"ALPHA_MODE":"1"}})
        ));
        for fmt in ["yuv420p", "yuv444p16le", "gbrp", "rgb24"] {
            assert!(!carries_alpha(
                &serde_json::json!({"pix_fmt":fmt,"tags":{"alpha_mode":"0"}})
            ));
        }
    }

    const FILE: Stamp = Stamp {
        dev: 1,
        ino: 2,
        len: 1000,
        changed: (3, 4),
    };

    #[test]
    fn simultaneous_fingerprint_uses_one_reader_and_rechecks_modified_files() -> Result<(), String>
    {
        let cache = Digests::new();
        let workers = Barrier::new(6);
        let reads = AtomicUsize::new(0);
        thread::scope(|scope| {
            for _ in 0..6 {
                scope.spawn(|| {
                    workers.wait();
                    let digest = cache
                        .get(FILE, &RUNNING, || {
                            reads.fetch_add(1, Ordering::Relaxed);
                            thread::sleep(Duration::from_millis(30));
                            Ok("abc".into())
                        })
                        .unwrap();
                    assert_eq!(digest, "abc");
                });
            }
        });
        assert_eq!(reads.load(Ordering::Relaxed), 1);
        let changed = Stamp {
            changed: (3, 5),
            ..FILE
        };
        assert_eq!(
            cache.get(changed, &RUNNING, || Ok("nouveau".into()))?,
            "nouveau"
        );
        Ok(())
    }

    #[test]
    fn fingerprint_wait_is_cancelable_and_failed_leader_releases_its_claim() -> Result<(), String> {
        struct StopAfterWait(AtomicBool);
        impl Stop for StopAfterWait {
            fn stopped(&self) -> bool {
                self.0.swap(true, Ordering::Relaxed)
            }
        }
        let cache = Digests::new();
        let cancelled = StopAfterWait(AtomicBool::new(false));
        let leader = cache.get(FILE, &RUNNING, || {
            let other = cache.get(FILE, &cancelled, || panic!("double calcul"));
            assert!(other.unwrap_err().contains("annulé"));
            // Une source distincte ne dépend pas de la première.
            let key = Stamp { ino: 3, ..FILE };
            assert_eq!(cache.get(key, &RUNNING, || Ok("autre".into()))?, "autre");
            Err("stockage interrompu".into())
        });
        assert_eq!(leader.unwrap_err(), "stockage interrompu");
        assert_eq!(
            cache.get(FILE, &RUNNING, || Ok("reprise".into()))?,
            "reprise"
        );
        assert!(cache.state.lock().unwrap().computing.is_empty());
        Ok(())
    }
}
