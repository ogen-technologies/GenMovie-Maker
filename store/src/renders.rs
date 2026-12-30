//! File locale de rendus. Un fichier GMR contient un instantané immuable du
//! projet (sans ses médias), la destination et la plage de sortie. Au redémarrage
//! les travaux sont toujours suspendus. Un processus ne reprend jamais le
//! travail d'un autre sans acquérir son verrou.
use crate::{disk, io};
use gm_core::{PROJECT_SCHEMA, Project};
use std::fs::{self, File};
use std::io::Read;
use std::ops::Range;
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 4] = b"GMR1";
const HEADER: usize = 40;
const MAX_RECORD: u64 = 17 * 1024 * 1024;
const MAX_QUEUE: u64 = 64 * 1024 * 1024;
pub const CAPACITY: usize = 16;

#[derive(Debug)]
pub struct Job {
    record: PathBuf,
    guard: File,
    pub output: PathBuf,
    pub revision: u64,
    pub range: Range<u64>,
    digest: [u8; 32],
}
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct Description {
    output: PathBuf,
    range: Range<u64>,
    revision: u64,
}

fn records(dir: &Path) -> Result<(Vec<PathBuf>, u64), String> {
    let mut list = Vec::new();
    let mut total = 0;
    for file in fs::read_dir(dir).map_err(io)? {
        let path = file.map_err(io)?.path();
        if path.extension().is_none_or(|s| s != "gmr") {
            continue;
        }
        let meta = path.symlink_metadata().map_err(io)?;
        if !meta.is_file()
            || meta.len() > MAX_RECORD
            || list.len() >= CAPACITY
            || meta.len() > MAX_QUEUE - total
        {
            return Err("File de rendus inaccessible ou quota de 64 Mio atteint".into());
        }
        total += meta.len();
        list.push(path);
    }
    list.sort();
    Ok((list, total))
}

