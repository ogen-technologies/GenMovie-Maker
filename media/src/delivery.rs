//! Les tubes vidéo et audio sont indépendants. Le proxy utilise seulement
//! le tube vidéo. L'encodeur reçoit un descripteur de sortie déjà réservé.
use crate::probe::{inspect, micros, number, stamp};
use crate::process::{Pipeline, Process, Stop, check, ffmpeg, nonblocking, send};
use crate::{Renderer, pixel_bytes};
use gm_core::{Curve, Format, Project, PropertyKind};
use serde_json::Value;
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{PipeWriter, Seek, Write, pipe};
use std::ops::Range;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

mod space;
pub use space::{SpaceReport, check_output_space};

#[cfg(test)]
mod tests;

/// Caractéristiques vérifiées de la piste publiée. `pcm_frames` compte
/// les trames stéréo remises à l'encodeur, avant son bourrage éventuel.
#[derive(Clone, Debug, serde::Serialize)]
pub struct AudioReport {
    pub codec: &'static str,
    pub hz: u32,
    pub channels: u16,
    pub duration_us: u64,
    pub pcm_frames: u64,
}

/// Reçu d'un export publié. La durée du conteneur et le temps de calcul
/// sont distincts. La RSS échantillonnée additionne le processus hôte et
/// les processus de l'encodeur et des décodeurs du travail. Le total inclut
/// les autres activités de l'hôte et peut recompter des pages partagées.
#[derive(Clone, Debug, serde::Serialize)]
pub struct ExportReport {
    pub frames: u64,
    pub duration_us: u64,
    pub elapsed_us: u64,
    pub render_fps: f64,
    pub bytes: u64,
    pub peak_rss_bytes: Option<u64>,
    pub video_codec: &'static str,
    pub audio: Option<AudioReport>,
}

const RSS_INTERVAL: Duration = Duration::from_millis(100);

