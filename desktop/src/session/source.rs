//! Le moniteur source a sa propre tête, ses propres bornes semi-ouvertes et
//! sa propre horloge. Il ne consulte ni les pistes ni le mixage du programme.
use super::transport::{Timebase, position};
use super::*;
use crate::audio::Clock;
use std::ops::Range;
use std::time::Instant;

const WIDTH: u32 = 640;
const HEIGHT: u32 = 360;
const PROVIDER_KEY: u64 = u64::MAX;

pub(crate) fn source_plan(
    project: &Project,
    id: AssetId,
    frame: u64,
) -> Result<gm_core::FramePlan, String> {
    let asset = project
        .assets
        .iter()
        .find(|a| a.id == id)
        .ok_or("Média absent")?;
    if frame >= asset.frames {
        return Err("Position hors du média".into());
    }
    let format = gm_core::Format {
        width: WIDTH,
        height: HEIGHT,
        frames: asset.frames,
        ..project.format
    };
    let audio_start = format.sample_at(frame)?;
    Ok(gm_core::FramePlan {
        format,
        output: None,
        revision: project.revision,
        frame,
        asset: Some(id),
        synthetic: asset.path.is_none(),
        source_frame: frame,
        audio_start,
        audio_end: format.sample_at(frame + 1)?,
        source_sample: audio_start,
        gain: if asset.has_audio { 1. } else { 0. },
        clip: None,
        look: Default::default(),
        video: vec![],
        audio: vec![],
        layers: vec![],
    })
}

struct Run {
    id: AssetId,
    revision: u64,
    span: Range<u64>,
    reverse: bool,
    audio: Option<Clock>,
    preparing: bool,
    time: Timebase,
    audible_source: bool,
}

#[derive(Default)]
pub(super) struct Source {
    preview: Option<Preview>,
    pending: Option<(Stamp, AssetId)>,
    pub(super) published: Option<(Stamp, AssetId)>,
    pub(super) cursor: u64,
    run: Option<Run>,
    serial: u64,
}

impl Source {
    pub(super) fn playing(&self) -> bool {
        self.run.is_some()
    }
    pub(super) fn audio_state(&self) -> &'static str {
        match &self.run {
            None => "idle",
            Some(r) if r.reverse || !r.audible_source => "silent",
            Some(r) if r.preparing => "starting",
            Some(r) if r.audio.is_some() => "playing",
            Some(_) => "fallback",
        }
    }

    pub(super) fn start(
        &mut self,
        project: Arc<Project>,
        session: u64,
        id: AssetId,
        cursor: u64,
        span: Range<u64>,
        reverse: bool,
    ) -> Result<(), String> {
        let asset = project
            .assets
            .iter()
            .find(|a| a.id == id)
            .ok_or("Média absent")?;
        if !span.contains(&cursor) || span.end > asset.frames {
            return Err("Plage source hors limites".into());
        }
        let span = if reverse {
            span.start..cursor + 1
        } else {
            cursor..span.end
        };
        self.seek(project.clone(), session, id, cursor)?;
        let audio = (!reverse && asset.has_audio)
            .then(|| Clock::source(project.clone(), id, span.start, span.end));
        self.run = Some(Run {
            id,
            revision: project.revision,
            reverse,
            span,
            time: Timebase::new(Instant::now()),
            preparing: audio.is_some(),
            audio,
            audible_source: asset.has_audio,
        });
        Ok(())
    }

    pub(super) fn seek(
        &mut self,
        project: Arc<Project>,
        session: u64,
        id: AssetId,
        frame: u64,
    ) -> Result<(), String> {
        self.run = None;
        self.request(project, session, id, frame)
    }

    fn request(
        &mut self,
        project: Arc<Project>,
        session: u64,
        id: AssetId,
        frame: u64,
    ) -> Result<(), String> {
        let plan = source_plan(&project, id, frame)?;
        self.cursor = frame;
        self.serial += 1;
        let stamp = Stamp {
            session,
            revision: project.revision,
            epoch: self.serial,
            request: self.serial,
            frame,
            intent: PreviewIntent::Exact,
            bounds: crate::work::Bounds {
                first: 0,
                end: plan.format.frames,
                reverse: false,
            },
        };
        if self.published.is_some_and(|(_, selected)| selected != id) {
            self.published = None;
        }
        self.pending = Some((stamp, id));
        self.preview.get_or_insert_with(Preview::new).schedule(
            stamp,
            project,
            plan,
            Vec::new(),
            0,
            false,
        );
        Ok(())
    }

    pub(super) fn close(&mut self) {
        self.run = None;
        self.preview = None;
        self.pending = None;
        self.published = None;
        self.cursor = 0;
    }

    fn receive(&mut self, session: u64, revision: u64) -> Result<bool, String> {
        let Some(result) = self.preview.as_ref().and_then(Preview::take) else {
            return Ok(false);
        };
        let Some((stamp, id)) = self.pending else {
            return Ok(false);
        };
        if stamp != result.stamp {
            return Ok(false);
        }
        self.pending = None;
        if stamp.session != session || stamp.revision != revision {
            return Ok(false);
        }
        let pixels = result.pixels?;
        ffi::publish(PROVIDER_KEY, WIDTH, HEIGHT, &pixels);
        self.published = Some((stamp, id));
        Ok(true)
    }

    pub(super) fn poll(&mut self, session: u64, project: &Arc<Project>) -> Result<bool, String> {
        let received = self
            .receive(session, project.revision)
            .inspect_err(|_| self.run = None)?;
        let Some(run) = &mut self.run else {
            return Ok(received);
        };
        if run.revision != project.revision {
            self.close();
            return Ok(true);
        }
        let now = Instant::now();
        let was_preparing = run.preparing;
        let Some(lost) = run.time.tick(now, &run.audio, &mut run.preparing) else {
            return Ok(received);
        };
        if lost {
            run.audio = None;
        }
        let elapsed = run
            .time
            .elapsed(now, project.format.audio_hz, run.audio.is_some());
        let next = position(project.format, run.span.start, run.span.end, elapsed, false)?;
        let id = run.id;
        let frame = next.map_or(run.span.end - 1, |(n, _)| n);
        let frame = if run.reverse {
            run.span.end - 1 - (frame - run.span.start)
        } else {
            frame
        };
        let moved = self.cursor != frame;
        self.cursor = frame;
        if next.is_none() {
            self.run = None;
        }
        // Une seule requête en vol. En cas de retard, rejoindre l'horloge
        // au prochain décodage sans annuler chaque image encore utile.
        let shown = self
            .published
            .is_some_and(|(stamp, asset)| stamp.frame == frame && id == asset);
        if !shown && (self.pending.is_none() || next.is_none()) {
            self.request(project.clone(), session, id, frame)?;
        }
        Ok(received || moved || lost || was_preparing || next.is_none())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn raw_source_uses_its_own_audio_grid_and_ignores_the_timeline() {
        let mut p = Project::multitrack();
        p.format.fps = [30000, 1001];
        p.tracks[0].muted = true;
        let asset = &p.assets[0];
        let a = source_plan(&p, asset.id, 17).unwrap();
        let b = source_plan(&p, asset.id, 18).unwrap();
        assert!(a.layers.is_empty() && a.video.is_empty() && a.audio.is_empty());
        assert_eq!(a.source_sample, 17 * 48000 * 1001 / 30000);
        assert_eq!(a.audio_end, b.audio_start);
        assert_eq!(a.gain, if asset.has_audio { 1. } else { 0. });
        assert!(source_plan(&p, asset.id, asset.frames).is_err());
    }
}
