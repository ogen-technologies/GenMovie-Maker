//! Une séquence emprunte ses pistes et ses calques. Chaque occurrence garde
//! une origine signée dans la grille commune du projet, en images entières.
use crate::composition::{MAX_DEFINITIONS, MAX_DEPTH, MAX_VISITS};
use crate::project::MAX_ITEMS;
use crate::{
    Asset, Clip, ClipId, Composition, Format, Instance, MAX_TRACKS, Project, SequenceId, Title,
    Track, TrackId,
};
use std::collections::BTreeMap;
use std::ops::Range;

#[derive(Clone, Copy, Debug)]
pub struct SequenceView<'a> {
    pub id: SequenceId,
    pub format: Format,
    pub tracks: &'a [Track],
    pub clips: &'a [Clip],
    pub titles: &'a [Title],
    pub instances: &'a [Instance],
    /// Image principale = image locale + décalage.
    pub offset: i128,
    pub(crate) assets: &'a [Asset],
    occurrence: u64,
}

impl<'a> SequenceView<'a> {
    pub(crate) fn child(self, definition: &'a Composition, offset: i128, occurrence: u64) -> Self {
        Self {
            id: definition.id,
            format: Format {
                frames: definition.frames,
                ..self.format
            },
            tracks: &definition.tracks,
            clips: &definition.clips,
            titles: &definition.titles,
            instances: &definition.instances,
            offset,
            occurrence,
            assets: self.assets,
        }
    }

    pub fn track_clips(&self, id: TrackId) -> &'a [Clip] {
        let start = self.clips.partition_point(|c| c.track < id);
        let tail = &self.clips[start..];
        &tail[..tail.partition_point(|c| c.track == id)]
    }

    /// La plage doit appartenir à la portion visible de l'occurrence.
    pub fn samples(&self, range: Range<u64>) -> Result<Range<u64>, String> {
        if range.start > range.end || range.end > self.format.frames {
            return Err("Plage hors de la séquence locale".into());
        }
        let sample = |f: u64| {
            let frame = u64::try_from(i128::from(f) + self.offset)
                .map_err(|_| "Image hors de la séquence principale")?;
            self.format.sample_at(frame)
        };
        Ok(sample(range.start)?..sample(range.end)?)
    }

    // L'espace haut est réservé aux lecteurs du plan et n'entre jamais dans
    // le document. Le parcours en profondeur numérote aussi les branches non
    // visibles, donc les identifiants sont stables à toute image du snapshot.
    fn virtual_id(&self, slot: usize) -> u64 {
        (1 << 63) | (self.occurrence << 32) | slot as u64
    }

    pub fn plan_clip_id(&self, clip: &Clip) -> ClipId {
        if self.occurrence == 0 {
            return clip.id;
        }
        let slot = self
            .clips
            .partition_point(|v| (v.track, v.start) < (clip.track, clip.start));
        ClipId(self.virtual_id(slot))
    }

    pub(crate) fn plan_track_id(&self, id: TrackId) -> TrackId {
        if self.occurrence == 0 {
            return id;
        }
        let index = self
            .tracks
            .iter()
            .position(|t| t.id == id)
            .unwrap_or_default();
        TrackId(self.virtual_id(index))
    }
}

