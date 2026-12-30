use super::*;
use crate::audio::Clock;
use gm_core::Format;
use std::ops::Range;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
enum PlaybackMode {
    Forward,
    Reverse,
    CutLoop,
    Range { looping: bool },
}

impl PlaybackMode {
    fn looping(self) -> bool {
        matches!(self, Self::CutLoop | Self::Range { looping: true })
    }
}

// Une lecture d'extrait doit pouvoir montrer même une image isolée,
// indépendamment du temps d'ouverture du décodeur.
struct Preroll {
    audible: bool,
}

pub(super) struct Playback {
    mode: PlaybackMode,
    pub(super) start: u64,
    pub(super) end: u64,
    origin: u64,
    time: Timebase,
    turn: u64,
    audio: Option<Clock>,
    preroll: Option<Preroll>,
    preparing: bool,
    measuring: bool,
}

impl Playback {
    pub(super) fn reverse(&self) -> bool {
        self.mode == PlaybackMode::Reverse
    }

    pub(super) fn looping(&self) -> bool {
        self.mode.looping()
    }

    pub(super) fn range_playing(&self) -> bool {
        matches!(self.mode, PlaybackMode::Range { .. })
    }

    fn start_clock(&mut self, project: &Arc<Project>, audible: bool) {
        self.audio =
            audible.then(|| Clock::start(project.clone(), self.start, self.end, self.looping()));
        self.preparing = self.audio.is_some();
        let now = Instant::now();
        self.time = Timebase::new(now);
        if self.measuring {
            crate::audio::start_probe(self.audio.as_ref(), now);
        }
    }
}

// En cas d'échec ou de blocage audio, ancrer le temps monotone sur la
// dernière trame réellement entendue sans ajouter le délai du blocage.
pub(super) struct Timebase {
    anchor: Instant,
    heard: u64,
}

impl Timebase {
    pub(super) fn new(now: Instant) -> Self {
        Self {
            anchor: now,
            heard: 0,
        }
    }
    fn update(&mut self, now: Instant, samples: Option<u64>) -> bool {
        if let Some(n) = samples {
            if n > self.heard {
                self.heard = n;
                self.anchor = now;
                return true;
            }
            let timeout = if n == 0 {
                Duration::from_secs(2)
            } else {
                Duration::from_millis(500)
            };
            if n == self.heard && now.saturating_duration_since(self.anchor) < timeout {
                return true;
            }
        }
        self.anchor = now;
        false
    }
    // None tant que le premier bloc est en préparation. Le booléen signale
    // le passage unique à l'horloge monotone si la sortie devient muette.
    pub(super) fn tick(
        &mut self,
        now: Instant,
        audio: &Option<Clock>,
        preparing: &mut bool,
    ) -> Option<bool> {
        if *preparing {
            if audio.as_ref().is_some_and(Clock::preparing) {
                if now.saturating_duration_since(self.anchor) < Duration::from_secs(30) {
                    return None;
                }
            } else {
                self.anchor = now;
            }
            *preparing = false;
        }
        Some(
            audio
                .as_ref()
                .is_some_and(|clock| !self.update(now, clock.frames())),
        )
    }
    pub(super) fn elapsed(&self, now: Instant, hz: u32, audible: bool) -> u64 {
        if audible {
            self.heard
        } else {
            self.wall(now, hz)
        }
    }
    fn wall(&self, now: Instant, hz: u32) -> u64 {
        let extra =
            now.saturating_duration_since(self.anchor).as_nanos() * u128::from(hz) / 1_000_000_000;
        self.heard
            .saturating_add(u64::try_from(extra).unwrap_or(u64::MAX))
    }
}

