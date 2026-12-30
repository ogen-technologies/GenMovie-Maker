//! Proxies à cadence de séquence, numérotés depuis zéro. La correspondance
//! est donc l'identité sur les indices source du FramePlan. La génération
//! emploie la même sélection des PTS et la même conversion que le moniteur.
//! Depuis la v2 seul le flux vidéo est encodé. Le mixeur garde l'original.
use crate::cache;
use crate::delivery::proxy_export;
use crate::probe::{Source, Stamp, stamp};
use crate::process::check;
use gm_core::{Asset, AssetId, Clip, ClipId, Format, Project};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Read;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

pub const QUOTA_BYTES: u64 = cache::TOTAL - crate::index::QUOTA - crate::waveform::QUOTA;
const MAX_MANIFEST: u64 = 4096;
const LEGACY_PROFILE: &str = "v1-mov-avc-gop12-pcm48-709-mobius100";
const PROFILE: &str = "v2-mov-avc-gop12-video-709-mobius100";
const VERSION: u8 = 2;
const COLOR_PROFILE: &str = "v3-mov-avc-gop12-video-709-normalized-mobius100";
const COLOR_VERSION: u8 = 3;
const PREFIX: &str = "gm-proxy-";

// N'accepter que les originaux opaques effectivement sondés. Les anciennes
// recettes restent valides uniquement si la conversion est inchangée. À
// l'éviction, la lecture reprend sur l'original.
static OPAQUE: Mutex<VecDeque<(Stamp, bool)>> = Mutex::new(VecDeque::new());

// Conserver la forme et l'ordre des champs de la recette 0.1.0. Le profil
// fait partie de sa clé. has_audio décrit toujours l'original.
#[derive(Clone, Serialize, Deserialize, PartialEq)]
struct Recipe {
    profile: String,
    original: Stamp,
    sha256: String,
    hdr_to_sdr: bool,
    has_audio: bool,
    format: Format,
}

impl Recipe {
    fn new(asset: &Asset, f: &Format, sha256: String, profile: &str) -> Result<Self, String> {
        let path = asset
            .path
            .as_deref()
            .ok_or("Une source synthétique ne nécessite pas de proxy.")?;
        let mut format = *f;
        let (long, short) = (f.width.max(f.height), f.width.min(f.height));
        let scale = (1280. / f64::from(long))
            .min(720. / f64::from(short))
            .min(1.0);
        let even = |v| (((f64::from(v) * scale * 0.5).round() as u32) * 2).max(2);
        format.width = even(f.width);
        format.height = even(f.height);
        format.frames = asset.frames;
        Ok(Self {
            profile: profile.to_owned(),
            original: stamp(path)?,
            sha256,
            hdr_to_sdr: asset.hdr,
            has_audio: asset.has_audio,
            format,
        })
    }

    fn key(&self) -> Result<String, String> {
        let bytes = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        Ok(format!("{PREFIX}{:x}", Sha256::digest(bytes)))
    }
}

#[derive(Serialize, Deserialize)]
struct Record {
    #[serde(default = "legacy_version")]
    version: u8,
    input: Recipe,
    output: Stamp,
    sha256: String,
}

fn legacy_version() -> u8 {
    1
}

impl Record {
    fn load(path: &Path) -> Option<Self> {
        if !path.file_name()?.to_str()?.starts_with(PREFIX) || path.extension()? != "mov" {
            return None;
        }
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path.with_extension("json"))
            .ok()?;
        let meta = file.metadata().ok()?;
        if !meta.is_file() || meta.len() > MAX_MANIFEST {
            return None;
        }
        let mut bytes = Vec::with_capacity(meta.len() as usize);
        file.take(MAX_MANIFEST + 1).read_to_end(&mut bytes).ok()?;
        let value: Self = serde_json::from_slice(&bytes).ok()?;
        if !matches!(
            (value.version, value.input.profile.as_str()),
            (1, LEGACY_PROFILE) | (VERSION, PROFILE) | (COLOR_VERSION, COLOR_PROFILE)
        ) || !path.symlink_metadata().ok()?.is_file()
            || value.output != stamp(path).ok()?
        {
            return None;
        }
        Some(value)
    }

    fn save(&self, path: &Path) -> Result<(), String> {
        let bytes = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        if bytes.len() as u64 > MAX_MANIFEST {
            return Err("Fiche de proxy trop volumineuse.".into());
        }
        crate::delivery::publish_record(&path.with_extension("json"), &bytes)
    }

    fn asset(&self, original: &Asset, path: PathBuf) -> Asset {
        Asset {
            path: Some(path),
            has_audio: self.version == 1 && original.has_audio,
            hdr: false,
            fingerprint: Some(self.sha256.clone()),
            ..original.clone()
        }
    }
}

