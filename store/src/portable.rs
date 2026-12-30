//! Copie autonome en flux borné. Aucun chemin d'utilisateur ne sert de nom
//! de sortie. Le manifeste ne paraît qu'après relecture des originaux copiés.
use super::{JOURNAL, MANIFEST, disk, io};
use gm_core::Project;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File, Metadata};
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

fn check(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Acquire) {
        return Err("Copie autonome annulée".into());
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Identity {
    #[cfg(unix)]
    device: u64,
    #[cfg(unix)]
    inode: u64,
    #[cfg(not(unix))]
    created: Option<std::time::SystemTime>,
}

impl From<&Metadata> for Identity {
    fn from(m: &Metadata) -> Self {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Self {
            #[cfg(unix)]
            device: m.dev(),
            #[cfg(unix)]
            inode: m.ino(),
            #[cfg(not(unix))]
            created: m.created().ok(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Stamp {
    identity: Identity,
    len: u64,
    #[cfg(unix)]
    change: (i64, i64),
    #[cfg(not(unix))]
    modified: Option<std::time::SystemTime>,
}
impl Stamp {
    fn read(m: &Metadata) -> Result<Self, String> {
        if !m.is_file() || m.len() == 0 {
            return Err("La copie exige un média local non vide".into());
        }
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Ok(Self {
            identity: m.into(),
            len: m.len(),
            #[cfg(unix)]
            change: (m.ctime(), m.ctime_nsec()),
            #[cfg(not(unix))]
            modified: m.modified().ok(),
        })
    }

    fn verify(self, m: &Metadata) -> Result<(), String> {
        if Self::read(m)? == self {
            Ok(())
        } else {
            Err("Le média a changé pendant la copie".into())
        }
    }
}

struct Pending {
    root: PathBuf,
    owned: Vec<(PathBuf, Identity)>,
    published: bool,
}

impl Pending {
    fn new(dir: &Path) -> Result<Self, String> {
        let path = std::path::absolute(dir).map_err(io)?;
        let parent = path
            .parent()
            .ok_or("Choisir un nouveau dossier")?
            .canonicalize()
            .map_err(io)?;
        let root = parent.join(path.file_name().ok_or("Nom du dossier manquant")?);
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder
            .create(&root)
            .map_err(|e| format!("Un dossier neuf est requis · {e}"))?;
        let mut job = Self {
            root: root.clone(),
            owned: Vec::new(),
            published: false,
        };
        job.owned.push((
            root.clone(),
            Identity::from(&root.symlink_metadata().map_err(io)?),
        ));
        for name in [JOURNAL, "media"] {
            let path = root.join(name);
            builder.create(&path).map_err(io)?;
            let id = Identity::from(&path.symlink_metadata().map_err(io)?);
            job.owned.push((path, id));
        }
        File::open(parent).and_then(|f| f.sync_all()).map_err(io)?;
        Ok(job)
    }

    fn reserve(&mut self, path: &Path) -> Result<File, String> {
        let file = File::options()
            .create_new(true)
            .read(true)
            .write(true)
            .open(path)
            .map_err(io)?;
        self.owned.push((
            path.to_owned(),
            Identity::from(&file.metadata().map_err(io)?),
        ));
        Ok(file)
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        if self.published || self.root.join(MANIFEST).exists() {
            return;
        }
        // Un autre fichier apparu entre-temps doit survivre à l'annulation.
        for (path, id) in self.owned.iter().rev() {
            if let Ok(meta) = path.symlink_metadata()
                && Identity::from(&meta) == *id
            {
                if meta.is_file() {
                    let _ = fs::remove_file(path);
                } else if meta.is_dir() {
                    let _ = fs::remove_dir(path);
                }
            }
        }
    }
}

fn transfer(
    input: &mut File,
    mut output: Option<&mut File>,
    length: u64,
    cancel: &AtomicBool,
) -> Result<String, String> {
    let mut buffer = vec![0u8; 256 * 1024];
    let mut hash = Sha256::new();
    let mut remaining = length;
    while remaining > 0 {
        check(cancel)?;
        let n = remaining.min(buffer.len() as u64) as usize;
        let part = &mut buffer[..n];
        input.read_exact(part).map_err(io)?;
        hash.update(&*part);
        if let Some(ref mut f) = output {
            f.write_all(part).map_err(io)?;
        }
        remaining -= n as u64;
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn check_digest(expected: Option<&str>, actual: &str) -> Result<(), String> {
    if expected.is_some_and(|s| s != actual) {
        return Err("Empreinte de média différente, copie abandonnée".into());
    }
    Ok(())
}

/// Le dossier doit être neuf. Les sources synthétiques restent autonomes.
/// Chaque fichier local est copié, synchronisé et relu avant le commit.
pub fn copy_portable(dir: &Path, project: &Project, cancel: &AtomicBool) -> Result<(), String> {
    check(cancel)?;
    project.validate()?;
    let mut inputs = BTreeMap::new();
    for asset in &project.assets {
        check(cancel)?;
        if let Some(path) = &asset.path {
            let m = path
                .metadata()
                .map_err(|e| format!("Original « {} » introuvable · {e}", asset.name))?;
            inputs.insert(asset.id, Stamp::read(&m)?);
        }
    }
    let mut job = Pending::new(dir)?;
    let media = job.root.join("media");
    let mut copy = project.clone();
    let mut copied = BTreeMap::<Stamp, (PathBuf, String, Stamp)>::new();
    for asset in &mut copy.assets {
        check(cancel)?;
        let Some(src) = &asset.path else { continue };
        let stamp = *inputs
            .get(&asset.id)
            .ok_or("Média absent de la préparation")?;
        stamp.verify(&src.metadata().map_err(io)?)?;
        if let Some((path, digest, last)) = copied.get(&stamp) {
            last.verify(&path.symlink_metadata().map_err(io)?)?;
            check_digest(asset.fingerprint.as_deref(), digest)?;
            asset.path = Some(path.clone());
            asset.fingerprint = Some(digest.clone());
            continue;
        }
        let mut input = File::open(src).map_err(io)?;
        stamp.verify(&input.metadata().map_err(io)?)?;
        let extension = src
            .extension()
            .and_then(|s| s.to_str())
            .filter(|s| {
                !s.is_empty() && s.len() <= 12 && s.bytes().all(|b| b.is_ascii_alphanumeric())
            })
            .unwrap_or("bin");
        let target = media.join(format!("plan-{:016x}.{extension}", asset.id.0));
        let mut output = job.reserve(&target)?;
        let digest = transfer(&mut input, Some(&mut output), stamp.len, cancel)?;
        stamp.verify(&input.metadata().map_err(io)?)?;
        check_digest(asset.fingerprint.as_deref(), &digest)?;
        check(cancel)?;
        output.sync_all().map_err(io)?;
        output.rewind().map_err(io)?;
        let verification = transfer(&mut output, None, stamp.len, cancel)?;
        check_digest(Some(&digest), &verification)?;
        let verified = Stamp::read(&output.metadata().map_err(io)?)?;
        if verified.len != stamp.len {
            return Err("Taille de la copie incorrecte".into());
        }
        copied.insert(stamp, (target.clone(), digest.clone(), verified));
        asset.path = Some(target);
        asset.fingerprint = Some(digest);
    }
    for source in &project.assets {
        check(cancel)?;
        if let Some(path) = &source.path {
            let stamp = inputs.get(&source.id).ok_or("Source non préparée")?;
            stamp.verify(&path.metadata().map_err(io)?)?;
            let (target, _, verified) = copied.get(stamp).ok_or("Média non copié")?;
            verified.verify(&target.symlink_metadata().map_err(io)?)?;
            if !target.canonicalize().map_err(io)?.starts_with(&media) {
                return Err("Chemin de copie modifié".into());
            }
        }
    }
    copy.validate()?;
    let bytes = disk::encode(&copy, &job.root)?;
    if disk::decode(&bytes, &job.root)?.0 != copy {
        return Err("Échec du contrôle des chemins de la copie".into());
    }
    File::open(media).and_then(|f| f.sync_all()).map_err(io)?;
    check(cancel)?;
    disk::write_atomic(&job.root.join(MANIFEST), &bytes, false)?;
    job.published = true;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancellation_after_reservation_only_removes_owned_files() -> Result<(), String> {
        let dir = std::env::temp_dir().join(format!("gm-portable-{}", std::process::id()));
        let mut job = Pending::new(&dir)?;
        let target = dir.join("media/unfinished");
        let foreign = dir.join("media/other");
        let mut partial = job.reserve(&target)?;
        fs::write(&foreign, b"intact").map_err(io)?;
        let err = transfer(&mut partial, None, 1, &AtomicBool::new(true)).unwrap_err();
        assert!(err.contains("annulée"));
        drop(partial);
        drop(job);
        assert!(!target.exists());
        assert_eq!(fs::read(&foreign).map_err(io)?, b"intact");
        fs::remove_file(foreign).map_err(io)?;
        fs::remove_dir(dir.join("media")).map_err(io)?;
        fs::remove_dir(dir).map_err(io)?;
        Ok(())
    }
}
