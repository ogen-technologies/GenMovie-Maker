//! Lecture locale et export. Chaque instance appartient à un seul consommateur.
//! Un export ne perturbe ni les décodeurs du moniteur ni sa tête de lecture.
mod cache;
mod delivery;
pub mod index;
mod pcm;
mod pictures;
mod probe;
mod process;
pub mod proxy;
pub mod waveform;

pub use delivery::{
    AudioReport, ExportReport, SpaceReport, check_output_space, export, export_with_report,
    preflight, preflight_with_space,
};
pub use probe::{
    ImportError, check_original, probe, probe_cancelable, probe_for_import, probe_with_size,
};

use gm_core::{
    Asset, AssetId, AudioSpan, ClipId, Format, FramePlan, MAX_TRACK_GAIN, MAX_TRACKS, Project,
    TrackId,
};
use probe::{Source, Stamp, stamp};
use process::{Process, RUNNING, Stop, check, ffmpeg, local_input};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

#[derive(Default)]
pub struct Renderer {
    #[cfg(feature = "preview-timings")]
    decode_time: std::time::Duration,
    anchors: index::Anchors,
    sources: HashMap<PathBuf, (Format, Source)>,
    pictures: HashMap<ClipId, PictureReader>,
    // Une deuxième tête pour les allers-retours entre deux repères.
    // Elle emprunte son espace à la même fenêtre d'images que la première.
    spare: Option<PictureReader>,
    allow_spare: bool,
    sounds: HashMap<TrackId, pcm::AudioReader>,
    capacity: usize,
    sequential: bool,
    interactive: bool,
    // À l'export, seules ces poses relisent des images déjà décodées.
    replay: HashSet<ClipId>,
}

const WINDOW_BYTES: usize = 48 * 1024 * 1024;

#[derive(Default)]
struct PictureReader {
    asset: AssetId,
    stream: Option<Stream>,
    window: VecDeque<(u64, Vec<u8>)>,
}

struct Stream {
    process: Process,
    next: u64,
    stamp: Stamp,
    format: Format,
    seek: Option<Seek>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Seek {
    Original,
    VerifiedProxy,
}

// Une ancre vérifiée a priorité sur le préroulage estimé. Ne jamais arrondir
// vers le futur, même à cadence fractionnaire. Une valeur hors limite
// laisse FFmpeg décoder depuis le début.
fn original_seek_us(frame: u64, fps: [u32; 2], short: bool, anchor: Option<u64>) -> Option<u64> {
    if let Some(point) = anchor {
        return Some(point);
    }
    let time = u128::from(frame) * u128::from(fps[1]);
    let rate = u128::from(std::num::NonZeroU32::new(fps[0])?.get());
    let us = if short {
        // Une seconde pleine avant la cible puis retour au point décodable.
        // Éviter la double troncature à la seconde des recherches proches.
        (time * 1_000_000 / rate).checked_sub(1_000_000)?
    } else {
        let second = time / rate;
        if second < 4 {
            return None;
        }
        (second - 2) * 1_000_000
    };
    u64::try_from(us).ok().filter(|t| *t > 0)
}

impl Stream {
    fn matches(&self, source: &Source, format: Format) -> bool {
        self.stamp == source.stamp && self.format == format
    }