/// Vérification légère sur le travailleur de lecture, sans décodage ni
/// hachage du contenu. À la moindre divergence il faut reprendre l'original.
pub fn fresh(original: &Asset, proxy: &Asset, format: &Format) -> bool {
    if original.id != proxy.id || proxy.hdr || original.frames != proxy.frames {
        return false;
    }
    let Some(path) = proxy.path.as_deref() else {
        return false;
    };
    let Some(record) = Record::load(path) else {
        return false;
    };
    if proxy.fingerprint.as_ref() != Some(&record.sha256)
        || proxy.has_audio != (record.version == 1 && original.has_audio)
    {
        return false;
    }
    let hash = original
        .fingerprint
        .as_ref()
        .unwrap_or(&record.input.sha256);
    Recipe::new(original, format, hash.clone(), &record.input.profile).is_ok_and(|r| {
        r == record.input
            && OPAQUE
                .lock()
                .is_ok_and(|seen| seen.contains(&(r.original, record.version == COLOR_VERSION)))
    })
}

/// Génération volontaire dans le cache de l'application. Un second écrivain
/// est refusé pour que deux travaux ne puissent consommer le même quota.
pub fn prepare(
    project: &Project,
    asset: AssetId,
    dir: &Path,
    cancel: &AtomicBool,
) -> Result<Asset, String> {
    with_quota(project, asset, dir, cancel, QUOTA_BYTES)
}

pub(crate) fn with_quota(
    project: &Project,
    asset: AssetId,
    dir: &Path,
    cancel: &AtomicBool,
    quota: u64,
) -> Result<Asset, String> {
    check(cancel)?;
    project.validate()?;
    let original = project
        .assets
        .iter()
        .find(|a| a.id == asset)
        .ok_or("Original absent.")?;
    let original_path = original
        .path
        .as_deref()
        .ok_or("Proxy inutile pour une source de démonstration.")?;
    let info = Source::read(original_path, &project.format, original.hdr, true, cancel)?;
    if info.has_alpha {
        return Err("Le proxy AVC ne conserve pas le canal alpha. Lecture sur l’original.".into());
    }
    if original.fingerprint.is_some() && info.fingerprint != original.fingerprint {
        return Err("La source du proxy a changé. Retrouver l’original.".into());
    }
    let sha256 = info.fingerprint.ok_or("Empreinte absente.")?;
    let normalize = info.anamorphic || info.color.normalize();
    let profile = if normalize { COLOR_PROFILE } else { PROFILE };
    let recipe = Recipe::new(original, &project.format, sha256, profile)?;
    if info.stamp != recipe.original {
        return Err("La source du proxy a changé pendant sa vérification.".into());
    }
    {
        let mut seen = OPAQUE
            .lock()
            .map_err(|_| "Cache des sources indisponible.")?;
        seen.retain(|(stamp, _)| *stamp != recipe.original);
        if seen.len() >= 256 {
            seen.pop_front();
        }
        seen.push_back((recipe.original, normalize));
    }
    fs::create_dir_all(dir).map_err(|e| format!("Création du cache : {e}"))?;
    let _lock = cache_lock(dir)?;
    let mut budget = quota.saturating_sub(MAX_MANIFEST);
    // Reprendre un ancien MOV compatible avant de produire un doublon.
    // Une variante valide peut subsister après suppression de la première.
    let mut vacant = None;
    let legacy = Recipe {
        profile: LEGACY_PROFILE.to_owned(),
        ..recipe.clone()
    };
    for candidate in std::iter::once(&recipe).chain((!normalize).then_some(&legacy)) {
        let key = candidate.key()?;
        for variant in 0..=32 {
            check(cancel)?;
            let path = if variant == 0 {
                dir.join(format!("{key}.mov"))
            } else {
                dir.join(format!("{key}-{variant}.mov"))
            };
            if let Some(record) = Record::load(&path)
                && record.input == *candidate
            {
                return Ok(record.asset(original, path));
            }
            if candidate.profile == profile
                && vacant.is_none()
                && path
                    .symlink_metadata()
                    .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
                && path
                    .with_extension("json")
                    .symlink_metadata()
                    .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            {
                vacant = Some(path);
            }
        }
    }
    let path = vacant.ok_or("Plusieurs proxies périmés occupent le cache.")?;
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        check(cancel)?;
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(PREFIX) || (name.starts_with(".genmovie-") && name.ends_with(".part")) {
            budget = budget.saturating_sub(entry.metadata().map_err(|e| e.to_string())?.len());
        }
    }
    let frames = original.frames;
    if budget < 4096 {
        return Err("Quota de proxies atteint. Libérer de l’espace dans le cache.".into());
    }
    let mut input = Project::empty();
    input.format = recipe.format;
    input.next_id = project.next_id.max(3);
    input.assets.push(Asset {
        fingerprint: Some(recipe.sha256.clone()),
        ..original.clone()
    });
    input.clips.push(Clip {
        id: ClipId(1),
        track: gm_core::TrackId(1),
        opacity: 1.,
        transition: 0,
        speed: Vec::new(),
        audio_offset: 0,
        asset,
        start: 0,
        end: frames,
        source_in: 0,
        linked_audio: None,
        gain: 1.0,
        look: Default::default(),
        curves: Default::default(),
    });
    proxy_export(&input, &path, cancel, budget)?;
    let output = stamp(&path)?;
    let result = (|| {
        check(cancel)?;
        let info = Source::read(&path, &recipe.format, false, true, cancel)?;
        if info.audio.is_some()
            || info.frames != frames
            || info.stamp != output
            || stamp(original_path)? != recipe.original
        {
            return Err("Les caractéristiques ou l’identité de la source ont changé.".into());
        }
        let record = Record {
            version: if normalize { COLOR_VERSION } else { VERSION },
            input: recipe,
            output,
            sha256: info.fingerprint.ok_or("Proxy sans empreinte.")?,
        };
        check(cancel)?;
        record.save(&path)?;
        Ok(record.asset(original, path.clone()))
    })();
    if result.is_err() && stamp(&path).ok() == Some(output) {
        let _ = fs::remove_file(&path);
    }
    result
}