fn unpack(bytes: &[u8], dir: &Path) -> Result<(Description, Project), String> {
    let damaged = "Travail de rendu endommagé";
    if bytes.len() < HEADER
        || bytes.len() > MAX_RECORD as usize
        || &bytes[..4] != MAGIC
        || bytes[4..36] != disk::fingerprint(&bytes[36..])
    {
        return Err(damaged.into());
    }
    let size = u32::from_le_bytes(bytes[36..40].try_into().map_err(|_| damaged)?) as usize;
    let (meta, data) = bytes[HEADER..].split_at_checked(size).ok_or(damaged)?;
    let mut info: Description = serde_json::from_slice(meta).map_err(|_| damaged)?;
    info.output = disk::native(&info.output, dir)?;
    let (p, version) = disk::decode(data, dir)?;
    // Le format GMR1 est inchangé. Les instantanés v3 et v4 sont convertis
    // en mémoire sans réécriture de la fiche lors de la reprise.
    if !(3..=PROJECT_SCHEMA).contains(&version)
        || p.revision != info.revision
        || info.range.is_empty()
        || info.range.end > p.format.frames
    {
        return Err("Version ou plage de rendu incompatible".into());
    }
    Ok((info, p))
}
fn read(guard: &File) -> Result<Vec<u8>, String> {
    use std::io::{Seek, SeekFrom};
    let mut f = guard;
    f.seek(SeekFrom::Start(0)).map_err(io)?;
    let mut b = Vec::new();
    f.take(MAX_RECORD + 1).read_to_end(&mut b).map_err(io)?;
    Ok(b)
}
impl Job {
    /// À appeler sur un fil de travail. La réservation de la sortie définitive
    /// est toujours effectuée par l'encodeur, juste avant publication.
    pub fn submit(
        dir: &Path,
        p: &Project,
        output: &Path,
        range: Range<u64>,
    ) -> Result<Self, String> {
        p.validate()?;
        if range.is_empty() || range.end > p.format.frames {
            return Err("Plage d’export invalide".into());
        }
        let output = std::path::absolute(output).map_err(io)?;
        if output.try_exists().map_err(io)? {
            return Err("La destination existe déjà.".into());
        }
        if !output.extension().is_some_and(|ext| {
            ["mkv", "mp4", "webm"]
                .iter()
                .any(|e| ext.eq_ignore_ascii_case(e))
        }) {
            return Err("Choisir une destination .mkv, .mp4 ou .webm.".into());
        }
        fs::create_dir_all(dir).map_err(io)?;
        let dir = dir.canonicalize().map_err(io)?;
        let _lock = crate::lock(&dir)?;
        let (paths, used) = records(&dir)?;
        if paths.len() >= CAPACITY {
            return Err("La file de rendus est pleine".into());
        }
        let meta = Description {
            output: disk::portable(&output, &dir)?,
            revision: p.revision,
            range: range.clone(),
        };
        let meta = serde_json::to_vec(&meta).map_err(|e| e.to_string())?;
        let data = disk::encode(p, &dir)?;
        let size = (HEADER + meta.len() + data.len()) as u64;
        if size > MAX_RECORD || size > MAX_QUEUE - used {
            return Err("Quota de la file de rendus atteint".into());
        }
        let mut bytes = Vec::with_capacity(size as usize);
        bytes.extend_from_slice(MAGIC);
        bytes.resize(36, 0);
        bytes.extend_from_slice(&(meta.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&meta);
        bytes.extend_from_slice(&data);
        let digest = disk::fingerprint(&bytes[36..]);
        bytes[4..36].copy_from_slice(&digest);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos();
        let record = dir.join(format!("{stamp:030}-{}.gmr", std::process::id()));
        disk::write_atomic(&record, &bytes, false)?;
        let guard = File::open(&record).map_err(io)?;
        guard.try_lock().map_err(|e| e.to_string())?;
        Ok(Self {
            guard,
            record,
            output,
            revision: p.revision,
            range,
            digest,
        })
    }

    /// Ne pas bloquer les autres rendus si un enregistrement est illisible.
    pub fn recover(dir: &Path) -> Result<(Vec<Self>, usize), String> {
        if !dir.try_exists().map_err(io)? {
            return Ok((Vec::new(), 0));
        }
        let dir = dir.canonicalize().map_err(io)?;
        let _lock = crate::lock(&dir)?;
        let (paths, _) = records(&dir)?;
        let mut jobs = Vec::new();
        let mut damaged = 0;
        for record in paths {
            let guard = File::open(&record).map_err(io)?;
            match guard.try_lock() {
                Ok(()) => {}
                Err(std::fs::TryLockError::WouldBlock) => continue,
                Err(std::fs::TryLockError::Error(e)) => return Err(io(e)),
            }
            let bytes = read(&guard)?;
            let Ok((info, _)) = unpack(&bytes, &dir) else {
                damaged += 1;
                continue;
            };
            jobs.push(Self {
                record,
                guard,
                output: info.output,
                revision: info.revision,
                range: info.range,
                digest: disk::fingerprint(&bytes[36..]),
            });
        }
        Ok((jobs, damaged))
    }

    pub fn project(&self) -> Result<Project, String> {
        let data = read(&self.guard)?;
        let (_, project) = unpack(&data, self.record.parent().ok_or("File invalide")?)?;
        if data[4..36] != self.digest {
            return Err("Travail remplacé depuis son ouverture".into());
        }
        Ok(project)
    }

    /// Ne retire que l'enregistrement détenu. Ni l'original ni la sortie ne sont touchés.
    pub fn discard(&self) -> Result<(), String> {
        use std::os::unix::fs::MetadataExt;
        let current = self.record.symlink_metadata().map_err(io)?;
        let guard = self.guard.metadata().map_err(io)?;
        if !current.is_file() || (current.dev(), current.ino()) != (guard.dev(), guard.ino()) {
            return Err("Travail déplacé, fichier conservé".into());
        }
        fs::remove_file(&self.record).map_err(io)?;
        File::open(self.record.parent().ok_or("File invalide")?)
            .and_then(|d| d.sync_all())
            .map_err(io)
    }
}