    fn video(
        path: &Path,
        source: &Source,
        format: Format,
        frame: u64,
        seek: Seek,
        anchor_us: Option<u64>,
        short: bool,
    ) -> Result<Self, String> {
        let [n, d] = format.fps;
        let (w, h) = (format.width, format.height);
        let start = if seek == Seek::Original {
            original_seek_us(frame, format.fps, short, anchor_us)
        } else {
            None
        };
        // Réserver les deux fils supplémentaires aux grands sauts du
        // moniteur, sur une seule source de taille connue au plus UHD.
        let parallel = short
            && start.is_some_and(|us| us > 0)
            && !source.anamorphic
            && source.display_size.is_some_and(|[w, h]| {
                let area = u64::from(w) * u64::from(h);
                area > 1920 * 1080 && area <= 3840 * 2160
            })
            && std::thread::available_parallelism().is_ok_and(|n| n.get() >= 8);
        let mut cmd = process::ffmpeg_with_threads(if parallel { "4" } else { "2" });
        cmd.arg("-copyts");
        // Revenir au GOP précédent. Le filtre choisit, en ordre de présentation,
        // le dernier PTS <= t (arrondi supérieur du premier indice où il vaut).
        let grid = match seek {
            Seek::Original => {
                if let Some(us) = start {
                    cmd.args(["-ss", &format!("{us}us"), "-noaccurate_seek"]);
                }
                // Après un saut, fps part du premier PTS réellement décodé.
                // Ancrer la grille sur une seconde entière décale son arrondi
                // d'une image à 30 000/1 001. Garder les PTS absolus de la source.
                let anchor = if start.is_some() { "" } else { ":start_time=0" };
                let rounding = if source.coarse_cfr { "near" } else { "up" };
                format!("fps=fps={n}/{d}{anchor}:round={rounding}:eof_action=pass")
            }
            Seek::VerifiedProxy => {
                // MOV à cadence du projet, GOP court et sans images B. Une image
                // de marge évite d'arrondir le départ après la cible au NTSC.
                let prev = u128::from(frame.saturating_sub(1)) * u128::from(d);
                let micros = prev * 1_000_000 / u128::from(n);
                if micros > 0 {
                    cmd.args(["-ss", &format!("{micros}us"), "-noaccurate_seek"]);
                }
                // Une image du MOV correspond exactement à un pas du projet.
                // La base de temps du fichier est 1/n, avec des PTS multiples de d.
                format!("settb=expr={d}/{n}")
            }
        };
        let input = source.reopen(path)?;
        match seek {
            Seek::Original => local_input(&mut cmd, input),
            Seek::VerifiedProxy => process::proxy_input(&mut cmd, input),
        }
        let mut filter = format!(
            "setpts=PTS-({}),{grid},trim=start_pts={frame},",
            source.video_pts
        );
        let (matrix, range) = source
            .color
            .filter(&mut filter, source.has_alpha, source.hdr);
        let pad = if source.has_alpha { "black@0" } else { "black" };
        // FFmpeg arrondit parfois le SAR avant la rotation et laisse un
        // bord noir d'un pixel. Ajuster au rapport de présentation complet.
        let size = if !source.anamorphic {
            format!("w={w}:h={h}:force_original_aspect_ratio=decrease")
        } else if source.display_size == Some([w, h]) {
            format!("w={w}:h={h}")
        } else {
            format!("w='max(1,min({w},round({h}*dar)))':h='max(1,min({h},round({w}/dar)))'")
        };
        filter.push_str(&format!(
            "scale={size}:flags=bicubic:reset_sar=1:in_color_matrix={matrix}:in_range={range}:out_range=pc,format=bgra,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:{pad}"
        ));
        cmd.args([
            "-map",
            &format!("0:{}", source.video),
            "-vf",
            &filter,
            "-fps_mode",
            "passthrough",
            "-threads:v",
            "1",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "bgra",
            "pipe:1",
        ]);
        let process = Process::reader(&mut cmd, "Décodage vidéo")?;
        Ok(Self {
            process,
            next: frame,
            stamp: source.stamp,
            format,
            seek: Some(seek),
        })
    }

    fn audio(path: &Path, source: &Source, format: Format, sample: u64) -> Result<Self, String> {
        let index = source.audio.ok_or("Piste audio liée introuvable.")?;
        let mut cmd = ffmpeg();
        cmd.arg("-copyts");
        let hz = format.audio_hz;
        let second = sample / u64::from(hz);
        if second >= 4 {
            cmd.args(["-ss", &(second - 2).to_string(), "-noaccurate_seek"]);
        }
        local_input(&mut cmd, source.reopen(path)?);
        // Une seule origine, celle de la vidéo. Préserver un retard audio
        // initial et compléter un éventuel silence en fin de piste.
        let filter = format!(
            "asettb=1/{hz},asetpts=PTS-({}),aresample={hz}:async=1:first_pts={sample},apad",
            source.audio_origin
        );
        cmd.args([
            "-map",
            &format!("0:{index}"),
            "-af",
            &filter,
            "-ac",
            "2",
            "-ar",
            &hz.to_string(),
            "-f",
            "s16le",
            "pipe:1",
        ]);
        let process = Process::reader(&mut cmd, "Décodage audio")?;
        Ok(Self {
            process,
            next: sample,
            stamp: source.stamp,
            format,
            seek: None,
        })
    }
}

fn asset<'p>(project: &'p Project, plan: &FramePlan) -> Result<&'p Asset, String> {
    by_id(project, plan.asset.ok_or("Aucun média pour cette image.")?)
}

