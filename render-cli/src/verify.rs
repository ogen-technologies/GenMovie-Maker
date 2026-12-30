//! Redécodage indépendant des flux Matroska sans perte, en mémoire bornée.
use super::Language;
use gm_core::Project;
use gm_media::Renderer;
use sha2::{Digest, Sha256};
use std::{
    io::Read,
    ops::Range,
    path::Path,
    process::{Child, Command, Stdio},
};

struct Decoded {
    child: Child,
    language: Language,
}
impl Drop for Decoded {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Decoded {
    fn new(path: &Path, video: bool, language: Language) -> Result<Self, String> {
        let mut ff = Command::new("ffmpeg");
        ff.args([
            "-v",
            "error",
            "-nostdin",
            "-protocol_whitelist",
            "file",
            "-max_alloc",
            "268435456",
            "-threads",
            "2",
            "-f",
            "matroska",
            "-i",
        ])
        .arg(path);
        if video {
            ff.args([
                "-map",
                "0:v:0",
                "-fps_mode",
                "passthrough",
                "-pix_fmt",
                "bgra",
                "-threads",
                "1",
                "-f",
                "rawvideo",
            ]);
        } else {
            ff.args(["-map", "0:a:0", "-c:a", "pcm_s16le", "-f", "s16le"]);
        }
        ff.arg("pipe:1")
            .stdout(Stdio::piped())
            .stdin(Stdio::null())
            .spawn()
            .map(|child| Self { child, language })
            .map_err(|e| language.engine("Could not start FFmpeg", e.to_string()))
    }
    fn finish(mut self) -> Result<(), String> {
        let mut last = [0];
        let n = self
            .child
            .stdout
            .take()
            .ok_or(
                self.language
                    .text("Flux manquant", "Missing decoder output stream"),
            )?
            .read(&mut last)
            .map_err(|e| e.to_string())?;
        if n > 0 {
            return Err(self
                .language
                .text(
                    "Le fichier contient des données au-delà de la plage",
                    "The file contains data beyond the selected range.",
                )
                .into());
        }
        if !self.child.wait().map_err(|e| e.to_string())?.success() {
            return Err(self
                .language
                .text("Échec du redécodage", "FFmpeg could not decode the file.")
                .into());
        }
        Ok(())
    }
    fn check(
        &mut self,
        expected: &[u8],
        buf: &mut Vec<u8>,
        n: u64,
        label: &str,
    ) -> Result<(), String> {
        buf.resize(expected.len(), 0);
        let lang = self.language;
        self.child
            .stdout
            .as_mut()
            .ok_or(lang.text("Flux manquant", "Missing decoder output stream"))?
            .read_exact(buf)
            .map_err(|e| match lang {
                Language::Fr => format!("{label} manquant à {n} · {e}"),
                Language::En => format!("Missing {label} data at frame {n} · {e}"),
            })?;
        check_bytes(lang, label, n, expected, buf)
    }
}
fn check_bytes(
    lang: Language,
    label: &str,
    n: u64,
    expected: &[u8],
    actual: &[u8],
) -> Result<(), String> {
    if let Some(offset) = actual.iter().zip(expected).position(|(a, b)| a != b) {
        return Err(match lang {
            Language::Fr => format!("{label} différent à l’image {n}, octet {offset}"),
            Language::En => format!("{label} mismatch at frame {n}, byte {offset}"),
        });
    }
    Ok(())
}
pub(super) fn compare(
    p: &Project,
    range: Range<u64>,
    file: &Path,
    lang: Language,
) -> Result<String, String> {
    let path = file.canonicalize().map_err(|e| e.to_string())?;
    if !path.is_file() {
        return Err(lang
            .text(
                "Fichier MKV local attendu",
                "Expected a local Matroska (.mkv) file.",
            )
            .into());
    }
    let mut video = Decoded::new(&path, true, lang)?;
    let mut audio = Decoded::new(&path, false, lang)?;
    let mut renderer = Renderer::new();
    let (mut video_hash, mut audio_hash) = (Sha256::new(), Sha256::new());
    let mut samples = 0;
    let (mut v, mut a) = (Vec::new(), Vec::new());
    for n in range.clone() {
        let plan = p
            .plan(n)
            .map_err(|e| lang.engine(&format!("Could not plan frame {n}"), e))?;
        let picture = renderer
            .render(p, &plan)
            .map_err(|e| lang.engine(&format!("Could not render reference frame {n}"), e))?;
        let pcm = renderer
            .audio(p, &plan)
            .map_err(|e| lang.engine(&format!("Could not mix reference audio for frame {n}"), e))?
            .into_iter()
            .flat_map(i16::to_le_bytes)
            .collect::<Vec<_>>();
        video.check(&picture, &mut v, n, "BGRA")?;
        audio.check(&pcm, &mut a, n, "PCM")?;
        samples += pcm.len() / 4;
        video_hash.update(&v);
        audio_hash.update(&a);
    }
    video.finish()?;
    audio.finish()?;
    Ok(format!(
        "{} · {} {} · {samples} {}\nBGRA SHA-256 {:x}\nPCM  SHA-256 {:x}",
        lang.text("Parité exacte", "Exact match"),
        range.end - range.start,
        lang.text("images", "frames"),
        lang.text("trames stéréo", "stereo sample frames"),
        video_hash.finalize(),
        audio_hash.finalize()
    ))
}

#[test]
fn mismatches_keep_the_exact_stream_frame_and_byte_offset() {
    for (lang, expected) in [
        (Language::Fr, "PCM différent à l’image 75, octet 2"),
        (Language::En, "PCM mismatch at frame 75, byte 2"),
    ] {
        assert_eq!(
            check_bytes(lang, "PCM", 75, &[1, 2, 3], &[1, 2, 5]).unwrap_err(),
            expected
        );
    }
}
