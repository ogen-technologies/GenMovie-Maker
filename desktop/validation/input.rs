//! Pont de recette isolé du binaire distribué.
#[cxx::bridge(namespace = "genmovie")]
pub mod ffi {
    // SAFETY: moteur Qt épinglé sur le fil GUI, emprunt limité à cet appel.
    // Le minuteur Qt est lié à son contexte et détruit avant le moteur.
    unsafe extern "C++" {
        include!("genmovie-maker/src/host.h");
        #[namespace = ""]
        type QQmlApplicationEngine = cxx_qt_lib::QQmlApplicationEngine;
        #[rust_name = "test_gestures"]
        fn testGestures(engine: Pin<&mut QQmlApplicationEngine>);
    }
}