/// Renvoie (image, tour). Le modulo porte sur la différence de bornes
/// absolues à 48 kHz, y compris pour un début hors phase à 30000/1001.
pub(super) fn position(
    f: Format,
    first: u64,
    end: u64,
    elapsed: u64,
    looping: bool,
) -> Result<Option<(u64, u64)>, String> {
    let origin = f.sample_at(first)?;
    let period = f
        .sample_at(end)?
        .checked_sub(origin)
        .filter(|n| *n > 0)
        .ok_or("Plage de lecture vide")?;
    let turn = elapsed / period;
    if turn > 0 && !looping {
        return Ok(None);
    }
    let absolute = origin + elapsed % period;
    let [n, d] = f.fps.map(u128::from);
    let frame = ((u128::from(absolute) + 1) * n - 1) / (d * u128::from(f.audio_hz));
    Ok(Some((
        u64::try_from(frame).map_err(|_| "Position de lecture hors limites")?,
        turn,
    )))
}

/// Une courbe peut rendre audible un son dont le gain de repos est nul.
/// La visibilité vidéo ne désactive jamais le son de la paire.
fn has_audio(p: &Project, from: u64, until: u64) -> Result<bool, String> {
    let mut heard = false;
    p.visit_sequences(0..p.format.frames, |view, range, gain| {
        let span = view.samples(range)?;
        let first = from.max(span.start);
        let last = until.min(span.end);
        if gain == 0. || first >= last || heard {
            return Ok(());
        }
        let solo = view.tracks.iter().any(|track| track.solo);
        for track in view.tracks {
            if track.muted || (solo && !track.solo) || track.gain == 0. {
                continue;
            }
            for c in view.track_clips(track.id) {
                if view.needs_audio(c, first..last)? {
                    heard = true;
                    return Ok(());
                }
            }
        }
        Ok(())
    })?;
    Ok(heard)
}

impl Session {
    pub(super) fn stop_for_seek(&mut self) {
        if self.playback.take().is_some()
            && matches!(
                self.status,
                Notice::Playing | Notice::Loop | Notice::Reverse | Notice::NoAudio
            )
        {
            self.status = Notice::Paused;
        }
        self.gesture = None;
    }

    pub(super) fn seek(&mut self, n: u64) -> Result<(), String> {
        self.stop_for_seek();
        self.frame = n.min(self.snapshot.format.frames - 1);
        self.schedule(true)
    }
    pub(super) fn transport(&mut self, cmd: &str) -> Result<(), String> {
        let mode = match cmd {
            "pause" => return self.seek(self.frame),
            "play" => PlaybackMode::Forward,
            "reverse" => PlaybackMode::Reverse,
            "loop" => PlaybackMode::CutLoop,
            _ => return Err("Commande de lecture inconnue".into()),
        };
        if let Some(current) = &self.playback
            && (mode == PlaybackMode::Forward
                || mode == PlaybackMode::CutLoop && current.mode == mode)
        {
            return self.seek(current.origin);
        }
        let f = self.snapshot.format;
        let origin = self.frame;
        let mut start = if mode == PlaybackMode::Reverse && origin == 0 {
            f.frames - 1
        } else if mode != PlaybackMode::Reverse && origin + 1 == f.frames {
            0
        } else {
            origin
        };
        let mut end = f.frames;
        if mode == PlaybackMode::CutLoop {
            let scope = self.scope();
            let cut = scope
                .clips
                .windows(2)
                .filter(|pair| {
                    pair[0].track == self.track
                        && pair[1].track == self.track
                        && pair[0].end == pair[1].start
                })
                .filter_map(|pair| u64::try_from(i128::from(pair[1].start) + scope.offset).ok())
                .filter(|cut| scope.visible.contains(cut) && *cut > scope.visible.start)
                .min_by_key(|frame| frame.abs_diff(origin))
                .ok_or("Choisir une piste avec deux plans contigus")?;
            let second = (u64::from(f.fps[0]) + u64::from(f.fps[1]) / 2) / u64::from(f.fps[1]);
            start = cut.saturating_sub(second).max(scope.visible.start);
            end = (cut + second).min(scope.visible.end);
        }
        self.start_playback(start..end, origin, mode)
    }

