//! La langue appartient à une invocation. Ni l'environnement, ni les
//! projets, ni les réponses JSON ne changent avec la langue d'affichage.
use std::{borrow::Cow, ffi::OsString, path::Path};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Language {
    #[default]
    Fr,
    En,
}

const FR: &str = "GenMovie Maker • moteur sans fenêtre
  genmovie-render index --input VIDEO [--fps 25/1] [--frames 0,25] [--json]
  genmovie-render timecode [SOURCE | --fps 30000/1001] [--mode ndf|df] (--frames 1799,1800 | --codes '00:01:00;02') [--json]
  genmovie-render inspect [SOURCE] [--frames 0,25,50,75,99,100,199] [--json]
  genmovie-render init [SOURCE] --output NOUVEAU_DOSSIER
  genmovie-render frame [SOURCE] --start IMAGE --output IMAGE.ppm
  genmovie-render export [SOURCE] --output VIDEO.mkv|mp4|webm [--start INCLUS --end EXCLU] [--json]
  genmovie-render captions [SOURCE] --output FICHIER.srt
  genmovie-render verify [SOURCE] --input VIDEO.mkv [--start INCLUS --end EXCLU]

SOURCE = --demo (Horizon par défaut), --motion (Mouvement), --multitrack (Superposition), --portrait (Portrait), --case CAS.json ou --project DOSSIER
Ajouter --variant 1080x1920 pour choisir ou créer un cadrage en mémoire, ou --variant source pour le montage original.
Sans cette option, le rendu utilise la variante active du projet.
Les indices commencent à zéro. Les sorties existantes sont protégées.
Timecode utilise par défaut 25/1 et la numérotation continue (ndf). Le mode compensé (df) accepte 30000/1001 et 60000/1001.

Options générales avant ou après la commande
  --language fr|en   Français par défaut. Le format JSON reste identique.
  --help, -h         Afficher cette aide.
  --version          Afficher la version de genmovie-render.";

const EN: &str = "GenMovie Maker • headless renderer
  genmovie-render index --input VIDEO [--fps 25/1] [--frames 0,25] [--json]
  genmovie-render timecode [SOURCE | --fps 30000/1001] [--mode ndf|df] (--frames 1799,1800 | --codes '00:01:00;02') [--json]
  genmovie-render inspect [SOURCE] [--frames 0,25,50,75,99,100,199] [--json]
  genmovie-render init [SOURCE] --output NEW_FOLDER
  genmovie-render frame [SOURCE] --start FRAME --output IMAGE.ppm
  genmovie-render export [SOURCE] --output VIDEO.mkv|mp4|webm [--start INCLUSIVE --end EXCLUSIVE] [--json]
  genmovie-render captions [SOURCE] --output FILE.srt
  genmovie-render verify [SOURCE] --input VIDEO.mkv [--start INCLUSIVE --end EXCLUSIVE]

Choose one SOURCE from --demo (Horizon, the default), --motion (Mouvement), --multitrack (Superposition),
--portrait (Portrait), --case CASE.json or --project FOLDER.
Use --variant 1080x1920 to select or create a framing in memory, or --variant source for the original edit.
Otherwise the renderer uses the project's active variant.
Frame numbers start at zero. Existing output files are protected.
Timecode defaults to 25/1 and non-drop-frame numbering (ndf). Drop-frame mode (df) supports 30000/1001 and 60000/1001.
Use verify to compare lossless Matroska video and stereo PCM against the selected range.

Global options before or after the command
  --language fr|en   French by default. JSON output uses the same format in either language.
  --help, -h         Show this help.
  --version          Show the genmovie-render version.";

/// Garder un nom natif non UTF-8 identifiable, sans le remplacer par U+FFFD.
/// Les entrées/sorties utilisent toujours le Path original.
pub(super) fn path_text(path: &Path) -> Cow<'_, str> {
    match path.to_str() {
        Some(s) if !s.chars().any(char::is_control) => Cow::Borrowed(s),
        _ => Cow::Owned(format!("{path:?}")),
    }
}

