//! Frontière FFmpeg. Les tubes sont bornés par le noyau et ne bloquent jamais
//! une annulation. Aucun nom de média n'est interprété par FFmpeg.
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::process::CommandExt;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub(crate) static RUNNING: AtomicBool = AtomicBool::new(false);
const TIMEOUT: Duration = Duration::from_secs(30);

pub(crate) trait Stop: Sync {
    fn stopped(&self) -> bool;
}

impl Stop for AtomicBool {
    fn stopped(&self) -> bool {
        self.load(Ordering::Acquire)
    }
}

/// Les deux producteurs appartiennent au même travail. Une erreur locale
/// interrompt le pair sans modifier le drapeau d'annulation de l'utilisateur.
pub(crate) struct Pipeline<'a> {
    user: &'a AtomicBool,
    cause: OnceLock<String>,
    epoch: Instant,
    last_us: AtomicU64,
    timeout: Duration,
}

impl Stop for Pipeline<'_> {
    fn stopped(&self) -> bool {
        self.user.stopped() || self.cause.get().is_some()
    }
}

impl<'a> Pipeline<'a> {
    pub(crate) fn new(user: &'a AtomicBool) -> Self {
        Self {
            user,
            cause: OnceLock::new(),
            epoch: Instant::now(),
            last_us: AtomicU64::new(0),
            timeout: TIMEOUT,
        }
    }

    pub(crate) fn fail(&self, cause: String) {
        let _ = self.cause.set(cause);
    }

    pub(crate) fn run(&self, phase: &str, task: impl FnOnce() -> Result<(), String>) {
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(task)) {
            Ok(Ok(())) => {}
            Ok(Err(e)) => self.fail(format!("{phase} · {e}")),
            Err(_) => self.fail(format!("Interruption interne du rendu {phase}.")),
        }
    }

    pub(crate) fn error(&self) -> Option<&str> {
        self.cause.get().map(String::as_str)
    }

    fn progress(&self) {
        self.last_us
            .fetch_max(self.epoch.elapsed().as_micros() as u64, Ordering::Relaxed);
    }

    fn stalled(&self, local: Instant) -> bool {
        // FFmpeg peut attendre la prochaine image avant de vider le tube
        // audio, ou l'inverse. Un octet transmis sur l'un des deux est un
        // progrès vérifiable. Le délai ne couvre pas toute la durée du bloc.
        let peer = self.epoch + Duration::from_micros(self.last_us.load(Ordering::Relaxed));
        local.max(peer).elapsed() >= self.timeout
    }
}

pub(crate) fn check(cancel: &dyn Stop) -> Result<(), String> {
    if cancel.stopped() {
        return Err("Export annulé.".into());
    }
    Ok(())
}

pub(crate) fn ffmpeg() -> Command {
    ffmpeg_with_threads("2")
}

pub(super) fn ffmpeg_with_threads(decoder_threads: &'static str) -> Command {
    let mut cmd = Command::new("ffmpeg");
    cmd.args([
        "-nostdin",
        "-v",
        "error",
        "-xerror",
        "-max_alloc",
        "268435456",
        "-filter_threads",
        "2",
        "-threads",
        decoder_threads,
    ]);
    cmd
}

pub(crate) fn local_input(cmd: &mut Command, file: std::fs::File) {
    local_input_limits(cmd, file, "8388608", "5000000");
}

/// Le profil, la vidéo du MOV et son empreinte ont déjà été contrôlés.
/// Ne pas sonder de nouveau plusieurs secondes à chaque saut dans le proxy.
pub(super) fn proxy_input(cmd: &mut Command, file: std::fs::File) {
    cmd.args(["-f", "mov"]);
    local_input_limits(cmd, file, "32", "1");
}

