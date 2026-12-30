use super::*;

// Préparer la destination et son verrou avant toute décision irréversible
// sur le journal du document courant.
struct Prepared<S = Journal> {
    store: Option<S>,
    missing: BTreeMap<AssetId, Asset>,
    dir: Option<PathBuf>,
    controller: Controller,
    project: Arc<Project>,
    migration: bool,
    dirty: bool,
    demo: bool,
    warning: Option<String>,
}

enum After {
    Close,
    Switch(Box<Prepared>),
    Copy(Journal, PathBuf),
    Save,
}

type Candidate = Box<Prepared<Store>>;

enum Step {
    Opening {
        task: Option<Task<Candidate>>,
        discard: bool,
        cancelled: bool,
    },
    Review {
        candidate: Candidate,
        discard: bool,
    },
    Create(Option<Task<(Journal, PathBuf)>>),
    Barrier(After),
}

pub(super) struct Pending {
    session: u64,
    revision: u64,
    step: Step,
}

impl Prepared<Store> {
    fn load(
        dir: PathBuf,
        active: Option<PathBuf>,
        cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<Candidate, String> {
        let check = || {
            if cancel.load(std::sync::atomic::Ordering::Acquire) {
                Err("Ouverture annulée".to_string())
            } else {
                Ok(())
            }
        };
        let dir = dir
            .canonicalize()
            .map_err(|e| format!("Dossier de projet inaccessible · {e}"))?;
        if active.as_ref() == Some(&dir) {
            return Err("Ce projet est déjà ouvert dans cette fenêtre".into());
        }
        check()?;
        let (store, project) = Store::open(&dir)?;
        let mut candidate = Self::prepare(project, Some(store), false)?;
        for asset in &candidate.project.assets {
            check()?;
            if gm_media::check_original(asset, cancel).is_err() {
                candidate.missing.insert(asset.id, asset.clone());
            }
        }
        check()?;
        Ok(Box::new(candidate))
    }

    fn prepare(p: Project, store: Option<Store>, demo: bool) -> Result<Self, String> {
        let mut controller = Controller::new(p.clone())?;
        let warning = store.as_ref().and_then(Store::warning).map(str::to_owned);
        let dirty = store.as_ref().is_some_and(Store::needs_save);
        let migration = store.as_ref().is_some_and(Store::needs_migration);
        let dir = store.as_ref().map(|s| s.directory().to_owned());
        let root = dir.clone();
        controller.set_validator(move |p| gm_store::validate_serialization(p, root.as_deref()));
        Ok(Self {
            store,
            dir,
            controller,
            project: Arc::new(p),
            migration,
            dirty,
            demo,
            missing: BTreeMap::new(),
            warning,
        })
    }

    fn ready(self) -> Result<Prepared, String> {
        let Self {
            store,
            dir,
            controller,
            project,
            migration,
            dirty,
            demo,
            missing,
            warning,
        } = self;
        Ok(Prepared {
            store: store.map(Journal::new).transpose()?,
            dir,
            controller,
            project,
            migration,
            dirty,
            demo,
            missing,
            warning,
        })
    }

    fn review(&self) -> Value {
        let mut counts = BTreeMap::new();
        for clip in self
            .project
            .clips
            .iter()
            .chain(self.project.compositions.iter().flat_map(|def| &def.clips))
        {
            *counts.entry(clip.asset).or_insert(0_u64) += 1;
        }
        let items:Vec<_>=self.missing.values().map(|asset|json!({
            "id":asset.id,"name":asset.name,"path":asset.path.as_deref().map(|p|p.to_string_lossy()),
            "count":counts.get(&asset.id).copied().unwrap_or_default()
        })).collect();
        json!({"candidate":self.controller.session(),"name":self.project.name,"items":items,
            "readOnly":self.store.as_ref().is_some_and(Store::read_only)})
    }
}

impl Session {
    pub(super) fn open(&mut self, dir: PathBuf, discard: bool) -> Result<(), String> {
        self.can_switch()?;
        let active = if self.read_only() {
            None
        } else {
            self.dir.clone()
        };
        self.set_pending(Step::Opening {
            task: Some(Task::spawn(move |cancel, _| {
                Prepared::load(dir, active, cancel)
            })),
            discard,
            cancelled: false,
        });
        Ok(())
    }

    pub(super) fn opening(&self) -> bool {
        matches!(
            self.writing.as_ref().map(|p| &p.step),
            Some(Step::Opening { .. } | Step::Review { .. })
        )
    }

    pub(super) fn opening_view(&mut self, state: &mut Value) {
        state["opening"] = json!(self.opening());
        if let Some(review) = self.review_update.take() {
            state["review"] = review;
        }
    }

    pub(super) fn cancel_open(&mut self) -> Result<(), String> {
        match self.writing.as_mut().map(|w| &mut w.step) {
            Some(Step::Opening {
                task, cancelled, ..
            }) => {
                *cancelled = true;
                if let Some(task) = task {
                    task.stop()
                }
            }
            Some(Step::Review { .. }) => {
                self.writing = None;
                self.review_update = Some(Value::Null);
                if self.request.request == 0 {
                    self.reset_view()
                }
            }
            _ => return Err("Aucune ouverture en cours".into()),
        }
        Ok(())
    }

