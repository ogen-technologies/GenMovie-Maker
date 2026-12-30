//! Les poses d'une paire sont rangées par début, sans recouvrement. Le rendu
//! parcourt les paires dans l'ordre de Project.tracks, du fond vers le dessus.
use crate::project::MAX_EXACT;
use crate::speed::audio_tick;
use crate::{
    Asset, AssetId, AudioSpan, Clip, Format, FramePlan, GainSegment, Key, MAX_AUDIO_OFFSET,
    MAX_TRACK_GAIN, MAX_TRACKS, Mode, Project, PropertyKind, SequenceView, Track, TrackId,
    VideoLayer,
};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

impl Clip {
    /// La durée impaire laisse l'image supplémentaire après le raccord.
    /// Les clips ne changent ni de géométrie ni de phase source.
    pub fn transition_range(&self) -> Result<Range<u64>, String> {
        let before = self.transition / 2;
        let start = self
            .end
            .checked_sub(before)
            .ok_or("Début de fondu hors limites")?;
        let end = start
            .checked_add(self.transition)
            .ok_or("Fin de fondu hors limites")?;
        Ok(start..end)
    }

    fn linked_range(&self, format: &Format, origin: i128) -> Result<Range<i128>, String> {
        if format.fps.contains(&0) {
            return Err("Cadence nulle".into());
        }
        let at = |f| audio_tick(format, i128::from(f) + origin) + i128::from(self.audio_offset);
        Ok(at(self.start)..at(self.end))
    }

    /// En trames stéréo absolues de sortie. Le retard ne rallonge pas le film.
    pub fn audio_range(&self, format: &Format) -> Result<Range<u64>, String> {
        if self.linked_audio.is_none() {
            return Ok(0..0);
        }
        let limit = i128::from(format.sample_at(format.frames)?);
        let full = self.linked_range(format, 0)?;
        Ok(full.start.clamp(0, limit) as u64..full.end.clamp(0, limit) as u64)
    }

    /// Le préroulage d'un fondu peut appeler les courbes avant l'image zéro.
    fn video_at(&self, asset: &Asset, frame: u64, weight: f64) -> Result<VideoLayer, String> {
        let local = i128::from(frame) - i128::from(self.start);
        let source_frame = self
            .picture_in_reserve(frame)
            .ok()
            .filter(|&n| n < asset.frames)
            .ok_or("Image source hors limites")?;
        let mut look = self.look;
        let mut opacity = self.opacity;
        for &kind in self.curves.keys() {
            let slot = match kind {
                PropertyKind::Gain => continue,
                PropertyKind::PanX => &mut look.pan_x,
                PropertyKind::PanY => &mut look.pan_y,
                PropertyKind::Zoom => &mut look.zoom,
                PropertyKind::Rotation => &mut look.rotation,
                PropertyKind::MaskX => &mut look.mask_x,
                PropertyKind::MaskY => &mut look.mask_y,
                PropertyKind::ClipOpacity => &mut opacity,
                PropertyKind::X | PropertyKind::Y | PropertyKind::Size | PropertyKind::Opacity => {
                    return Err("Propriété de plan invalide".into());
                }
            };
            *slot = self
                .curve(kind)
                .ok_or("Propriété de plan invalide")?
                .value_at(local as i64);
        }
        look.validate()?;
        Ok(VideoLayer {
            track: self.track,
            clip: self.id,
            asset: self.asset,
            synthetic: asset.path.is_none(),
            source_frame,
            look,
            opacity: opacity * weight,
        })
    }

    fn validate_join(
        &self,
        incoming: u64,
        right: Option<&Self>,
        assets: &BTreeMap<AssetId, &Asset>,
    ) -> Result<u64, String> {
        if self.transition == 0 {
            return Ok(0);
        }
        let next = right
            .filter(|r| r.start == self.end)
            .ok_or("Le fondu exige un voisin contigu sur la même piste")?;
        let span = self.transition_range()?;
        if span.start < self.start || span.end > next.end {
            return Err("Fondu plus long que les plans du raccord".into());
        }
        if span.start < incoming {
            return Err("Deux fondus se chevaucheraient sur la même piste".into());
        }
        let a = assets.get(&self.asset).ok_or("Source de gauche absente")?;
        let b = assets.get(&next.asset).ok_or("Source de droite absente")?;
        self.validate_path(self.start..span.end, a.frames)
            .and_then(|_| next.validate_path(span.start..next.end, b.frames))
            .map_err(|e| format!("Réserves du fondu insuffisantes · {e}"))?;
        Ok(span.end)
    }
}

