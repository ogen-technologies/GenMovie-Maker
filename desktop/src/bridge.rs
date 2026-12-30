//! Les invocations Qt sont synchrones et sur le fil GUI. Le moteur QML
//! détruit le Studio avant QGuiApplication. Aucune référence Qt ne va aux workers.
use crate::audio::measured_samples;
use crate::library::library_frame;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

#[cxx_qt::bridge(namespace = "genmovie")]
pub mod ffi {
    extern "Rust" {
        fn measured_samples() -> u64;
        fn library_frame(request: &str) -> Vec<u8>;
        fn fallback_frame(
            bottom: &mut [u8],
            upper: &[u8],
            overlay: &[u8],
            width: u32,
            weight: f64,
        ) -> bool;
    }
    // SAFETY: types Qt des en-têtes cxx-qt-lib. Le moteur reste épinglé
    // et les octets sont copiés par publish avant le retour côté Rust.
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        #[namespace = ""]
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qqmlapplicationengine.h");
        #[namespace = ""]
        type QQmlApplicationEngine = cxx_qt_lib::QQmlApplicationEngine;
        include!("genmovie-maker/src/host.h");
        fn install(engine: Pin<&mut QQmlApplicationEngine>);
        fn loaded(engine: &QQmlApplicationEngine) -> bool;
        fn publish(id: u64, width: u32, height: u32, bgra: &[u8]);
        #[rust_name = "publish_program"]
        fn publishProgram(serial: u64, frame: u64, width: u32, height: u32, bgra: &[u8]) -> bool;
        #[rust_name = "publish_pair"]
        fn publishPair(
            serial: u64,
            frame: u64,
            size: [u32; 2],
            weight: f64,
            bottom: &[u8],
            upper: &[u8],
            overlay: &[u8],
        ) -> bool;
        #[rust_name = "remove_thumbnail"]
        fn removeThumbnail(id: u64);
        #[rust_name = "clear_images"]
        fn clearImages();
    }
    extern "RustQt" {
        #[qobject]
        type Studio = super::StudioState;
        #[qinvokable]
        fn dispatch(self: Pin<&mut Studio>, action: &QString, payload: &QString) -> QString;
        #[qinvokable]
        fn poll(self: Pin<&mut Studio>) -> QString;
        #[qsignal]
        #[cxx_name = "previewReady"]
        fn preview_ready(self: Pin<&mut Studio>);
    }
    impl cxx_qt::Threading for Studio {}
}

// Les QImage vivent dans le fournisseur pendant cet appel synchrone.
// La destination est une copie privée et les sources sont immuables.
fn fallback_frame(
    bottom: &mut [u8],
    upper: &[u8],
    overlay: &[u8],
    width: u32,
    weight: f64,
) -> bool {
    catch_unwind(AssertUnwindSafe(|| {
        gm_composite::blend_surfaces(bottom, upper, overlay, width, weight)
    }))
    .unwrap_or(false)
}

#[derive(Default)]
pub struct StudioState {
    pub(crate) session: Option<crate::session::Session>,
}

impl ffi::Studio {
    // Ce jeton de file reste valide même après la destruction de l’objet.
    // Aucune référence au Studio ni à la session ne quitte le fil graphique.
    fn new_session(&self) -> crate::session::Session {
        let gui = self.qt_thread();
        let pending = Arc::new(AtomicBool::new(false));
        let preview = crate::work::Preview::with_wakeup(move || {
            if pending.swap(true, Ordering::AcqRel) {
                return;
            }
            let queued = Arc::clone(&pending);
            if gui
                .queue(move |studio| {
                    queued.store(false, Ordering::Release);
                    studio.preview_ready();
                })
                .is_err()
            {
                // Fermeture ou indisponibilité de la file. Le poll régulier
                // peut toujours prendre la dernière image encore valable.
                pending.store(false, Ordering::Release);
            }
        });
        crate::session::Session::with_preview(preview)
    }
    fn dispatch(self: Pin<&mut Self>, action: &QString, payload: &QString) -> QString {
        self.handle(&action.to_string(), &payload.to_string())
    }
    fn poll(self: Pin<&mut Self>) -> QString {
        self.handle("poll", "{}")
    }
    fn handle(mut self: Pin<&mut Self>, name: &str, input: &str) -> QString {
        let run = catch_unwind(AssertUnwindSafe(|| {
            if name == "libraryCatalog" {
                return crate::library::catalog();
            }
            if let Some(session) = self.as_mut().rust_mut().get_mut().session.as_mut() {
                return session.handle(name, input);
            }
            let session = self.new_session();
            self.rust_mut()
                .get_mut()
                .session
                .insert(session)
                .handle(name, input)
        }));
        QString::from(&run.unwrap_or_else(|_| {
            String::from(r#"{"error":"Incident interne. Rouvrez la dernière sauvegarde."}"#)
        }))
    }
}
