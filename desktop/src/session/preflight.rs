//! La vérification ne réserve ni fichier ni emplacement dans la file.
//! Un seul travailleur actif et au plus une demande de remplacement.
use super::{Arc, PathBuf, Project, Task, Value, json, renders::Queue};
use std::ops::Range;

enum Stage {
    Checking,
    Ready(gm_media::SpaceReport),
    Failed(String),
}

struct Ticket {
    id: u64,
    session: u64,
    snapshot: Arc<Project>,
    path: PathBuf,
    range: Range<u64>,
    stage: Stage,
}

impl Ticket {
    fn view(&self) -> Value {
        let (state, message, space) = match &self.stage {
            Stage::Checking => ("checking", "", None),
            Stage::Ready(space) => ("ready", "", Some(space)),
            Stage::Failed(message) => ("failed", message.as_str(), None),
        };
        json!({
            "id":self.id, "session":self.session, "revision":self.snapshot.revision,
            "path":self.path.to_string_lossy(), "start":self.range.start, "end":self.range.end,
            "state":state, "message":message, "space":space
        })
    }
}

#[derive(Default)]
pub(super) struct Check {
    serial: u64,
    current: Option<Ticket>,
    running: u64,
    task: Option<Task<gm_media::SpaceReport>>,
    changed: bool,
}

impl Check {
    pub fn start(
        &mut self,
        session: u64,
        snapshot: Arc<Project>,
        path: PathBuf,
        range: Range<u64>,
        queue: &Queue,
    ) {
        if let Some(task) = &self.task {
            task.stop();
        }
        self.serial += 1;
        let stage = match queue.check(&snapshot, &path, &range) {
            Ok(()) => Stage::Checking,
            Err(message) => Stage::Failed(message),
        };
        self.current = Some(Ticket {
            id: self.serial,
            session,
            snapshot,
            path,
            range,
            stage,
        });
        self.changed = true;
        self.launch();
    }

    fn launch(&mut self) {
        // Task::drop rejoint son fil. Attendre la fin dans poll() avant de
        // réutiliser l'emplacement évite de bloquer la boucle de la fenêtre.
        if self.task.is_some() {
            return;
        }
        let Some(ticket) = &self.current else { return };
        if !matches!(ticket.stage, Stage::Checking) {
            return;
        }
        let snapshot = ticket.snapshot.clone();
        let path = ticket.path.clone();
        let range = ticket.range.clone();
        self.running = ticket.id;
        self.task = Some(Task::spawn(move |cancel, _| {
            gm_media::preflight_with_space(&snapshot, &path, range, cancel)
        }));
    }

    fn invalidate(&mut self, session: u64, snapshot: &Arc<Project>) {
        if let Some(ticket) = &self.current
            && (ticket.session != session || !Arc::ptr_eq(&ticket.snapshot, snapshot))
        {
            self.cancel(ticket.id);
        }
    }

    pub fn cancel(&mut self, id: u64) {
        if self.current.as_ref().is_some_and(|t| t.id == id) {
            if let Some(task) = &self.task {
                task.stop();
            }
            self.current = None;
            self.changed = true;
        }
    }

    pub fn poll(&mut self, session: u64, snapshot: &Arc<Project>) -> bool {
        self.invalidate(session, snapshot);
        if let Some(result) = Task::take(&mut self.task)
            && let Some(ticket) = &mut self.current
            && self.running == ticket.id
        {
            ticket.stage = match result {
                Ok(space) => Stage::Ready(space),
                Err(message) => Stage::Failed(message),
            };
            self.changed = true;
        }
        self.launch();
        self.changed
    }

    pub fn update(&mut self, state: &mut Value, session: u64, snapshot: &Arc<Project>) {
        self.invalidate(session, snapshot);
        if std::mem::take(&mut self.changed) {
            state["preflight"] = self.current.as_ref().map_or(Value::Null, Ticket::view);
        }
    }

    pub fn confirm(
        &mut self,
        id: u64,
        session: u64,
        snapshot: &Arc<Project>,
        queue: &mut Queue,
    ) -> Result<(), String> {
        self.invalidate(session, snapshot);
        let ticket = self
            .current
            .as_mut()
            .filter(|t| t.id == id && matches!(t.stage, Stage::Ready(_)))
            .ok_or("Vérification expirée ou incomplète. Relancer la vérification.")?;
        // Aucune donnée fournie lors de la confirmation ne peut substituer
        // une autre destination, plage ou révision à celle annoncée.
        let result = queue.submit(
            ticket.snapshot.clone(),
            ticket.path.clone(),
            ticket.range.clone(),
        );
        if let Err(message) = &result {
            ticket.stage = Stage::Failed(message.clone());
        } else {
            self.current = None;
        }
        self.changed = true;
        result
    }
}