impl Project {
    pub(crate) fn root_view(&self) -> SequenceView<'_> {
        SequenceView {
            id: self.sequence,
            format: self.format,
            tracks: &self.tracks,
            clips: &self.clips,
            titles: &self.titles,
            instances: &self.instances,
            assets: &self.assets,
            offset: 0,
            occurrence: 0,
        }
    }

    /// Vue de la définition sur sa propre grille, sans décalage de présentation.
    pub fn sequence_view(&self, id: SequenceId) -> Option<SequenceView<'_>> {
        let root = self.root_view();
        if id == self.sequence {
            Some(root)
        } else {
            self.composition(id).map(|child| root.child(child, 0, 0))
        }
    }

    pub fn all_clips(&self) -> impl Iterator<Item = &Clip> {
        self.clips
            .iter()
            .chain(self.compositions.iter().flat_map(|c| &c.clips))
    }

    /// Visite les occurrences réellement intersectées, racine comprise,
    /// avec leur plage locale et le gain cumulé de leurs instances.
    pub fn visit_sequences<'a>(
        &'a self,
        range: Range<u64>,
        mut visitor: impl FnMut(SequenceView<'a>, Range<u64>, f64) -> Result<(), String>,
    ) -> Result<(), String> {
        if range.start > range.end || range.end > self.format.frames {
            return Err("Plage hors de la séquence principale".into());
        }
        if range.is_empty() {
            return Ok(());
        }
        let root = self.root_view();
        visitor(root, range.clone(), 1.)?;
        if self.instances.is_empty() {
            return Ok(());
        }
        if self.compositions.len() > MAX_DEFINITIONS {
            return Err("Trop de définitions".into());
        }
        let definitions: BTreeMap<_, _> = self.compositions.iter().map(|d| (d.id, d)).collect();
        let mut walk = Walk {
            definitions,
            count: 0,
            visitor,
        };
        walk.children(root, range, 1., 1)
    }

    /// L'ordre des trames adjacentes dépend de la phase de grille de chaque
    /// occurrence à cadence fractionnaire. Vérifier aussi les pistes décalées.
    pub(crate) fn validate_occurrences(&self) -> Result<(), String> {
        if !self.compositions.iter().any(|c| !c.tracks.is_empty()) {
            return Ok(());
        }
        let mut events = Vec::new();
        let mut budget = 2 * MAX_ITEMS;
        self.visit_sequences(0..self.format.frames, |view, range, _| {
            budget = budget
                .checked_sub(view.clips.len())
                .ok_or("Trop de plans après développement des séquences")?;
            let mut active = 0i32;
            for track in view.tracks {
                let lane = view.track_clips(track.id);
                if lane.is_empty() {
                    continue;
                }
                active += 1;
                if view.offset != 0 {
                    let mut last = 0;
                    for clip in lane.iter().filter(|c| c.linked_audio.is_some()) {
                        let samples = view.audio_range(clip)?;
                        if samples.start < last {
                            return Err("Décalage d’instance créant un chevauchement audio".into());
                        }
                        last = samples.end;
                    }
                }
            }
            if active > 0 {
                events.push((i128::from(range.start) + view.offset, active));
                events.push((i128::from(range.end) + view.offset, -active));
            }
            Ok(())
        })?;
        // À une coupe, les sorties (négatives) précèdent les entrées.
        events.sort_unstable();
        let mut active = 0;
        for (_, delta) in events {
            active += delta;
            if active > MAX_TRACKS as i32 {
                return Err("Plus de huit paires de pistes simultanées après imbrication".into());
            }
        }
        Ok(())
    }
}

struct Walk<'a, F> {
    definitions: BTreeMap<SequenceId, &'a Composition>,
    count: u64,
    visitor: F,
}

impl<'a, F: FnMut(SequenceView<'a>, Range<u64>, f64) -> Result<(), String>> Walk<'a, F> {
    fn children(
        &mut self,
        view: SequenceView<'a>,
        range: Range<u64>,
        gain: f64,
        depth: usize,
    ) -> Result<(), String> {
        if depth > MAX_DEPTH {
            return Err("Imbrication trop profonde ou cyclique".into());
        }
        for item in view.instances {
            self.count += 1;
            if self.count > MAX_VISITS as u64 {
                return Err("Trop d’occurrences de séquences".into());
            }
            let definition = *self
                .definitions
                .get(&item.composition)
                .ok_or("Définition liée absente")?;
            let offset = view.offset + i128::from(item.start) - i128::from(item.source_in);
            let child = view.child(definition, offset, self.count);
            let start = range.start.max(item.start);
            let end = range.end.min(item.end);
            let gain = gain * item.gain;
            let local = if start < end {
                let at = item.local_frame(start).ok_or("Origine locale invalide")?;
                let stop = at
                    .checked_add(end - start)
                    .filter(|&n| n <= definition.frames)
                    .ok_or("Sortie hors de la séquence locale")?;
                (self.visitor)(child, at..stop, gain)?;
                at..stop
            } else {
                0..0
            };
            self.children(child, local, gain, depth + 1)?;
        }
        Ok(())
    }
}
