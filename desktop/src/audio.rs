//! Production des blocs PCM hors du thread de sortie et horloge audible.
//! L'unique propriétaire du handle ALSA est le thread de sortie.
use gm_core::Project;
use std::{
    ffi::{CStr, c_char, c_int, c_long, c_uint, c_ulong, c_void},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

type Pcm = *mut c_void;
#[link(name = "libasound.so.2", kind = "dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    fn snd_pcm_open(pcm: *mut Pcm, name: *const c_char, stream: c_int, mode: c_int) -> c_int;
    fn snd_pcm_set_params(
        pcm: Pcm,
        format: c_int,
        access: c_int,
        channels: c_uint,
        rate: c_uint,
        resample: c_int,
        latency: c_uint,
    ) -> c_int;
    fn snd_pcm_writei(pcm: Pcm, src: *const c_void, frames: c_ulong) -> c_long;
    fn snd_pcm_state(pcm: Pcm) -> c_int;
    fn snd_pcm_start(pcm: Pcm) -> c_int;
    fn snd_pcm_delay(pcm: Pcm, frames: *mut c_long) -> c_int;
    fn snd_pcm_get_params(pcm: Pcm, buffer: *mut c_ulong, period: *mut c_ulong) -> c_int;
    fn snd_pcm_recover(pcm: Pcm, err: c_int, silent: c_int) -> c_int;
    fn snd_pcm_drop(pcm: Pcm) -> c_int;
    fn snd_pcm_close(pcm: Pcm) -> c_int;
}
struct Device(Pcm);
impl Device {
    fn open(name: &CStr) -> Option<Self> {
        let mut handle = std::ptr::null_mut();
        // SAFETY: ALSA écrit dans cette variable locale. Nom C valide pendant l'appel,
        // flux de sortie non bloquant. Seul un succès donne la propriété.
        if unsafe { snd_pcm_open(&mut handle, name.as_ptr(), 0, 1) } < 0 {
            return None;
        }
        let device = Self(handle);
        // SAFETY: handle valide, ce fil seul, S16_LE (2), RW_INTERLEAVED (3),
        // deux canaux. L'échec libère le handle par Drop avant le retour.
        (unsafe { snd_pcm_set_params(handle, 2, 3, 2, 48_000, 1, 80_000) } >= 0).then_some(device)
    }
    fn prepared(&self) -> bool {
        const SND_PCM_STATE_PREPARED: c_int = 2;
        // SAFETY: interrogation synchrone de la poignée valide sur son fil.
        (unsafe { snd_pcm_state(self.0) }) == SND_PCM_STATE_PREPARED
    }
    fn start_if_prepared(&mut self) -> Result<(), ()> {
        // SAFETY: la poignée préparée n'est utilisée que par ce fil. ALSA
        // démarre les données déjà copiées par writei, sans emprunt Rust.
        if self.prepared() && unsafe { snd_pcm_start(self.0) } < 0 {
            return Err(());
        }
        Ok(())
    }
    fn parameters(&self, state: &State) {
        let (mut capacity, mut period) = (0, 0);
        // SAFETY: les deux valeurs appartiennent au fil ALSA et la poignée
        // reste valide pendant la lecture des paramètres négociés.
        if unsafe { snd_pcm_get_params(self.0, &mut capacity, &mut period) } == 0 {
            state.capacity.store(capacity, Ordering::Release);
            state.period.store(period, Ordering::Release);
        }
    }
    fn write(&mut self, buffer: &[i16], state: &State) -> Result<usize, ()> {
        // SAFETY: la tranche entrelacée reste lisible pour exactement les
        // trames passées à writei. Aucune rétention par ALSA après l'appel.
        let n = unsafe {
            snd_pcm_writei(
                self.0,
                buffer.as_ptr().cast(),
                (buffer.len() / 2) as c_ulong,
            )
        };
        if n >= 0 {
            return Ok(n as usize);
        }
        if n == -(libc::EAGAIN as c_long) {
            return Ok(0);
        }
        if n == -(libc::EINTR as c_long) {
            return Ok(0);
        }
        // Une reprise réussie reste une interruption pour la recette.
        state.interruptions.fetch_add(1, Ordering::Relaxed);
        // SAFETY: même périphérique et code d'erreur, encore sur son fil.
        if unsafe { snd_pcm_recover(self.0, n as c_int, 1) } < 0 {
            return Err(());
        }
        Ok(0)
    }
    fn delay(&self) -> Result<u64, ()> {
        let mut frames = 0;
        // SAFETY: sortie scalaire locale valable jusqu'au retour.
        if unsafe { snd_pcm_delay(self.0, &mut frames) } < 0 {
            return Err(());
        }
        u64::try_from(frames).map_err(|_| ())
    }
}
impl Drop for Device {
    fn drop(&mut self) {
        // SAFETY: l'unique propriétaire est détruit sur le fil qui a ouvert
        // le PCM, après le dernier writei et avant de quitter ce fil.
        unsafe {
            snd_pcm_drop(self.0);
            snd_pcm_close(self.0);
        }
    }
}

