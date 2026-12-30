//! Processus distinct pour ne pas hériter, entre fork et exec, des descripteurs
//! de fichiers des autres tests de verrouillage lancés en parallèle.
#![cfg(unix)]
use gm_core::{Action, Controller, Project};
use gm_store::Store;
use std::fs::{self, File};
use std::path::PathBuf;

type Test = Result<(), String>;
const MANIFEST: &str = "project.json";

fn io(e: std::io::Error) -> String {
    e.to_string()
}

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let path =
            std::env::temp_dir().join(format!("gm-store-interruption-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Le processus victime s'arrête entre un reçu de journal durable et la
/// sauvegarde du manifeste. Aucun destructeur Rust ne doit pouvoir l'aider.
#[test]
fn recovery_after_writer_sigkill() -> Test {
    use gm_core::Mode;
    use std::os::unix::process::ExitStatusExt;
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    const CHILD: &str = "GM_STORE_TEST_WRITER_SIGKILL";
    if let Some(temp) = std::env::var_os(CHILD) {
        let temp = PathBuf::from(temp);
        let (mut store, p) = Store::open(&temp.join("projet"))?;
        assert!(!store.read_only());
        let mut c = Controller::new(p)?;
        c.apply(Action::Split(c.project().clips[0].id, 80))?;
        store.append(c.project())?;
        c.apply(Action::SetKey(
            c.project().titles[0].id,
            50,
            612.0,
            Mode::Smooth,
        ))?;
        store.append(c.project())?;
        File::create_new(temp.join("prêt")).map_err(io)?;
        std::thread::sleep(Duration::from_secs(30));
        return Err("Le parent n’a pas interrompu l’écrivain à temps".into());
    }

    // Même si une assertion échoue, ne jamais laisser l'enfant en attente.
    struct Writer(Child);
    impl Drop for Writer {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    let tmp = Temp::new();
    let dir = tmp.0.join("projet");
    let p = Project::demo();
    drop(Store::create(&dir, &p)?);
    let initial = fs::read(dir.join(MANIFEST)).map_err(io)?;
    let mut child = Writer(
        Command::new(std::env::current_exe().map_err(io)?)
            .args([
                "--exact",
                "recovery_after_writer_sigkill",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(CHILD, &tmp.0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .spawn()
            .map_err(io)?,
    );
    let start = Instant::now();
    while !tmp.0.join("prêt").try_exists().map_err(io)? {
        if let Some(status) = child.0.try_wait().map_err(io)? {
            return Err(format!(
                "Écrivain interrompu avant journalisation · {status}"
            ));
        }
        if start.elapsed() > Duration::from_secs(10) {
            return Err("Délai de démarrage de l’écrivain dépassé".into());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let (other, visible) = Store::open(&dir)?;
    assert!(other.read_only());
    assert_eq!(visible.revision, 2);
    drop(other);

    child.0.kill().map_err(io)?;
    assert_eq!(child.0.wait().map_err(io)?.signal(), Some(9));
    assert_eq!(fs::read(dir.join(MANIFEST)).map_err(io)?, initial);

    let (mut store, recovered) = Store::open(&dir)?;
    assert!(!store.read_only() && store.needs_save());
    assert_eq!(recovered, visible);
    assert_eq!(recovered.clips[1].start, 80);
    assert_eq!(recovered.plan(50)?.layers[0].y, 612.0);
    assert_eq!(recovered.plan(100)?.source_sample, 19_200);
    store.save(&recovered)?;
    drop(store);
    let (saved, final_project) = Store::open(&dir)?;
    assert!(!saved.read_only() && !saved.needs_save());
    assert_eq!(saved.warning(), None);
    assert_eq!(final_project, recovered);
    Ok(())
}
