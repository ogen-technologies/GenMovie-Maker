//! Les travailleurs ne détiennent aucune référence Qt ou au contrôleur.
use gm_core::{Asset, AssetId, FramePlan, Project};
use gm_media::Renderer;
use std::collections::VecDeque;
use std::sync::{
    Arc, Condvar, Mutex,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
use std::thread::{self, JoinHandle};
use std::time::Instant;

pub struct Task<T> {
    worker: Option<JoinHandle<Result<T, String>>>,
    cancel: Arc<AtomicBool>,
    count: Arc<AtomicU64>,
}
impl<T: Send + 'static> Task<T> {
    pub fn spawn(
        run: impl FnOnce(&AtomicBool, &AtomicU64) -> Result<T, String> + Send + 'static,
    ) -> Self {
        let cancel = Arc::new(AtomicBool::new(false));
        let count = Arc::new(AtomicU64::new(0));
        let (c, n) = (cancel.clone(), count.clone());
        let worker = thread::spawn(move || run(&c, &n));
        Self {
            worker: Some(worker),
            cancel,
            count,
        }
    }
    pub fn stop(&self) {
        self.cancel.store(true, Ordering::Release);
    }
    pub fn progress(&self) -> u64 {
        self.count.load(Ordering::Acquire)
    }
    pub fn take(slot: &mut Option<Self>) -> Option<Result<T, String>> {
        if !slot.as_ref()?.worker.as_ref()?.is_finished() {
            return None;
        }
        let h = slot.take()?.worker.take()?;
        Some(
            h.join()
                .unwrap_or_else(|_| Err("Travail interrompu par une erreur interne".into())),
        )
    }
}
impl<T> Drop for Task<T> {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// Le proxy est une autorisation de décodage vidéo, jamais une source audio.
/// Seule la lecture peut publier une image légèrement en retard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PreviewIntent {
    Scrub,
    Playback,
    #[default]
    Exact,
}
impl PreviewIntent {
    pub fn allows_proxy(self) -> bool {
        matches!(self, Self::Scrub | Self::Playback)
    }
}

