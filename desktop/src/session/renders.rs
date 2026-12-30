//! Les instantanés sont enregistrés puis décodés sur des travailleurs. Le
//! contrôleur graphique gère l'ordre et ne déclenche qu'un encodeur à la fois.
use super::{Arc, Notice, PathBuf, Project, Task, Value, json};
use gm_store::renders::{CAPACITY, Job};
use std::ops::Range;
use std::path::Path;
use std::sync::atomic::Ordering;

fn directory() -> Result<PathBuf, String> {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
        .map(|p| p.join("genmovie-maker/renders"))
        .ok_or_else(|| "Dossier des rendus indisponible".to_string())
}

enum State {
    Pending(Arc<Project>),
    Saving(Option<Task<Job>>),
    Ready,
    Running(Option<Task<gm_media::ExportReport>>),
    Paused(String),
    Removing(Option<Task<()>>),
}
struct Row {
    id: u64,
    path: PathBuf,
    revision: u64,
    range: Range<u64>,
    state: State,
    job: Option<Arc<Job>>,
    done: u64,
    pause_after_save: bool,
}

impl Row {
    fn fraction(&self) -> f64 {
        self.done as f64 / (self.range.end - self.range.start) as f64
    }
    fn running(&self) -> bool {
        matches!(self.state, State::Running(_))
    }
    fn active(&self) -> bool {
        !matches!(self.state, State::Paused(_))
    }
    fn view(&self) -> Value {
        let state = match self.state {
            State::Pending(_) | State::Saving(_) => "saving",
            State::Ready => "ready",
            State::Running(_) => "running",
            State::Paused(_) => "paused",
            State::Removing(_) => "removing",
        };
        let reason = if let State::Paused(reason) = &self.state {
            reason.as_str()
        } else {
            ""
        };
        json!({"id":self.id,"name":self.path.file_name().unwrap_or_default().to_string_lossy(),
            "path":self.path.to_string_lossy(),"revision":self.revision,"start":self.range.start,
            "end":self.range.end,"state":state,"reason":reason,"progress":self.fraction()})
    }
}
pub(super) struct Queue {
    restore: Option<Task<(Vec<Job>, usize)>>,
    rows: Vec<Row>,
    completed: std::collections::VecDeque<Value>,
    serial: u64,
    changed: bool,
    dir: Result<PathBuf, String>,
}