    pub(super) fn play_range(&mut self, span: Range<u64>, looping: bool) -> Result<(), String> {
        // Valider même un second appel avant de l'interpréter comme un arrêt.
        if span.is_empty() || span.end > self.snapshot.format.frames {
            self.error_code = "invalid_range";
            return Err("Plage de lecture vide ou hors de la séquence".into());
        }
        let mode = PlaybackMode::Range { looping };
        let origin = match &self.playback {
            Some(p) if p.mode == mode => return self.seek(p.origin),
            // Changer le mode d'écoute de l'extrait conserve le point de retour.
            Some(p) if p.range_playing() => p.origin,
            _ => self.frame,
        };
        self.start_playback(span, origin, mode)
    }

    fn start_playback(
        &mut self,
        Range { start, end }: Range<u64>,
        origin: u64,
        mode: PlaybackMode,
    ) -> Result<(), String> {
        let f = self.snapshot.format;
        let from = f.sample_at(start)?;
        let until = f.sample_at(end)?;
        let audible = mode != PlaybackMode::Reverse && has_audio(&self.snapshot, from, until)?;
        self.cancel_gesture()?;
        if self.source.playing() {
            self.source.close();
        }
        self.frame = start;
        self.playback = None;
        let mut play = Playback {
            mode,
            start,
            end,
            origin,
            time: Timebase::new(Instant::now()),
            turn: 0,
            preroll: None,
            preparing: false,
            measuring: std::env::args_os().any(|arg| arg == "--measure-playback"),
            audio: None,
        };
        if play.range_playing() {
            play.preroll = Some(Preroll { audible });
        } else {
            play.start_clock(&self.snapshot, audible);
        }
        self.playback = Some(play);
        self.status = match mode {
            PlaybackMode::Reverse => Notice::Reverse,
            PlaybackMode::CutLoop => Notice::Loop,
            _ => Notice::Playing,
        };
        self.schedule(true).inspect_err(|_| self.stop_for_seek())
    }

    pub(super) fn range_picture_published(&mut self, stamp: Stamp) {
        if let Some(play) = &mut self.playback
            && stamp.frame == play.start
            && stamp.epoch == self.request.epoch
            && stamp.intent == PreviewIntent::Playback
            && let Some(preroll) = play.preroll.take()
        {
            play.start_clock(&self.snapshot, preroll.audible);
        }
    }

    pub(super) fn advance(&mut self) -> Result<bool, String> {
        self.advance_at(Instant::now())
    }

