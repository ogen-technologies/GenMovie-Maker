//! Un seul fil détient le Store et son verrou de projet. Le contrôleur ne
//! transmet que des instantanés immuables. Aucune référence Qt ne traverse.
use gm_core::Project;
use gm_store::Store;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{Receiver, SyncSender, TryRecvError, TrySendError, sync_channel},
};
use std::thread::{self, JoinHandle};

/// Comptés dès l'envoi jusqu'à la consommation de leur accusé, y compris le
/// travail en cours. Une place supplémentaire est réservée à la sauvegarde.
const LIMIT: usize = 4;
const FULL: &str =
    "Journal occupé · Attendre la confirmation des écritures avant de modifier le projet";
const CLOSED: &str = "Le fil de journalisation s’est arrêté · Enregistrer une copie du projet";
const FAILED: &str =
    "Journal interrompu · Enregistrer le projet avant de reprendre les modifications";
type Receipt = Result<u64, String>;
type WriteResult = Result<(), String>;

#[derive(Clone, Copy)]
enum Barrier {
    Save,
    Discard,
}

enum Write {
    Append(Arc<Project>),
    Finish(Barrier, Arc<Project>, SyncSender<WriteResult>),
}

pub struct Journal {
    read_only: bool,
    queue: Option<SyncSender<Write>>,
    worker: Option<JoinHandle<()>>,
    receipts: Receiver<Receipt>,
    failed: Arc<AtomicBool>,
    pending: usize,
    barrier: Option<(Barrier, Receiver<WriteResult>)>,
}

fn run(
    mut store: Store,
    queue: Receiver<Write>,
    receipts: SyncSender<Receipt>,
    failed: Arc<AtomicBool>,
) {
    for task in queue {
        match task {
            Write::Append(project) => {
                // Une écriture manquante invalide la suite de la branche.
                // Les demandes déjà acceptées reçoivent chacune une réponse.
                let receipt = if failed.load(Ordering::Acquire) {
                    Err(FAILED.to_owned())
                } else {
                    store.append(&project).map(|()| project.revision).map_err(|error| {
                        failed.store(true, Ordering::Release);
                        format!("Révision {} non journalisée · {error} · Enregistrer pour reprendre", project.revision)
                    })
                };
                if receipts.send(receipt).is_err() {
                    break;
                }
            }
            Write::Finish(action, project, reply) => {
                // Un manifeste complet peut rétablir la continuité après une
                // écriture manquante. Seul un succès lève le blocage.
                let result = match action {
                    Barrier::Save => store.save(&project),
                    Barrier::Discard => store.discard(&project),
                };
                let retired = result.is_ok() && matches!(action, Barrier::Discard);
                failed.store(result.is_err(), Ordering::Release);
                if reply.send(result).is_err() || retired {
                    break;
                }
            }
        }
    }
}