impl Queue {
    pub fn new() -> Self {
        Self::at(directory())
    }
    fn at(dir: Result<PathBuf, String>) -> Self {
        let d = dir.clone();
        let restore = Some(Task::spawn(move |_, _| Job::recover(&d?)));
        Self {
            restore,
            rows: Vec::new(),
            completed: Default::default(),
            serial: 1,
            changed: true,
            dir,
        }
    }
    fn front(&self) -> Option<&Row> {
        self.rows
            .iter()
            .find(|r| r.running())
            .or_else(|| self.rows.iter().find(|r| r.active()))
    }
    pub fn status(&self, revision: u64) -> Option<Notice> {
        self.front().map(|r| {
            Notice::Rendering(
                r.revision,
                (r.fraction() * 100.).round() as u8,
                r.path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                r.revision != revision,
            )
        })
    }
    pub fn progress(&self) -> f64 {
        self.front().map_or(-1., Row::fraction)
    }
    pub fn update(&mut self, state: &mut Value) {
        if self.changed {
            state["renders"] = Value::Array(
                self.rows
                    .iter()
                    .map(Row::view)
                    .chain(self.completed.iter().cloned())
                    .collect(),
            );
            self.changed = false;
        }
    }
    pub(super) fn check(&self, p: &Project, path: &Path, range: &Range<u64>) -> Result<(), String> {
        if range.is_empty() || range.end > p.format.frames {
            return Err("Plage d’export invalide".into());
        }
        if self.rows.len() >= CAPACITY {
            return Err("La file de rendus est pleine".into());
        }
        if self.rows.iter().any(|r| r.path == path) {
            return Err("Cette destination est déjà dans la file".into());
        }
        self.dir.as_ref().map_err(Clone::clone)?;
        Ok(())
    }
    pub fn submit(
        &mut self,
        p: Arc<Project>,
        path: PathBuf,
        range: Range<u64>,
    ) -> Result<(), String> {
        self.check(&p, &path, &range)?;
        self.rows.push(Row {
            id: self.serial,
            revision: p.revision,
            path,
            range,
            state: State::Pending(p),
            job: None,
            done: 0,
            pause_after_save: false,
        });
        self.serial += 1;
        self.changed = true;
        self.schedule();
        Ok(())
    }
    pub fn cancel(&mut self) -> Result<(), String> {
        if let Some(id) = self.front().map(|r| r.id) {
            return self.command(id, "pauseRender");
        }
        Ok(())
    }
    pub fn command(&mut self, id: u64, action: &str) -> Result<(), String> {
        let index = self
            .rows
            .iter()
            .position(|r| r.id == id)
            .ok_or("Rendu introuvable")?;
        let row = &mut self.rows[index];
        match (action, &row.state) {
            ("pauseRender", State::Pending(_) | State::Saving(_)) => row.pause_after_save = true,
            ("pauseRender", State::Running(Some(task))) => task.stop(),
            ("pauseRender", State::Ready) => row.state = State::Paused("En attente".into()),
            ("resumeRender", State::Paused(_)) => {
                row.done = 0;
                row.state = State::Ready;
            }
            ("firstRender", State::Ready) => {
                let row = self.rows.remove(index);
                let next = self
                    .rows
                    .iter()
                    .position(|r| !r.running())
                    .unwrap_or(self.rows.len());
                self.rows.insert(next, row);
            }
            ("removeRender", State::Paused(_) | State::Ready) => {
                let job = row.job.clone().ok_or("Travail non enregistré")?;
                row.state = State::Removing(Some(Task::spawn(move |_, _| job.discard())));
            }
            _ => return Err("Action indisponible pendant cette étape du rendu".into()),
        }
        self.changed = true;
        Ok(())
    }
    fn schedule(&mut self) {
        if self.restore.is_some() {
            return;
        }
        if !self
            .rows
            .iter()
            .any(|r| matches!(r.state, State::Saving(_)))
            && let Some(r) = self
                .rows
                .iter_mut()
                .find(|r| matches!(r.state, State::Pending(_)))
            && let State::Pending(p) = &r.state
        {
            let (dir, p, path, range) =
                (self.dir.clone(), p.clone(), r.path.clone(), r.range.clone());
            r.state = State::Saving(Some(Task::spawn(move |_, _| {
                gm_media::check_output_space(&p, &path, range.clone())?;
                Job::submit(&dir?, &p, &path, range)
            })));
            self.changed = true;
        }
        if !self.rows.iter().any(Row::running)
            && let Some(r) = self
                .rows
                .iter_mut()
                .find(|r| matches!(r.state, State::Ready))
            && let Some(job) = r.job.clone()
        {
            r.state = State::Running(Some(Task::spawn(move |cancel, count| {
                let p = job.project()?;
                let report = gm_media::export_with_report(
                    &p,
                    job.range.clone(),
                    &job.output,
                    cancel,
                    |n| count.store(n, Ordering::Release),
                )?;
                job.discard()?;
                Ok(report)
            })));
            self.changed = true;
        }
    }
    pub fn poll(&mut self, status: &mut Notice) -> Result<bool, String> {
        let mut failure = None;
        if let Some(result) = Task::take(&mut self.restore) {
            self.changed = true;
            let (jobs, damaged) = result?;
            if !jobs.is_empty() {
                *status = Notice::Recover(jobs.len());
            }
            if damaged > 0 {
                failure = Some(format!("{damaged} travail(aux) illisible(s) conservé(s)"));
            }
            for job in jobs {
                self.rows.push(Row {
                    id: self.serial,
                    revision: job.revision,
                    path: job.output.clone(),
                    range: job.range.clone(),
                    state: State::Paused("Interrompu".into()),
                    done: 0,
                    pause_after_save: false,
                    job: Some(Arc::new(job)),
                });
                self.serial += 1;
            }
        }
        self.rows.retain_mut(|r| {
            match &mut r.state {
                State::Saving(task) => {
                    if let Some(result) = Task::take(task) {
                        self.changed = true;
                        match result {
                            Ok(job) => {
                                r.job = Some(Arc::new(job));
                                r.state = if std::mem::take(&mut r.pause_after_save) {
                                    State::Paused("En attente".into())
                                } else {
                                    State::Ready
                                };
                            }
                            Err(e) => {
                                failure = Some(e);
                                return false;
                            }
                        }
                    }
                }
                State::Removing(task) => {
                    if let Some(result) = Task::take(task) {
                        self.changed = true;
                        if let Err(e) = result {
                            failure = Some(e.clone());
                            r.state = State::Paused(e);
                        } else {
                            return false;
                        }
                    }
                }
                State::Running(task) => {
                    if let Some(result) = Task::take(task) {
                        self.changed = true;
                        match result {
                            Ok(report) => {
                                *status =
                                    Notice::Rendered(r.revision, r.path.display().to_string());
                                let mut summary = r.view();
                                summary["state"] = json!("completed");
                                summary["progress"] = json!(1.);
                                summary["elapsed_ms"] = json!(report.elapsed_us / 1000);
                                summary["fps"] = json!(report.render_fps);
                                summary["peak_kib"] =
                                    json!(report.peak_rss_bytes.map(|n| n / 1024));
                                summary["audio_hz"] = json!(report.audio.as_ref().map(|a| a.hz));
                                summary["channels"] =
                                    json!(report.audio.as_ref().map(|a| a.channels));
                                summary["report"] = json!(report);
                                self.completed.push_front(summary);
                                self.completed.truncate(8);
                                return false;
                            }
                            Err(e) => {
                                failure = Some(e.clone());
                                r.state = State::Paused(e);
                            }
                        }
                    } else if let Some(t) = task {
                        let count = t.progress();
                        self.changed |= count != r.done;
                        r.done = count;
                    }
                }
                _ => {}
            }
            true
        });
        self.schedule();
        failure.map_or(Ok(self.changed), Err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::preflight::Check;
    use std::{
        fs,
        time::{Duration, Instant},
    };
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "gm-queue-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn wait(queue: &mut Queue, done: impl Fn(&Queue) -> bool) {
        let start = Instant::now();
        let mut status = Notice::Open;
        while !done(queue) {
            assert!(
                start.elapsed() < Duration::from_secs(30),
                "Étape de rendu bloquée"
            );
            queue.poll(&mut status).unwrap();
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    fn wait_check(check: &mut Check, project: &Arc<Project>) -> Value {
        let start = Instant::now();
        loop {
            assert!(start.elapsed() < Duration::from_secs(30));
            if check.poll(1, project) {
                let mut state = json!({});
                check.update(&mut state, 1, project);
                let check = state["preflight"].take();
                if check["state"] != "checking" {
                    return check;
                }
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn preflight_reads_only_and_confirmation_consumes_the_checked_snapshot() {
        let tmp = Temp::new();
        let mut queue = Queue::at(Ok(tmp.0.join("file")));
        let mut check = Check::default();
        let mut project = Arc::new(Project::multitrack());
        let output = tmp.0.join("essai local.mkv");
        fs::write(&output, "préserver").unwrap();
        check.start(1, project.clone(), output.clone(), 92..108, &queue);
        assert!(check.confirm(1, 1, &project, &mut queue).is_err());
        let issue = wait_check(&mut check, &project);
        assert_eq!(issue["state"], "failed");
        assert!(!issue["message"].as_str().unwrap().is_empty());
        assert_eq!(fs::read_to_string(&output).unwrap(), "préserver");
        assert!(queue.rows.is_empty());
        fs::remove_file(&output).unwrap();
        check.start(1, project.clone(), output.clone(), 92..108, &queue);
        let ready = wait_check(&mut check, &project);
        assert_eq!(ready["state"], "ready", "{ready}");
        assert!(!output.exists() && queue.rows.is_empty());
        assert!(
            ready["space"]["estimatedBytes"].as_u64().unwrap()
                > ready["space"]["minimumBytes"].as_u64().unwrap()
        );
        let id = ready["id"].as_u64().unwrap();
        assert!(check.confirm(id - 1, 1, &project, &mut queue).is_err());
        check.confirm(id, 1, &project, &mut queue).unwrap();
        assert!(check.confirm(id, 1, &project, &mut queue).is_err());
        Arc::make_mut(&mut project).revision += 1;
        // La restauration de la file n'a pas encore été consommée. Le
        // rendu est ainsi inspectable sans lancer l'encodeur.
        assert_eq!(queue.rows.len(), 1);
        let row = &queue.rows[0];
        assert_eq!(row.path, output);
        assert_eq!(row.range, 92..108);
        assert_eq!(row.revision + 1, project.revision);
        assert!(matches!(&row.state, State::Pending(p) if p.revision == row.revision));
    }

    #[test]
    fn preflight_drops_cancelled_superseded_and_stale_checks() {
        let tmp = Temp::new();
        let mut queue = Queue::at(Ok(tmp.0.join("file")));
        let project = Arc::new(Project::motion());
        let mut check = Check::default();
        let a = tmp.0.join("a.mkv");
        let b = tmp.0.join("b.mkv");
        check.start(1, project.clone(), a.clone(), 0..4, &queue);
        check.cancel(1);
        check.start(1, project.clone(), a.clone(), 0..4, &queue);
        check.start(1, project.clone(), b.clone(), 6..10, &queue);
        check.cancel(2);
        let ready = wait_check(&mut check, &project);
        assert_eq!(ready["id"], 3);
        assert_eq!(ready["state"], "ready", "{ready}");
        assert_eq!(ready["path"], b.to_string_lossy().as_ref());
        let replacement = Arc::new((*project).clone());
        assert!(check.confirm(3, 1, &replacement, &mut queue).is_err());
        let mut state = json!({});
        check.update(&mut state, 1, &replacement);
        assert_eq!(state, json!({"preflight":null}));
        check.start(1, project.clone(), a.clone(), 2..6, &queue);
        assert!(check.poll(2, &project));
        assert!(check.confirm(4, 2, &project, &mut queue).is_err());
        assert!(queue.rows.is_empty() && !a.exists() && !b.exists());
    }
    #[test]
    fn immediate_cancel_does_not_encode_or_lose_the_snapshot() {
        let tmp = Temp::new();
        let dir = tmp.0.join("file");
        let output = tmp.0.join("interrompu.mkv");
        let mut queue = Queue::at(Ok(dir.clone()));
        queue
            .submit(Arc::new(Project::motion()), output.clone(), 20..24)
            .unwrap();
        queue.cancel().unwrap();
        wait(&mut queue, |q| q.progress() < 0.);
        assert!(!output.exists());
        drop(queue);
        assert_eq!(Job::recover(&dir).unwrap().0.len(), 1);
    }
    #[test]
    fn interrupted_jobs_are_not_started_without_a_command() {
        let tmp = Temp::new();
        let dir = tmp.0.join("file");
        let p = Project::motion();
        let output = tmp.0.join("montage.mkv");
        drop(Job::submit(&dir, &p, &output, 1..12).unwrap());
        let mut queue = Queue::at(Ok(dir.clone()));
        wait(&mut queue, |q| q.restore.is_none());
        assert_eq!(queue.progress(), -1.);
        assert!(!output.exists());
        let id = queue.rows[0].id;
        queue.command(id, "resumeRender").unwrap();
        queue.command(id, "pauseRender").unwrap();
        queue.command(id, "removeRender").unwrap();
        wait(&mut queue, |q| q.rows.is_empty());
        assert!(Job::recover(&dir).unwrap().0.is_empty());
        assert!(!output.exists());
    }
    #[test]
    fn two_frozen_revisions_are_encoded_sequentially() {
        let tmp = Temp::new();
        let mut q = Queue::at(Ok(tmp.0.join("file")));
        let mut project = Project::multitrack();
        project.format.width = 160;
        project.format.height = 90;
        let a = tmp.0.join("A.mkv");
        let b = tmp.0.join("B.mkv");
        q.submit(Arc::new(project.clone()), a.clone(), 97..102)
            .unwrap();
        assert_eq!(q.progress(), 0.);
        project.revision += 1;
        project.tracks[1].muted = true;
        q.submit(Arc::new(project.clone()), b.clone(), 97..102)
            .unwrap();
        assert!(q.submit(Arc::new(project), a.clone(), 1..22).is_err());
        assert_eq!(q.rows[0].revision + 1, q.rows[1].revision);
        wait(&mut q, |q| {
            assert!(q.rows.iter().filter(|r| r.running()).count() <= 1);
            q.rows.is_empty()
        });
        assert!(a.is_file() && b.is_file());
        assert_eq!(q.progress(), -1.);
        assert_eq!(q.completed.len(), 2);
        let last = &q.completed[0];
        assert_eq!(last["name"], "B.mkv");
        assert_eq!(last["state"], "completed");
        assert_eq!(last["report"]["frames"], 5);
        assert!(last["fps"].as_f64().unwrap() > 0.);
        assert_eq!(last["audio_hz"], 48_000);
        assert_eq!(last["channels"], 2);
    }
}
