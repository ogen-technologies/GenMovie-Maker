//! Dossier projet à écrivain unique. Un enregistrement du journal est un
//! instantané complet, borné et contrôlé avant sa publication.
#![forbid(unsafe_code)]
mod disk;
mod legacy;
mod portable;
pub mod renders;
pub mod subtitles;
pub use disk::validate_serialization;
use disk::{decode, encode, load, read_entry, write_atomic, write_entry};
use gm_core::{PROJECT_SCHEMA, Project, ProjectId};
pub use portable::copy_portable;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

const MANIFEST: &str = "project.json";
const PREVIOUS: &str = "project.previous.json";
const JOURNAL: &str = "journal";
const CHECKPOINT: &str = "point.gmj";
const MAX_JOURNAL: u64 = 64 * 1024 * 1024;
const MAX_ENTRIES: usize = 128;

fn io(e: std::io::Error) -> String {
    format!("Accès au projet impossible · {e}")
}

fn entry(dir: &Path, revision: u64) -> PathBuf {
    dir.join(JOURNAL).join(format!("{revision:020}.gmj"))
}

fn lock(dir: &Path) -> Result<File, String> {
    let path = dir.join(".writer.lock");
    match path.symlink_metadata() {
        Ok(meta) if !meta.is_file() => return Err("Le verrou du projet est invalide".into()),
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(io(e)),
        _ => {}
    }
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
        .map_err(io)?;
    file.try_lock()
        .map_err(|e| format!("Écrivain déjà actif ou verrou inaccessible · {e}"))?;
    Ok(file)
}

#[derive(Debug, PartialEq, Eq)]
struct Record {
    path: PathBuf,
    revision: u64,
    digest: [u8; 32],
}