/// Intervalle absolu semi-ouvert de la séquence, ou du média pour la source.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bounds {
    pub first: u64,
    pub end: u64,
    pub reverse: bool,
}
impl Bounds {
    pub fn contains(self, frame: u64) -> bool {
        (self.first..self.end).contains(&frame)
    }
    pub fn future(self, frame: u64, candidate: u64) -> bool {
        if self.reverse {
            candidate < frame
        } else {
            candidate > frame
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stamp {
    pub session: u64,
    pub revision: u64,
    pub epoch: u64,
    pub request: u64,
    pub frame: u64,
    pub intent: PreviewIntent,
    pub bounds: Bounds,
}
impl Stamp {
    fn same_context(self, other: Stamp) -> bool {
        self.session == other.session
            && self.revision == other.revision
            && self.epoch == other.epoch
            && self.intent == other.intent
            && self.bounds == other.bounds
    }
    pub fn accepts(self, returned: Stamp) -> bool {
        self.same_context(returned)
            && self.bounds.contains(self.frame)
            && self.bounds.contains(returned.frame)
            && (self == returned
                || (self.intent == PreviewIntent::Playback
                    && self.request > returned.request
                    && !self.bounds.future(self.frame, returned.frame)
                    && self.frame.abs_diff(returned.frame) <= 3))
    }
}
struct Request {
    allow_pair: bool,
    submitted: Instant,
    original: bool,
    scope: u8,
    stamp: Stamp,
    project: Arc<Project>,
    plan: FramePlan,
    proxies: Vec<Asset>,
}
struct Mailbox {
    next: VecDeque<Request>,
    closed: bool,
    active: Option<(Stamp, Arc<AtomicBool>)>,
}
pub struct OriginalView {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

pub struct Pair {
    pub upper: Vec<u8>,
    pub overlay: Vec<u8>,
    pub weight: f64,
}

/// Bornes cumulées depuis la soumission, sur la même horloge monotone.
/// Le binaire de production ne contient ni ces relevés ni leur sortie.
#[cfg(feature = "native-validation")]
#[derive(Default)]
pub struct PreviewTiming {
    start_us: u128,
    decoded_us: u128,
    ready_us: u128,
}

#[cfg(feature = "native-validation")]
impl PreviewTiming {
    pub fn report(&self, stamp: Stamp, received_us: u128, published_us: u128) {
        use std::io::Write;
        static MEASURE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if !*MEASURE.get_or_init(|| std::env::args_os().any(|a| a == "--measure-scrub")) {
            return;
        }
        let _ = writeln!(
            std::io::stderr().lock(),
            "GM_PREVIEW_US {} {} {} {} {} {} {}",
            stamp.request,
            stamp.frame,
            self.start_us,
            self.decoded_us,
            self.ready_us - self.start_us - self.decoded_us,
            received_us - self.ready_us,
            published_us - received_us,
        );
    }
}

pub struct Output {
    #[cfg(feature = "native-validation")]
    pub timing: PreviewTiming,
    // Autorisation au départ. Même une erreur ou une image finalement
    // composée sur CPU doit rester attachée au mode qui l'a demandée.
    allow_pair: bool,
    pub pair: Option<Pair>,
    pub submitted: Instant,
    pub original: Option<OriginalView>,
    pub chart: Option<Vec<u8>>,
    pub stamp: Stamp,
    pub pixels: Result<Vec<u8>, String>,
    pub used_proxy: bool,
}
pub struct Preview {
    allow_pair: bool,
    queue: Arc<(Mutex<Mailbox>, Condvar)>,
    latest: Arc<Mutex<VecDeque<Output>>>,
    worker: Option<JoinHandle<()>>,
}
impl Preview {
    pub fn new() -> Self {
        Self::with_wakeup(|| {})
    }

    pub fn with_wakeup(wake: impl Fn() + Send + 'static) -> Self {
        let queue = Arc::new((
            Mutex::new(Mailbox {
                next: VecDeque::new(),
                closed: false,
                active: None,
            }),
            Condvar::new(),
        ));
        let latest = Arc::new(Mutex::new(VecDeque::<Output>::new()));
        let (q, l) = (queue.clone(), latest.clone());
        let worker = thread::spawn(move || {
            let mut renderer = Renderer::interactive();
            let mut session = 0;
            loop {
                let (request, cancel) = {
                    let Ok(slot) = q.0.lock() else {
                        return;
                    };
                    let Ok(mut slot) = q.1.wait_while(slot, |s| !s.closed && s.next.is_empty())
                    else {
                        return;
                    };
                    if slot.closed {
                        return;
                    }
                    let Some(request) = slot.next.pop_front() else {
                        continue;
                    };
                    let cancel = Arc::new(AtomicBool::new(false));
                    slot.active = Some((request.stamp, cancel.clone()));
                    (request, cancel)
                };
                if session != request.stamp.session {
                    session = request.stamp.session;
                    renderer = Renderer::interactive();
                }
                let stamp = request.stamp;
                let submitted = request.submitted;
                #[cfg(feature = "native-validation")]
                let start_us = {
                    renderer.take_decode_time();
                    submitted.elapsed().as_micros()
                };
                let scope = request.scope;
                let fmt = request.plan.output_format();
                let mut original = None;
                let mut pair = None;
                let allow_pair = request.allow_pair;
                let (pixels, used_proxy) =
                    match render(&mut renderer, request, &cancel, &mut original, &mut pair) {
                        Ok((pixels, used)) => (Ok(pixels), used),
                        Err(message) => (Err(message), false),
                    };
                let chart = pixels.as_ref().ok().and_then(|bgra| {
                    if scope == 0 || cancel.load(Ordering::Acquire) {
                        return None;
                    }
                    gm_composite::scopes::plot(bgra, fmt.width, fmt.height, scope)
                });
                if let Ok(mut result) = l.lock() {
                    if cancel.load(Ordering::Acquire) {
                        continue;
                    }
                    // L’image courante et jusqu’à deux images futures. Le budget
                    // supplémentaire tombe à zéro pour les grands formats.
                    let capacity = 1 + if stamp.intent == PreviewIntent::Playback {
                        preview_ahead(fmt, allow_pair)
                    } else {
                        0
                    };
                    while result.len() >= capacity {
                        result.pop_front();
                    }
                    result.push_back(Output {
                        #[cfg(feature = "native-validation")]
                        timing: PreviewTiming {
                            start_us,
                            decoded_us: renderer.take_decode_time().as_micros(),
                            ready_us: submitted.elapsed().as_micros(),
                        },
                        allow_pair,
                        pair,
                        submitted,
                        original,
                        chart,
                        stamp,
                        pixels,
                        used_proxy,
                    });
                    // Signaler une disponibilité, sans transférer de pixels
                    // ni de droits sur le résultat. La lecture garde son horloge.
                    drop(result);
                    if stamp.intent != PreviewIntent::Playback {
                        wake();
                    }
                }
            }
        });
        Self {
            allow_pair: false,
            queue,
            latest,
            worker: Some(worker),
        }
    }
    pub fn invalidate(&self) {
        if let Ok(mut slot) = self.queue.0.lock() {
            if let Some((_, cancel)) = &slot.active {
                cancel.store(true, Ordering::Release);
            }
            slot.next.clear();
            if let Ok(mut ready) = self.latest.lock() {
                ready.clear();
            }
        }
    }
    pub fn allows_pair(&self) -> bool {
        self.allow_pair
    }
    pub fn set_pairing(&mut self, enabled: bool) -> bool {
        if self.allow_pair == enabled {
            return false;
        }
        // Annuler sous les verrous de publication, même si le programme
        // visible est encore une composition CPU de la requête précédente.
        self.invalidate();
        self.allow_pair = enabled;
        true
    }
    pub fn schedule(
        &self,
        stamp: Stamp,
        project: Arc<Project>,
        plan: FramePlan,
        proxies: Vec<Asset>,
        scope: u8,
        original: bool,
    ) {
        let submitted = Instant::now();
        let playback = stamp.intent == PreviewIntent::Playback;
        if let Ok(mut slot) = self.queue.0.lock() {
            if let Some((active, cancel)) = &slot.active
                && (!playback || !stamp.same_context(*active))
            {
                cancel.store(true, Ordering::Release);
            }
            // Purger avant de lancer un travail de dimensions différentes.
            // Le producteur vérifie son annulation sous ce même verrou.
            if let Ok(mut ready) = self.latest.lock() {
                ready.retain(|out| playback && stamp.same_context(out.stamp));
            }
            slot.next
                .retain(|r| playback && stamp.same_context(r.stamp));
            let capacity = 1 + if playback {
                preview_ahead(plan.output_format(), self.allow_pair)
            } else {
                0
            };
            while slot.next.len() >= capacity {
                slot.next.pop_front();
            }
            slot.next.push_back(Request {
                allow_pair: self.allow_pair,
                submitted,
                original,
                scope,
                stamp,
                project,
                plan,
                proxies,
            });
            self.queue.1.notify_one();
        }
    }
    pub fn take(&self) -> Option<Output> {
        self.latest.lock().ok()?.pop_back()
    }
    pub fn take_due(&self, wanted: Stamp) -> Option<Output> {
        let mut ready = self.latest.lock().ok()?;
        pop_due(&mut ready, wanted, self.allow_pair)
    }
}

/// 16 Mio au maximum pour les images BGRA d’avance. Une éventuelle figure
/// d’instrument ajoute 384 × 256 × 4 octets par image.
pub fn lookahead(format: gm_core::Format) -> usize {
    let bytes = u64::from(format.width) * u64::from(format.height) * 4;
    (16 * 1024 * 1024u64).checked_div(bytes).unwrap_or(0).min(2) as usize
}

// Le chemin GPU conserve au plus une image d’avance à 1080p (trois
// surfaces de 8 Mio), aucune en UHD. Le programme CPU garde son budget.
pub fn preview_ahead(format: gm_core::Format, allow_pair: bool) -> usize {
    if allow_pair {
        lookahead(format).min(1)
    } else {
        lookahead(format)
    }
}

fn pop_due(ready: &mut VecDeque<Output>, wanted: Stamp, allow_pair: bool) -> Option<Output> {
    let mut due = None;
    while let Some(first) = ready.front() {
        let stamp = first.stamp;
        if first.allow_pair != allow_pair
            || (first.pair.is_some() && (!allow_pair || stamp.intent != PreviewIntent::Playback))
            || !wanted.same_context(stamp)
            || !wanted.bounds.contains(stamp.frame)
        {
            ready.pop_front();
            continue;
        }
        if wanted.intent == PreviewIntent::Playback
            && wanted.bounds.future(wanted.frame, stamp.frame)
        {
            break;
        }
        // Une erreur en retard ne doit ni arrêter la lecture ni évincer
        // une image complète et admissible juste avant elle dans la file.
        if wanted.accepts(stamp) && (first.pixels.is_ok() || stamp.frame == wanted.frame) {
            due = ready.pop_front();
        } else {
            ready.pop_front();
        }
    }
    due
}
// Repère du dialogue de cadrage. La grille de sélection reste celle du
// master. La miniature est échantillonnée uniquement à l’arrêt sur le fil
// de rendu, sans deuxième décodage. Au plus 640 × 640 × 4 octets.
fn overview(f: gm_core::Format, pixels: &[u8]) -> Option<OriginalView> {
    let (w, h) = (f.width as usize, f.height as usize);
    if f.validate().is_err() || pixels.len() != w * h * 4 {
        return None;
    }
    let longest = w.max(h).max(640);
    let extent = |n: usize| ((n * 640 + longest / 2) / longest).max(1);
    let (width, height) = (extent(w), extent(h));
    let mut image = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        let start = ((2 * y + 1) * h / (2 * height)) * w;
        for x in 0..width {
            let at = (start + (2 * x + 1) * w / (2 * width)) * 4;
            image.extend_from_slice(&pixels[at..at + 4]);
        }
    }
    Some(OriginalView {
        width: width as u32,
        height: height as u32,
        pixels: image,
    })
}

fn render(
    renderer: &mut Renderer,
    request: Request,
    cancel: &AtomicBool,
    original: &mut Option<OriginalView>,
    pair: &mut Option<Pair>,
) -> Result<(Vec<u8>, bool), String> {
    // Les arrêts, proxys, scopes et recadrages sont toujours évalués sur
    // CPU. Un graphe non représentable ne perd jamais un calque en silence.
    if request.allow_pair
        && request.stamp.intent == PreviewIntent::Playback
        && request.scope == 0
        && !request.original
        && request.proxies.is_empty()
        && request.plan.video.len() == 2
        && request.plan.output.is_none()
        && let Some(overlay) = if request.plan.layers.is_empty() {
            Some(vec![0; 4])
        } else {
            gm_composite::text_overlay(&request.plan)?
        }
        && let Some([bottom, upper]) =
            renderer.decode_pair(&request.project, &request.plan, cancel)?
    {
        *pair = Some(Pair {
            upper,
            overlay,
            weight: request.plan.video[1].opacity,
        });
        return Ok((bottom, false));
    }
    let Request {
        original: capture,
        stamp,
        project,
        mut plan,
        proxies,
        ..
    } = request;
    let output = if capture { plan.output.take() } else { None };
    let (pixels, used_proxy) = if stamp.intent.allows_proxy() && !proxies.is_empty() {
        renderer.render_with_proxies(&project, &plan, &proxies, cancel)?
    } else {
        (renderer.render_cancelable(&project, &plan, cancel)?, false)
    };
    if !capture || cancel.load(Ordering::Acquire) {
        return Ok((pixels, used_proxy));
    }
    *original = overview(plan.format, &pixels);
    plan.output = output;
    Ok((gm_composite::output(&plan, pixels)?, used_proxy))
}

impl Drop for Preview {
    fn drop(&mut self) {
        if let Ok(mut slot) = self.queue.0.lock() {
            slot.closed = true;
            if let Some((_, cancel)) = &slot.active {
                cancel.store(true, Ordering::Release);
            }
            slot.next.clear();
            self.queue.1.notify_one();
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

pub struct Thumbnail {
    pub id: AssetId,
    pub session: u64,
    pub original: Asset,
    pub pixels: Vec<u8>,
}
pub fn thumbnail(
    asset: Asset,
    session: u64,
    project: Arc<Project>,
    cancel: &AtomicBool,
) -> Result<Thumbnail, String> {
    let mut plan = crate::session::source_plan(&project, asset.id, asset.frames / 3)?;
    plan.format.width = 320;
    plan.format.height = 180;
    let mut renderer = Renderer::new();
    let pixels = renderer.render_cancelable(&project, &plan, cancel)?;
    if cancel.load(Ordering::Acquire) {
        return Err("Analyse interrompue".into());
    }
    Ok(Thumbnail {
        id: asset.id,
        session,
        original: asset,
        pixels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_late_seek_and_reopened_session() {
        let a = Stamp {
            session: 41,
            revision: 7,
            epoch: 1,
            request: 1,
            frame: 25,
            intent: PreviewIntent::Exact,
            bounds: Bounds {
                first: 0,
                end: 125,
                reverse: false,
            },
        };
        let b = Stamp {
            frame: 100,
            epoch: 2,
            request: 2,
            ..a
        };
        let playing = Stamp {
            intent: PreviewIntent::Playback,
            ..b
        };
        assert!(playing.accepts(Stamp {
            request: 1,
            frame: 99,
            ..playing
        }));
        assert!(!playing.accepts(Stamp {
            request: 1,
            frame: 94,
            ..playing
        }));
        assert!(!playing.accepts(Stamp {
            request: 1,
            frame: 106,
            ..playing
        }));
        assert!(b.accepts(b));
        assert!(!b.accepts(a));
        assert!(!b.accepts(Stamp { session: 40, ..b }));
        assert!(!b.accepts(Stamp { revision: 6, ..b }));
        assert!(!b.accepts(Stamp { request: 1, ..b }));
    }

    #[test]
    fn preview_wakes_after_publication_and_leaves_playback_on_its_clock() {
        use std::{sync::mpsc, time::Duration};
        let (sender, receiver) = mpsc::channel();
        let preview = Preview::with_wakeup(move || {
            let _ = sender.send(());
        });
        let mut project = Project::demo();
        project.format.width = 160;
        project.format.height = 90;
        project.titles.clear();
        let project = Arc::new(project);
        for (request, intent) in [
            (1, PreviewIntent::Scrub),
            (2, PreviewIntent::Playback),
            (3, PreviewIntent::Exact),
        ] {
            let stamp = Stamp {
                session: 1,
                request,
                frame: request,
                intent,
                bounds: Bounds {
                    first: 0,
                    end: 200,
                    reverse: false,
                },
                ..Stamp::default()
            };
            preview.schedule(
                stamp,
                project.clone(),
                project.plan(stamp.frame).unwrap(),
                Vec::new(),
                0,
                false,
            );
            if intent != PreviewIntent::Playback {
                receiver.recv_timeout(Duration::from_secs(3)).unwrap();
            } else {
                let start = Instant::now();
                while preview.latest.lock().unwrap().is_empty() {
                    assert!(start.elapsed() < Duration::from_secs(3));
                    thread::sleep(Duration::from_millis(1));
                }
            }
            let frame = preview
                .take_due(stamp)
                .expect("Résultat disponible au réveil");
            assert_eq!(frame.stamp, stamp);
            assert!(frame.pixels.is_ok());
        }
        drop(preview);
        assert_eq!(receiver.try_recv(), Err(mpsc::TryRecvError::Disconnected));
    }

    #[test]
    fn scrub_accepts_only_latest_request_even_when_returning_to_the_same_frame() {
        let target = Stamp {
            session: 8,
            revision: 23,
            epoch: 5,
            request: 105,
            frame: 7,
            intent: PreviewIntent::Scrub,
            bounds: Bounds {
                first: 7,
                end: 9,
                reverse: false,
            },
        };
        assert!(target.accepts(target));
        assert!(!target.accepts(Stamp {
            request: 103,
            ..target
        }));
        assert!(!target.accepts(Stamp { frame: 8, ..target }));
        let exact = Stamp {
            intent: PreviewIntent::Exact,
            ..target
        };
        assert!(!exact.accepts(target));
        assert!(!target.accepts(exact));
        assert!(!exact.intent.allows_proxy());
        assert!(target.intent.allows_proxy());
        let expired = Stamp { frame: 9, ..target };
        assert!(!expired.accepts(expired));
        let audio_clock = Stamp {
            intent: PreviewIntent::Playback,
            ..target
        };
        assert!(audio_clock.intent.allows_proxy());
        assert!(!audio_clock.accepts(Stamp {
            frame: 6,
            request: 104,
            ..audio_clock
        }));
        assert!(!audio_clock.accepts(Stamp {
            frame: 8,
            request: 104,
            ..audio_clock
        }));
        let backwards = Stamp {
            bounds: Bounds {
                reverse: true,
                ..target.bounds
            },
            ..audio_clock
        };
        assert!(backwards.accepts(Stamp {
            frame: 8,
            request: 104,
            ..backwards
        }));
        assert!(!audio_clock.accepts(backwards));
    }
}

#[test]
fn no_future_frame_and_no_crossing_playback_epochs() {
    let output = |frame, epoch| Output {
        #[cfg(feature = "native-validation")]
        timing: PreviewTiming::default(),
        allow_pair: false,
        submitted: Instant::now(),
        original: None,
        pair: None,
        chart: None,
        pixels: Ok(vec![]),
        used_proxy: false,
        stamp: Stamp {
            session: 1,
            revision: 0,
            epoch,
            request: 10,
            frame,
            intent: PreviewIntent::Playback,
            bounds: Bounds {
                first: 0,
                end: 125,
                reverse: epoch == 2,
            },
        },
    };
    let mut queue = VecDeque::from([output(95, 0), output(88, 1), output(89, 1), output(90, 1)]);
    assert!(pop_due(&mut queue, output(87, 1).stamp, false).is_none());
    assert_eq!(
        pop_due(&mut queue, output(89, 1).stamp, false)
            .unwrap()
            .stamp
            .frame,
        89
    );
    assert_eq!(queue.len(), 1);
    queue.push_back(output(84, 2));
    queue.push_back(output(83, 2));
    assert_eq!(
        pop_due(&mut queue, output(84, 2).stamp, false)
            .unwrap()
            .stamp
            .frame,
        84
    );
    assert!(pop_due(&mut queue, output(84, 2).stamp, false).is_none());
    assert_eq!(
        pop_due(&mut queue, output(83, 2).stamp, false)
            .unwrap()
            .stamp
            .frame,
        83
    );
    assert_eq!(lookahead(gm_core::Format::default()), 2);
    assert_eq!(
        lookahead(gm_core::Format {
            width: 3840,
            height: 2160,
            ..Default::default()
        }),
        0
    );
}

#[test]
fn disable_pairing_cancels_active_work_and_ignores_late_results_or_errors() {
    let stamp = Stamp {
        request: 12,
        frame: 17,
        intent: PreviewIntent::Playback,
        bounds: Bounds {
            end: 27,
            reverse: true,
            ..Bounds::default()
        },
        ..Stamp::default()
    };
    let frame = |allow_pair, lag| Output {
        #[cfg(feature = "native-validation")]
        timing: PreviewTiming::default(),
        allow_pair,
        submitted: Instant::now(),
        stamp: Stamp {
            request: stamp.request - lag,
            frame: stamp.frame + lag,
            ..stamp
        },
        original: None,
        pair: allow_pair.then(|| Pair {
            upper: vec![255; 4],
            overlay: vec![0; 4],
            weight: 0.5,
        }),
        chart: None,
        pixels: Ok(vec![0, 0, 0, 255]),
        used_proxy: false,
    };
    let cancel = Arc::new(AtomicBool::new(false));
    let mut preview = Preview {
        allow_pair: true,
        queue: Arc::new((
            Mutex::new(Mailbox {
                next: VecDeque::new(),
                closed: false,
                active: Some((stamp, cancel.clone())),
            }),
            Condvar::new(),
        )),
        latest: Arc::new(Mutex::new(VecDeque::from([frame(true, 0)]))),
        worker: None,
    };
    assert!(!preview.set_pairing(true));
    assert!(!cancel.load(Ordering::Acquire));
    assert!(preview.set_pairing(false));
    assert!(cancel.load(Ordering::Acquire));
    assert!(preview.latest.lock().unwrap().is_empty());
    // Forcer le retour tardif à génération égale pour isoler la garde
    // sur le mode du contrôle de génération déjà effectué dans la session.
    let error = |gpu, lag| Output {
        pixels: Err("Surface perdue".into()),
        pair: None,
        ..frame(gpu, lag)
    };
    preview.latest.lock().unwrap().extend([
        frame(false, 2),
        error(false, 1),
        frame(true, 0),
        error(true, 0),
    ]);
    let retained = preview.take_due(stamp).unwrap();
    assert_eq!(retained.stamp.frame, 19);
    assert!(retained.pair.is_none() && retained.pixels.is_ok());
    assert!(preview.take_due(stamp).is_none());
    preview.latest.lock().unwrap().push_back(error(false, 0));
    assert!(preview.take_due(stamp).unwrap().pixels.is_err());
}

#[test]
fn replacing_a_large_preview_releases_the_old_output_before_starting_work() {
    let old = Stamp {
        session: 1,
        revision: 0,
        epoch: 1,
        request: 1,
        frame: 0,
        intent: PreviewIntent::Exact,
        bounds: Bounds {
            first: 0,
            end: 125,
            reverse: false,
        },
    };
    let cancel = Arc::new(AtomicBool::new(false));
    let preview = Preview {
        allow_pair: false,
        queue: Arc::new((
            Mutex::new(Mailbox {
                next: VecDeque::new(),
                closed: false,
                active: Some((old, cancel.clone())),
            }),
            Condvar::new(),
        )),
        latest: Arc::new(Mutex::new(VecDeque::from([Output {
            #[cfg(feature = "native-validation")]
            timing: PreviewTiming::default(),
            allow_pair: false,
            submitted: Instant::now(),
            stamp: old,
            pixels: Ok(vec![1]),
            original: None,
            pair: None,
            chart: None,
            used_proxy: false,
        }]))),
        worker: None,
    };
    let project = Arc::new(Project::multitrack());
    let current = Stamp {
        epoch: 2,
        request: 2,
        intent: PreviewIntent::Playback,
        ..old
    };
    preview.schedule(
        current,
        project.clone(),
        project.plan(0).unwrap(),
        Vec::new(),
        0,
        false,
    );
    assert!(cancel.load(Ordering::Acquire));
    assert!(preview.latest.lock().unwrap().is_empty());
    assert_eq!(preview.queue.0.lock().unwrap().next[0].stamp, current);
    // Deux déplacements partagent leur génération. La seconde position doit
    // annuler le calcul déjà actif, même s'il s'agit de la même image.
    let active = Stamp {
        intent: PreviewIntent::Scrub,
        request: 3,
        ..current
    };
    let live = Arc::new(AtomicBool::new(false));
    preview.queue.0.lock().unwrap().active = Some((active, live.clone()));
    let latest = Stamp {
        request: 4,
        ..active
    };
    preview.schedule(
        latest,
        project.clone(),
        project.plan(0).unwrap(),
        Vec::new(),
        0,
        false,
    );
    assert!(live.load(Ordering::Acquire));
    {
        let mailbox = preview.queue.0.lock().unwrap();
        assert_eq!(mailbox.next.len(), 1);
        assert_eq!(mailbox.next[0].stamp, latest);
    }
    preview.invalidate();
    assert!(preview.queue.0.lock().unwrap().next.is_empty());
}

#[test]
fn overview_keeps_the_entire_frame_and_bounds_its_storage() {
    let mut format = gm_core::Format::default();
    let image = vec![37; 1920 * 1080 * 4];
    let h = overview(format, &image).unwrap();
    assert_eq!((h.width, h.height), (640, 360));
    assert_eq!(h.pixels, vec![37; 640 * 360 * 4]);
    std::mem::swap(&mut format.width, &mut format.height);
    let v = overview(format, &image).unwrap();
    assert_eq!((v.width, v.height), (360, 640));
    assert!(overview(format, &image[..40]).is_none());
    format.width = 2;
    format.height = 2;
    let tiny: Vec<u8> = (0..16).collect();
    assert_eq!(overview(format, &tiny).unwrap().pixels, tiny);
}