    pub(super) fn accept_open(&mut self, id: u64, read_only: bool) -> Result<(), String> {
        let Some(Pending {
            session,
            revision,
            step: Step::Review { candidate, .. },
        }) = &self.writing
        else {
            return Err("Aucun projet à confirmer".into());
        };
        if candidate.controller.session() != id
            || *session != self.controller.session()
            || *revision != self.snapshot.revision
        {
            return Err("Choix d’ouverture périmé".into());
        }
        let Some(Pending {
            step:
                Step::Review {
                    mut candidate,
                    discard,
                },
            ..
        }) = self.writing.take()
        else {
            unreachable!()
        };
        self.review_update = Some(Value::Null);
        if read_only && let Some(store) = &mut candidate.store {
            store.make_read_only()
        }
        self.switch(*candidate, discard)
    }

    fn can_switch(&self) -> Result<(), String> {
        if self.writing.is_some()
            || self.importing.is_some()
            || self.renders.progress() >= 0.
            || self.captions.is_some()
            || self.indexing.is_some()
            || self.proxy.is_some()
            || self.portable.is_some()
        {
            return Err("Terminer ou annuler les travaux avant de changer de projet".into());
        }
        Ok(())
    }

    pub(super) fn replace(
        &mut self,
        project: Project,
        demo: bool,
        discard: bool,
    ) -> Result<(), String> {
        self.can_switch()?;
        self.switch(Prepared::prepare(project, None, demo)?, discard)
    }

    fn switch(&mut self, candidate: Prepared<Store>, discard: bool) -> Result<(), String> {
        let next = After::Switch(Box::new(candidate.ready()?));
        if discard {
            self.discard_for(next)
        } else {
            self.finish(next);
            Ok(())
        }
    }

    fn install(&mut self, prepared: Prepared) {
        let Prepared {
            store,
            dir,
            controller,
            project,
            migration,
            dirty,
            demo,
            warning,
            missing,
        } = prepared;
        self.missing = missing;
        self.store = store;
        self.migration = migration;
        self.dir = dir;
        self.controller = controller;
        self.snapshot = project;
        self.dirty = dirty && !self.read_only();
        self.status = warning.map(Notice::Warning).unwrap_or_else(|| {
            if demo {
                Notice::Demo(self.snapshot.name.clone())
            } else if self.dir.is_some() {
                Notice::Open
            } else {
                Notice::Empty
            }
        });
        self.frame = if demo { 50 } else { 0 };
        self.reset_view();
    }
    fn set_pending(&mut self, step: Step) {
        self.writing = Some(Pending {
            session: self.controller.session(),
            revision: self.snapshot.revision,
            step,
        });
    }

    pub(super) fn start_write(&mut self, path: Option<PathBuf>) -> Result<(), String> {
        if self.writing.is_some() {
            return Err("Écriture du projet en cours".into());
        }
        let project = self.snapshot.clone();
        let step = if let Some(path) = path {
            Step::Create(Some(Task::spawn(move |_, _| {
                let store = Store::create(&path, &project)?;
                let root = store.directory().to_owned();
                Ok((Journal::new(store)?, root))
            })))
        } else {
            self.store
                .as_mut()
                .ok_or("Choisir d’abord un dossier de projet")?
                .start_save(project)?;
            Step::Barrier(After::Save)
        };
        self.set_pending(step);
        Ok(())
    }

    pub(super) fn discard_close(&mut self) -> Result<(), String> {
        self.discard_for(After::Close)
    }

    fn discard_for(&mut self, next: After) -> Result<(), String> {
        if self.writing.is_some() {
            return Err("Écriture du projet en cours".into());
        }
        if self.dirty
            && let Some(store) = &mut self.store
            && !store.read_only()
        {
            store.start_discard(self.snapshot.clone())?;
            self.set_pending(Step::Barrier(next));
        } else {
            self.finish(next);
        }
        Ok(())
    }

    fn finish(&mut self, next: After) {
        match next {
            After::Switch(prepared) => self.install(*prepared),
            After::Close => self.dirty = false,
            After::Copy(store, root) => {
                self.store = Some(store);
                self.dir = Some(root.clone());
                self.controller
                    .set_validator(move |p| gm_store::validate_serialization(p, Some(&root)));
                self.migration = false;
                self.full_update = true;
                self.finish(After::Save);
            }
            After::Save => {
                self.dirty = false;
                self.status = Notice::Saved;
            }
        }
    }

