use super::io;
use gm_core::{PROJECT_SCHEMA, Project};
use sha2::{Digest, Sha256};
use std::borrow::Cow;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const MAX_PROJECT: usize = 16 * 1024 * 1024;
const MAGIC: &[u8; 4] = b"GMJ1";
const NATIVE: &str = "@gm-native/";
static SERIAL: AtomicU64 = AtomicU64::new(0);

pub(super) fn portable(path: &Path, root: &Path) -> Result<PathBuf, String> {
    storage_path(path, Some(root))
}

fn storage_path(path: &Path, root: Option<&Path>) -> Result<PathBuf, String> {
    let absolute = std::path::absolute(path).map_err(io)?;
    let relative = root
        .and_then(|dir| absolute.strip_prefix(dir).ok())
        .unwrap_or(&absolute);
    if relative.as_os_str().is_empty()
        || relative == Path::new(super::MANIFEST)
        || relative == Path::new(super::PREVIOUS)
        || relative == Path::new(".writer.lock")
        || relative.starts_with(super::JOURNAL)
    {
        return Err("Le média se confond avec une ressource réservée du projet".into());
    }
    if relative.to_str().is_some_and(|s| !s.starts_with(NATIVE)) {
        return Ok(relative.into());
    }
    #[cfg(unix)]
    {
        use std::{fmt::Write, os::unix::ffi::OsStrExt};
        let mut encoded = NATIVE.to_owned();
        for b in relative.as_os_str().as_bytes() {
            write!(&mut encoded, "{b:02x}").map_err(|_| "Chemin non sérialisable")?;
        }
        Ok(encoded.into())
    }
    #[cfg(not(unix))]
    Err("Chemin non représentable dans le manifeste".into())
}

pub(super) fn native(path: &Path, root: &Path) -> Result<PathBuf, String> {
    let text = path.to_str().ok_or("Chemin illisible dans le projet")?;
    let Some(hex) = text.strip_prefix(NATIVE) else {
        if text.is_empty() {
            return Err("Chemin vide dans le projet".into());
        }
        return Ok(root.join(path));
    };
    #[cfg(unix)]
    {
        use std::{ffi::OsString, os::unix::ffi::OsStringExt};
        if !hex.is_ascii() || !hex.len().is_multiple_of(2) || hex.is_empty() || hex.len() > 131072 {
            return Err("Chemin natif endommagé".into());
        }
        let bytes = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).map_err(|_| "Chemin natif invalide"))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(root.join(OsString::from_vec(bytes)))
    }
    #[cfg(not(unix))]
    Err("Chemin natif incompatible avec cette plateforme".into())
}

struct Bounded<W> {
    writer: W,
    remaining: usize,
}

impl<W: Write> Write for Bounded<W> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() > self.remaining {
            return Err(std::io::Error::other("Manifeste supérieur à 16 Mio"));
        }
        let count = self.writer.write(bytes)?;
        self.remaining -= count;
        Ok(count)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.writer.flush()
    }
}

fn serialize(project: &Project, root: Option<&Path>, writer: impl Write) -> Result<(), String> {
    let mut copy = Cow::Borrowed(project);
    for (i, asset) in project.assets.iter().enumerate() {
        if let Some(path) = &asset.path {
            let stored = storage_path(path, root)?;
            if stored.as_os_str() != path.as_os_str() {
                copy.to_mut().assets[i].path = Some(stored);
            }
        }
    }
    let output = Bounded {
        writer,
        remaining: MAX_PROJECT,
    };
    serde_json::to_writer(output, copy.as_ref())
        .map_err(|e| format!("Sérialisation du projet impossible · {e}"))
}

/// Vérifie exactement le flux de la future sauvegarde sans le conserver.
/// Le dossier canonique vient de Store::directory. Avant le premier
/// enregistrement, les références aux médias restent absolues.
pub fn validate_serialization(project: &Project, root: Option<&Path>) -> Result<(), String> {
    serialize(project, root, std::io::sink())
}

pub(super) fn encode(project: &Project, root: &Path) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    serialize(project, Some(root), &mut bytes)?;
    Ok(bytes)
}

pub(super) fn decode(bytes: &[u8], root: &Path) -> Result<(Project, u32), String> {
    let version = schema(bytes)?;
    let mut project: Project = match version {
        0 => return Err("Schéma de projet inconnu".into()),
        1 | 2 => super::legacy::read(bytes, version)?,
        _ => serde_json::from_slice(bytes).map_err(|e| format!("Projet illisible · {e}"))?,
    };
    // Le schéma 3 contient déjà toutes les pistes, sans variantes.
    // Les valeurs par défaut de Serde suffisent pour lire les documents
    // et les transactions de cette génération. Le store reste en lecture seule.
    if version == 3 && (!project.variants.is_empty() || project.active_variant.is_some()) {
        return Err("Variante incompatible avec le schéma 3".into());
    }
    if version < 5
        && (project
            .compositions
            .iter()
            .any(|c| !c.tracks.is_empty() || !c.clips.is_empty())
            || project
                .instances
                .iter()
                .chain(project.compositions.iter().flat_map(|c| &c.instances))
                .any(|item| item.gain != 1.))
    {
        return Err("Séquence audiovisuelle ou gain d’instance incompatible avec ce schéma".into());
    }
    if version < 5
        && project
            .titles
            .iter()
            .chain(project.compositions.iter().flat_map(|c| &c.titles))
            .any(|title| title.graphic.is_transformed())
    {
        return Err("Transformation graphique incompatible avec ce schéma".into());
    }
    if version < PROJECT_SCHEMA
        && project
            .all_clips()
            .flat_map(|clip| clip.look.effects.iter())
            .any(|effect| version < effect.kind.since_schema())
    {
        return Err("Pile d’effets incompatible avec ce schéma".into());
    }
    if version != PROJECT_SCHEMA {
        project.schema = PROJECT_SCHEMA;
    }
    for asset in &mut project.assets {
        if let Some(path) = &mut asset.path {
            *path = native(path, root)?;
        }
    }
    project.validate()?;
    Ok((project, version))
}