fn observed_rss(video: &Renderer, encoder: &Process, audio: &AtomicU64) -> Option<u64> {
    let host = crate::process::resident_bytes(std::process::id())?;
    let memory = host
        .checked_add(encoder.resident_bytes()?)?
        .checked_add(audio.load(Ordering::Relaxed))?;
    video.video_processes().try_fold(memory, |total, process| {
        total.checked_add(process.resident_bytes()?)
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Profile {
    Reference,
    Mp4,
    WebM,
    Proxy(u64),
}

// Matroska expose souvent la durée par piste sous la forme HH:MM:SS.nnnnnnnnn.
// La durée du conteneur seule ne détecte pas un son tronqué sous une image complète.
fn stream_micros(stream: &Value) -> Option<u64> {
    if let Some(duration) = micros(&stream["duration"]) {
        return Some(duration);
    }
    let tag = stream["tags"]["DURATION"].as_str()?;
    let (h, rest) = tag.split_once(':')?;
    let (m, rest) = rest.split_once(':')?;
    let (s, fraction) = rest.split_once('.')?;
    let h = h.parse::<u64>().ok()?;
    let m = m.parse::<u64>().ok()?;
    let s = s.parse::<u64>().ok()?;
    if m >= 60 || s >= 60 || fraction.len() != 9 || !fraction.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    h.checked_mul(3600)?
        .checked_add(m * 60 + s)?
        .checked_mul(1_000_000)?
        .checked_add(fraction.parse::<u64>().ok()? / 1_000)
}

impl Profile {
    fn for_path(path: &Path) -> Result<Self, String> {
        match path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "mkv" => Ok(Self::Reference),
            "mp4" => Ok(Self::Mp4),
            "webm" => Ok(Self::WebM),
            _ => Err("Choisir une destination .mkv, .mp4 ou .webm.".into()),
        }
    }

    fn codecs(self) -> (&'static str, Option<&'static str>) {
        match self {
            Self::Reference => ("ffv1", Some("pcm_s16le")),
            Self::Mp4 => ("h264", Some("aac")),
            Self::WebM => ("vp9", Some("opus")),
            Self::Proxy(_) => ("h264", None),
        }
    }

    fn options(self) -> &'static [&'static str] {
        match self {
            Self::Reference => &[
                "-vf",
                "setparams=color_trc=bt709:colorspace=gbr:color_primaries=bt709:range=pc",
                "-c:v",
                "ffv1",
                "-level",
                "3",
                "-pix_fmt",
                "bgra",
                "-colorspace",
                "rgb",
                "-color_range",
                "pc",
                "-c:a",
                "pcm_s16le",
                "-f",
                "matroska",
            ][..],
            Self::Mp4 => &[
                "-c:v", "libx264", "-preset", "veryfast", "-crf", "18", "-c:a", "aac", "-b:a",
                "192k", "-f", "mp4",
            ],
            Self::Proxy(_) => &[
                "-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-g", "12", "-bf", "0",
                "-f", "mov",
            ],
            Self::WebM => &[
                "-c:v",
                "libvpx-vp9",
                "-deadline",
                "good",
                "-cpu-used",
                "5",
                "-row-mt",
                "1",
                "-crf",
                "30",
                "-b:v",
                "0",
                "-c:a",
                "libopus",
                "-b:a",
                "160k",
                "-f",
                "webm",
            ],
        }
    }

    fn check_encoders(
        self,
        cmd: &mut std::process::Command,
        cancel: &AtomicBool,
    ) -> Result<(), String> {
        // Initialiser réellement les deux encodeurs avec leurs options de
        // livraison, puis jeter les paquets sans ouvrir la destination.
        let options = self.options();
        cmd.args([
            "-f",
            "lavfi",
            "-i",
            "color=size=64x64:rate=25:duration=0.08",
            "-f",
            "lavfi",
            "-i",
            "anullsrc=r=48000:cl=stereo:d=0.08",
            "-threads:v",
            "1",
        ])
        .args(&options[..options.len() - 2])
        .args(["-f", "null", "-"])
        .stdout(Stdio::null());
        Process::start(cmd, "Vérification des encodeurs")?.finish(cancel)
    }

    fn encoder(self, f: &Format, file: File) -> Result<(Process, Option<PipeWriter>), String> {
        let mut cmd = ffmpeg();
        let [n, d] = f.fps;
        cmd.args([
            "-f",
            "rawvideo",
            "-pixel_format",
            "bgra",
            "-video_size",
            &format!("{}x{}", f.width, f.height),
            "-framerate",
            &format!("{n}/{d}"),
            "-probesize",
            "32",
            "-i",
            "pipe:0",
        ]);
        let audio = if self.codecs().1.is_some() {
            let (reader, writer) = pipe().map_err(|e| format!("Canal audio : {e}"))?;
            nonblocking(&writer)?;
            let audio_fd = reader.as_raw_fd();
            if audio_fd <= 2 {
                return Err("Descripteurs standard indisponibles.".into());
            }
            cmd.args([
                "-f",
                "s16le",
                "-ar",
                "48000",
                "-ac",
                "2",
                "-probesize",
                "32",
                "-i",
                &format!("pipe:{audio_fd}"),
                "-map",
                "0:v:0",
                "-map",
                "1:a:0",
            ]);
            // SAFETY: reader reste détenu dans audio pendant spawn. Après
            // fork et avant exec, seul fcntl (async-signal-safe) est appelé
            // sur ce descripteur. Le parent garde CLOEXEC et ferme sa copie.
            unsafe {
                cmd.pre_exec(move || {
                    if libc::fcntl(audio_fd, libc::F_SETFD, 0) < 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
            Some((reader, writer))
        } else {
            cmd.args(["-map", "0:v:0", "-an"]);
            None
        };
        cmd.args([
            "-fps_mode",
            "passthrough",
            "-threads:v",
            "4",
            "-color_trc",
            "bt709",
            "-color_primaries",
            "bt709",
        ]);
        if self != Self::Reference {
            cmd.args([
                "-vf",
                "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p,setparams=color_trc=bt709:colorspace=bt709:color_primaries=bt709:range=tv",
                "-colorspace",
                "bt709",
                "-color_range",
                "tv",
            ]);
        }
        if let Self::Proxy(max_bytes) = self {
            cmd.args([
                "-fs",
                &max_bytes.to_string(),
                "-video_track_timescale",
                &n.to_string(),
            ]);
        }
        cmd.args(self.options());
        cmd.args(["-fd", "1", "fd:"])
            .stdin(Stdio::piped())
            .stdout(file);
        let proc = Process::start(&mut cmd, "Encodage")?;
        nonblocking(proc.stdin.as_ref().ok_or("Canal vidéo indisponible.")?)?;
        Ok((proc, audio.map(|(_, writer)| writer)))
    }

    fn verify(
        self,
        file: &mut File,
        f: &Format,
        count: u64,
        pcm_frames: u64,
        cancel: &AtomicBool,
    ) -> Result<(u64, Option<AudioReport>), String> {
        file.rewind().map_err(|e| e.to_string())?;
        let info = inspect(file.try_clone().map_err(|e| e.to_string())?, true, cancel)?;
        let streams = info["streams"].as_array().ok_or("Aucune piste exportée.")?;
        let v = streams
            .iter()
            .find(|s| s["codec_type"] == "video")
            .ok_or("Piste vidéo exportée absente.")?;
        let audio = streams.iter().find(|s| s["codec_type"] == "audio");
        let (vc, ac) = self.codecs();
        let audio_ok = match (ac, audio) {
            (None, None) => true,
            (Some(codec), Some(a)) => {
                a["codec_name"] == codec
                    && number(&a["nb_read_packets"]).unwrap_or(0) > 0
                    && number(&a["sample_rate"]) == Some(u64::from(f.audio_hz))
                    && a["channels"] == 2
            }
            _ => false,
        };
        if v["codec_name"] != vc
            || streams.len() != 1 + usize::from(ac.is_some())
            || !audio_ok
            || v["width"] != f.width
            || v["height"] != f.height
            || number(&v["nb_read_packets"]) != Some(count)
        {
            return Err("Les pistes ou le nombre d’images diffèrent du rendu demandé.".into());
        }
        let (pixels, matrix, levels) = match self {
            Self::Reference => ("bgra", "gbr", "pc"),
            _ => ("yuv420p", "bt709", "tv"),
        };
        if v["pix_fmt"] != pixels
            || v["color_space"] != matrix
            || v["color_range"] != levels
            || v["color_transfer"] != "bt709"
            || v["color_primaries"] != "bt709"
        {
            return Err("Format des pixels ou colorimétrie Rec.709 incorrects.".into());
        }
        let expected = u128::from(count) * 1_000_000 * u128::from(f.fps[1]) / u128::from(f.fps[0]);
        let actual = micros(&info["format"]["duration"]).ok_or("Durée du rendu inconnue.")?;
        // Matroska arrondit à la milliseconde. AAC et Opus peuvent ajouter
        // une unité de codage à la durée du conteneur.
        let tolerance = match self {
            Self::Reference | Self::Proxy(_) => 1100,
            Self::Mp4 | Self::WebM => 30000,
        };
        if expected.abs_diff(u128::from(actual)) > tolerance {
            return Err("La durée du fichier exporté est incorrecte.".into());
        }
        for stream in streams {
            let duration = stream_micros(stream).ok_or("Durée de piste exportée absente.")?;
            if expected.abs_diff(u128::from(duration)) > tolerance {
                return Err("Une piste exportée est tronquée ou trop longue.".into());
            }
        }
        let report = match (ac, audio) {
            (Some(codec), Some(track)) => Some(AudioReport {
                codec,
                hz: f.audio_hz,
                channels: 2,
                duration_us: stream_micros(track).ok_or("Durée audio inconnue.")?,
                pcm_frames,
            }),
            _ => None,
        };
        Ok((actual, report))
    }
}

struct Pending {
    name: PathBuf,
    file: File,
}

fn ensure_new(path: &Path) -> Result<(), String> {
    match path.symlink_metadata() {
        Ok(_) => Err("La destination existe déjà.".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("Destination inaccessible · {e}")),
    }
}

impl Pending {
    fn new(path: &Path) -> Result<Self, String> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        ensure_new(path)?;
        for _ in 0..64 {
            let seq = NEXT.fetch_add(1, Ordering::Relaxed);
            let name = path.with_file_name(format!(".genmovie-{}-{seq}.part", std::process::id()));
            match OpenOptions::new()
                .create_new(true)
                .read(true)
                .write(true)
                .mode(0o600)
                .open(&name)
            {
                Ok(file) => return Ok(Self { name, file }),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(format!("Réservation de la sortie : {e}")),
            }
        }
        Err("Impossible de réserver une sortie temporaire.".into())
    }

    fn owns(&self) -> bool {
        self.file
            .metadata()
            .ok()
            .zip(self.name.symlink_metadata().ok())
            .is_some_and(|(a, b)| {
                use std::os::unix::fs::MetadataExt;
                a.dev() == b.dev() && a.ino() == b.ino()
            })
    }

    fn publish(&self, path: &Path, cancel: &AtomicBool) -> Result<(), String> {
        self.file
            .sync_all()
            .map_err(|e| format!("Synchronisation de la sortie : {e}"))?;
        if !self.owns() {
            return Err("Le fichier de travail a été déplacé.".into());
        }
        check(cancel)?;
        // Création atomique exclusive sur le même volume, y compris si un
        // autre export vient de prendre le nom entre la sonde et la publication.
        std::fs::hard_link(&self.name, path)
            .map_err(|e| format!("Publication sans écrasement impossible : {e}"))
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        if self.owns() {
            let _ = std::fs::remove_file(&self.name);
        }
    }
}

pub(crate) fn publish_record(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut output = Pending::new(path)?;
    output
        .file
        .write_all(bytes)
        .map_err(|e| format!("Fiche du proxy : {e}"))?;
    output.publish(path, &crate::process::RUNNING)
}

fn feed_audio(
    mut renderer: Renderer,
    project: &Project,
    range: Range<u64>,
    writer: &mut PipeWriter,
    job: &Pipeline<'_>,
    rss: &AtomicU64,
) -> Result<(), String> {
    let mut bytes = Vec::new();
    let mut last = None::<Instant>;
    for frame in range {
        check(job)?;
        let plan = project.plan(frame)?;
        let pcm = renderer
            .audio_job(project, &plan, job)
            .map_err(|e| format!("trame {} · {e}", plan.audio_start))?;
        if plan
            .audio_end
            .checked_sub(plan.audio_start)
            .and_then(|n| n.checked_mul(2))
            != Some(pcm.len() as u64)
        {
            return Err("Longueur du bloc stéréo incorrecte.".into());
        }
        if last.is_none_or(|t| t.elapsed() >= RSS_INTERVAL) {
            let current = renderer.sounds.values().try_fold(0_u64, |total, reader| {
                total.checked_add(reader.stream.process.resident_bytes()?)
            });
            rss.store(current.unwrap_or(u64::MAX), Ordering::Relaxed);
            last = Some(Instant::now());
        }
        bytes.clear();
        bytes.extend(pcm.iter().flat_map(|x| x.to_le_bytes()));
        send(writer, &bytes, job).map_err(|e| format!("trame {} · {e}", plan.audio_start))?;
    }
    rss.store(0, Ordering::Relaxed);
    Ok(())
}

/// Exporte l'intervalle semi-ouvert de la révision reçue. Le rappel indique
/// le nombre d'images envoyées, seul le retour Ok confirme la publication.
pub fn export(
    project: &Project,
    range: Range<u64>,
    path: &Path,
    cancel: &AtomicBool,
    progress: impl FnMut(u64),
) -> Result<(), String> {
    export_with_report(project, range, path, cancel, progress).map(drop)
}

/// Comme `export`, avec un reçu établi après contrôle des pistes par
/// ffprobe, vérification des originaux et publication exclusive.
pub fn export_with_report(
    project: &Project,
    range: Range<u64>,
    path: &Path,
    cancel: &AtomicBool,
    progress: impl FnMut(u64),
) -> Result<ExportReport, String> {
    deliver(
        project,
        range,
        path,
        cancel,
        progress,
        Profile::for_path(path)?,
    )
}

pub(crate) fn proxy_export(
    project: &Project,
    path: &Path,
    cancel: &AtomicBool,
    max_bytes: u64,
) -> Result<(), String> {
    deliver(
        project,
        0..project.format.frames,
        path,
        cancel,
        |_| {},
        Profile::Proxy(max_bytes),
    )
    .map(drop)
}

// L'abscisse temporelle monotone et l'opacité bornée sont validées par
// le domaine. Quatre images distinctes suffisent par segment car une
// cubique non nulle admet au plus trois racines. Conserver les temps locaux
// signés des réserves de fondu et des clés décalées après une coupe.
fn visible(curve: Curve<'_>, origin: u64, range: Range<u64>) -> bool {
    if range.is_empty() {
        return false;
    }
    if curve.keys.is_empty() {
        return curve.rest > 0.;
    }
    // Les bornes validées sont inférieures à 2^53.
    let mut start = range.start as i64 - origin as i64;
    let end = range.end as i64 - origin as i64;
    let mut right = curve.keys.partition_point(|k| k.at <= start);
    while start < end {
        let stop = curve.keys.get(right).map_or(end, |k| end.min(k.at));
        // Réutiliser l'interpolation du domaine avec les seules clés voisines.
        let segment = Curve {
            rest: curve.rest,
            keys: &curve.keys[right.saturating_sub(1)..(right + 1).min(curve.keys.len())],
        };
        if (start..stop.min(start + 4)).any(|at| segment.value_at(at) > 0.) {
            return true;
        }
        start = stop;
        right += 1;
    }
    false
}

// Appelé uniquement après project.validate(), qui borne la profondeur et le
// nombre total de visites dans les définitions partagées.
fn preflight_titles(
    project: &Project,
    range: Range<u64>,
    titles: &[gm_core::Title],
    instances: &[gm_core::Instance],
    cancel: &AtomicBool,
) -> Result<(), String> {
    let mut masks = None;
    for title in titles {
        check(cancel)?;
        let mut span = range.start.max(title.start)..range.end.min(title.end);
        if span.is_empty() || !title.graphic.kind.is_text() {
            continue;
        }
        let Err(err) = gm_composite::check_glyphs(&title.text) else {
            continue;
        };
        // La projection omet le titre hors de la période du cache. Les
        // identifiants sont locaux à chaque définition, même après duplication.
        if let Some(id) = title.graphic.matte {
            let index = masks.get_or_insert_with(|| {
                titles
                    .iter()
                    .filter(|t| t.graphic.kind.is_shape())
                    .map(|t| (t.id, t.start..t.end))
                    .collect::<HashMap<_, _>>()
            });
            let mask = index.get(&id).ok_or("Cache alpha du titre absent.")?;
            span.start = span.start.max(mask.start);
            span.end = span.end.min(mask.end);
        }
        let opacity = title
            .curve(PropertyKind::Opacity)
            .ok_or("Opacité du titre absente.")?;
        if visible(opacity, title.start, span) {
            return Err(format!("Titre {} · {err}", title.id.0));
        }
    }
    for i in instances {
        check(cancel)?;
        let from = i.start.max(range.start);
        let to = i.end.min(range.end);
        if from >= to {
            continue;
        }
        let local = i.local_frame(from).ok_or("Borne de composition invalide")?;
        let def = project
            .composition(i.composition)
            .ok_or("Composition absente")?;
        preflight_titles(
            project,
            local..local + (to - from),
            &def.titles,
            &def.instances,
            cancel,
        )?;
    }
    Ok(())
}

struct Prepared<'a> {
    video: Renderer,
    originals: HashMap<&'a PathBuf, crate::probe::Stamp>,
}

/// Vérification en lecture seule. La tâche d'export doit tout contrôler à
/// nouveau sur sa révision figée avant de créer le fichier temporaire.
pub fn preflight(
    project: &Project,
    path: &Path,
    range: Range<u64>,
    cancel: &AtomicBool,
) -> Result<(), String> {
    preflight_with_space(project, path, range, cancel).map(drop)
}

/// Comme `preflight`, avec la capacité du volume et le poids indicatif
/// de la variante et de la plage de cette révision.
pub fn preflight_with_space(
    project: &Project,
    path: &Path,
    range: Range<u64>,
    cancel: &AtomicBool,
) -> Result<SpaceReport, String> {
    check(cancel)?;
    let profile = Profile::for_path(path)?;
    let space = space::inspect(project, path, range.clone(), profile)?;
    prepare(project, range, profile, cancel)?;
    profile.check_encoders(&mut ffmpeg(), cancel)?;
    Ok(space)
}

fn prepare<'a>(
    project: &'a Project,
    range: Range<u64>,
    profile: Profile,
    cancel: &AtomicBool,
) -> Result<Prepared<'a>, String> {
    check(cancel)?;
    project.validate()?;
    let f = project.format;
    pixel_bytes(&f)?;
    let target = project.output_format();
    pixel_bytes(&target)?;
    if range.is_empty() || range.end > f.frames {
        return Err("Plage d’export invalide.".into());
    }
    if profile != Profile::Reference
        && (!target.width.is_multiple_of(2) || !target.height.is_multiple_of(2))
    {
        return Err("Les exports 4:2:0 nécessitent des dimensions paires.".into());
    }
    preflight_titles(
        project,
        range.clone(),
        &project.titles,
        &project.instances,
        cancel,
    )?;
    let mut video = Renderer {
        sequential: true,
        ..Renderer::default()
    };
    // La projection scalaire peut décrire une autre piste. Inclure les
    // réserves de fondu et les sons arrivant hors des bornes de la vidéo.
    let mut originals = HashMap::new();
    let mut issues = Vec::new();
    let mut failed = std::collections::BTreeSet::new();
    project.visit_sequences(range, |view, range, gain| {
        let samples = view.samples(range.clone())?;
        let solo = view.tracks.iter().any(|t| t.solo);
        for track in view.tracks {
            let audible = gain > 0.
                && profile.codecs().1.is_some()
                && !track.muted
                && (!solo || track.solo)
                && track.gain > 0.;
            let mut incoming = None;
            for clip in view.track_clips(track.id) {
                check(cancel)?;
                let start = incoming.unwrap_or(clip.start);
                let join = clip.transition_range()?;
                // Le poids de droite commence à zéro, sauf pour la transition
                // d'une image qui mélange directement les deux plans à 50 %.
                incoming =
                    (clip.transition > 0).then_some(join.start + u64::from(clip.transition > 1));
                let picture = !track.hidden
                    && visible(
                        clip.curve(PropertyKind::ClipOpacity)
                            .ok_or("Opacité du plan absente.")?,
                        clip.start,
                        start.max(range.start)..join.end.min(range.end),
                    );
                if picture && clip.speed.iter().any(|key| key.rate < 100) {
                    // Même budget d'images que le moniteur pour les ralentis,
                    // le maintien et la marche arrière. Le débit nominal continue
                    // de céder le tampon de décodage sans copie au compositeur.
                    video.replay.insert(view.plan_clip_id(clip));
                }
                let sound = audible && view.needs_audio(clip, samples.clone())?;
                if !picture && !sound {
                    continue;
                }
                let asset = super::by_id(project, clip.asset)?;
                if let Some(input) = &asset.path
                    && !failed.contains(&asset.id)
                {
                    let source = video.source(input, asset, &f, cancel).and_then(|src| {
                        if sound && src.audio.is_none() {
                            return Err("Piste audio manquante.".to_owned());
                        }
                        Ok(src)
                    });
                    let src = match source {
                        Ok(src) => src,
                        Err(error) => {
                            check(cancel)?;
                            failed.insert(asset.id);
                            if issues.len() < 16 {
                                issues.push(format!("« {} » · {error}", asset.name));
                            }
                            continue;
                        }
                    };
                    // Conserver toutes les identités indépendamment de l'éviction
                    // des métadonnées des décodeurs, même au-delà de 256 médias.
                    let initial = originals.entry(input).or_insert(src.stamp);
                    if *initial != src.stamp {
                        return Err("Un original a changé pendant les vérifications.".into());
                    }
                }
            }
        }
        Ok(())
    })?;
    if !issues.is_empty() {
        if failed.len() > issues.len() {
            issues.push(format!(
                "Et {} autre(s) source(s) à vérifier.",
                failed.len() - issues.len()
            ));
        }
        return Err(issues.join("\n"));
    }
    Ok(Prepared { video, originals })
}