const FAILED: u64 = u64::MAX;
const QUANTUM: Duration = Duration::from_millis(2);
#[derive(Default)]
struct State {
    stop: AtomicBool,
    audible: AtomicU64,
    ready: AtomicBool,
    sent: AtomicU64,
    interruptions: AtomicU64,
    delay_errors: AtomicU64,
    capacity: AtomicU64,
    period: AtomicU64,
}
pub struct Clock(Arc<State>);

// Sonde explicite, limitée au parcours de mesure 48 kHz. Le fil du graphe
// ne touche ni au périphérique ni à la session GUI. L'audio ne prend jamais
// ce verrou. L'Arc ne retient que des compteurs, pas la poignée PCM.
struct Probe {
    device: Option<Arc<State>>,
    wall: Option<(Instant, u64)>,
}
static PROBE: Mutex<Option<Probe>> = Mutex::new(None);

pub fn start_probe(clock: Option<&Clock>, now: Instant) {
    if let Ok(mut slot) = PROBE.lock() {
        *slot = Some(Probe {
            device: clock.map(|c| Arc::clone(&c.0)),
            wall: clock.is_none().then_some((now, 0)),
        });
    }
}

pub fn fallback_probe(now: Instant, heard: u64) {
    if let Ok(mut slot) = PROBE.lock()
        && let Some(probe) = slot.as_mut()
    {
        probe.wall = Some((now, heard));
    }
}

pub fn measured_samples() -> u64 {
    let Ok(slot) = PROBE.lock() else {
        return FAILED;
    };
    match slot.as_ref() {
        Some(Probe {
            wall: Some((start, heard)),
            ..
        }) => {
            let extra = start.elapsed().as_nanos().saturating_mul(48_000) / 1_000_000_000;
            heard.saturating_add(u64::try_from(extra).unwrap_or(FAILED))
        }
        Some(Probe {
            device: Some(state),
            ..
        }) => state.audible.load(Ordering::Acquire),
        _ => FAILED,
    }
}

pub fn finish_probe() {
    if let Ok(mut slot) = PROBE.lock()
        && let Some(probe) = slot.take()
    {
        let mode = if probe.wall.is_some() {
            "video"
        } else {
            "audio"
        };
        let s = probe.device.unwrap_or_default();
        let read = |value: &AtomicU64| value.load(Ordering::Acquire);
        eprintln!(
            "GM_CLOCK {mode} {} {} {} {} {} {}",
            read(&s.interruptions),
            read(&s.delay_errors),
            read(&s.period),
            read(&s.capacity),
            read(&s.sent),
            read(&s.audible)
        );
    }
}
impl Drop for Clock {
    fn drop(&mut self) {
        self.0.stop.store(true, Ordering::Release);
    }
}
#[derive(Clone, Copy)]
enum Input {
    Program,
    Loop,
    Source(gm_core::AssetId),
}

impl Clock {
    pub fn start(project: Arc<Project>, first: u64, end: u64, looping: bool) -> Self {
        Self::spawn(
            project,
            first,
            end,
            if looping { Input::Loop } else { Input::Program },
        )
    }

    pub fn source(project: Arc<Project>, id: gm_core::AssetId, first: u64, end: u64) -> Self {
        Self::spawn(project, first, end, Input::Source(id))
    }

    fn spawn(project: Arc<Project>, first: u64, end: u64, input: Input) -> Self {
        let shared = Arc::new(State::default());
        let out = Arc::clone(&shared);
        let worker = thread::Builder::new()
            .name("gm-audio-out".into())
            .spawn(move || {
                if play(project, first, end, input, &out).is_err() {
                    out.audible.store(FAILED, Ordering::Release);
                    out.stop.store(true, Ordering::Release);
                }
            });
        if worker.is_err() {
            shared.audible.store(FAILED, Ordering::Release);
        }
        Self(shared)
    }
    pub fn frames(&self) -> Option<u64> {
        let n = self.0.audible.load(Ordering::Acquire);
        (n != FAILED).then_some(n)
    }
    pub fn preparing(&self) -> bool {
        !self.0.ready.load(Ordering::Acquire) && self.frames().is_some()
    }
}

type Pair = [i16; 2];
const RING_CAPACITY: usize = 24_000;
// Les boucles courtes, dont le raccord ±1 s, tiennent dans ce cache PCM.
// Au-delà, le producteur alimente la même file bornée à chaque tour.
const LOOP_LIMIT: u64 = 3 * 48_000;