impl Journal {
    pub fn new(store: Store) -> Result<Self, String> {
        let read_only = store.read_only();
        let (queue, tasks) = sync_channel(LIMIT + 1);
        let (send, receipts) = sync_channel(LIMIT);
        let failed = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&failed);
        let worker = thread::Builder::new()
            .name("genmovie-journal".into())
            .spawn(move || run(store, tasks, send, flag))
            .map_err(|e| format!("Démarrage du journal impossible · {e}"))?;
        Ok(Self {
            read_only,
            queue: Some(queue),
            worker: Some(worker),
            receipts,
            failed,
            pending: 0,
            barrier: None,
        })
    }

    pub fn read_only(&self) -> bool {
        self.read_only
    }

    fn writer(&self) -> Result<&SyncSender<Write>, String> {
        if self.barrier.is_some() {
            return Err("Fin d’écriture du projet en cours".into());
        }
        if self.read_only {
            return Err("Projet en lecture seule".into());
        }
        if self.worker.as_ref().is_none_or(JoinHandle::is_finished) {
            return Err(CLOSED.into());
        }
        self.queue.as_ref().ok_or_else(|| CLOSED.to_owned())
    }

    /// À consulter avant la commande durable, y compris Annuler et Rétablir.
    pub fn ready(&self) -> Result<(), String> {
        self.writer()?;
        if self.failed.load(Ordering::Acquire) {
            return Err(FAILED.into());
        }
        if self.pending >= LIMIT {
            return Err(FULL.into());
        }
        Ok(())
    }

    /// Retour immédiat. Seul l'accusé reçu dans poll confirme la durabilité.
    pub fn append(&mut self, p: Arc<Project>) -> Result<(), String> {
        self.ready()?;
        self.writer()?
            .try_send(Write::Append(p))
            .map_err(|error| match error {
                TrySendError::Full(_) => FULL.to_owned(),
                TrySendError::Disconnected(_) => CLOSED.to_owned(),
            })?;
        self.pending += 1;
        Ok(())
    }

    pub fn poll(&mut self) -> Option<Receipt> {
        if self.pending == 0 || self.barrier.is_some() {
            return None;
        }
        match self.receipts.try_recv() {
            Ok(ack) => {
                self.pending -= 1;
                Some(ack)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.pending = 0;
                Some(Err(CLOSED.into()))
            }
        }
    }

    /// La cinquième place de la file FIFO reste réservée à cette opération.
    /// Aucun appel de la boucle Qt n'attend une écriture du système de fichiers.
    fn start_barrier(&mut self, action: Barrier, p: Arc<Project>) -> WriteResult {
        let (reply, result) = sync_channel(1);
        self.writer()?
            .try_send(Write::Finish(action, p, reply))
            .map_err(|error| match error {
                TrySendError::Full(_) => FULL.to_owned(),
                TrySendError::Disconnected(_) => CLOSED.to_owned(),
            })?;
        self.barrier = Some((action, result));
        Ok(())
    }

    pub fn start_save(&mut self, p: Arc<Project>) -> WriteResult {
        self.start_barrier(Barrier::Save, p)
    }

    /// Un abandon réussi termine cette génération d'écrivain. La session
    /// appelante attend le reçu avant de fermer ou de remplacer le document.
    pub fn start_discard(&mut self, p: Arc<Project>) -> WriteResult {
        self.start_barrier(Barrier::Discard, p)
    }

    pub fn poll_barrier(&mut self) -> Option<WriteResult> {
        let result = match self.barrier.as_ref()?.1.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(CLOSED.into()),
        };
        Some(self.finish_barrier(result))
    }

    fn finish_barrier(&mut self, result: WriteResult) -> WriteResult {
        if matches!(self.barrier.take(), Some((Barrier::Discard, _))) && result.is_ok() {
            drop(self.queue.take());
        }
        // Le résultat final remplace tous les reçus de la même branche. Le
        // fil les a déjà envoyés et aucune autre écriture n'a pu être admise.
        let drained = self.receipts.try_iter().count();
        let expected = self.pending;
        self.pending = 0;
        if drained != expected {
            return Err(CLOSED.into());
        }
        result
    }

    #[cfg(test)]
    fn save(&mut self, p: Arc<Project>) -> WriteResult {
        self.start_save(p)?;
        let saved = self
            .barrier
            .as_ref()
            .unwrap()
            .1
            .recv()
            .map_err(|_| CLOSED.to_owned())?;
        self.finish_barrier(saved)
    }
}

impl Drop for Journal {
    fn drop(&mut self) {
        // La capacité des accusés couvre toutes les écritures en attente,
        // le fil peut donc vider sa file même si la fenêtre ne lit plus les réponses.
        drop(self.queue.take());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::AtomicU64,
        time::{Duration, Instant},
    };

    struct Temp(PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn start() -> (Temp, Journal, Project) {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let index = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("gm-journal-{}-{index}", std::process::id()));
        fs::create_dir(&path).unwrap();
        let dir = Temp(path);
        let p = Project::demo();
        let store = Store::create(&dir.0, &p).unwrap();
        (dir, Journal::new(store).unwrap(), p)
    }

    fn submit(journal: &mut Journal, p: &mut Project) {
        journal.ready().unwrap();
        p.revision += 1;
        p.name = format!("Révision {}", p.revision);
        journal.append(Arc::new(p.clone())).unwrap();
    }