fn deliver(
    project: &Project,
    range: Range<u64>,
    path: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64),
    profile: Profile,
) -> Result<ExportReport, String> {
    let started = Instant::now();
    check(cancel)?;
    let space = space::inspect(project, path, range.clone(), profile)?;
    let Prepared {
        mut video,
        originals,
    } = prepare(project, range.clone(), profile, cancel)?;
    let target = project.output_format();
    let frame_bytes = pixel_bytes(&target)?;
    let count = range.end - range.start;
    let pcm_frames =
        project.format.sample_at(range.end)? - project.format.sample_at(range.start)?;
    check(cancel)?;
    let mut output = Pending::new(path)?;
    space.check_file(&output.file)?;
    let (mut encoder, writer) =
        profile.encoder(&target, output.file.try_clone().map_err(|e| e.to_string())?)?;
    let mut input = encoder.stdin.take().ok_or("Canal vidéo absent.")?;
    let pipeline = Pipeline::new(cancel);
    let job = &pipeline;
    let mut peak_rss_bytes = None;
    let audio_memory = AtomicU64::new(0);
    thread::scope(|scope| {
        let audio_rss = &audio_memory;
        let sound = writer
            .map(|mut writer| {
                let audio = Renderer {
                    sources: video.sources.clone(),
                    ..Renderer::default()
                };
                let audio_range = range.clone();
                thread::Builder::new()
                    .name("gm-audio-export".into())
                    .spawn_scoped(scope, move || {
                        job.run("audio", || {
                            feed_audio(audio, project, audio_range, &mut writer, job, audio_rss)
                        });
                    })
                    .map_err(|e| format!("Lancement de l’audio : {e}"))
            })
            .transpose()?;
        job.run("vidéo", || {
            let mut last = None::<Instant>;
            for frame in range.clone() {
                check(job)?;
                let pixels = video
                    .render_job(project, &project.plan(frame)?, job)
                    .map_err(|e| format!("image {frame} · {e}"))?;
                if pixels.len() != frame_bytes {
                    return Err(format!(
                        "Dimensions de sortie incohérentes à l’image {frame}."
                    ));
                }
                send(&mut input, &pixels, job).map_err(|e| format!("image {frame} · {e}"))?;
                if last.is_none_or(|t| t.elapsed() >= RSS_INTERVAL) || frame + 1 == range.end {
                    peak_rss_bytes = peak_rss_bytes.max(observed_rss(&video, &encoder, audio_rss));
                    last = Some(Instant::now());
                }
                progress(frame - range.start + 1);
            }
            Ok(())
        });
        drop(input);
        if let Some(thread) = sound
            && thread.join().is_err()
        {
            job.fail("Interruption du rendu audio.".into());
        }
        if job.stopped() {
            let detail = encoder.abort();
            check(cancel)?;
            let cause = job.error().unwrap_or("Export interrompu.");
            return Err(if detail.is_empty() {
                cause.into()
            } else {
                format!("{cause} · {detail}")
            });
        }
        encoder.finish(cancel)
    })?;
    check(cancel)?;
    let bytes = output.file.metadata().map_err(|e| e.to_string())?.len();
    if let Profile::Proxy(limit) = profile
        && bytes > limit
    {
        return Err("Quota du cache de proxies atteint.".into());
    }
    let (duration_us, audio) =
        profile.verify(&mut output.file, &target, count, pcm_frames, cancel)?;
    for (name, original) in originals {
        check(cancel)?;
        if stamp(name)? != original {
            return Err("Un original a changé pendant le rendu.".into());
        }
    }
    check(cancel)?;
    output.publish(path, cancel)?;
    let elapsed_us = u64::try_from(started.elapsed().as_micros())
        .unwrap_or(u64::MAX)
        .max(1);
    Ok(ExportReport {
        frames: count,
        duration_us,
        elapsed_us,
        render_fps: count as f64 * 1_000_000. / elapsed_us as f64,
        bytes,
        peak_rss_bytes,
        video_codec: profile.codecs().0,
        audio,
    })
}
