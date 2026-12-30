mod audio;
mod bridge;
#[cfg(feature = "native-validation")]
#[path = "../validation/input.rs"]
mod input;
mod journal;
mod library;
mod session;
mod work;

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QString, QUrl};
use std::process::ExitCode;

fn main() -> ExitCode {
    // Interroger la version ne doit pas nécessiter de session graphique.
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--version" || arg == "-V")
    {
        println!("genmovie-maker {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    if std::env::args_os().any(|a| a == "--help" || a == "-h") {
        println!(
            "genmovie-maker [--version] [--demo | --motion | --multitrack | --portrait | --project DOSSIER] [--language fr|en] [--compositor cpu|qrhi] [--screenshot CAPTURE.png]"
        );
        return ExitCode::SUCCESS;
    }
    let mut args = std::env::args_os().skip(1);
    while let Some(key) = args.next() {
        if key == "--compositor"
            && !matches!(
                args.next().as_deref().and_then(|v| v.to_str()),
                Some("cpu" | "qrhi")
            )
        {
            eprintln!("Choisissez le compositeur cpu ou qrhi.");
            return ExitCode::FAILURE;
        }
        if key == "--language"
            && !matches!(
                args.next().as_deref().and_then(|v| v.to_str()),
                Some("fr" | "en")
            )
        {
            eprintln!("Choisissez la langue avec --language fr ou --language en.");
            return ExitCode::FAILURE;
        }
    }
    let exercise = std::env::args_os().any(|a| a == "--exercise");
    let measure = std::env::args_os().any(|a| a == "--measure-playback");
    let gestures = std::env::args_os().any(|a| a == "--test-gestures");
    if (gestures || exercise) && !cfg!(feature = "native-validation") {
        eprintln!("Le scénario nécessite la compilation avec --features native-validation");
        return ExitCode::FAILURE;
    }
    let mut app = QGuiApplication::new();
    app.pin_mut().set_organization_name(&QString::from("OGEN"));
    app.pin_mut()
        .set_application_name(&QString::from("GenMovie Maker"));
    app.pin_mut()
        .set_application_version(&QString::from(env!("CARGO_PKG_VERSION")));
    QGuiApplication::set_desktop_file_name(&QString::from(
        "io.github.ogen_technologies.genmoviemaker",
    ));
    let mut engine = QQmlApplicationEngine::new();
    bridge::ffi::install(engine.pin_mut());
    let url = if measure {
        "qrc:/validation/Playback.qml"
    } else if exercise {
        "qrc:/validation/Scenario.qml"
    } else {
        "qrc:/qml/Main.qml"
    };
    engine.pin_mut().load(&QUrl::from(url));
    if !bridge::ffi::loaded(&engine) {
        return ExitCode::FAILURE;
    }
    #[cfg(feature = "native-validation")]
    if gestures {
        input::ffi::test_gestures(engine.pin_mut());
    }
    let code = app.pin_mut().exec();
    drop(engine);
    bridge::ffi::clear_images();
    ExitCode::from(u8::try_from(code).unwrap_or(1))
}