fn local_input_limits(cmd: &mut Command, file: std::fs::File, bytes: &str, micros: &str) {
    // fd: est seekable sur un fichier ordinaire. Le seul descripteur offert
    // en entrée est détenu par le lecteur, jamais un nom ou une URL du projet.
    cmd.stdin(file).args([
        "-protocol_whitelist",
        "fd",
        "-format_whitelist",
        "mov,mp4,m4a,3gp,3g2,mj2,matroska,webm,avi,mpegts,mpeg,flv,ogg,asf,mxf,nut,dv",
        "-probesize",
        bytes,
        "-analyzeduration",
        micros,
        "-fd",
        "0",
        "-i",
        "fd:",
    ]);
}

pub(crate) fn nonblocking(stream: &impl AsRawFd) -> Result<(), String> {
    // SAFETY: descripteur de tube emprunté vivant le temps des deux appels,
    // possédé par ce seul thread. fcntl ne conserve ni pointeur ni descripteur.
    let fd = stream.as_raw_fd();
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        if flags < 0 || libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) < 0 {
            return Err(format!(
                "Configuration du flux média : {}",
                io::Error::last_os_error()
            ));
        }
    }
    Ok(())
}

fn wait_io(
    stream: &impl AsRawFd,
    events: i16,
    cancel: &dyn Stop,
    stalled: impl Fn() -> bool,
) -> Result<(), String> {
    let mut fd = libc::pollfd {
        fd: stream.as_raw_fd(),
        events,
        revents: 0,
    };
    loop {
        check(cancel)?;
        if stalled() {
            return Err("Délai de réponse du processus média dépassé sans progression.".into());
        }
        // SAFETY: un seul pollfd sur la pile du thread propriétaire, emprunt
        // valable jusqu'au retour synchrone de poll, y compris si le pair ferme.
        let ret = unsafe { libc::poll(&mut fd, 1, 50) };
        if ret > 0 {
            return Ok(());
        }
        if ret < 0 && io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
            return Err(format!("Flux média : {}", io::Error::last_os_error()));
        }
    }
}

pub(crate) fn send(
    stream: &mut (impl Write + AsRawFd),
    mut data: &[u8],
    job: &Pipeline<'_>,
) -> Result<(), String> {
    let start = Instant::now();
    let total = data.len();
    while !data.is_empty() {
        check(job)?;
        match stream.write(data) {
            Ok(0) => return Err("L’encodeur ne lit plus les données.".into()),
            Ok(n) => {
                job.progress();
                data = &data[n..];
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                wait_io(stream, libc::POLLOUT, job, || job.stalled(start)).map_err(|e| {
                    format!("{e} Bloc envoyé {}/{total} octets.", total - data.len())
                })?
            }
            Err(e) => return Err(format!("Écriture vers l’encodeur : {e}")),
        }
    }
    Ok(())
}

// Inclut les enfants dont l'arrêt est demandé mais que le noyau n'a pas
// encore libérés (par exemple pendant la perte d'un volume). Une saturation
// interdit une nouvelle ouverture, sans abandonner les enfants déjà confiés.
const CHILD_LIMIT: usize = 256;
static LIVE: AtomicUsize = AtomicUsize::new(0);
struct Slot;
impl Slot {
    fn reserve() -> Result<Self, String> {
        LIVE.try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
            (n < CHILD_LIMIT).then_some(n + 1)
        })
        .map(|_| Self)
        .map_err(|_| "Trop de processus média en cours ou en attente d’arrêt.".into())
    }
}
impl Drop for Slot {
    fn drop(&mut self) {
        LIVE.fetch_sub(1, Ordering::AcqRel);
    }
}
struct Running {
    child: Child,
    _slot: Slot,
}

impl Running {
    fn reaped(&mut self) -> bool {
        match self.child.try_wait() {
            Ok(status) => status.is_some(),
            Err(e) => e.raw_os_error() == Some(libc::ECHILD),
        }
    }
}

