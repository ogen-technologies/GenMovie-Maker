//! Cache local des dérivés. Répartition fixe pour que des producteurs
//! concurrents n'aient pas à conserver un verrou pendant le décodage.
use crate::probe::{Stamp, stamp};
use crate::process::{Stop, check};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::ops::RangeInclusive;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

pub(super) const TOTAL: u64 = 2 * 1024 * 1024 * 1024;
pub(super) const DIGEST: usize = 32;

pub(super) fn directory(subdir: &str) -> Result<PathBuf, String> {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .map(|p| p.join(".cache"))
        })
        .map(|p| p.join("genmovie-maker").join(subdir))
        .ok_or_else(|| "Dossier du cache indisponible".to_string())
}

pub(super) struct Lock(pub(super) File);

impl Drop for Lock {
    fn drop(&mut self) {
        // Un autre travailleur peut être entre fork et exec avec une copie
        // transitoire du descripteur CLOEXEC. Déverrouiller explicitement
        // évite de dépendre de la fermeture du dernier descripteur hérité.
        let _ = self.0.unlock();
    }
}

pub(super) fn lock(dir: &Path, busy: &str) -> Result<Lock, String> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(dir)
        .map_err(io_error)?;
    file.try_lock().map_err(|_| busy)?;
    Ok(Lock(file))
}

pub(super) fn remaining(dir: &Path, quota: u64, cancel: &dyn Stop) -> Result<u64, String> {
    let mut budget = quota;
    for entry in fs::read_dir(dir).map_err(io_error)? {
        check(cancel)?;
        let meta = entry.map_err(io_error)?.metadata().map_err(io_error)?;
        if meta.is_file() {
            budget = budget
                .checked_sub(meta.len())
                .ok_or("Quota du cache dépassé.")?;
        }
    }
    Ok(budget)
}

pub(super) fn checksum(key: &str, data: &[u8], cancel: &dyn Stop) -> Result<[u8; DIGEST], String> {
    let mut sum = Sha256::new();
    sum.update(key.as_bytes());
    for block in data.chunks(256 * 1024) {
        check(cancel)?;
        sum.update(block);
    }
    Ok(sum.finalize().into())
}

fn io_error(e: io::Error) -> String {
    format!("Accès au cache · {e}")
}

/// Valide la taille avant allocation et l'identité après lecture. La clé
/// attendue entre dans l'empreinte pour détecter les fichiers intervertis.
pub(super) fn read(
    file: &Path,
    key: &str,
    sizes: RangeInclusive<usize>,
    cancel: &dyn Stop,
) -> Result<Vec<u8>, String> {
    let mut f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(file)
        .map_err(io_error)?;
    let meta = f.metadata().map_err(io_error)?;
    let len = usize::try_from(meta.len()).map_err(|_| "Fichier de cache trop grand.")?;
    if !meta.is_file() || len < DIGEST || !sizes.contains(&len) {
        return Err("Taille de cache invalide.".into());
    }
    let mut bytes = vec![0; len];
    for block in bytes.chunks_mut(256 * 1024) {
        check(cancel)?;
        f.read_exact(block).map_err(io_error)?;
    }
    if stamp(file)? != Stamp::from(meta) {
        return Err("Fichier de cache déplacé ou modifié en cours de lecture.".into());
    }
    let (content, hash) = bytes.split_at(len - DIGEST);
    if checksum(key, content, cancel)? != hash {
        return Err("Empreinte du cache incorrecte.".into());
    }
    bytes.truncate(len - DIGEST);
    Ok(bytes)
}