impl Record {
    fn unchanged(&self) -> bool {
        disk::entry_unchanged(&self.path, self.digest)
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Checkpoint {
    Missing,
    Saved(Record),
    Pending(Record),
}

impl Checkpoint {
    fn record(&self) -> Option<&Record> {
        match self {
            Self::Missing => None,
            Self::Saved(record) | Self::Pending(record) => Some(record),
        }
    }
}

fn same_file(path: &Path, digest: Option<[u8; 32]>) -> bool {
    match digest {
        Some(before) => load(path).is_ok_and(|bytes| disk::fingerprint(&bytes) == before),
        None => fs::symlink_metadata(path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound),
    }
}

fn manifest_id(bytes: &[u8]) -> Option<ProjectId> {
    #[derive(serde::Deserialize)]
    struct Identity {
        id: ProjectId,
    }
    serde_json::from_slice::<Identity>(bytes).ok().map(|h| h.id)
}

#[derive(Debug)]
pub struct Store {
    dir: PathBuf,
    guard: Option<File>,
    warning: Option<String>,
    migration: bool,
    id: ProjectId,
    revision: u64,
    primary: Option<Vec<u8>>,
    damaged_manifest: Option<[u8; 32]>,
    recovery_base: Option<Vec<u8>>,
    journal: Vec<Record>,
    journal_bytes: u64,
    damaged: Vec<PathBuf>,
    checkpoint: Checkpoint,
    state: [u8; 32],
}

impl Store {
    /// Réserve le dossier ou adopte un dossier vide. Ne remplace jamais un projet.
    pub fn create(dir: &Path, project: &Project) -> Result<Self, String> {
        project.validate()?;
        let (dir, create) = match dir.canonicalize() {
            Ok(dir) => {
                if fs::read_dir(&dir).map_err(io)?.next().is_some() {
                    return Err("Choisir un nouveau dossier ou un dossier vide".into());
                }
                (dir, false)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let path = std::path::absolute(dir).map_err(io)?;
                let name = path.file_name().ok_or("Nom du dossier manquant")?;
                let parent = path
                    .parent()
                    .ok_or("Dossier parent absent")?
                    .canonicalize()
                    .map_err(io)?;
                (parent.join(name), true)
            }
            Err(e) => return Err(io(e)),
        };
        let bytes = encode(project, &dir)?;
        if create {
            fs::create_dir(&dir).map_err(io)?;
        }
        let file = lock(&dir)?;
        fs::create_dir(dir.join(JOURNAL)).map_err(io)?;
        write_atomic(&dir.join(MANIFEST), &bytes, false)?;
        if let Some(parent) = dir.parent() {
            File::open(parent).and_then(|f| f.sync_all()).map_err(io)?;
        }
        Ok(Self {
            dir,
            guard: Some(file),
            warning: None,
            migration: false,
            id: project.id,
            revision: project.revision,
            state: disk::fingerprint(&bytes),
            primary: Some(bytes),
            damaged_manifest: None,
            recovery_base: None,
            journal: Vec::new(),
            journal_bytes: 0,
            damaged: Vec::new(),
            checkpoint: Checkpoint::Missing,
        })
    }

    pub fn open(dir: &Path) -> Result<(Self, Project), String> {
        let dir = dir.canonicalize().map_err(io)?;
        let manifest = dir.join(MANIFEST);
        let previous = dir.join(PREVIOUS);
        let checkpoint = dir.join(JOURNAL).join(CHECKPOINT);
        let mut notes = Vec::new();
        let manifest_bytes = load(&manifest);
        let header = manifest_bytes
            .as_deref()
            .ok()
            .and_then(|b| disk::schema(b).ok());
        let mut previous_digest = None;
        let mut recovery_digest = None;
        let mut damaged_id = None;
        let mut primary = None;
        let mut damaged_manifest = None;
        let mut recovered = false;
        let (mut project, version) = match manifest_bytes.and_then(|bytes| {
            let decoded = decode(&bytes, &dir).inspect_err(|_| {
                damaged_manifest = Some(disk::fingerprint(&bytes));
                damaged_id = manifest_id(&bytes);
            })?;
            primary = Some(bytes);
            Ok(decoded)
        }) {
            Ok(parsed) => parsed,
            Err(error) if header.is_some_and(|v| v > PROJECT_SCHEMA) => {
                return Err(format!(
                    "Version plus récente illisible, projet intact · {error}"
                ));
            }
            Err(error) => {
                recovered = true;
                let backup = previous
                    .try_exists()
                    .map_err(io)?
                    .then(|| load(&previous))
                    .transpose()?;
                let backup_version = backup.as_deref().and_then(|b| disk::schema(b).ok());
                previous_digest = backup.as_deref().map(disk::fingerprint);
                let previous_id = backup.as_deref().and_then(manifest_id);
                let parsed = if let Some(parsed) =
                    backup.as_deref().and_then(|bytes| decode(bytes, &dir).ok())
                {
                    notes.push(format!("Révision précédente récupérée · {error}"));
                    parsed
                } else {
                    if backup_version.is_some_and(|v| v > PROJECT_SCHEMA) {
                        return Err(
                            "Révision précédente plus récente illisible, projet intact".into()
                        );
                    }
                    // La base est autonome, y compris si les deux manifestes
                    // ont été endommagés. Une génération étrangère est refusée.
                    if !fs::symlink_metadata(dir.join(JOURNAL)).is_ok_and(|m| m.is_dir())
                        || !checkpoint.try_exists().map_err(io)?
                    {
                        if !manifest.try_exists().map_err(io)? {
                            return Err("Ce dossier ne contient aucun projet GenMovie Maker".into());
                        }
                        return Err(format!("Manifeste irrécupérable · {error}"));
                    }
                    let (p, version, digest) =
                        disk::recover_checkpoint(&checkpoint, &dir, header.or(backup_version))
                            .map_err(|_| {
                                format!("Manifestes et point de reprise illisibles · {error}")
                            })?;
                    recovery_digest = Some(digest);
                    notes.push(format!("Base du journal récupérée · {error}"));
                    (p, version)
                };
                if [damaged_id, previous_id]
                    .into_iter()
                    .flatten()
                    .any(|id| id != parsed.0.id)
                {
                    return Err("Identité du projet différente de la révision de secours".into());
                }
                parsed
            }
        };
        let migration = version < PROJECT_SCHEMA || header.is_some_and(|s| s < PROJECT_SCHEMA);
        let future = version > PROJECT_SCHEMA;
        // Aucune ouverture en écriture, même pour .writer.lock, tant que la
        // version effective (y compris le secours) n'est pas connue.
        let guard = if future {
            notes.push("Version plus récente du projet, ouverte en lecture seule".into());
            None
        } else if migration {
            notes.push(format!("Schéma {version} en lecture seule · Enregistrer sous dans un nouveau dossier pour le convertir"));
            None
        } else {
            match lock(&dir) {
                Ok(file) => {
                    // Un autre écrivain a pu publier un manifeste pendant la
                    // lecture initiale. Vérifier la révision sous verrou.
                    let changed = if let Some(bytes) = &primary {
                        &load(&manifest)? != bytes
                    } else {
                        !same_file(&manifest, damaged_manifest)
                            || !same_file(&previous, previous_digest)
                            || recovery_digest
                                .is_some_and(|digest| !disk::entry_unchanged(&checkpoint, digest))
                    };
                    if changed {
                        return Err("Projet modifié pendant l’ouverture, rouvrir le dossier".into());
                    }
                    Some(file)
                }
                Err(error) => {
                    notes.push(format!("Lecture seule · {error}"));
                    None
                }
            }
        };
        let mut store = Self {
            dir,
            guard,
            warning: None,
            migration,
            id: project.id,
            revision: project.revision,
            primary,
            damaged_manifest,
            recovery_base: None,
            journal: Vec::new(),
            journal_bytes: 0,
            damaged: Vec::new(),
            checkpoint: Checkpoint::Missing,
            state: [0; 32],
        };
        let journal = store.dir.join(JOURNAL);
        if !future && journal.try_exists().map_err(io)? {
            if !fs::symlink_metadata(&journal).map_err(io)?.is_dir() {
                return Err("Emplacement du journal invalide".into());
            }
            if checkpoint.try_exists().map_err(io)? {
                match read_entry(&checkpoint, &store.dir, version) {
                    Err(disk::EntryError::OtherVersion) => {
                        store.guard = None;
                        notes.push("Point de reprise d’une autre version, lecture seule".into());
                    }
                    Ok((item, size, digest))
                        if item.id == project.id
                            && item.revision > project.revision
                            && item.next_id >= project.next_id =>
                    {
                        store.revision = item.revision;
                        store.journal_bytes = size;
                        store.checkpoint = Checkpoint::Pending(Record {
                            path: checkpoint,
                            revision: item.revision,
                            digest,
                        });
                        project = item;
                    }
                    Ok((item, size, digest)) if item == project => {
                        store.checkpoint = Checkpoint::Saved(Record {
                            path: checkpoint,
                            revision: item.revision,
                            digest,
                        });
                        store.journal_bytes = size;
                    }
                    _ => {
                        notes.push(
                            "Point de reprise incomplet, lecture des transactions conservées"
                                .into(),
                        );
                        store.damaged.push(checkpoint);
                    }
                }
            }
            // Un trou de numérotation interrompt aussi la branche. Sans ce
            // contrôle, une nouvelle édition pourrait ressusciter sa suite.
            let mut candidates = Vec::new();
            for record in fs::read_dir(&journal).map_err(io)? {
                let path = record.map_err(io)?.path();
                let Some(number) = path
                    .file_stem()
                    .and_then(|v| v.to_str())
                    .and_then(|v| v.parse::<u64>().ok())
                else {
                    continue;
                };
                if number <= store.revision || path != entry(&store.dir, number) {
                    continue;
                }
                if candidates.len() >= MAX_ENTRIES {
                    notes.push(
                        "Journal au-delà du quota, lecture seule au dernier point vérifié".into(),
                    );
                    store.guard = None;
                    candidates.clear();
                    break;
                }
                candidates.push((number, path));
            }
            candidates.sort_unstable_by_key(|(number, _)| *number);
            for (number, path) in candidates {
                let expected = store
                    .revision
                    .checked_add(1)
                    .ok_or("Révision de journal hors limites")?;
                let parsed = read_entry(&path, &store.dir, version);
                if matches!(parsed, Err(disk::EntryError::OtherVersion)) {
                    store.guard = None;
                    notes.push(
                        "Journal d’une autre version, lecture seule au dernier point vérifié"
                            .into(),
                    );
                    break;
                }
                if number == expected
                    && let Ok((item, size, digest)) = parsed
                    && item.id == project.id
                    && item.revision == number
                    && item.next_id >= project.next_id
                    && store.journal_bytes + size <= MAX_JOURNAL
                {
                    project = item;
                    store.revision = number;
                    store.journal_bytes += size;
                    store.journal.push(Record {
                        path,
                        revision: number,
                        digest,
                    });
                } else {
                    if store.damaged.is_empty() {
                        notes.push(format!("Journal interrompu à la révision {expected}, dernière révision valide conservée"));
                    }
                    store.damaged.push(path);
                }
            }
            if matches!(store.checkpoint, Checkpoint::Pending(_)) || !store.journal.is_empty() {
                notes.push(format!(
                    "Révision {} récupérée depuis le journal",
                    store.revision
                ));
                recovered = true;
            }
        }
        if recovered && !store.read_only() {
            notes.push("Enregistrer pour confirmer la reprise".into());
        }
        if !notes.is_empty() {
            store.warning = Some(notes.join(" · "));
        }
        if !store.read_only() {
            let bytes = encode(&project, &store.dir)?;
            store.state = disk::fingerprint(&bytes);
            if store.primary.is_none() {
                // Un abandon ultérieur doit préserver toute la reprise que
                // l'utilisateur a trouvée à l'ouverture, même après compactage.
                store.recovery_base = Some(bytes);
            }
        }
        Ok((store, project))
    }

    /// Les originaux des anciens schémas sont immuables. Seul Store::create dans un
    /// nouveau dossier publie la conversion, sans recopier les médias.
    pub fn needs_migration(&self) -> bool {
        self.migration
    }

    /// Abandonne le verrou sans écrire de point de reprise ni vider le journal.
    /// Une nouvelle ouverture sera nécessaire pour redevenir écrivain.
    pub fn make_read_only(&mut self) {
        self.guard = None;
    }

    pub fn read_only(&self) -> bool {
        self.guard.is_none()
    }
    pub fn directory(&self) -> &Path {
        &self.dir
    }
    pub fn warning(&self) -> Option<&str> {
        self.warning.as_deref()
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn needs_save(&self) -> bool {
        self.primary.is_none()
            || matches!(self.checkpoint, Checkpoint::Pending(_))
            || !self.journal.is_empty()
    }

    fn check(&self, project: &Project) -> Result<Vec<u8>, String> {
        if self.read_only() {
            return Err("Projet en lecture seule".into());
        }
        #[cfg(unix)]
        if let Some(guard) = &self.guard {
            use std::os::unix::fs::MetadataExt;
            let held = guard.metadata().map_err(io)?;
            let current = fs::symlink_metadata(self.dir.join(".writer.lock")).map_err(io)?;
            if !current.is_file() || (current.dev(), current.ino()) != (held.dev(), held.ino()) {
                return Err("Le verrou d'écriture du projet a changé".into());
            }
        }
        if self.id != project.id || project.revision < self.revision {
            return Err("Projet étranger ou révision périmée".into());
        }
        project.validate()?;
        let bytes = encode(project, &self.dir)?;
        if project.revision == self.revision && disk::fingerprint(&bytes) != self.state {
            return Err("Contenu divergent pour une même révision".into());
        }
        Ok(bytes)
    }

    fn prepare_journal(&mut self) -> Result<PathBuf, String> {
        let journal = self.dir.join(JOURNAL);
        if !journal.try_exists().map_err(io)? {
            fs::create_dir(&journal).map_err(io)?;
            File::open(&self.dir)
                .and_then(|f| f.sync_all())
                .map_err(io)?;
            self.checkpoint = Checkpoint::Missing;
        }
        if !fs::symlink_metadata(&journal).map_err(io)?.is_dir() {
            return Err("Journal invalide".into());
        }
        self.quarantine_tail()?;
        Ok(journal)
    }

    /// La base complète et sa somme sont synchronisées avant toute purge.
    /// Si le manifeste échoue ensuite, la révision reste récupérable et sale.
    fn publish_checkpoint(
        &mut self,
        journal: &Path,
        revision: u64,
        bytes: &[u8],
    ) -> Result<(), String> {
        if self.checkpoint.record().is_some_and(|r| !r.unchanged()) {
            return Err("Le point de reprise a changé depuis l’ouverture".into());
        }
        let path = journal.join(CHECKPOINT);
        let size = write_entry(&path, bytes, self.checkpoint != Checkpoint::Missing)?;
        self.state = disk::fingerprint(bytes);
        self.checkpoint = Checkpoint::Pending(Record {
            path,
            revision,
            digest: self.state,
        });
        self.revision = revision;
        self.clear_entries();
        self.journal_bytes = size;
        Ok(())
    }

    pub fn append(&mut self, project: &Project) -> Result<(), String> {
        let bytes = self.check(project)?;
        if project.revision == self.revision {
            return Ok(());
        }
        if self.revision.checked_add(1) != Some(project.revision) {
            return Err("Révision de journal manquante, enregistrer le projet complet".into());
        }
        let journal = self.prepare_journal()?;
        if self.checkpoint == Checkpoint::Missing {
            // Protéger aussi le premier ajout après création ou ouverture
            // d'un dossier ancien dont le journal était vidé à chaque save.
            if !self.journal.is_empty() || self.primary.is_none() {
                return self.publish_checkpoint(&journal, project.revision, &bytes);
            }
            if let Some(base) = &self.primary {
                let path = journal.join(CHECKPOINT);
                self.journal_bytes = write_entry(&path, base, false)?;
                self.checkpoint = Checkpoint::Saved(Record {
                    path,
                    revision: self.revision,
                    digest: disk::fingerprint(base),
                });
            }
        }
        if self.journal.len() >= MAX_ENTRIES
            || self.journal_bytes + bytes.len() as u64 + 36 > MAX_JOURNAL
        {
            return self.publish_checkpoint(&journal, project.revision, &bytes);
        }
        let path = entry(&self.dir, project.revision);
        let size = write_entry(&path, &bytes, false)?;
        self.journal_bytes += size;
        self.state = disk::fingerprint(&bytes);
        self.journal.push(Record {
            path,
            revision: project.revision,
            digest: self.state,
        });
        self.revision = project.revision;
        Ok(())
    }

    /// Ne jamais écraser une entrée incomplète. Les suivantes sont également
    /// écartées afin de ne pas réintroduire l'ancienne branche à la réouverture.
    fn quarantine_tail(&mut self) -> Result<(), String> {
        if self.damaged.is_empty() {
            return Ok(());
        }
        while let Some(path) = self.damaged.last() {
            if path.try_exists().map_err(io)? {
                let target = (0..1000)
                    .map(|i| path.with_extension(format!("gmj.interrompu-{i}")))
                    .find(|p| !p.exists())
                    .ok_or("Trop de journaux interrompus")?;
                fs::hard_link(path, target).map_err(io)?;
                fs::remove_file(path).map_err(io)?;
            }
            self.damaged.pop();
        }
        File::open(self.dir.join(JOURNAL))
            .and_then(|f| f.sync_all())
            .map_err(io)?;
        Ok(())
    }

    fn check_manifest(&self) -> Result<(), String> {
        let manifest = self.dir.join(MANIFEST);
        let unchanged = if let Some(old) = &self.primary {
            *old == load(&manifest)?
        } else {
            same_file(&manifest, self.damaged_manifest)
        };
        if !unchanged {
            return Err(
                "Le manifeste a été modifié hors de l’application, enregistrer une copie".into(),
            );
        }
        Ok(())
    }

    /// Termine cette génération d'écrivain sans modifier le manifeste ni
    /// effacer les données de secours présentes lors d'une double avarie.
    /// La file appelante doit avoir traité toutes les écritures antérieures.
    pub fn discard(&mut self, project: &Project) -> Result<(), String> {
        self.check(project)?;
        self.check_manifest()?;
        let bytes = self
            .primary
            .as_ref()
            .or(self.recovery_base.as_ref())
            .ok_or("Base du projet indisponible")?;
        let (base, _) = decode(bytes, &self.dir)?;
        if base.id != self.id || base.revision > self.revision {
            return Err("Base du projet incompatible".into());
        }
        if self.revision == base.revision {
            self.guard = None;
            return Ok(());
        }
        let dir = self.dir.join(JOURNAL);
        if !fs::symlink_metadata(&dir).map_err(io)?.is_dir()
            || self.checkpoint.record().is_some_and(|r| !r.unchanged())
            || self.journal.iter().any(|r| !r.unchanged())
        {
            return Err("Le journal a changé depuis l’ouverture, abandon refusé".into());
        }
        let journal = File::open(&dir).map_err(io)?;
        let keep = self
            .journal
            .partition_point(|r| r.revision <= base.revision);
        let first = entry(&self.dir, base.revision + 1);
        // Le lecteur exige une suite contiguë. Une seule opération coupe
        // donc la branche. Synchroniser cette coupure avant toute purge
        // garantit qu'après une panne on ne rejoue jamais une partie du lot.
        if self
            .checkpoint
            .record()
            .is_some_and(|r| r.revision > base.revision)
        {
            // Après compactage les écritures suivantes commencent au-delà
            // de la première révision abandonnée. Vérifier ce trou avant de
            // remettre atomiquement le point de base à sa place.
            if !same_file(&first, None) {
                return Err("Une autre branche du journal existe, abandon refusé".into());
            }
            let path = dir.join(CHECKPOINT);
            self.journal_bytes = write_entry(&path, bytes, true)?;
            self.checkpoint = Checkpoint::Saved(Record {
                path,
                revision: base.revision,
                digest: disk::fingerprint(bytes),
            });
        } else {
            if self.journal.get(keep).is_none_or(|r| r.path != first) {
                return Err("Première écriture de la branche introuvable".into());
            }
            fs::remove_file(&first).map_err(io)?;
            journal.sync_all().map_err(io)?;
            self.journal.remove(keep);
        }
        self.state = disk::fingerprint(bytes);
        self.revision = base.revision;
        self.retire_entries(keep);
        self.guard = None;
        Ok(())
    }

    pub fn save(&mut self, project: &Project) -> Result<(), String> {
        let bytes = self.check(project)?;
        self.check_manifest()?;
        let manifest = self.dir.join(MANIFEST);
        let journal = self.prepare_journal()?;
        if let Some(ref old) = self.primary
            && old != &bytes
        {
            write_atomic(&self.dir.join(PREVIOUS), old, true)?;
        }
        self.warning = None;
        self.publish_checkpoint(&journal, project.revision, &bytes)?;
        write_atomic(&manifest, &bytes, true)?;
        self.primary = Some(bytes);
        self.damaged_manifest = None;
        self.recovery_base = None;
        self.checkpoint = Checkpoint::Saved(Record {
            path: journal.join(CHECKPOINT),
            revision: project.revision,
            digest: self.state,
        });
        Ok(())
    }

    fn clear_entries(&mut self) {
        self.retire_entries(0);
        self.journal_bytes = 0;
    }

    fn retire_entries(&mut self, keep: usize) {
        // Seulement les enregistrements déjà rejoués ou écrits par ce Store.
        for record in self.journal.drain(keep..) {
            if !record.unchanged() {
                self.warning =
                    Some("Entrée du journal modifiée hors de l’application, conservée".into());
            } else if let Err(e) = fs::remove_file(record.path) {
                self.warning = Some(format!("Entrée du journal conservée · {e}"));
            }
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod library_tests;