    fn receipt(journal: &mut Journal) -> Receipt {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(ack) = journal.poll() {
                return ack;
            }
            assert!(Instant::now() < deadline, "Réponse du journal absente");
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn barrier(journal: &mut Journal) -> WriteResult {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(result) = journal.poll_barrier() {
                assert!(journal.poll_barrier().is_none());
                assert!(journal.poll().is_none());
                return result;
            }
            assert!(Instant::now() < deadline, "Réponse de la barrière absente");
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn async_save_then_discard_order_all_outstanding_writes() {
        let (dir, mut journal, mut p) = start();
        for _ in 0..LIMIT {
            submit(&mut journal, &mut p);
        }
        let saved = p.clone();
        journal.start_save(Arc::new(p.clone())).unwrap();
        assert!(journal.ready().is_err());
        assert!(journal.start_discard(Arc::new(p.clone())).is_err());
        assert!(journal.poll().is_none());
        barrier(&mut journal).unwrap();
        assert!(journal.ready().is_ok());
        for _ in 0..LIMIT {
            submit(&mut journal, &mut p);
        }
        journal.start_discard(Arc::new(p.clone())).unwrap();
        assert!(journal.ready().is_err());
        assert!(journal.start_save(Arc::new(p)).is_err());
        assert!(journal.poll().is_none());
        barrier(&mut journal).unwrap();
        assert!(journal.ready().is_err());
        let (store, reopened) = Store::open(&dir.0).unwrap();
        assert!(!store.read_only() && !store.needs_save());
        assert_eq!(saved, reopened);
    }

    #[test]
    fn failed_async_barrier_keeps_lock_and_permits_retry() {
        let (dir, mut journal, mut p) = start();
        let stale = p.clone();
        submit(&mut journal, &mut p);
        journal.start_discard(Arc::new(stale)).unwrap();
        assert!(barrier(&mut journal).is_err());
        assert!(journal.ready().is_err());
        let (store, recovered) = Store::open(&dir.0).unwrap();
        assert!(store.read_only() && store.needs_save());
        assert_eq!(p, recovered);
        fs::create_dir(dir.0.join("project.previous.json")).unwrap();
        journal.start_save(Arc::new(p.clone())).unwrap();
        assert!(barrier(&mut journal).is_err());
        fs::remove_dir(dir.0.join("project.previous.json")).unwrap();
        journal.start_save(Arc::new(p.clone())).unwrap();
        barrier(&mut journal).unwrap();
        assert!(journal.ready().is_ok());
        drop(journal);
        assert_eq!(Store::open(&dir.0).unwrap().1, p);
    }

    #[test]
    fn bounded_fifo_requires_consuming_receipts() {
        let (_dir, mut journal, mut p) = start();
        for _ in 0..LIMIT {
            submit(&mut journal, &mut p);
        }
        assert!(journal.ready().is_err());
        assert!(journal.append(Arc::new(p.clone())).is_err());
        assert_eq!(receipt(&mut journal), Ok(1));
        submit(&mut journal, &mut p);
        for n in 2..=p.revision {
            assert_eq!(receipt(&mut journal), Ok(n));
        }
        assert!(journal.poll().is_none());
        assert!(journal.ready().is_ok());
    }

    #[test]
    fn explicit_save_drains_full_queue_and_supersedes_receipts() {
        let (dir, mut journal, mut p) = start();
        for _ in 0..LIMIT {
            submit(&mut journal, &mut p);
        }
        journal.save(Arc::new(p.clone())).unwrap();
        assert!(journal.ready().is_ok());
        assert!(journal.poll().is_none());
        drop(journal);
        let (store, reopened) = Store::open(&dir.0).unwrap();
        assert_eq!(reopened, p);
        assert!(!store.needs_save());
        assert!(!store.read_only());
    }

    #[test]
    fn append_failure_blocks_edits_until_successful_save() {
        let (dir, mut journal, mut p) = start();
        let log = dir.0.join("journal");
        fs::remove_dir(&log).unwrap();
        fs::write(&log, b"obstacle").unwrap();
        submit(&mut journal, &mut p);
        assert!(receipt(&mut journal).is_err());
        assert!(journal.ready().is_err());
        assert!(journal.save(Arc::new(Project::empty())).is_err());
        assert!(journal.ready().is_err());
        fs::remove_file(&log).unwrap();
        journal.save(Arc::new(p.clone())).unwrap();
        submit(&mut journal, &mut p);
        assert_eq!(receipt(&mut journal), Ok(2));
        drop(journal);
        assert_eq!(Store::open(&dir.0).unwrap().1, p);
    }

    #[test]
    fn drop_drains_pending_records_then_releases_lock() {
        let (dir, mut journal, mut p) = start();
        let (second, _) = Store::open(&dir.0).unwrap();
        let mut reader = Journal::new(second).unwrap();
        assert!(reader.read_only());
        assert!(reader.ready().is_err());
        assert!(reader.append(Arc::new(p.clone())).is_err());
        assert!(reader.save(Arc::new(p.clone())).is_err());
        drop(reader);
        for _ in 0..LIMIT {
            submit(&mut journal, &mut p);
        }
        drop(journal);
        let (store, reopened) = Store::open(&dir.0).unwrap();
        assert!(!store.read_only());
        assert!(store.needs_save());
        assert_eq!(reopened, p);
    }
}