impl Language {
    pub fn text(self, fr: &'static str, en: &'static str) -> &'static str {
        match self {
            Self::Fr => fr,
            Self::En => en,
        }
    }

    pub fn help(self) -> &'static str {
        self.text(FR, EN)
    }

    /// Résoudre la langue avant de diagnostiquer la commande. Consommer
    /// explicitement les opérandes, y compris un fichier nommé --language.
    pub fn extract(
        mut raw: impl Iterator<Item = OsString>,
    ) -> Result<(Self, Vec<OsString>), String> {
        let mut language: Option<Self> = None;
        let mut rest = Vec::new();
        while let Some(key) = raw.next() {
            if key == "--language" {
                if let Some(selected) = language {
                    return Err(selected
                        .text("Indiquer une seule langue", "Specify --language only once")
                        .into());
                }
                language = Some(match raw.next().as_deref().and_then(|v| v.to_str()) {
                    Some("fr") => Self::Fr,
                    Some("en") => Self::En,
                    _ => return Err("Choisir --language fr ou --language en. Use --language fr or --language en.".into()),
                });
            } else {
                let operand = !rest.is_empty()
                    && matches!(
                        key.to_str(),
                        Some(
                            "--project"
                                | "--case"
                                | "--input"
                                | "--output"
                                | "--start"
                                | "--end"
                                | "--variant"
                                | "--frames"
                                | "--fps"
                                | "--mode"
                                | "--codes"
                        )
                    );
                rest.push(key);
                if operand && let Some(value) = raw.next() {
                    rest.push(value);
                }
            }
        }
        Ok((language.unwrap_or_default(), rest))
    }

    /// Les bibliothèques exposent encore des erreurs String. Reconnaître
    /// uniquement les diagnostics constants complets. Une cause dynamique,
    /// notamment un nom de plan ou la sortie FFmpeg, est transmise intacte.
    pub fn engine(self, operation: &str, detail: String) -> String {
        if self == Self::Fr {
            return detail;
        }
        let reason = match detail.as_str() {
            "Ce dossier ne contient aucun projet GenMovie Maker" => {
                "This folder contains no GenMovie Maker project."
            }
            "Choisir un nouveau dossier ou un dossier vide" => {
                "Choose a new or empty project folder."
            }
            "Version de projet non prise en charge" => "Unsupported project version.",
            "Dimensions hors limites de rendu" => {
                "Dimensions exceed the supported rendering limits."
            }
            "La largeur et la hauteur d’une variante doivent être paires" => {
                "Variant width and height must be even."
            }
            "Au plus 8 variantes par projet" => "A project can have up to eight variants.",
            "Image hors de la séquence" => "Frame outside the sequence.",
            "Cadence attendue de 1 à 240 i/s et son 48 kHz" => {
                "Expected 1 to 240 fps and 48 kHz audio."
            }
            "Choisir une destination .mkv, .mp4 ou .webm." => {
                "Use a .mkv, .mp4 or .webm output file."
            }
            "La destination existe déjà." => {
                "The output file already exists. Choose a new filename."
            }
            "Les exports 4:2:0 nécessitent des dimensions paires." => {
                "4:2:0 exports require even dimensions."
            }
            "Un original a changé pendant le rendu." => "A source file changed during export.",
            "Un original a changé pendant les vérifications." => {
                "A source file changed during validation."
            }
            "Aucun sous-titre à exporter" => "There are no captions to export.",
            "Choisir un nouveau fichier .srt" => "Choose a new .srt file.",
            _ => &detail,
        };
        format!("{operation} · {reason}")
    }

    pub fn file(self, operation: &str, path: &Path, detail: String) -> String {
        if self == Self::Fr {
            return detail;
        }
        self.engine(&format!("{operation} “{}”", path_text(path)), detail)
    }
}