fn by_id(project: &Project, id: AssetId) -> Result<&Asset, String> {
    project
        .assets
        .iter()
        .find(|a| a.id == id)
        .ok_or("Source du plan introuvable.".into())
}

fn pixel_bytes(format: &Format) -> Result<usize, String> {
    let (w, h) = (format.width, format.height);
    if w == 0 || h == 0 || w > 8192 || h > 8192 || w * h > 16_777_216 || format.fps.contains(&0) {
        return Err("Définition ou cadence invalide.".into());
    }
    Ok((w * h * 4) as usize)
}

/// Enveloppe mesurée en trames stéréo absolues de la source. Une coupe
/// conserve ces repères même si la taille des blocs varie entre deux images.
struct Envelope {
    start: u64,
    end: u64,
    rise: u64,
    fall: u64,
}

impl Envelope {
    fn new(f: &Format, look: &gm_core::Look) -> Result<Option<Self>, String> {
        if look.audio_in == 0 && look.audio_out == 0 {
            return Ok(None);
        }
        look.validate()?;
        f.validate()?;
        // validate garantit start <= end et chaque durée <= end - start.
        let start = f.sample_at(look.start)?;
        let end = f.sample_at(look.end)?;
        let rise = f.sample_at(look.start + look.audio_in)? - start;
        let fall = end - f.sample_at(look.end - look.audio_out)?;
        Ok(Some(Self {
            start,
            end,
            rise,
            fall,
        }))
    }

    fn amplitude(&self, sample: u64) -> f64 {
        let mut a = 1.0_f64;
        if self.rise > 0 {
            a = a.min(sample.saturating_sub(self.start) as f64 / self.rise as f64);
        }
        if self.fall > 0 {
            a = a.min(self.end.saturating_sub(1).saturating_sub(sample) as f64 / self.fall as f64);
        }
        a
    }
}