fn enqueue(tx: &mut rtrb::Producer<Pair>, mut data: &[Pair], stop: &AtomicBool) -> Result<(), ()> {
    while !data.is_empty() {
        if stop.load(Ordering::Acquire) || tx.is_abandoned() {
            return Err(());
        }
        let count = tx.slots().min(data.len()).min(480);
        if count == 0 {
            thread::sleep(QUANTUM);
            continue;
        }
        for &pair in &data[..count] {
            tx.push(pair).map_err(|_| ())?;
        }
        data = &data[count..];
    }
    Ok(())
}

fn sample_count(project: &Project, first: u64, end: u64) -> Result<u64, ()> {
    let f = project.format;
    f.sample_at(end)
        .map_err(|_| ())?
        .checked_sub(f.sample_at(first).map_err(|_| ())?)
        .filter(|n| *n > 0)
        .ok_or(())
}

fn loop_pcm(
    project: &Project,
    first: u64,
    end: u64,
    stop: &AtomicBool,
) -> Result<Option<Vec<Pair>>, ()> {
    if end > project.format.frames {
        return Err(());
    }
    let length = sample_count(project, first, end)?;
    if length > LOOP_LIMIT {
        return Ok(None);
    }
    let length = usize::try_from(length).map_err(|_| ())?;
    let mut pairs = Vec::new();
    pairs.try_reserve_exact(length).map_err(|_| ())?;
    let mut renderer = gm_media::Renderer::new();
    for frame in first..end {
        if stop.load(Ordering::Acquire) {
            return Err(());
        }
        let plan = project.plan(frame).map_err(|_| ())?;
        let block = renderer
            .audio_cancelable(project, &plan, stop)
            .map_err(|_| ())?;
        let (stereo, tail) = block.as_chunks::<2>();
        if !tail.is_empty() || stereo.len() > length - pairs.len() {
            return Err(());
        }
        pairs.extend_from_slice(stereo);
    }
    if pairs.len() != length {
        return Err(());
    }
    Ok(Some(pairs))
}

fn produce(
    project: &Project,
    first: u64,
    end: u64,
    input: Input,
    stop: &AtomicBool,
    mut tx: rtrb::Producer<Pair>,
) -> Result<(), ()> {
    let looping = matches!(input, Input::Loop);
    if looping && let Some(pairs) = loop_pcm(project, first, end, stop)? {
        // Un seul décodage de la plage. La file, le périphérique et le
        // compteur audible traversent tous les tours sans réouverture.
        loop {
            enqueue(&mut tx, &pairs, stop)?;
        }
    }
    let mut renderer = gm_media::Renderer::new();
    loop {
        // Les plans utilisent les bornes PCM absolues. À cadence fractionnaire
        // la longueur d'un tour dépend aussi de la phase de la première image.
        for frame in first..end {
            if stop.load(Ordering::Acquire) || tx.is_abandoned() {
                return Err(());
            }
            let plan = match input {
                Input::Source(id) => crate::session::source_plan(project, id, frame),
                _ => project.plan(frame),
            }
            .map_err(|_| ())?;
            let block = renderer
                .audio_cancelable(project, &plan, stop)
                .map_err(|_| ())?;
            let (stereo, tail) = block.as_chunks::<2>();
            if !tail.is_empty()
                || plan.audio_end.checked_sub(plan.audio_start) != Some(stereo.len() as u64)
            {
                return Err(());
            }
            enqueue(&mut tx, stereo, stop)?;
        }
        if !looping {
            return Ok(());
        }
    }
}