fn cache_lock(dir: &Path) -> Result<cache::Lock, String> {
    cache::lock(dir, "Une opération sur les proxies est en cours.")
}

/// Retire seulement la paire générée et vérifiée par prepare. Le répertoire
/// de confiance provient des réglages de l'application, jamais d'un projet.
pub fn discard(dir: &Path, proxy: &Asset) -> Result<(), String> {
    let path = proxy.path.as_deref().ok_or("Proxy absent.")?;
    if path.parent() != Some(dir)
        || dir.canonicalize().map_err(|e| e.to_string())?
            != std::path::absolute(dir).map_err(|e| e.to_string())?
    {
        return Err("Le fichier ne se trouve pas directement dans le cache géré.".into());
    }
    let lock = cache_lock(dir)?;
    let manifest = path.with_extension("json");
    let file_identity = |file: &Path| -> Result<Stamp, String> {
        let meta = file.symlink_metadata().map_err(|e| e.to_string())?;
        if !meta.is_file() || meta.nlink() != 1 {
            return Err("Lien ou fichier extérieur au cache. Suppression refusée.".into());
        }
        Ok(Stamp::from(meta))
    };
    let content = file_identity(path)?;
    let sidecar = file_identity(&manifest)?;
    let record = Record::load(path).ok_or("Fiche absente ou proxy modifié.")?;
    let key = record.input.key()?;
    let variant = path
        .file_stem()
        .and_then(|s| s.to_str())
        .and_then(|s| s.strip_prefix(&key))
        .ok_or("Nom de proxy non reconnu.")?;
    let valid_variant = variant.is_empty()
        || variant
            .strip_prefix('-')
            .and_then(|s| s.parse::<u32>().ok())
            .is_some_and(|n| (1..=32).contains(&n));
    if !valid_variant
        || proxy.fingerprint.as_ref() != Some(&record.sha256)
        || record.output != content
        || record.output == record.input.original
        || proxy.hdr
    {
        return Err("Le fichier n’est pas le proxy demandé.".into());
    }
    let remove = |file: &Path, expected: Stamp| -> Result<(), String> {
        use std::os::fd::AsRawFd;
        use std::os::unix::ffi::OsStrExt;
        let name =
            std::ffi::CString::new(file.file_name().ok_or("Nom de proxy absent.")?.as_bytes())
                .map_err(|e| e.to_string())?;
        if file_identity(file)? != expected {
            return Err("Le fichier a changé.".into());
        }
        // SAFETY: nom de base vérifié (aucun séparateur), chaîne terminée
        // par NUL et dossier verrouillé vivants sur ce thread jusqu'au retour.
        // unlinkat est relatif à ce descripteur et ne suit pas le dernier lien.
        if unsafe { libc::unlinkat(lock.0.as_raw_fd(), name.as_ptr(), 0) } != 0 {
            return Err(format!(
                "Suppression du proxy : {}",
                std::io::Error::last_os_error()
            ));
        }
        Ok(())
    };
    remove(path, content)?;
    remove(&manifest, sidecar)?;
    Ok(())
}

#[test]
fn cache_lock_releases_even_with_an_inherited_descriptor() {
    let temp = crate::tests::Temp::new();
    let owner = cache_lock(&temp.0).unwrap();
    let inherited = owner.0.try_clone().unwrap();
    assert!(cache_lock(&temp.0).is_err());
    drop(owner);
    let next = cache_lock(&temp.0).unwrap();
    drop(inherited);
    assert!(cache_lock(&temp.0).is_err());
    drop(next);
}