    fn tick_write(&mut self) -> Option<Result<(), String>> {
        let pending = self.writing.as_mut()?;
        if pending.session != self.controller.session()
            || pending.revision != self.snapshot.revision
        {
            self.writing = None;
            return Some(Err("Résultat d’écriture périmé".into()));
        }
        match &mut pending.step {
            Step::Opening {
                task,
                discard,
                cancelled,
            } => {
                let result = Task::take(task)?;
                let (discard, cancelled) = (*discard, *cancelled);
                self.writing = None;
                if cancelled {
                    if self.request.request == 0 {
                        self.reset_view()
                    }
                    self.full_update = true;
                    return None;
                }
                let candidate = match result {
                    Ok(c) => c,
                    Err(error) => return Some(Err(error)),
                };
                if !candidate.missing.is_empty() {
                    self.review_update = Some(candidate.review());
                    self.set_pending(Step::Review { candidate, discard });
                    self.full_update = true;
                    return None;
                }
                let result = self.switch(*candidate, discard);
                self.writing.is_none().then_some(result)
            }
            Step::Review { .. } => None,
            Step::Create(task) => {
                let result = Task::take(task)?;
                self.writing = None;
                let result =
                    result.and_then(|(store, dir)| self.discard_for(After::Copy(store, dir)));
                self.writing.is_none().then_some(result)
            }
            Step::Barrier(_) => {
                let result = self.store.as_mut()?.poll_barrier()?;
                let Step::Barrier(next) = self.writing.take()?.step else {
                    unreachable!()
                };
                Some(result.map(|()| self.finish(next)))
            }
        }
    }

    pub(super) fn poll_writing(&mut self) -> bool {
        let Some(pending) = &self.writing else {
            return false;
        };
        let (session, revision) = (pending.session, pending.revision);
        let opening = self.opening();
        let Some(result) = self.tick_write() else {
            return false;
        };
        if let Err(message) = &result {
            self.error.clone_from(message);
            self.error_code = if opening {
                "open_failed"
            } else {
                "save_failed"
            };
            if opening && self.request.request == 0 {
                self.reset_view()
            }
            if !opening {
                self.status = Notice::Unsaved;
            }
        }
        self.file_result = Some(json!({
            "ok":result.is_ok(), "session":session, "revision":revision, "reason":result.err(),"code":self.error_code
        }));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        sync::atomic::{AtomicUsize, Ordering},
        time::{Duration, Instant},
    };

    struct Folder(PathBuf);
    impl Folder {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(format!(
                "gm-open-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn settle(s: &mut Session) {
        let start = Instant::now();
        while s
            .writing
            .as_ref()
            .is_some_and(|p| !matches!(p.step, Step::Review { .. }))
        {
            assert!(start.elapsed() < Duration::from_secs(8));
            s.poll_writing();
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn cancelled_invalid_and_missing_candidates_preserve_the_old_journal() -> Result<(), String> {
        let f = Folder::new();
        let original = f.0.join("Projet");
        let target = f.0.join("Autre");
        let mut s = Session::new();
        s.start_write(Some(original.clone()))?;
        settle(&mut s);
        s.commit(Some(gm_core::Action::Rename("À conserver".into())), false)?;
        let revision = s.snapshot.revision;
        let session = s.controller.session();
        let mut candidate = Project::demo();
        candidate.assets[1].path = Some(f.0.join("absent.mkv"));
        drop(Store::create(&target, &candidate)?);
        s.open(target.clone(), true)?;
        s.cancel_open()?;
        settle(&mut s);
        assert!(s.dirty && s.writing.is_none());
        s.open(f.0.join("Inconnu"), true)?;
        settle(&mut s);
        assert!(s.dirty && !s.error.is_empty());
        s.open(target.clone(), true)?;
        settle(&mut s);
        let review = s.view()["review"].clone();
        assert_eq!(review["items"][0]["count"], 1);
        assert!(s.accept_open(0, false).is_err());
        s.cancel_open()?;
        assert!(s.dirty && s.controller.session() == session && s.snapshot.revision == revision);
        drop(s);
        let (_, restored) = Store::open(&original)?;
        assert_eq!(restored.name, "À conserver");
        assert_eq!(restored.revision, revision);
        assert!(!Store::open(&target)?.0.read_only());
        Ok(())
    }

    #[test]
    fn changed_original_can_be_opened_without_holding_the_writer_lock() -> Result<(), String> {
        let f = Folder::new();
        let file = f.0.join("Déplacé.mkv");
        let target = f.0.join("Candidat");
        fs::write(&file, b"another file").unwrap();
        let mut p = Project::demo();
        p.assets[1].path = Some(file.clone());
        p.assets[1].fingerprint = Some("a".repeat(64));
        drop(Store::create(&target, &p)?);
        let manifest = target.join("project.json");
        let before = fs::read(&manifest).unwrap();
        let mut s = Session::new();
        s.open(target.clone(), false)?;
        settle(&mut s);
        let review = s.view()["review"].clone();
        assert_eq!(review["items"][0]["id"], 2);
        s.accept_open(review["candidate"].as_u64().unwrap(), true)?;
        assert!(s.read_only());
        assert_eq!(s.view()["assets"][1]["missing"], true);
        assert!(
            s.commit(Some(gm_core::Action::Rename("Interdit".into())), false)
                .is_err()
        );
        assert!(!Store::open(&target)?.0.read_only());
        assert_eq!(fs::read(&manifest).unwrap(), before);
        assert_eq!(fs::read(&file).unwrap(), b"another file");
        Ok(())
    }
}