fn play(
    project: Arc<Project>,
    first: u64,
    end: u64,
    input: Input,
    state: &Arc<State>,
) -> Result<(), ()> {
    if state.stop.load(Ordering::Acquire) {
        return Ok(());
    }
    let mut device = Device::open(c"default").ok_or(())?;
    device.parameters(state);
    // Après une reprise ALSA, même la fin d'un long extrait peut rester
    // sous le seuil de démarrage. Contrôler l'état à la dernière écriture.
    let final_sample = if matches!(input, Input::Loop) {
        None
    } else {
        Some(sample_count(&project, first, end)?)
    };
    // Toute allocation de blocs et tout décodage sont limités au producteur.
    let (tx, mut rx) = rtrb::RingBuffer::<Pair>::new(RING_CAPACITY);
    let producer = Arc::clone(state);
    thread::Builder::new()
        .name("gm-audio-data".into())
        .spawn(move || {
            if produce(&project, first, end, input, &producer.stop, tx).is_err()
                && !producer.stop.load(Ordering::Acquire)
            {
                producer.audible.store(FAILED, Ordering::Release);
                producer.stop.store(true, Ordering::Release);
            }
        })
        .map_err(|_| ())?;
    let mut sent = 0u64;
    let mut buffer = [0i16; 960];
    let mut len = 0;
    let mut offset = 0;
    // Attendre deux blocs ou la fin d'un extrait très court. L'attente du
    // premier décodage n'est pas une panne du périphérique en lecture.
    while rx.slots() < 960 && !rx.is_abandoned() {
        if state.stop.load(Ordering::Acquire) {
            return Ok(());
        }
        thread::sleep(QUANTUM);
    }
    state.ready.store(true, Ordering::Release);
    while !state.stop.load(Ordering::Acquire) {
        if offset == len {
            offset = 0;
            len = 0;
            while len < buffer.len() {
                let Ok(pair) = rx.pop() else {
                    break;
                };
                buffer[len..len + 2].copy_from_slice(&pair);
                len += 2;
            }
        }
        let count = if len > 0 {
            device.write(&buffer[offset..len], state)?
        } else {
            0
        };
        offset += count * 2;
        sent += count as u64;
        if count > 0 && final_sample == Some(sent) {
            device.start_if_prepared()?;
        }
        state.sent.store(sent, Ordering::Release);
        let played = sent.saturating_sub(device.delay().inspect_err(|_| {
            state.delay_errors.fetch_add(1, Ordering::Relaxed);
        })?);
        state.audible.fetch_max(played, Ordering::Release);
        if count == 0 {
            if len == 0 && rx.is_abandoned() && rx.slots() == 0 && played >= sent {
                break;
            }
            thread::sleep(QUANTUM);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_frame_starts_below_the_alsa_buffer_threshold() {
        // Sortie ALSA virtuelle. Ce test n'ouvre jamais le périphérique par défaut.
        let mut device = Device::open(c"null").expect("PCM virtuel ALSA null");
        let state = State::default();
        device.parameters(&state);
        let length = sample_count(&Project::demo(), 0, 1).unwrap();
        assert_eq!(length, 1920);
        assert!(length < state.capacity.load(Ordering::Acquire));
        for _ in 0..4 {
            assert_eq!(device.write(&[0; 960], &state), Ok(480));
        }
        device.start_if_prepared().unwrap();
        assert!(!device.prepared());
        device.start_if_prepared().unwrap();
    }

    #[test]
    fn loop_pcm_matches_cut_and_cancellation() {
        let p = Project::demo();
        let stop = AtomicBool::new(false);
        let pairs = loop_pcm(&p, 75, 125, &stop).unwrap().unwrap();
        assert_eq!(pairs.len(), 96_000);
        assert_eq!(pairs[48_000], [-960, -960]);
        assert!(loop_pcm(&p, 0, 200, &stop).unwrap().is_none());
        assert!(loop_pcm(&p, 0, 201, &stop).is_err());
        assert!(loop_pcm(&p, 50, 50, &stop).is_err());
        stop.store(true, Ordering::Release);
        assert!(loop_pcm(&p, 75, 125, &stop).is_err());
        let (mut tx, _rx) = rtrb::RingBuffer::<Pair>::new(2);
        assert!(enqueue(&mut tx, &pairs, &stop).is_err());
    }

    #[test]
    fn long_ntsc_loop_streams_exactly_two_periods_into_a_bounded_ring() {
        let mut project = Project::demo();
        project.format.fps = [30_000, 1_001];
        let stop = AtomicBool::new(false);
        let (first, mid, end) = (8, 56, 104);
        let at = |frame| project.format.sample_at(frame).unwrap();
        let period = at(end) - at(first);
        assert!(period > LOOP_LIMIT);
        assert_ne!(period, at(end - first));
        assert!(loop_pcm(&project, first, end, &stop).unwrap().is_none());
        let mut expected = loop_pcm(&project, first, mid, &stop).unwrap().unwrap();
        expected.extend(loop_pcm(&project, mid, end, &stop).unwrap().unwrap());
        assert_eq!(expected.len() as u64, period);
        thread::scope(|scope| {
            let (tx, mut rx) = rtrb::RingBuffer::<Pair>::new(RING_CAPACITY);
            let worker = scope.spawn(|| produce(&project, first, end, Input::Loop, &stop, tx));
            let deadline = Instant::now() + Duration::from_secs(8);
            for sample in expected.iter().chain(&expected) {
                while rx.slots() == 0 {
                    assert!(!rx.is_abandoned() && Instant::now() < deadline);
                    thread::sleep(QUANTUM);
                }
                assert_eq!(&rx.pop().unwrap(), sample);
            }
            stop.store(true, Ordering::Release);
            assert!(worker.join().unwrap().is_err());
        });
    }
}