// Un seul propriétaire par enfant. Quand un wait non bloquant ne suffit pas,
// le collecteur conserve le Child et sa place jusqu'à sa sortie. Un enfant
// en sommeil noyau ininterruptible ne retarde pas les suivants.
fn collector() -> Result<&'static mpsc::Sender<Running>, String> {
    static QUEUE: OnceLock<Result<mpsc::Sender<Running>, String>> = OnceLock::new();
    QUEUE
        .get_or_init(|| {
            let (tx, rx) = mpsc::channel::<Running>();
            thread::Builder::new()
                .name("gm-media-reap".into())
                .spawn(move || {
                    let mut pending = Vec::new();
                    loop {
                        if pending.is_empty() {
                            let Ok(next) = rx.recv() else { break };
                            pending.push(next);
                        } else if let Ok(next) = rx.recv_timeout(Duration::from_millis(10)) {
                            pending.push(next);
                        }
                        pending.retain_mut(|p| !p.reaped());
                    }
                })
                .map_err(|e| format!("Collecteur des processus média : {e}"))?;
            Ok(tx)
        })
        .as_ref()
        .map_err(Clone::clone)
}

// Même si un tiers conserve une copie du tube d'erreurs, le lecteur sort au
// plus tard au prochain réveil après l'arrêt. En fonctionnement, vider aussi
// les données au-delà des premiers 4 Kio pour ne pas bloquer l'encodeur.
struct Journal {
    stop: Arc<AtomicBool>,
    reader: JoinHandle<String>,
}

