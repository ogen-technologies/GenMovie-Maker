use cxx_qt_build::CxxQtBuilder;
use std::{fs, path::PathBuf, process::Command};

// CXX-Qt inscrit le catalogue et son manifeste parmi les entrées de Cargo.
// Les réécrire à contenu égal invaliderait la construction à chaque passage.
fn write_changed(path: &std::path::Path, bytes: &[u8]) {
    if fs::read(path).ok().as_deref() != Some(bytes) {
        fs::write(path, bytes).expect("Écriture de la ressource Qt générée");
    }
}

fn translations() -> PathBuf {
    println!("cargo:rerun-if-changed=i18n/en.ts");
    println!("cargo:rerun-if-env-changed=LRELEASE");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let tool = std::env::var_os("LRELEASE").unwrap_or_else(|| {
        let local = std::path::Path::new("/usr/lib/qt6/bin/lrelease");
        if local.is_file() {
            local.as_os_str().to_owned()
        } else {
            "lrelease".into()
        }
    });
    let generated = out.join("en.new.qm");
    let result = Command::new(tool)
        .args(["-silent", "-nounfinished", "i18n/en.ts", "-qm"])
        .arg(&generated)
        .status()
        .expect("Qt Linguist requis. Définir LRELEASE ou installer les outils de traduction Qt 6.");
    assert!(result.success(), "Le catalogue anglais ne compile pas");
    let catalog = fs::read(&generated).expect("Lecture du catalogue Qt");
    fs::remove_file(generated).expect("Retrait du catalogue temporaire");
    write_changed(&out.join("en.qm"), &catalog);
    let qrc = out.join("translations.qrc");
    write_changed(
        &qrc,
        br#"<RCC><qresource prefix="/i18n"><file>en.qm</file></qresource></RCC>"#,
    );
    qrc
}

fn main() {
    println!("cargo:rerun-if-env-changed=CXX_QT_AUTORCC_OPTIONS");
    println!("cargo:rerun-if-changed=qml");
    println!("cargo:rerun-if-changed=src/host.h");
    let mut files = std::fs::read_dir("qml")
        .expect("répertoire QML")
        .map(|entry| entry.expect("composant QML").path())
        .filter(|file| {
            file.extension()
                .is_some_and(|s| s == "qml" || s == "svg" || s == "js")
        })
        .collect::<Vec<_>>();
    // La sonde de lecture doit aussi s'exécuter sur le binaire distribué,
    // sans lier le pilote de gestes Qt Test.
    println!("cargo:rerun-if-changed=validation/Playback.qml");
    files.push("validation/Playback.qml".into());
    if cfg!(feature = "native-validation") {
        println!("cargo:rerun-if-changed=validation/Scenario.qml");
        files.push("validation/Scenario.qml".into());
    }
    println!("cargo:rerun-if-changed=shaders/mix.frag.qsb");
    files.push("shaders/mix.frag.qsb".into());
    files.sort();
    let mut builder = CxxQtBuilder::new()
        .qrc(translations())
        .file("src/bridge.rs")
        .qt_module("Quick")
        .cpp_file("src/host.cpp");
    if cfg!(feature = "native-validation") {
        builder = builder
            .file("validation/input.rs")
            .qt_module("Test")
            .cpp_file("validation/gestures.cpp");
    }
    builder.qrc_resources(files).build();
}