impl Project {
    pub fn track_clips(&self, id: TrackId) -> &[Clip] {
        self.root_view().track_clips(id)
    }

    pub(crate) fn plan_tracks(&self, plan: &mut FramePlan) -> Result<(), String> {
        let frame = plan.frame;
        if self.instances.is_empty() || !self.compositions.iter().any(|d| !d.clips.is_empty()) {
            return self.root_view().project_tracks(plan, frame, 1.);
        }
        self.visit_sequences(frame..frame + 1, |view, local, gain| {
            view.project_tracks(plan, local.start, gain)
        })
    }
}

impl SequenceView<'_> {
    /// Bloc d'un plan dans l'horloge principale, avant intersection avec
    /// les fenêtres des instances parentes et la plage de rendu.
    pub fn audio_range(&self, clip: &Clip) -> Result<Range<u64>, String> {
        if clip.linked_audio.is_none() {
            return Ok(0..0);
        }
        if self.offset == 0 {
            return clip.audio_range(&self.format);
        }
        let range = clip.linked_range(&self.format, self.offset)?;
        let clip_tick = |t: i128| t.clamp(0, i128::from(u64::MAX)) as u64;
        Ok(clip_tick(range.start)..clip_tick(range.end))
    }

    pub(crate) fn validate_tracks(
        &self,
        assets: &BTreeMap<AssetId, &Asset>,
        next_id: u64,
    ) -> Result<(), String> {
        if self.tracks.is_empty()
            || self.tracks.len() > MAX_TRACKS
            || self.tracks[0].id != TrackId(1)
        {
            return Err(format!(
                "Le montage doit contenir V1 et au plus {MAX_TRACKS} paires"
            ));
        }
        let mut ids = BTreeSet::new();
        for t in self.tracks {
            if t.id.0 == 0
                || t.id.0 > MAX_EXACT
                || (t.id.0 != 1 && t.id.0 >= next_id)
                || !ids.insert(t.id)
                || !(0.0..=MAX_TRACK_GAIN).contains(&t.gain)
            {
                return Err("Identité ou gain de piste invalide".into());
            }
        }
        if self.clips.windows(2).any(|p| p[0].track > p[1].track)
            || self.clips.iter().any(|c| !ids.contains(&c.track))
        {
            return Err("Piste de montage inconnue ou ordre des plans invalide".into());
        }
        for (index, t) in self.tracks.iter().enumerate() {
            let lane = self.track_clips(t.id);
            let mut last_end = 0;
            let mut last_sound = None;
            let mut join_end = 0;
            for (i, c) in lane.iter().enumerate() {
                if c.start < last_end {
                    return Err(format!(
                        "Chevauchement sur V{} ou ordre des plans invalide",
                        index + 1
                    ));
                }
                if !(0.0..=1.0).contains(&c.opacity) {
                    return Err("Opacité de plan hors de la plage 0–1".into());
                }
                if c.audio_offset.unsigned_abs() > MAX_AUDIO_OFFSET as u64 {
                    return Err("Décalage audio supérieur à dix secondes".into());
                }
                if c.linked_audio.is_some() {
                    let sound = c.linked_range(&self.format, 0)?;
                    if last_sound.is_some_and(|end| sound.start < end) {
                        return Err(format!(
                            "Le décalage ferait chevaucher ou inverser les sons sur A{}",
                            index + 1
                        ));
                    }
                    last_sound = Some(sound.end);
                } else if c.audio_offset != 0 {
                    return Err("Décalage impossible sans son lié".into());
                }
                join_end = c.validate_join(join_end, lane.get(i + 1), assets)?;
                last_end = c.end;
            }
        }
        Ok(())
    }

    fn asset_for(&self, c: &Clip) -> Result<&Asset, String> {
        self.assets
            .iter()
            .find(|a| a.id == c.asset)
            .ok_or_else(|| "Média introuvable".into())
    }

    fn add_video(
        &self,
        plan: &mut FramePlan,
        c: &Clip,
        frame: u64,
        weight: f64,
    ) -> Result<(), String> {
        if c.opacity == 0.0 && !c.curves.contains_key(&PropertyKind::ClipOpacity) {
            return Ok(());
        }
        if plan.video.len() >= 2 * MAX_TRACKS {
            return Err("Trop de couches vidéo après imbrication".into());
        }
        let mut v = c.video_at(self.asset_for(c)?, frame, weight)?;
        v.clip = self.plan_clip_id(c);
        v.track = self.plan_track_id(c.track);
        if plan.clip.is_none() && (c.start..c.end).contains(&frame) {
            // Les anciens champs décrivent le plan nominal à la coupe, même
            // quand deux images contribuent au fondu. Le rendu lit les listes.
            plan.clip = Some(v.clip);
            plan.asset = Some(v.asset);
            plan.synthetic = v.synthetic;
            plan.source_frame = v.source_frame;
            plan.look = v.look;
            plan.source_sample = if c.speed.iter().all(|k| k.rate == 100) {
                self.format.source_sample(
                    plan.audio_start,
                    i128::from(c.start) + self.offset,
                    c.source_in,
                )?
            } else {
                self.format.sample_at(v.source_frame)?
            };
        }
        plan.video.push(v);
        Ok(())
    }

    fn add_picture_track(
        &self,
        plan: &mut FramePlan,
        lane: &[Clip],
        i: usize,
        frame: u64,
    ) -> Result<(), String> {
        let Some(c) = lane.get(i).filter(|c| c.start <= frame) else {
            return Ok(());
        };
        for j in i.saturating_sub(1)..=i {
            let left = &lane[j];
            if left.transition == 0 {
                continue;
            }
            let range = left.transition_range()?;
            if !range.contains(&frame) {
                continue;
            }
            let right = lane.get(j + 1).ok_or("Fondu sans voisin de droite")?;
            let blend = if left.transition == 1 {
                0.5
            } else {
                (frame - range.start) as f64 / left.transition as f64
            };
            let index = plan.video.len();
            self.add_video(plan, left, frame, 1.0)?;
            let has_left = plan.video.len() > index;
            self.add_video(plan, right, frame, blend)?;
            if has_left {
                // Dans une superposition "over", la pondération de la couche
                // gauche est à nouveau multipliée par (1 − alpha_droit).
                // La compenser donne (1 − blend) même si la droite est translucide.
                let alpha = plan.video.get(index + 1).map_or(0., |v| v.opacity);
                if alpha < blend {
                    plan.video[index].opacity *= (1.0 - blend) / (1.0 - alpha);
                }
            }
            return Ok(());
        }
        self.add_video(plan, c, frame, 1.0)
    }

    /// La plage est en trames absolues de sortie, déjà limitée à l'occurrence.
    /// L'appelant filtre le gain d'instance, le solo, le muet et le gain de piste.
    /// Une rampe qui part de zéro exige aussi une lecture du média.
    pub fn needs_audio(&self, clip: &Clip, samples: Range<u64>) -> Result<bool, String> {
        self.any_audio_span(clip, samples, 1., |span| {
            Ok(span.gain != 0. || span.automation.is_some())
        })
    }

    /// Même découpage pour le rendu et le contrôle préalable. Chaque pas
    /// atteint la clé suivante de vitesse ou de gain, ou la fin de plage.
    /// Le prédicat peut interrompre le parcours dès le premier bloc utile.
    fn any_audio_span(
        &self,
        clip: &Clip,
        samples: Range<u64>,
        mix: f64,
        mut test: impl FnMut(AudioSpan) -> Result<bool, String>,
    ) -> Result<bool, String> {
        let Some(curve) = clip.curve(PropertyKind::Gain) else {
            return Ok(false);
        };
        if curve.keys.is_empty() && curve.rest == 0.0 {
            return Ok(false);
        }
        let range = self.audio_range(clip)?;
        let start = samples.start.max(range.start);
        let end = samples.end.min(range.end);
        if start >= end {
            return Ok(false);
        }
        let asset = self.asset_for(clip)?;
        if !asset.has_audio {
            return Err("Source du son lié introuvable".into());
        }
        clip.check_speed()?;
        let reader = self.plan_clip_id(clip);
        let track = self.plan_track_id(clip.track);
        let tick = |key: &Key| clip.key_sample(&self.format, key.at, self.offset);
        let mut cursor = start;
        while cursor < end {
            let i = curve
                .keys
                .partition_point(|k| tick(k) <= i128::from(cursor));
            let right = curve.keys.get(i);
            let stop = right.map_or(end, |k| tick(k).min(i128::from(end)) as u64);
            let (next, piece) =
                clip.sound_piece(&self.format, asset.frames, cursor..stop, self.offset)?;
            if next <= cursor {
                return Err("Découpage des voix hors limites".into());
            }
            cursor = next;
            let Some(piece) = piece else {
                continue;
            };
            let left = i.checked_sub(1).and_then(|j| curve.keys.get(j));
            let (gain, automation) = match (left, right) {
                (Some(a), Some(b)) if a.mode != Mode::Hold && a.value != b.value => {
                    let segment = GainSegment {
                        start: tick(a),
                        end: tick(b),
                        from: a.value * mix,
                        to: b.value * mix,
                        mode: a.mode,
                    };
                    (segment.at(piece.start), Some(segment))
                }
                _ => (left.or(right).map_or(curve.rest, |k| k.value) * mix, None),
            };
            let span = AudioSpan {
                rate: piece.rate,
                phase: piece.phase,
                track,
                clip: reader,
                asset: clip.asset,
                synthetic: asset.path.is_none(),
                source_sample: piece.source,
                start: piece.start,
                end: piece.end,
                gain,
                automation,
                look: clip.look,
            };
            if test(span)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn add_sound(&self, plan: &mut FramePlan, t: &Track, clip: &Clip) -> Result<(), String> {
        self.any_audio_span(clip, plan.audio_start..plan.audio_end, t.gain, |span| {
            if plan.audio.len() >= 2 * MAX_TRACKS {
                return Err("Trop de segments de son par image".into());
            }
            if Some(span.clip) == plan.clip
                && span.start == plan.audio_start
                && span.end == plan.audio_end
            {
                plan.gain = span.gain;
                plan.source_sample = span.source_sample;
            }
            plan.audio.push(span);
            Ok(false)
        })?;
        Ok(())
    }

    fn add_audio_track(
        &self,
        plan: &mut FramePlan,
        t: &Track,
        lane: &[Clip],
        i: usize,
        frame: u64,
    ) -> Result<(), String> {
        // Les voix d'une paire ne se chevauchent pas. Une pose liée non décalée
        // couvre déjà le bloc entier, même si sa sortie est silencieuse.
        if let Some(c) = lane
            .get(i)
            .filter(|c| c.start <= frame && c.linked_audio.is_some() && c.audio_offset == 0)
        {
            return self.add_sound(plan, t, c);
        }
        // Un raccord décalé peut traverser le bloc. Examiner seulement la
        // fenêtre de ±10 s, y compris les poses hors de l'image demandée.
        let min = i128::from(plan.audio_start) - i128::from(MAX_AUDIO_OFFSET);
        let max = i128::from(plan.audio_end) + i128::from(MAX_AUDIO_OFFSET);
        let tick = |f: u64| audio_tick(&self.format, self.offset + i128::from(f));
        let first = lane.partition_point(|c| tick(c.end) <= min);
        for c in &lane[first..] {
            if tick(c.start) >= max {
                break;
            }
            self.add_sound(plan, t, c)?;
        }
        Ok(())
    }

    fn project_tracks(&self, plan: &mut FramePlan, frame: u64, gain: f64) -> Result<(), String> {
        if self.tracks.len() > MAX_TRACKS {
            return Err("Trop de pistes".into());
        }
        let solo = self.tracks.iter().any(|t| t.solo);
        for t in self.tracks {
            let lane = self.track_clips(t.id);
            let i = lane.partition_point(|c| c.end <= frame);
            if !t.hidden {
                self.add_picture_track(plan, lane, i, frame)?;
            }
            if !t.muted && (!solo || t.solo) && t.gain > 0.0 && gain > 0.0 {
                let mut mix = *t;
                mix.gain *= gain;
                self.add_audio_track(plan, &mix, lane, i, frame)?;
            }
        }
        Ok(())
    }
}