pub(super) fn load(path: &Path) -> Result<Vec<u8>, String> {
    let meta = fs::symlink_metadata(path).map_err(io)?;
    if !meta.is_file() || meta.len() > (MAX_PROJECT + 36) as u64 {
        return Err("Type ou longueur de manifeste invalide".into());
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    File::open(path)
        .map_err(io)?
        .take((MAX_PROJECT + 37) as u64)
        .read_to_end(&mut bytes)
        .map_err(io)?;
    if bytes.len() as u64 != meta.len() {
        return Err("Manifeste modifié pendant la lecture".into());
    }
    Ok(bytes)
}

pub(super) fn write_atomic(path: &Path, data: &[u8], replace: bool) -> Result<(), String> {
    let parent = path.parent().ok_or("Dossier parent absent")?;
    let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
    let temp = parent.join(format!(".gm-{}-{serial}.part", std::process::id()));
    let mut file = File::create_new(&temp).map_err(io)?;
    let result = (|| {
        file.write_all(data).map_err(io)?;
        file.sync_all().map_err(io)?;
        if replace {
            fs::rename(&temp, path).map_err(io)?;
        } else {
            // Le lien publie les octets déjà synchronisés sans écrasement.
            fs::hard_link(&temp, path).map_err(io)?;
            fs::remove_file(&temp).map_err(io)?;
        }
        File::open(parent).and_then(|f| f.sync_all()).map_err(io)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

pub(super) fn fingerprint(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

pub(super) fn schema(bytes: &[u8]) -> Result<u32, String> {
    #[derive(serde::Deserialize)]
    struct Header {
        schema: u32,
    }
    serde_json::from_slice::<Header>(bytes)
        .map(|h| h.schema)
        .map_err(|e| format!("Version de manifeste illisible · {e}"))
}

pub(super) fn write_entry(path: &Path, bytes: &[u8], replace: bool) -> Result<u64, String> {
    let mut entry = Vec::with_capacity(36 + bytes.len());
    entry.extend_from_slice(MAGIC);
    entry.extend_from_slice(&Sha256::digest(bytes));
    entry.extend_from_slice(bytes);
    write_atomic(path, &entry, replace)?;
    Ok(entry.len() as u64)
}

pub(super) enum EntryError {
    Damaged,
    OtherVersion,
}

fn entry_digest(bytes: &[u8]) -> Result<[u8; 32], EntryError> {
    if bytes.len() <= 36 || &bytes[..4] != MAGIC {
        return Err(EntryError::Damaged);
    }
    let digest = fingerprint(&bytes[36..]);
    if bytes[4..36] != digest {
        return Err(EntryError::Damaged);
    }
    Ok(digest)
}

pub(super) fn entry_unchanged(path: &Path, digest: [u8; 32]) -> bool {
    load(path).is_ok_and(|bytes| entry_digest(&bytes).is_ok_and(|found| found == digest))
}

/// Les deux manifestes peuvent avoir perdu jusqu'à leur en-tête. Le point
/// autonome porte alors sa propre version et reste soumis à la migration.
pub(super) fn recover_checkpoint(
    path: &Path,
    root: &Path,
    expected: Option<u32>,
) -> Result<(Project, u32, [u8; 32]), EntryError> {
    let bytes = load(path).map_err(|_| EntryError::Damaged)?;
    let digest = entry_digest(&bytes)?;
    let (project, version) = decode(&bytes[36..], root).map_err(|_| EntryError::Damaged)?;
    if expected.is_some_and(|s| s != version) || version > PROJECT_SCHEMA {
        return Err(EntryError::OtherVersion);
    }
    Ok((project, version, digest))
}

pub(super) fn read_entry(
    path: &Path,
    root: &Path,
    version: u32,
) -> Result<(Project, u64, [u8; 32]), EntryError> {
    let bytes = load(path).map_err(|_| EntryError::Damaged)?;
    let digest = entry_digest(&bytes)?;
    // Vérifier les octets source avant conversion. Une branche de version
    // différente ne doit jamais être mise en quarantaine comme un fichier cassé.
    if schema(&bytes[36..]).map_err(|_| EntryError::Damaged)? != version {
        return Err(EntryError::OtherVersion);
    }
    let (project, _) = decode(&bytes[36..], root).map_err(|_| EntryError::Damaged)?;
    Ok((project, bytes.len() as u64, digest))
}