fn drain(mut stderr: impl Read + AsRawFd, stop: &AtomicBool) -> String {
    let mut first = Vec::new();
    let mut block = [0; 4096];
    loop {
        match stderr.read(&mut block) {
            Ok(0) => break,
            Ok(n) => {
                let keep = n.min(4096 - first.len());
                first.extend_from_slice(&block[..keep]);
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                if wait_io(&stderr, libc::POLLIN, stop, || false).is_err() {
                    break;
                }
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
        if stop.load(Ordering::Acquire) && first.len() == 4096 {
            break;
        }
    }
    String::from_utf8_lossy(&first).trim().to_owned()
}

pub(crate) struct Process {
    running: Option<Running>,
    collector: &'static mpsc::Sender<Running>,
    pub(crate) stdin: Option<ChildStdin>,
    stdout: Option<ChildStdout>,
    log: Option<Journal>,
    task: &'static str,
}

// Une lecture synchrone et bornée du statut Linux, sans nouveau processus.
// Un système sans /proc conserve l'export, avec une mesure indisponible.
pub(super) fn resident_bytes(pid: u32) -> Option<u64> {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let size = status.lines().find_map(|s| s.strip_prefix("VmRSS:"))?;
    size.trim()
        .strip_suffix(" kB")?
        .trim()
        .parse::<u64>()
        .ok()?
        .checked_mul(1024)
}

impl Process {
    pub(super) fn resident_bytes(&self) -> Option<u64> {
        resident_bytes(self.running.as_ref()?.child.id())
    }

    pub(crate) fn start(cmd: &mut Command, task: &'static str) -> Result<Self, String> {
        let collector = collector()?;
        let slot = Slot::reserve()?;
        let mut child = cmd
            .process_group(0)
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| {
                format!(
                    "{task} : démarrage de {} impossible : {e}",
                    cmd.get_program().to_string_lossy()
                )
            })?;
        let stderr = child.stderr.take();
        let mut proc = Self {
            stdin: child.stdin.take(),
            stdout: child.stdout.take(),
            running: Some(Running { child, _slot: slot }),
            collector,
            log: None,
            task,
        };
        let stderr = stderr.ok_or("Flux d’erreurs indisponible")?;
        nonblocking(&stderr)?;
        let stop = Arc::new(AtomicBool::new(false));
        let end = stop.clone();
        let reader = thread::Builder::new()
            .name("gm-media-log".into())
            .spawn(move || drain(stderr, &end))
            .map_err(|e| format!("Journal média : {e}"))?;
        proc.log = Some(Journal { stop, reader });
        Ok(proc)
    }

    #[cfg(test)]
    pub(crate) fn id(&self) -> u32 {
        self.running.as_ref().unwrap().child.id()
    }

    pub(crate) fn reader(cmd: &mut Command, task: &'static str) -> Result<Self, String> {
        let proc = Self::start(cmd.stdout(Stdio::piped()), task)?;
        nonblocking(proc.stdout.as_ref().ok_or("Pipe de lecture absent")?)?;
        Ok(proc)
    }

    fn diagnostic(&mut self, needed: bool) -> String {
        let Some(log) = self.log.take() else {
            return String::new();
        };
        log.stop.store(true, Ordering::Release);
        if !needed {
            return String::new();
        }
        let start = Instant::now();
        while !log.reader.is_finished() {
            if start.elapsed() >= Duration::from_millis(75) {
                return "Journal média indisponible.".into();
            }
            thread::sleep(Duration::from_millis(1));
        }
        log.reader.join().unwrap_or_default()
    }

    fn terminate(&mut self) {
        self.stdin.take();
        self.stdout.take();
        if let Some(mut owner) = self.running.take() {
            // SAFETY: ce Child est l'unique propriétaire du PID, pas encore
            // récolté. process_group(0) a créé un groupe distinct dont il est
            // le chef. Aucun signal n'est envoyé après un try_wait réussi.
            let pid = owner.child.id() as libc::pid_t;
            if pid > 1 && unsafe { libc::kill(-pid, libc::SIGKILL) } != 0 {
                let _ = owner.child.kill();
            }
            if !owner.reaped() {
                // Le destinataire appartient au processus entier. La file
                // reste bornée par les places réservées avant chaque spawn.
                let _ = self.collector.send(owner);
            }
        }
    }

    /// Ne pas attendre le drainage du multiplexeur après l'échec d'un
    /// producteur. Le diagnostic reste borné par la taille du journal.
    pub(crate) fn abort(&mut self) -> String {
        self.terminate();
        self.diagnostic(true)
    }

    pub(crate) fn finish(&mut self, cancel: &dyn Stop) -> Result<(), String> {
        let start = Instant::now();
        loop {
            check(cancel)?;
            if let Some(status) = self
                .running
                .as_mut()
                .ok_or("Processus média déjà terminé.")?
                .child
                .try_wait()
                .map_err(|e| format!("{} : {e}", self.task))?
            {
                self.running.take();
                let detail = self.diagnostic(!status.success());
                if !status.success() {
                    return Err(format!("{} ({status}) : {detail}", self.task));
                }
                return Ok(());
            }
            if start.elapsed() > TIMEOUT {
                return Err(format!("{} : délai d’arrêt dépassé.", self.task));
            }
            thread::sleep(Duration::from_millis(5));
        }
    }

    pub(super) fn read(&mut self, data: &mut [u8], cancel: &dyn Stop) -> Result<usize, String> {
        let out = self.stdout.as_mut().ok_or("Flux média fermé")?;
        let start = Instant::now();
        loop {
            check(cancel)?;
            match out.read(data) {
                Ok(n) => return Ok(n),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    wait_io(out, libc::POLLIN, cancel, || start.elapsed() >= TIMEOUT)
                        .map_err(|e| format!("{} · {e}", self.task))?
                }
                Err(e) => return Err(format!("Lecture média : {e}")),
            }
        }
    }

    pub(crate) fn exact(&mut self, mut data: &mut [u8], cancel: &dyn Stop) -> Result<(), String> {
        while !data.is_empty() {
            let n = self.read(data, cancel)?;
            if n == 0 {
                self.finish(cancel)?;
                return Err(format!("{} : fin de flux prématurée.", self.task));
            }
            data = &mut data[n..];
        }
        Ok(())
    }

    pub(crate) fn metadata(mut self, cancel: &dyn Stop) -> Result<serde_json::Value, String> {
        let mut buf = vec![0; 256 * 1024];
        let mut pos = 0;
        loop {
            if pos == buf.len() {
                return Err("Métadonnées trop volumineuses.".into());
            }
            let n = self.read(&mut buf[pos..], cancel)?;
            if n == 0 {
                break;
            }
            pos += n;
        }
        self.finish(cancel)?;
        serde_json::from_slice(&buf[..pos]).map_err(|e| format!("Réponse ffprobe illisible : {e}"))
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        self.terminate();
        self.diagnostic(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stopped_child_is_killed_reaped_and_does_not_block_retry() -> Result<(), String> {
        let mut command = Command::new("sleep");
        command.arg("60");
        let mut proc = Process::reader(&mut command, "Lecteur bloqué")?;
        let pid = proc.id();
        // SAFETY: seul notre enfant non collecté reçoit SIGSTOP. Son groupe
        // distinct sera arrêté par abort même en cas d'échec du test.
        assert_eq!(unsafe { libc::kill(pid as libc::pid_t, libc::SIGSTOP) }, 0);
        assert!(proc.exact(&mut [0; 1], &AtomicBool::new(true)).is_err());
        let start = Instant::now();
        proc.abort();
        assert!(start.elapsed() < Duration::from_secs(1));
        drop(proc);
        let path = format!("/proc/{pid}");
        while std::path::Path::new(&path).exists() {
            assert!(
                start.elapsed() < Duration::from_secs(3),
                "enfant non collecté"
            );
            thread::sleep(Duration::from_millis(5));
        }
        Process::start(&mut Command::new("true"), "Reprise")?.finish(&RUNNING)
    }

    #[test]
    fn journal_stops_even_when_an_inherited_writer_stays_open() {
        let (reader, mut writer) = std::io::pipe().unwrap();
        nonblocking(&reader).unwrap();
        writer.write_all(b"diagnostic").unwrap();
        let stop = AtomicBool::new(false);
        thread::scope(|scope| {
            let worker = scope.spawn(|| drain(reader, &stop));
            stop.store(true, Ordering::Release);
            let start = Instant::now();
            while !worker.is_finished() && start.elapsed() < Duration::from_secs(2) {
                thread::sleep(Duration::from_millis(5));
            }
            let finished = worker.is_finished();
            drop(writer);
            assert_eq!(worker.join().unwrap(), "diagnostic");
            assert!(finished, "le journal attendait la fermeture du tube");
        });
    }

    #[test]
    fn failed_child_reports_stderr_and_releases_the_slot() -> Result<(), String> {
        let mut command = Command::new("cat");
        command.arg("--gm-no-option");
        let mut proc = Process::start(&mut command, "Diagnostic")?;
        assert!(proc.finish(&RUNNING).unwrap_err().contains("gm-no-option"));
        assert!(proc.running.is_none());
        assert!(proc.abort().is_empty());
        Ok(())
    }

    #[test]
    fn encoder_timeout_measures_inactivity_across_both_pipes() {
        let mut job = Pipeline::new(&RUNNING);
        job.epoch -= Duration::from_secs(60);
        let start = job.epoch;
        assert!(job.stalled(start));
        job.progress();
        assert!(!job.stalled(start));

        // Pair bloqué. La durée injectée évite d'attendre 30 s pendant le test.
        let (_reader, mut writer) = std::io::pipe().unwrap();
        nonblocking(&writer).unwrap();
        job.timeout = Duration::ZERO;
        let err = send(&mut writer, &vec![0; 2 * 1024 * 1024], &job).unwrap_err();
        assert!(err.contains("sans progression") && err.contains("octets"));
    }

    #[test]
    fn failure_stops_other_producer_preserves_cause_and_allows_retry() {
        let user = AtomicBool::new(false);
        let job = Pipeline::new(&user);
        let (_reader, mut writer) = std::io::pipe().unwrap();
        nonblocking(&writer).unwrap();
        thread::scope(|scope| {
            let video = scope.spawn(|| {
                job.run("vidéo", || {
                    send(&mut writer, &vec![0; 2 * 1024 * 1024], &job)
                })
            });
            job.run("audio", || Err("trame 48000 · source absente".into()));
            video.join().unwrap();
        });
        assert_eq!(job.error(), Some("audio · trame 48000 · source absente"));
        assert!(job.stopped() && !user.stopped());
        let retry = Pipeline::new(&user);
        assert!(!retry.stopped());
        user.store(true, Ordering::Release);
        assert!(retry.stopped());
    }
}