    fn advance_at(&mut self, now: Instant) -> Result<bool, String> {
        let Some(play) = &mut self.playback else {
            return Ok(false);
        };
        if play.preroll.is_some() {
            if now.saturating_duration_since(play.time.anchor) < Duration::from_secs(30) {
                return Ok(false);
            }
            let origin = play.origin;
            self.seek(origin)?;
            self.error_code = "range_timeout";
            self.error = "Première image de l’extrait indisponible.".into();
            return Ok(true);
        }
        let f = self.snapshot.format;
        let Some(lost_audio) = play.time.tick(now, &play.audio, &mut play.preparing) else {
            return Ok(false);
        };
        if lost_audio {
            if play.measuring {
                crate::audio::fallback_probe(now, play.time.heard);
            }
            play.audio = None;
            self.status = Notice::NoAudio;
        }
        let current = if play.reverse() {
            let [n, d] = f.fps.map(u128::from);
            let frames = now.saturating_duration_since(play.time.anchor).as_nanos() * n
                / (d * 1_000_000_000);
            u64::try_from(frames)
                .ok()
                .and_then(|offset| play.start.checked_sub(offset))
                .map(|frame| (frame, 0))
        } else {
            let elapsed = play.time.elapsed(now, f.audio_hz, play.audio.is_some());
            position(f, play.start, play.end, elapsed, play.looping())?
        };
        let Some((next, turn)) = current else {
            if play.measuring {
                crate::audio::finish_probe();
            }
            let origin = play.origin;
            self.status = Notice::End;
            self.seek(origin)?;
            return Ok(true);
        };
        let wrapped = turn != play.turn;
        play.turn = turn;
        if next == self.frame && (!wrapped || play.range_playing() && play.end == play.start + 1) {
            return Ok(lost_audio);
        }
        self.frame = next;
        self.schedule(wrapped)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn silent_session() -> Result<Session, String> {
        let mut project = Project::demo();
        project.tracks[0].muted = true;
        let mut s = Session::new();
        s.replace(project, true, false)?;
        Ok(s)
    }

    fn first_picture(s: &mut Session) -> Instant {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !s.poll_preview() {
            assert!(Instant::now() < deadline, "Première image non publiée");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(s.error.is_empty(), "{}", s.error);
        let play = s.playback.as_ref().unwrap();
        assert!(play.preroll.is_none());
        assert_eq!(s.program_frame, play.start);
        assert_eq!(s.program_intent, PreviewIntent::Playback);
        play.time.anchor
    }

    #[test]
    fn single_frame_at_end_limits_preview_and_returns_to_origin() -> Result<(), String> {
        let mut s = silent_session()?;
        let origin = s.frame;
        let before = s.view();
        let start = s.snapshot.format.frames - 1;
        s.dispatch(
            "playRange",
            &json!({"start":start,"end":start+1,"looping":false}),
        )?;
        let active = s.view();
        assert_eq!(active["playing"], true);
        assert_eq!(active["rangePlaying"], true);
        assert_eq!(active["looping"], false);
        assert!(active.get("clips").is_none());
        assert_eq!(s.frame, start);
        let stamp = s.request;
        assert_eq!(stamp.intent, PreviewIntent::Playback);
        assert_eq!(stamp.frame, start);
        assert_eq!(stamp.bounds.first, start);
        assert_eq!(stamp.bounds.end, start + 1);
        // Simuler une ouverture bien plus longue que l'image demandée.
        s.playback.as_mut().unwrap().time.anchor -= Duration::from_secs(2);
        assert!(!s.advance()?);
        assert_eq!(s.frame, start);
        let earliest = Instant::now();
        let anchor = first_picture(&mut s);
        assert!(anchor >= earliest);
        assert!(!s.advance_at(anchor + Duration::from_millis(39))?);
        assert!(s.advance_at(anchor + Duration::from_millis(40))?);
        assert_eq!(s.frame, origin);
        assert_eq!(s.request.intent, PreviewIntent::Exact);
        assert!(!s.request.accepts(stamp));
        let stopped = s.view();
        assert_eq!(stopped["rangePlaying"], false);
        assert_eq!(stopped["playing"], false);
        for field in ["dirty", "selectedTitle", "selectedClip", "activeTrack"] {
            assert_eq!(stopped[field], before[field]);
        }
        assert_eq!(s.snapshot.revision, before["revision"]);
        Ok(())
    }

    #[test]
    fn one_frame_loop_keeps_its_picture_without_decoding_each_turn() -> Result<(), String> {
        let mut s = silent_session()?;
        s.play_range(14..15, true)?;
        let anchor = first_picture(&mut s);
        let stamp = s.request;
        assert!(!s.advance_at(anchor + Duration::from_secs(3))?);
        assert_eq!(s.request, stamp);
        assert_eq!(s.frame, 14);
        assert_eq!(s.playback.as_ref().unwrap().turn, 75);
        s.transport("pause")?;
        assert!(s.playback.is_none());
        assert_eq!(s.frame, 14);
        Ok(())
    }

    #[test]
    fn stale_picture_or_timeout_never_starts_range_audio() -> Result<(), String> {
        let mut s = Session::new();
        let origin = s.frame;
        s.play_range(14..15, true)?;
        let stale = s.request;
        s.play_range(14..15, false)?;
        assert_ne!(s.request.epoch, stale.epoch);
        s.range_picture_published(stale);
        let play = s.playback.as_ref().unwrap();
        assert!(play.preroll.as_ref().unwrap().audible);
        assert!(play.audio.is_none());
        let deadline = play.time.anchor + Duration::from_secs(30);
        assert!(s.advance_at(deadline)?);
        assert_eq!(s.error_code, "range_timeout");
        assert_eq!(s.frame, origin);
        assert!(s.playback.is_none());
        assert_eq!(s.request.intent, PreviewIntent::Exact);
        assert!(!s.request.accepts(stale));
        Ok(())
    }

    #[test]
    fn range_pause_loop_and_cut_are_independent() -> Result<(), String> {
        let mut s = silent_session()?;
        let origin = s.frame;
        let once = json!({"start":20,"end":23,"looping":false});
        let repeat = json!({"start":20,"end":23,"looping":true});
        s.dispatch("playRange", &once)?;
        s.dispatch("playRange", &repeat)?;
        let anchor = first_picture(&mut s);
        let stamp = s.request;
        assert_eq!(stamp.bounds.end, 23);
        s.advance_at(anchor + Duration::from_millis(119))?;
        assert_eq!(s.frame, 22);
        s.advance_at(anchor + Duration::from_millis(120))?;
        assert_eq!(s.frame, 20);
        assert_ne!(s.request.epoch, stamp.epoch);
        assert!(!s.request.accepts(stamp));
        s.dispatch("playRange", &repeat)?;
        assert_eq!(s.frame, origin);
        assert!(!s.view()["playing"].as_bool().unwrap());
        s.dispatch("loop", &json!({}))?;
        assert_eq!(s.view()["rangePlaying"], false);
        assert_eq!((s.request.bounds.first, s.request.bounds.end), (75, 125));
        s.dispatch("playRange", &repeat)?;
        assert_eq!(s.view()["looping"], true);
        assert_eq!(s.view()["rangePlaying"], true);
        s.dispatch("loop", &json!({}))?;
        assert_eq!(s.view()["status"]["kind"], "loop");
        s.dispatch("playRange", &once)?;
        let anchor = first_picture(&mut s);
        s.advance_at(anchor + Duration::from_millis(80))?;
        s.dispatch("pause", &json!({}))?;
        assert_eq!(s.frame, 22);
        assert_eq!(s.request.intent, PreviewIntent::Exact);
        s.dispatch("playRange", &repeat)?;
        s.dispatch("play", &json!({}))?;
        assert_eq!(s.frame, 22);
        assert!(s.playback.is_none());
        Ok(())
    }

    #[test]
    fn malformed_or_stale_range_cannot_interrupt_the_current_transport() -> Result<(), String> {
        let mut s = silent_session()?;
        s.dispatch("playRange", &json!({"start":0,"end":2,"looping":true}))?;
        let stamp = s.request;
        for payload in [
            json!({"start":-1,"end":2,"looping":true}),
            json!({"start":1.5,"end":2,"looping":true}),
            json!({"start":0,"end":0,"looping":true}),
            json!({"start":2,"end":1,"looping":true}),
            json!({"start":0,"end":u64::MAX,"looping":true}),
            json!({"start":0,"end":2}),
            json!({"start":0,"end":2,"looping":"true"}),
            json!({"start":0,"end":2,"looping":true,
                   "baseRevision":s.snapshot.revision, "baseSession":s.controller.session()+1}),
            json!({"start":0,"end":2,"looping":true,
                   "baseRevision":s.snapshot.revision+1, "baseSession":s.controller.session()}),
        ] {
            let reply: Value =
                serde_json::from_str(&s.handle("playRange", &payload.to_string())).unwrap();
            let code = if payload.get("baseRevision").is_some() {
                "stale_revision"
            } else {
                "invalid_range"
            };
            assert_eq!(reply["errorCode"], code);
            assert_eq!(reply["rangePlaying"], true);
            assert_eq!(reply["frame"], 0);
            assert_eq!(stamp, s.request);
        }
        Ok(())
    }

    #[test]
    fn invalid_range_preserves_an_uncommitted_gesture() -> Result<(), String> {
        let mut s = Session::new();
        s.dispatch("beginGesture", &json!({"id":7,"property":"x"}))?;
        s.dispatch(
            "previewGesture",
            &json!({"id":7,"property":"x","op":"set","frame":50,"value":308}),
        )?;
        let before = s.request;
        s.handle("playRange", r#"{"start":10,"end":10,"looping":false}"#);
        assert_eq!(s.error_code, "invalid_range");
        assert_eq!(s.request, before);
        assert_eq!(s.animation_state()["values"]["x"], 308.);
        s.dispatch("cancelGesture", &json!({}))
    }

    #[test]
    fn read_only_empty_sequence_can_play_a_range_without_a_write() -> Result<(), String> {
        use std::fs;
        struct Scratch(PathBuf);
        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let project = Project::empty();
        let dir = std::env::temp_dir().join(format!("gm-range-{}", project.id.0));
        fs::create_dir(&dir).unwrap();
        let dir = Scratch(dir);
        let mut store = Store::create(&dir.0, &project)?;
        store.make_read_only();
        let manifest = dir.0.join("project.json");
        let before = fs::read(&manifest).unwrap();
        let mut s = Session::new();
        s.replace(project, false, false)?;
        s.store = Some(Journal::new(store)?);
        s.dispatch(
            "playRange",
            &json!({"start":13,"end":15,"looping":false,
                 "baseRevision":s.snapshot.revision,"baseSession":s.controller.session()}),
        )?;
        assert_eq!(s.frame, 13);
        assert!(s.read_only() && !s.dirty && s.playback.as_ref().unwrap().audio.is_none());
        s.dispatch("play", &json!({}))?;
        assert_eq!(s.frame, 0);
        drop(s);
        assert_eq!(before, fs::read(manifest).unwrap());
        Ok(())
    }

    #[test]
    fn playback_keeps_animated_audio_on_hidden_video() -> Result<(), String> {
        use gm_core::{Key, KeyId, Mode, PropertyKind};
        let mut p = Project::multitrack();
        p.tracks[0].muted = true;
        p.tracks[1].hidden = true;
        let from = p.format.sample_at(40)?;
        let until = p.format.sample_at(41)?;
        p.clips[2].gain = 0.;
        assert!(!has_audio(&p, from, until)?);
        p.clips[2].curves.insert(
            PropertyKind::Gain,
            vec![Key {
                id: KeyId(p.next_id),
                at: 0,
                value: 0.7,
                mode: Mode::Hold,
            }],
        );
        p.next_id += 1;
        assert!(has_audio(&p, from, until)?);
        assert!(!has_audio(&p, from, from + 240)?);
        assert_eq!(p.plan(40)?.audio.len(), 1);
        p.tracks[0].solo = true;
        assert!(!has_audio(&p, from, until)?);
        p.tracks[0].solo = false;
        p.clips[2].curves.get_mut(&PropertyKind::Gain).unwrap()[0].value = 0.;
        assert!(!has_audio(&p, from, until)?);
        Ok(())
    }

    #[test]
    fn exact_wraps_on_fractional_audio_grid() -> Result<(), String> {
        let f = Format {
            fps: [30000, 1001],
            ..Format::default()
        };
        let (start, end) = (8, 69);
        let length = f.sample_at(end)? - f.sample_at(start)?;
        assert_ne!(length, f.sample_at(end - start)?);
        for turn in [0, 1, 100_000] {
            let base = turn * length;
            assert_eq!(position(f, start, end, base, true)?, Some((start, turn)));
            assert_eq!(
                position(f, start, end, base + length - 1, true)?,
                Some((end - 1, turn))
            );
            assert_eq!(
                position(f, start, end, base + length, true)?,
                Some((start, turn + 1))
            );
        }
        assert_eq!(position(f, start, end, length, false)?, None);
        assert!(position(f, start, start, 0, true).is_err());
        Ok(())
    }

    #[test]
    fn stalled_device_reanchors_without_jump() {
        let t = Instant::now();
        let mut clock = Timebase::new(t);
        assert!(clock.update(t + Duration::from_secs(1), Some(0)));
        assert!(clock.update(t + Duration::from_millis(1100), Some(4800)));
        assert!(clock.update(t + Duration::from_millis(1500), Some(4800)));
        let resume = t + Duration::from_millis(1600);
        assert!(!clock.update(resume, Some(4800)));
        assert_eq!(clock.wall(resume, 48000), 4800);
        assert_eq!(clock.wall(resume + Duration::from_millis(40), 48000), 6720);
        let mut muted = Timebase::new(t);
        assert!(!muted.update(t + Duration::from_secs(2), Some(0)));
        assert!(!muted.update(t + Duration::from_secs(3), None));
    }
}