impl Renderer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Moniteur interactif. Les rendus de référence, exports et analyses
    /// conservent leur préroulage et leur nombre de fils habituels.
    pub fn interactive() -> Self {
        Self {
            interactive: true,
            ..Self::default()
        }
    }

    /// Temps de récupération des images de toutes les couches depuis le
    /// dernier relevé. Le pilote l'isole du mélange, des effets et du titrage.
    #[cfg(feature = "preview-timings")]
    pub fn take_decode_time(&mut self) -> std::time::Duration {
        std::mem::take(&mut self.decode_time)
    }

    fn source(
        &mut self,
        path: &Path,
        asset: &Asset,
        format: &Format,
        cancel: &dyn Stop,
    ) -> Result<Source, String> {
        let current = stamp(path)?;
        if let Some((cached_format, source)) = self.sources.get(path)
            && cached_format.fps == format.fps
            && cached_format.audio_hz == format.audio_hz
            && source.fingerprint == asset.fingerprint
            && source.hdr == asset.hdr
        {
            if source.stamp == current {
                return Ok(source.clone());
            }
            if asset.fingerprint.is_none() {
                return Err(format!(
                    "« {} » a changé. Retrouver ou réimporter l’original.",
                    asset.name
                ));
            }
        }
        let source = Source::read(path, format, asset.hdr, asset.fingerprint.is_some(), cancel)?;
        if source.fingerprint != asset.fingerprint || source.hdr != asset.hdr {
            return Err(format!(
                "« {} » ne correspond plus au média importé.",
                asset.name
            ));
        }
        if self.sources.len() >= 256 {
            self.sources.clear();
        }
        self.sources
            .insert(path.to_owned(), (*format, source.clone()));
        Ok(source)
    }

    /// Tampon d'arrière-plan, sans titre. Les décors de démonstration et les
    /// vides de montage sont remplis ensuite par le compositeur commun.
    pub fn video(&mut self, project: &Project, plan: &FramePlan) -> Result<Vec<u8>, String> {
        self.video_at(project, plan, &RUNNING).map(Cow::into_owned)
    }

    // Une seule fenêtre en octets est partagée par toutes les poses actives.
    // Les deux côtés du même fondu ont des têtes indépendantes, y compris si
    // le même média est utilisé à deux instants différents.
    fn begin_pictures(&mut self, plan: &FramePlan, stack: bool) -> Result<(), String> {
        let size = pixel_bytes(&plan.format)?;
        if plan.video.len() > MAX_TRACKS * 2 {
            return Err("Trop de couches vidéo.".into());
        }
        let visible = |l: &&gm_core::VideoLayer| l.opacity > 0. && !l.synthetic;
        let count = if stack {
            plan.video.iter().filter(visible).count()
        } else {
            usize::from(!plan.synthetic && plan.asset.is_some())
        };
        self.capacity = if self.sequential && self.replay.is_empty() {
            0
        } else {
            (WINDOW_BYTES / size).min(24) / count.max(1)
        };
        self.allow_spare = !self.sequential && count == 1 && self.capacity >= 2;
        if !self.allow_spare
            || self.spare.as_ref().is_some_and(|reader| {
                reader
                    .stream
                    .as_ref()
                    .is_none_or(|s| s.format != plan.format)
            })
        {
            self.spare = None;
        }
        let active = |clip| {
            if stack {
                plan.video.iter().filter(visible).any(|l| l.clip == clip)
            } else {
                !plan.synthetic && plan.asset.is_some() && plan.clip.unwrap_or_default() == clip
            }
        };
        // Une coupe change l'identifiant du clip, y compris au milieu d'une
        // pile. Réaffecter uniquement une tête libérée, à l'image attendue.
        // decode_picture revérifie ensuite l'empreinte et le type de source.
        let mut resume = |clip, asset, frame| {
            if self.pictures.contains_key(&clip) {
                return;
            }
            let previous = self.pictures.iter().find_map(|(&id, reader)| {
                (reader.asset == asset
                    && reader
                        .stream
                        .as_ref()
                        .is_some_and(|s| s.next == frame && s.format == plan.format)
                    && !active(id))
                .then_some(id)
            });
            if let Some(reader) = previous.and_then(|id| self.pictures.remove(&id)) {
                self.pictures.insert(clip, reader);
            }
        };
        if stack {
            for layer in plan.video.iter().filter(visible) {
                resume(layer.clip, layer.asset, layer.source_frame);
            }
        } else if !plan.synthetic
            && let Some(asset) = plan.asset
        {
            resume(plan.clip.unwrap_or_default(), asset, plan.source_frame);
        }
        let single = self.pictures.len() == 1;
        self.pictures.retain(|&clip, reader| {
            if reader
                .stream
                .as_ref()
                .is_none_or(|s| s.format != plan.format)
            {
                return false;
            }
            if !active(clip) {
                if self.allow_spare && single {
                    self.spare = Some(std::mem::take(reader));
                }
                return false;
            }
            reader.trim(self.capacity);
            true
        });
        Ok(())
    }

    fn video_at(
        &mut self,
        project: &Project,
        plan: &FramePlan,
        cancel: &dyn Stop,
    ) -> Result<Cow<'_, [u8]>, String> {
        check(cancel)?;
        self.begin_pictures(plan, false)?;
        if plan.asset.is_none() || plan.synthetic {
            return Ok(Cow::Owned(vec![0; pixel_bytes(&plan.format)?]));
        }
        self.decode_picture(
            asset(project, plan)?,
            plan.clip.unwrap_or_default(),
            plan.source_frame,
            plan.format,
            cancel,
            Seek::Original,
        )
    }

    fn decode_picture(
        &mut self,
        asset: &Asset,
        clip: ClipId,
        frame: u64,
        format: Format,
        cancel: &dyn Stop,
        seek: Seek,
    ) -> Result<Cow<'_, [u8]>, String> {
        #[cfg(feature = "preview-timings")]
        let started = std::time::Instant::now();
        let size = pixel_bytes(&format)?;
        let path = asset.path.as_deref().ok_or("Fichier vidéo manquant.")?;
        let source = self.source(path, asset, &format, cancel)?;
        if frame >= source.frames {
            return Err("Image demandée hors du média.".into());
        }
        let capacity = if self.sequential && !self.replay.contains(&clip) {
            0
        } else {
            self.capacity
        };
        let reader = self.pictures.entry(clip).or_default();
        let capacity = if self.allow_spare {
            reader.select(&mut self.spare, &source, format, frame, seek, capacity)
        } else {
            capacity
        };
        reader.asset = asset.id;
        let stream = reader
            .stream
            .take()
            .filter(|s| s.matches(&source, format) && s.seek == Some(seek));
        if stream.is_some()
            && let Some(index) = reader.window.iter().position(|(key, _)| *key == frame)
        {
            reader.stream = stream;
            #[cfg(feature = "preview-timings")]
            {
                self.decode_time += started.elapsed();
            }
            return Ok(Cow::Borrowed(&reader.window[index].1));
        }
        let mut stream = match stream {
            Some(s) if s.next <= frame && frame - s.next <= 8 => s,
            old => {
                // Une recherche arrière ouvre une fenêtre décodée dans
                // l'ordre de présentation. Le nombre d'octets reste borné.
                let reverse =
                    capacity > 1 && old.is_some_and(|s| s.next > frame && s.next - frame <= 32);
                reader.window.clear();
                let start = if reverse {
                    frame.saturating_sub(capacity as u64 - 1)
                } else {
                    frame
                };
                let anchor = match seek {
                    Seek::Original => self
                        .anchors
                        .seek_us(path, &source, start, format.fps, cancel),
                    Seek::VerifiedProxy => None,
                };
                check(cancel)?;
                let short = self.interactive
                    && self.allow_spare
                    && source.short_preroll
                    && seek == Seek::Original;
                Stream::video(path, &source, format, start, seek, anchor, short)?
            }
        };
        loop {
            let at = stream.next;
            let mut pixels = if capacity > 0 && reader.window.len() >= capacity {
                reader.window.pop_front().ok_or("Cache vidéo vide.")?.1
            } else {
                vec![0; size]
            };
            stream.process.exact(&mut pixels, cancel)?;
            stream.next += 1;
            if at == frame {
                reader.stream = Some(stream);
                #[cfg(feature = "preview-timings")]
                {
                    self.decode_time += started.elapsed();
                }
                if capacity == 0 {
                    return Ok(Cow::Owned(pixels));
                }
                let index = reader.window.len();
                reader.window.push_back((at, pixels));
                return Ok(Cow::Borrowed(&reader.window[index].1));
            }
            if capacity > 0 {
                reader.window.push_back((at, pixels));
            }
        }
    }

    pub fn render(&mut self, project: &Project, plan: &FramePlan) -> Result<Vec<u8>, String> {
        self.render_cancelable(project, plan, &RUNNING)
    }

    pub fn render_cancelable(
        &mut self,
        project: &Project,
        plan: &FramePlan,
        cancel: &AtomicBool,
    ) -> Result<Vec<u8>, String> {
        self.render_job(project, plan, cancel)
    }

    fn render_job(
        &mut self,
        project: &Project,
        plan: &FramePlan,
        cancel: &dyn Stop,
    ) -> Result<Vec<u8>, String> {
        self.program(project, plan, &[], cancel)
            .map(|(pixels, _)| pixels)
    }

    /// Une panne ou une péremption de proxy ne touche que sa propre couche.
    /// Le booléen indique si au moins une image de travail a servi au rendu.
    pub fn render_with_proxies(
        &mut self,
        project: &Project,
        plan: &FramePlan,
        proxies: &[Asset],
        cancel: &AtomicBool,
    ) -> Result<(Vec<u8>, bool), String> {
        self.program(project, plan, proxies, cancel)
    }

    fn program(
        &mut self,
        project: &Project,
        plan: &FramePlan,
        proxies: &[Asset],
        cancel: &dyn Stop,
    ) -> Result<(Vec<u8>, bool), String> {
        let (source, used) = self.composition(project, plan, proxies, cancel)?;
        Ok((Self::output(plan, source, cancel)?, used))
    }

    fn output(plan: &FramePlan, source: Vec<u8>, cancel: &dyn Stop) -> Result<Vec<u8>, String> {
        check(cancel)?;
        let pixels = gm_composite::output(plan, source)?;
        check(cancel)?;
        Ok(pixels)
    }

    // Les originaux et leurs proxies partagent la grille de la séquence.
    // Composer puis titrer avant tout passage à la grille de diffusion.
    fn composition(
        &mut self,
        project: &Project,
        plan: &FramePlan,
        proxies: &[Asset],
        cancel: &dyn Stop,
    ) -> Result<(Vec<u8>, bool), String> {
        check(cancel)?;
        if !gm_composite::needs_stack(plan) {
            if let Some(proxy) = proxies.iter().find(|p| Some(p.id) == plan.asset)
                && let Ok(image) = self.proxy_frame(asset(project, plan)?, proxy, plan, cancel)
            {
                return Ok((image, true));
            }
            let pixels = self.video_at(project, plan, cancel)?;
            check(cancel)?;
            return Ok((gm_composite::compose(plan, pixels)?, false));
        }
        self.begin_pictures(plan, true)?;
        let mut stack = gm_composite::LayerStack::new(plan)?;
        let mut used = false;
        for layer in &plan.video {
            check(cancel)?;
            if layer.opacity == 0. || layer.synthetic {
                stack.push(None)?;
                continue;
            }
            let original = by_id(project, layer.asset)?;
            if let Some(proxy) = proxies.iter().find(|p| p.id == layer.asset)
                && proxy::fresh(original, proxy, &plan.format)
                && let Ok(pixels) = self.decode_picture(
                    proxy,
                    layer.clip,
                    layer.source_frame,
                    plan.format,
                    cancel,
                    Seek::VerifiedProxy,
                )
            {
                check(cancel)?;
                stack.push(Some(pixels))?;
                used = true;
                continue;
            }
            check(cancel)?;
            let pixels = self
                .decode_picture(
                    original,
                    layer.clip,
                    layer.source_frame,
                    plan.format,
                    cancel,
                    Seek::Original,
                )
                .map_err(|e| format!("Piste {} · {e}", layer.track.0))?;
            check(cancel)?;
            stack.push(Some(pixels))?;
        }
        check(cancel)?;
        Ok((stack.finish()?, used))
    }

    /// Lecture vidéo de travail uniquement. Les originaux et l'audio gardent
    /// leur stratégie de recherche, y compris pour un média à cadence variable.
    pub fn render_proxy(
        &mut self,
        original: &Asset,
        proxy: &Asset,
        plan: &FramePlan,
        cancel: &AtomicBool,
    ) -> Result<Vec<u8>, String> {
        let source = self.proxy_frame(original, proxy, plan, cancel)?;
        Self::output(plan, source, cancel)
    }

    fn proxy_frame(
        &mut self,
        original: &Asset,
        proxy: &Asset,
        plan: &FramePlan,
        cancel: &dyn Stop,
    ) -> Result<Vec<u8>, String> {
        check(cancel)?;
        if gm_composite::needs_stack(plan)
            || plan.asset != Some(original.id)
            || plan.synthetic
            || !proxy::fresh(original, proxy, &plan.format)
        {
            return Err("Proxy absent ou périmé".into());
        }
        self.begin_pictures(plan, false)?;
        let pixels = self.decode_picture(
            proxy,
            plan.clip.unwrap_or_default(),
            plan.source_frame,
            plan.format,
            cancel,
            Seek::VerifiedProxy,
        )?;
        check(cancel)?;
        gm_composite::compose(plan, pixels)
    }

    /// Stéréo entrelacée, deux i16 par trame, avant remise au périphérique.
    pub fn audio(&mut self, project: &Project, plan: &FramePlan) -> Result<Vec<i16>, String> {
        self.audio_cancelable(project, plan, &RUNNING)
    }

    pub fn audio_cancelable(
        &mut self,
        project: &Project,
        plan: &FramePlan,
        cancel: &AtomicBool,
    ) -> Result<Vec<i16>, String> {
        self.audio_job(project, plan, cancel)
    }

    fn audio_job(
        &mut self,
        project: &Project,
        plan: &FramePlan,
        cancel: &dyn Stop,
    ) -> Result<Vec<i16>, String> {
        check(cancel)?;
        let count = plan
            .audio_end
            .checked_sub(plan.audio_start)
            .filter(|&n| n <= 48_000)
            .ok_or("Taille de bloc audio invalide.")?;
        if plan.format.audio_hz != 48000 || plan.audio.len() > MAX_TRACKS * 2 {
            return Err("Format ou nombre de blocs audio invalide.".into());
        }
        // Un lecteur de source peut utiliser la projection scalaire seule.
        // Elle est aussi exacte quand l'unique son nominal remplit le bloc.
        let mut single;
        let voices = match plan.audio.as_slice() {
            [] if plan.asset.is_none() || plan.gain == 0. => &[][..],
            [] => {
                single = AudioSpan {
                    track: TrackId::default(),
                    clip: plan.clip.unwrap_or_default(),
                    asset: plan.asset.ok_or("Média sonore absent.")?,
                    synthetic: plan.synthetic,
                    gain: plan.gain,
                    automation: None,
                    rate: 100,
                    phase: 0,
                    start: plan.audio_start,
                    end: plan.audio_end,
                    source_sample: plan.source_sample,
                    look: plan.look,
                };
                std::slice::from_ref(&single)
            }
            [span]
                if plan.clip == Some(span.clip)
                    && span.automation.is_none()
                    && span.rate == 100
                    && span.phase == 0
                    && plan.asset == Some(span.asset)
                    && span.start == plan.audio_start
                    && span.end == plan.audio_end =>
            {
                single = *span;
                single.look = plan.look;
                single.gain = plan.gain;
                single.source_sample = plan.source_sample;
                single.synthetic = plan.synthetic;
                std::slice::from_ref(&single)
            }
            spans => spans,
        };
        // Une coupe décalée peut partager le bloc d'une piste en deux.
        // Refuser recouvrement, débordement ou trop de lecteurs avant décodage.
        let mut windows = [pcm::Window::default(); 2 * MAX_TRACKS];
        let mut tracks = 0;
        for (i, s) in voices.iter().enumerate() {
            if s.start < plan.audio_start
                || s.start >= s.end
                || s.end > plan.audio_end
                || !(0.0..=16.0 * MAX_TRACK_GAIN).contains(&s.gain)
            {
                return Err("Intervalle ou gain sonore hors limites.".into());
            }
            windows[i] = pcm::Window::for_span(s, count)?;
            if let Some(previous) = voices[..i].iter().rev().find(|prev| prev.track == s.track) {
                if previous.end > s.start {
                    return Err("Recouvrement sonore sur une même piste.".into());
                }
            } else {
                tracks += 1;
                if tracks > MAX_TRACKS {
                    return Err("Trop de pistes sonores.".into());
                }
            }
        }
        self.sounds.retain(|id, _| {
            voices.iter().any(|s| {
                s.track == *id
                    && !s.synthetic
                    && s.rate != 0
                    && (s.gain > 0. || s.automation.is_some())
            })
        });
        let mut mix = vec![0.; count as usize * 2];
        for (span, window) in voices.iter().zip(windows) {
            check(cancel)?;
            if span.rate == 0 {
                continue;
            }
            let envelope = Envelope::new(&plan.format, &span.look)?;
            let asset = by_id(project, span.asset)?;
            if (span.gain == 0. && span.automation.is_none()) || !asset.has_audio {
                continue;
            }
            let start = (span.start - plan.audio_start) as usize * 2;
            let end = (span.end - plan.audio_start) as usize * 2;
            let raw = if span.synthetic {
                None
            } else {
                Some(
                    self.read_pcm(asset, span, plan.format, window, cancel)
                        .map_err(|e| format!("Piste {} · {e}", span.track.0))?,
                )
            };
            for (i, pair) in mix[start..end]
                .as_chunks_mut::<2>()
                .0
                .iter_mut()
                .enumerate()
            {
                let (position, index) = window.position(span, i);
                // L'automation suit le temps de sortie, tandis que le fondu
                // est fixé sur le média source, même après coupe ou retard.
                let automated = span.gain_at(span.start + i as u64);
                if !(0.0..=16.0 * MAX_TRACK_GAIN).contains(&automated) {
                    return Err("Gain animé hors limites.".into());
                }
                let gain = automated
                    * envelope
                        .as_ref()
                        .map_or(1., |ramp| ramp.amplitude(position));
                let samples = if let Some(bytes) = &raw {
                    let [a, b, c, d] = bytes[index];
                    [i16::from_le_bytes([a, b]), i16::from_le_bytes([c, d])]
                } else {
                    pcm::demo_sample(asset.id, position)
                };
                for c in 0..2 {
                    pair[c] += f64::from(samples[c]) * gain;
                }
            }
        }
        // L'arrondi et la saturation n'arrivent qu'après superposition.
        Ok(mix
            .into_iter()
            .map(|sample| sample.round() as i16)
            .collect())
    }
}

#[cfg(test)]
mod tests;
