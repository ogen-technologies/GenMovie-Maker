use crate::project::{MAX_ITEMS, MAX_TITLES};
use crate::property::{rebase, resize_curves};
use crate::{
    Asset, AssetId, Clip, ClipId, EditProperty, Mode, Project, PropertyKind, PropertyRef, Title,
    Track, TrackId,
};

/// Les positions et durées sont des indices d'images de sortie, fin exclue.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Group(Vec<Action>),
    OnTrack(TrackId, Box<Action>),
    AddTrack,
    RemoveTrack(TrackId),
    SetTrack(Track),
    MoveToTrack(ClipId, TrackId, u64),
    Opacity(ClipId, f64),
    AudioOffset(ClipId, i64),
    Transition(ClipId, u64),
    Rename(String),
    SetFormat(u32, u32),
    SelectVariant(Option<[u32; 2]>),
    SetFraming(u64, crate::Framing),
    ClearFraming(u64),
    DeleteVariant,
    Lock(usize, bool),
    Import(Asset),
    Relink(AssetId, Asset),
    /// Média, début de pose, entrée source, durée.
    Insert(AssetId, u64, u64, u64),
    /// Remplace la plage couverte sur la paire ciblée (V1/A1 par défaut).
    Overwrite(AssetId, u64, u64, u64),
    /// Ouvre un intervalle sur la paire ciblée sans déplacer les titres.
    RippleInsert(AssetId, u64, u64, u64),
    Split(ClipId, u64),
    Move(ClipId, u64),
    Trim(ClipId, u64, u64),
    /// Bornes rognées exprimées avant fermeture, puis propagation sur la paire liée.
    RippleTrim(ClipId, u64, u64),
    /// Édite uniquement la partie visible d'un plan dans une instance.
    /// Fenêtre et rognage en images de la définition, None retire la partie.
    EditClipRange {
        id: ClipId,
        window: std::ops::Range<u64>,
        keep: Option<std::ops::Range<u64>>,
        ripple: bool,
    },
    /// Nouvelle entrée source sans changer la pose.
    Slip(ClipId, u64),
    Speed(ClipId, Vec<crate::SpeedKey>),
    /// Déplace le raccord de sortie en conservant les deux extrémités externes.
    Roll(ClipId, u64),
    /// Déplace le plan entre ses voisins en conservant sa durée et sa phase.
    Slide(ClipId, u64),
    Remove(ClipId, bool),
    Gain(ClipId, f64),
    Look(ClipId, crate::Look),
    EditEffects(ClipId, crate::EditEffects),
    AddTitle(String, u64, u64),
    Text(ClipId, String),
    Graphic(ClipId, crate::Graphic),
    /// X, taille en pixels et opacité.
    Style(ClipId, f64, f64, f64),
    EditProperty(PropertyRef, EditProperty),
    SetY(ClipId, f64),
    SetKey(ClipId, u64, f64, Mode),
    InsertKey(ClipId, u64),
    RemoveKey(ClipId, u64),
    ClearKeys(ClipId, u64),
    /// Regroupe toute la séquence principale sans changer sa durée.
    NestSequence,
    Nest(Vec<ClipId>),
    DuplicateInstance(ClipId, u64),
    MakeIndependent(ClipId),
    InSequence(crate::SequenceId, Box<Action>),
}

enum Placement {
    Free,
    Overwrite,
    Ripple,
}

fn shift(value: u64, delta: i128) -> Result<u64, String> {
    u64::try_from(i128::from(value) + delta)
        .map_err(|_| "Déplacement hors de la grille temporelle".into())
}

fn shift_title(t: &mut Title, delta: i128) -> Result<(), String> {
    t.start = shift(t.start, delta)?;
    t.end = shift(t.end, delta)?;
    Ok(())
}

fn add(a: u64, b: u64) -> Result<u64, String> {
    a.checked_add(b)
        .ok_or_else(|| "Dépassement de la durée maximale".into())
}

fn on_title(title: &Title, at: u64) -> Result<(), String> {
    if !(title.start..title.end).contains(&at) {
        return Err("Le curseur est hors du titre".into());
    }
    Ok(())
}

impl Project {
    pub(crate) fn titles_free(&self) -> Result<(), String> {
        if self.locked[2] {
            return Err("La piste des titres est verrouillée".into());
        }
        Ok(())
    }

    fn pair_free(&self, id: TrackId, audio: bool) -> Result<(), String> {
        let i = self
            .tracks
            .iter()
            .position(|t| t.id == id)
            .ok_or("Piste inconnue")?;
        let t = self.tracks[i];
        let locked = if audio {
            t.locked_audio
        } else {
            t.locked_video
        };
        if locked || (id == TrackId(1) && self.locked[usize::from(audio)]) {
            return Err(format!(
                "La piste {}{} est verrouillée",
                if audio { "A" } else { "V" },
                i + 1
            ));
        }
        Ok(())
    }

    pub(crate) fn video_index(&self, id: ClipId) -> Result<usize, String> {
        let i = self
            .clips
            .iter()
            .position(|c| c.id == id)
            .ok_or("Plan vidéo introuvable")?;
        self.pair_free(self.clips[i].track, false)?;
        Ok(i)
    }

    pub(crate) fn audio_index(&self, id: ClipId) -> Result<usize, String> {
        let i = self
            .clips
            .iter()
            .position(|c| c.id == id || c.linked_audio == Some(id))
            .ok_or("Plan introuvable")?;
        if self.clips[i].linked_audio.is_none() {
            return Err("Ce plan n’a pas de son lié".into());
        }
        self.pair_free(self.clips[i].track, true)?;
        Ok(i)
    }

    fn set_track(&mut self, value: Track) -> Result<(), String> {
        let i = self
            .tracks
            .iter()
            .position(|t| t.id == value.id)
            .ok_or("Piste inconnue")?;
        if !(0.0..=crate::MAX_TRACK_GAIN).contains(&value.gain) {
            return Err("Gain de piste en dehors de la plage 0–4".into());
        }
        if self.tracks[i].gain != value.gain {
            self.pair_free(value.id, true)?;
        }
        self.tracks[i] = value;
        if value.id == TrackId(1) {
            self.locked[0] = value.locked_video;
            self.locked[1] = value.locked_audio;
        }
        Ok(())
    }

    fn lock(&mut self, target: TrackId, part: usize, value: bool) -> Result<(), String> {
        let mut track = *self.track(target).ok_or("Piste inconnue")?;
        match part {
            0 => track.locked_video = value,
            1 => track.locked_audio = value,
            2 => {
                self.locked[2] = value;
                return Ok(());
            }
            _ => return Err("Piste inconnue".into()),
        }
        self.set_track(track)
    }

    fn add_track(&mut self) -> Result<(), String> {
        if self.tracks.len() >= crate::MAX_TRACKS {
            return Err(format!(
                "Limite de {} paires de pistes atteinte",
                crate::MAX_TRACKS
            ));
        }
        self.next_id = self.next_id.max(2);
        let id = TrackId(self.allocate()?);
        self.tracks.push(Track {
            id,
            ..Default::default()
        });
        Ok(())
    }

    fn remove_track(&mut self, id: TrackId) -> Result<(), String> {
        if id == TrackId(1) {
            return Err("La première paire de pistes est permanente".into());
        }
        self.pair_free(id, false)?;
        self.pair_free(id, true)?;
        if self.clips.iter().any(|c| c.track == id) {
            return Err("Déplacez ou retirez les plans avant de supprimer la piste".into());
        }
        self.tracks.retain(|t| t.id != id);
        Ok(())
    }

    fn move_to_track(&mut self, id: ClipId, target: TrackId, at: u64) -> Result<(), String> {
        let index = self.clip_index(id)?;
        self.pair_free(target, false)?;
        if self.clips[index].linked_audio.is_some() {
            self.pair_free(target, true)?;
        }
        self.move_pose(id, at)?;
        self.clips[index].track = target;
        Ok(())
    }

    /// Une cible explicite ne peut pas emporter une pose d'une autre piste,
    /// même dans un groupe. Les actions par ID non ciblées résolvent la paire.
    fn check_target(&self, target: TrackId, action: &Action) -> Result<(), String> {
        use Action::*;
        self.track(target).ok_or("Piste cible absente")?;
        let id = match *action {
            Group(_)
            | Lock(0 | 1, _)
            | Import(_)
            | Insert(..)
            | Overwrite(..)
            | RippleInsert(..) => return Ok(()),
            Split(id, _)
            | Move(id, _)
            | MoveToTrack(id, ..)
            | Trim(id, ..)
            | RippleTrim(id, ..)
            | EditClipRange { id, .. }
            | Slip(id, _)
            | Speed(id, _)
            | Roll(id, _)
            | Slide(id, _)
            | Remove(id, _)
            | Gain(id, _)
            | Look(id, _)
            | EditEffects(id, _)
            | Opacity(id, _)
            | AudioOffset(id, _)
            | Transition(id, _) => id,
            EditProperty(property, _) => property.owner,
            _ => return Err("Commande indisponible sur cette paire de pistes".into()),
        };
        if self
            .clips
            .iter()
            .any(|c| c.track == target && (c.id == id || c.linked_audio == Some(id)))
        {
            Ok(())
        } else {
            Err("Le plan sélectionné n’appartient pas à la piste cible".into())
        }
    }

    fn title_index(&self, id: ClipId) -> Result<usize, String> {
        self.titles_free()?;
        // Les réglages d'une création groupée ciblent la dernière pose ajoutée.
        self.titles
            .iter()
            .rposition(|t| t.id == id)
            .ok_or_else(|| "Titre introuvable".into())
    }

    fn clip_index(&self, id: ClipId) -> Result<usize, String> {
        let i = self
            .clips
            .iter()
            .position(|c| c.id == id || c.linked_audio == Some(id))
            .ok_or("Plan introuvable")?;
        self.pair_free(self.clips[i].track, false)?;
        if self.clips[i].linked_audio.is_some() {
            self.pair_free(self.clips[i].track, true)?;
        }
        Ok(i)
    }

    fn title_mut(&mut self, id: ClipId) -> Result<&mut Title, String> {
        let i = self.title_index(id)?;
        Ok(&mut self.titles[i])
    }

    fn split_pose(&mut self, id: ClipId, at: u64) -> Result<(), String> {
        let right = ClipId(self.allocate()?);
        if let Some(i) = self.instances.iter().position(|v| v.id == id) {
            self.titles_free()?;
            let mut item = self.instances[i];
            if at <= item.start || at >= item.end {
                return Err("Couper à l’intérieur de l’instance".into());
            }
            item.id = right;
            item.source_in = add(item.source_in, at - item.start)?;
            item.start = at;
            self.instances[i].end = at;
            self.instances.insert(i + 1, item);
        } else if self.titles.iter().any(|t| t.id == id) {
            let i = self.title_index(id)?;
            if self
                .titles
                .iter()
                .any(|t| t.graphic.parent == Some(id) || t.graphic.matte == Some(id))
            {
                return Err(
                    "Détacher les enfants ou les caches avant de couper cette source graphique"
                        .into(),
                );
            }
            self.check_capacity(self.titles[i].bytes())?;
            let mut item = self.titles[i].clone();
            if at <= item.start || at >= item.end {
                return Err("Couper à l’intérieur du titre".into());
            }
            item.id = right;
            // Les deux fragments gardent la courbe y compris ses clés masquées.
            rebase(&mut item.curves, i128::from(at - item.start))?;
            self.remap_keys(&mut item.curves)?;
            item.start = at;
            self.titles[i].end = at;
            self.titles.insert(i + 1, item);
        } else {
            let i = self.clip_index(id)?;
            self.check_capacity(self.clips[i].bytes())?;
            let mut clip = self.clips[i].clone();
            if at <= clip.start || at >= clip.end {
                return Err("Couper à l’intérieur du plan".into());
            }
            clip.id = right;
            if clip.linked_audio.is_some() {
                clip.linked_audio = Some(ClipId(self.allocate()?));
            }
            clip.source_in = add(clip.source_in, at - clip.start)?;
            clip.rebase_keys(i128::from(at - clip.start))?;
            self.remap_keys(&mut clip.curves)?;
            self.remap_effects(&mut clip.look.effects)?;
            clip.start = at;
            self.clips[i].end = at;
            // Le raccord de sortie appartient au fragment de droite.
            self.clips[i].transition = 0;
            self.clips.insert(i + 1, clip);
        }
        Ok(())
    }

    fn edit_clip_range(
        &mut self,
        id: ClipId,
        window: &std::ops::Range<u64>,
        keep: Option<&std::ops::Range<u64>>,
        ripple: bool,
    ) -> Result<(), String> {
        let index = self.clip_index(id)?;
        let clip = &self.clips[index];
        let visible = clip.start.max(window.start)..clip.end.min(window.end);
        if window.end > self.format.frames
            || visible.is_empty()
            || keep.is_some_and(|r| r.is_empty() || r.start < window.start || r.end > window.end)
        {
            return Err("Édition hors de la plage de l’instance".into());
        }
        if keep == Some(&visible) {
            return Ok(());
        }
        // Isoler le fragment sur la copie transactionnelle. Le raccord de
        // sortie reste sur le fragment de droite, les clés gardent leur phase.
        // Une seule entrée d'historique recouvre les coupes et la propagation.
        let start = clip.start;
        if visible.end < clip.end {
            self.split_pose(id, visible.end)?;
        }
        let target = if start < visible.start {
            self.split_pose(id, visible.start)?;
            self.clips[index + 1].id
        } else {
            id
        };
        if let Some(range) = keep {
            self.trim_pose(target, range.start, range.end, ripple)
        } else {
            self.remove_pose(target, ripple)
        }
    }

    fn shift_after(
        &mut self,
        track: TrackId,
        from: u64,
        delta: i128,
        except: ClipId,
    ) -> Result<(), String> {
        if delta == 0 {
            return Ok(());
        }
        let selected = |c: &Clip| c.track == track && c.id != except && c.start >= from;
        if self
            .clips
            .iter()
            .any(|c| selected(c) && c.linked_audio.is_some())
        {
            self.pair_free(track, true)?;
        }
        for c in self.clips.iter_mut().filter(|c| selected(c)) {
            c.start = shift(c.start, delta)?;
            c.end = shift(c.end, delta)?;
        }
        Ok(())
    }

    fn close_duration(&mut self) {
        self.format.frames = self
            .clips
            .iter()
            .map(|c| c.end)
            .chain(self.titles.iter().map(|t| t.end))
            .chain(self.instances.iter().map(|t| t.end))
            .max()
            .unwrap_or_default()
            .max(1);
    }

    fn remove_pose(&mut self, id: ClipId, ripple: bool) -> Result<(), String> {
        if self.titles.iter().any(|t| t.id == id) || self.instances.iter().any(|t| t.id == id) {
            self.titles_free()?;
            let (start, end) = if let Some(i) = self.instances.iter().position(|v| v.id == id) {
                let t = self.instances.remove(i);
                (t.start, t.end)
            } else {
                let i = self.title_index(id)?;
                let t = self.titles.remove(i);
                (t.start, t.end)
            };
            if ripple {
                for title in self.titles.iter_mut().filter(|other| other.start >= end) {
                    shift_title(title, -i128::from(end - start))?;
                }
                for item in self.instances.iter_mut().filter(|other| other.start >= end) {
                    item.start -= end - start;
                    item.end -= end - start;
                }
            }
        } else {
            let i = self.clip_index(id)?;
            let c = self.clips.remove(i);
            if ripple {
                self.shift_after(c.track, c.end, -i128::from(c.end - c.start), c.id)?;
            }
        }
        if ripple {
            self.close_duration();
        }
        Ok(())
    }

    fn trim_pose(&mut self, id: ClipId, start: u64, end: u64, ripple: bool) -> Result<(), String> {
        if start >= end {
            return Err("Le rognage doit conserver au moins une image".into());
        }
        if let Some(i) = self.instances.iter().position(|v| v.id == id) {
            if ripple {
                return Err(
                    "Rognage avec propagation réservé aux plans vidéo et à leur son lié".into(),
                );
            }
            self.titles_free()?;
            let item = &mut self.instances[i];
            item.source_in = shift(item.source_in, i128::from(start) - i128::from(item.start))?;
            item.start = start;
            item.end = end;
        } else if self.titles.iter().any(|t| t.id == id) {
            if ripple {
                return Err(
                    "Rognage avec propagation réservé aux plans vidéo et à leur son lié".into(),
                );
            }
            let t = self.title_mut(id)?;
            rebase(&mut t.curves, i128::from(start) - i128::from(t.start))?;
            t.start = start;
            t.end = end;
        } else {
            let i = self.clip_index(id)?;
            let c = &mut self.clips[i];
            let delta = i128::from(start) - i128::from(c.start);
            c.source_in = shift(c.source_in, delta)?;
            c.rebase_keys(delta)?;
            if ripple {
                let previous_end = c.end;
                let track = c.track;
                let id = c.id;
                c.end = add(c.start, end - start)?;
                let delta = i128::from(c.end) - i128::from(previous_end);
                self.shift_after(track, previous_end, delta, id)?;
                self.close_duration();
                return Ok(());
            }
            c.start = start;
            c.end = end;
        }
        self.format.frames = self.format.frames.max(end);
        Ok(())
    }

    fn move_pose(&mut self, id: ClipId, start: u64) -> Result<(), String> {
        let end = if let Some(i) = self.instances.iter().position(|v| v.id == id) {
            self.titles_free()?;
            let item = &mut self.instances[i];
            item.end = add(start, item.end - item.start)?;
            item.start = start;
            item.end
        } else if self.titles.iter().any(|t| t.id == id) {
            let t = self.title_mut(id)?;
            shift_title(t, i128::from(start) - i128::from(t.start))?;
            t.end
        } else {
            let i = self.clip_index(id)?;
            let c = &mut self.clips[i];
            c.end = add(start, c.end - c.start)?;
            c.start = start;
            c.end
        };
        self.format.frames = self.format.frames.max(end);
        Ok(())
    }

    fn right_neighbor(&self, index: usize) -> Result<usize, String> {
        let start = self.clips[index].end;
        let right = self
            .clips
            .iter()
            .find(|c| c.track == self.clips[index].track && c.start == start)
            .ok_or("Un plan contigu à droite est nécessaire")?;
        self.clip_index(right.id)
    }

    fn set_join(&mut self, left: usize, right: usize, at: u64) -> Result<(), String> {
        if at <= self.clips[left].start || at >= self.clips[right].end {
            return Err("Le raccord doit laisser au moins une image à chaque voisin".into());
        }
        let delta = i128::from(at) - i128::from(self.clips[right].start);
        self.clips[right].source_in = shift(self.clips[right].source_in, delta)
            .map_err(|_| "La source de droite ne contient pas assez d’images en amont")?;
        self.clips[right].rebase_keys(delta)?;
        self.clips[left].end = at;
        self.clips[right].start = at;
        Ok(())
    }

    fn slide_pose(&mut self, id: ClipId, start: u64) -> Result<(), String> {
        let middle = self.clip_index(id)?;
        let clip = &self.clips[middle];
        let left = self
            .clips
            .iter()
            .find(|c| c.track == clip.track && c.end == clip.start)
            .ok_or("Un plan contigu à gauche est nécessaire")?;
        let left = self.clip_index(left.id)?;
        let right = self.right_neighbor(middle)?;
        let end = add(start, clip.end - clip.start)?;
        if start <= self.clips[left].start || end >= self.clips[right].end {
            return Err("Le déplacement doit laisser au moins une image à chaque voisin".into());
        }
        self.clips[middle].start = start;
        self.set_join(middle, right, end)?;
        self.clips[left].end = start;
        Ok(())
    }

    fn relink(&mut self, id: AssetId, asset: &Asset) -> Result<(), String> {
        let old = self
            .assets
            .iter_mut()
            .find(|a| a.id == id)
            .ok_or("Original inconnu")?;
        if old.path.is_none() || asset.path.is_none() {
            return Err("Une source synthétique ne peut être reliée à un fichier".into());
        }
        if old.frames != asset.frames || old.has_audio != asset.has_audio || old.hdr != asset.hdr {
            return Err("La durée, les pistes ou l’espace couleur de l’original diffèrent".into());
        }
        if old.fingerprint.is_some() && old.fingerprint != asset.fingerprint {
            return Err("Le fichier retrouvé ne correspond pas à l’empreinte de l’original".into());
        }
        old.path.clone_from(&asset.path);
        old.fingerprint.clone_from(&asset.fingerprint);
        Ok(())
    }

    fn resize(&mut self, width: u32, height: u32) -> Result<(), String> {
        if !self.titles.is_empty() || !self.compositions.is_empty() {
            self.titles_free()?;
        }
        let sx = f64::from(width) / f64::from(self.format.width);
        let sy = f64::from(height) / f64::from(self.format.height);
        let changes_pan = |c: &&Clip| {
            (sx != 1.0 && (c.look.pan_x != 0.0 || c.curves.contains_key(&PropertyKind::PanX)))
                || (sy != 1.0
                    && (c.look.pan_y != 0.0 || c.curves.contains_key(&PropertyKind::PanY)))
        };
        for c in self.clips.iter().filter(changes_pan) {
            self.pair_free(c.track, false)?;
        }
        for def in &self.compositions {
            for c in def.clips.iter().filter(changes_pan) {
                if def.tracks.iter().any(|t| t.id == c.track && t.locked_video) {
                    return Err("Piste vidéo verrouillée dans une séquence liée".into());
                }
            }
        }
        self.format.width = width;
        self.format.height = height;
        self.format.validate()?;
        for t in self
            .titles
            .iter_mut()
            .chain(self.compositions.iter_mut().flat_map(|c| &mut c.titles))
        {
            t.x *= sx;
            t.y *= sy;
            t.size = (t.size * sx.min(sy)).max(1.0);
            t.graphic.anchor_x *= sx.min(sy);
            t.graphic.anchor_y *= sx.min(sy);
            resize_curves(&mut t.curves, sx, sy);
        }
        for c in self
            .clips
            .iter_mut()
            .chain(self.compositions.iter_mut().flat_map(|d| &mut d.clips))
        {
            c.look.pan_x *= sx;
            c.look.pan_y *= sy;
            resize_curves(&mut c.curves, sx, sy);
        }
        Ok(())
    }

    fn erase_interval(&mut self, track: TrackId, start: u64, end: u64) -> Result<(), String> {
        if self
            .clips
            .iter()
            .any(|c| c.track == track && c.start < end && start < c.end && c.linked_audio.is_some())
        {
            self.pair_free(track, true)?;
        }
        // Un plan traversant les deux bords conserve son identifiant à gauche.
        // La coupe reprend les effets et la phase, et donne un nouveau lien à droite.
        if let Some(c) = self
            .clips
            .iter()
            .find(|c| c.track == track && c.start < start && end < c.end)
        {
            self.split_pose(c.id, end)?;
        }
        self.clips
            .retain(|c| c.track != track || c.start < start || end < c.end);
        for c in self
            .clips
            .iter_mut()
            .filter(|c| c.track == track && c.start < end && start < c.end)
        {
            if c.start < start {
                c.end = start;
            } else {
                c.source_in = add(c.source_in, end - c.start)?;
                c.rebase_keys(i128::from(end - c.start))?;
                c.start = end;
            }
        }
        Ok(())
    }

    fn insert_pose(
        &mut self,
        placement: Placement,
        track: TrackId,
        asset: AssetId,
        start: u64,
        source_in: u64,
        duration: u64,
    ) -> Result<(), String> {
        self.pair_free(track, false)?;
        if duration == 0 {
            return Err("Durée d’insertion nulle".into());
        }
        let end = add(start, duration)?;
        let id = ClipId(self.allocate()?);
        let source = self
            .assets
            .iter()
            .find(|a| a.id == asset)
            .ok_or("Média inconnu")?;
        if add(source_in, duration)? > source.frames {
            return Err("La plage d’insertion dépasse la durée de l’original".into());
        }
        let linked_audio = if source.has_audio {
            self.pair_free(track, true)?;
            Some(ClipId(self.allocate()?))
        } else {
            None
        };
        if self.clips.is_empty() && self.titles.is_empty() && self.instances.is_empty() {
            self.format.frames = end;
        }
        match placement {
            Placement::Free => {}
            Placement::Overwrite => self.erase_interval(track, start, end)?,
            Placement::Ripple => {
                if let Some(c) = self
                    .clips
                    .iter()
                    .find(|c| c.track == track && c.start < start && start < c.end)
                {
                    self.split_pose(c.id, start)?;
                }
                // L'identifiant de la nouvelle pose est déjà réservé mais la
                // pose n'est pas encore présente dans la piste à décaler.
                self.shift_after(track, start, i128::from(duration), id)?;
                if let Some(last) = self.clips.iter().map(|c| c.end).max() {
                    self.format.frames = self.format.frames.max(last);
                }
            }
        }
        self.format.frames = self.format.frames.max(end);
        self.clips.push(Clip {
            speed: Vec::new(),
            track,
            opacity: 1.0,
            audio_offset: 0,
            transition: 0,
            id,
            asset,
            start,
            end,
            source_in,
            linked_audio,
            gain: 1.0,
            look: Default::default(),
            curves: Default::default(),
        });
        Ok(())
    }

    /// Adaptateur des anciennes commandes exprimées en images de séquence.
    fn edit_y(&mut self, id: ClipId, at: u64, action: &Action) -> Result<(), String> {
        let t = &self.titles[self.title_index(id)?];
        on_title(t, at)?;
        let local = i64::try_from(at - t.start).map_err(|_| "Temps de clé hors limites")?;
        let edit = match *action {
            Action::SetKey(_, _, value, mode) => EditProperty::Set(local, value, mode),
            Action::InsertKey(..) => EditProperty::Insert(local),
            Action::ClearKeys(..) => EditProperty::Clear(local),
            Action::RemoveKey(..) => {
                let key = t
                    .curves
                    .get(&PropertyKind::Y)
                    .and_then(|keys| keys.iter().find(|k| k.at == local))
                    .ok_or("Aucune clé à cette image")?;
                EditProperty::Remove(vec![key.id])
            }
            _ => return Err("Commande Y inconnue".into()),
        };
        self.edit_property(
            PropertyRef {
                owner: id,
                kind: PropertyKind::Y,
            },
            &edit,
        )
    }

    pub(crate) fn edit(
        &mut self,
        action: &Action,
        depth: usize,
        budget: &mut usize,
    ) -> Result<(), String> {
        self.edit_targeted(action, depth, budget, None)
    }

    fn edit_targeted(
        &mut self,
        action: &Action,
        depth: usize,
        budget: &mut usize,
        target: Option<TrackId>,
    ) -> Result<(), String> {
        if depth > 16 || *budget == 0 {
            return Err("Groupe de commandes trop complexe".into());
        }
        *budget -= 1;
        if let Some(track) = target {
            self.check_target(track, action)?;
        }
        let track = target.unwrap_or_default();
        use Action::*;
        match *action {
            Group(ref actions) => {
                if actions.len() > *budget {
                    return Err("Groupe de commandes trop volumineux".into());
                }
                for child in actions {
                    self.edit_targeted(child, depth + 1, budget, target)?;
                }
            }
            OnTrack(id, ref child) => self.edit_targeted(child, depth + 1, budget, Some(id))?,
            AddTrack => self.add_track()?,
            RemoveTrack(id) => self.remove_track(id)?,
            SetTrack(value) => self.set_track(value)?,
            MoveToTrack(id, destination, at) => self.move_to_track(id, destination, at)?,
            Transition(id, duration) => {
                let i = self.video_index(id)?;
                self.clips[i].transition = duration;
            }
            Opacity(id, opacity) => {
                let i = self.video_index(id)?;
                self.clips[i].opacity = opacity;
            }
            AudioOffset(id, offset) => {
                let i = self.audio_index(id)?;
                self.clips[i].audio_offset = offset;
            }
            NestSequence => self.nest_sequence()?,
            Nest(ref ids) => self.nest(ids)?,
            DuplicateInstance(id, start) => self.duplicate_instance(id, start)?,
            MakeIndependent(id) => self.independent(id)?,
            InSequence(id, ref action) => self.edit_local(id, action, depth + 1, budget)?,
            Rename(ref text) => {
                if text.len() > 4096 || text.trim().is_empty() {
                    return Err("Nom de projet invalide".into());
                }
                self.name.clone_from(text);
            }
            SetFormat(w, h) => self.resize(w, h)?,
            SelectVariant(size) => self.select_variant(size)?,
            SetFraming(frame, pose) => self.edit_framing(frame, Some(pose))?,
            ClearFraming(frame) => self.edit_framing(frame, None)?,
            DeleteVariant => self.delete_variant()?,
            Lock(part, value) => self.lock(track, part, value)?,
            Import(ref asset) => {
                if asset.path.is_none() {
                    return Err("L’import exige un fichier local".into());
                }
                if asset.bytes() > 72 * 1024 {
                    return Err("Métadonnées de média trop volumineuses".into());
                }
                let mut asset = asset.clone();
                asset.id = AssetId(self.allocate()?);
                self.assets.push(asset);
            }
            Relink(id, ref asset) => self.relink(id, asset)?,
            Insert(asset, start, source_in, duration) => {
                self.insert_pose(Placement::Free, track, asset, start, source_in, duration)?
            }
            Overwrite(asset, start, source_in, duration) => self.insert_pose(
                Placement::Overwrite,
                track,
                asset,
                start,
                source_in,
                duration,
            )?,
            RippleInsert(asset, start, source_in, duration) => {
                self.insert_pose(Placement::Ripple, track, asset, start, source_in, duration)?
            }
            Split(id, at) => self.split_pose(id, at)?,
            Move(id, start) => self.move_pose(id, start)?,
            Trim(id, start, end) => self.trim_pose(id, start, end, false)?,
            RippleTrim(id, start, end) => self.trim_pose(id, start, end, true)?,
            EditClipRange {
                id,
                ref window,
                ref keep,
                ripple,
            } => self.edit_clip_range(id, window, keep.as_ref(), ripple)?,
            Roll(id, at) => {
                let left = self.clip_index(id)?;
                let right = self.right_neighbor(left)?;
                self.set_join(left, right, at)?;
            }
            Slide(id, start) => self.slide_pose(id, start)?,
            Speed(id, ref keys) => {
                let i = self.clip_index(id)?;
                if keys.len() > crate::MAX_SPEED_KEYS {
                    return Err("Au plus 256 clés de vitesse par plan".into());
                }
                self.clips[i].speed.clone_from(keys);
                self.clips[i].check_speed()?;
            }
            Slip(id, source_in) => {
                let i = self.clip_index(id)?;
                self.clips[i].source_in = source_in;
            }
            Remove(id, ripple) => self.remove_pose(id, ripple)?,
            EditEffects(id, edit) => self.edit_effects(id, edit)?,
            Look(id, mut look) => {
                let i = self.video_index(id)?;
                look.validate()?;
                let before = self.clips[i].look;
                let sound_change = (before.audio_in, before.audio_out)
                    != (look.audio_in, look.audio_out)
                    || ((look.audio_in > 0 || look.audio_out > 0)
                        && (before.start, before.end) != (look.start, look.end));
                if sound_change {
                    self.audio_index(id)?;
                }
                // Un ancien réglage ne contient aucune pile. Son application
                // ne retire pas les effets ajoutés séparément sur ce plan.
                if look.effects.is_empty() {
                    look.effects = before.effects;
                } else if look.effects != before.effects {
                    self.remap_effects(&mut look.effects)?;
                }
                self.clips[i].look = look;
            }
            Gain(id, gain) => {
                if let Some(i) = self.instances.iter().position(|v| v.id == id) {
                    self.titles_free()?;
                    if !(0.0..=1.0).contains(&gain) {
                        return Err("Gain d’instance en dehors de la plage 0–1".into());
                    }
                    self.instances[i].gain = gain;
                } else {
                    let i = self.audio_index(id)?;
                    self.clips[i].gain = gain;
                }
            }
            AddTitle(ref text, start, end) => {
                if text.len() > 8192 {
                    return Err("Texte du titre trop long".into());
                }
                if start >= end {
                    return Err("Durée du titre invalide".into());
                }
                self.titles_free()?;
                let id = ClipId(self.allocate()?);
                self.format.frames = self.format.frames.max(end);
                self.titles
                    .push(Title::new(id, text.clone(), start, end, self.format));
            }
            Text(id, ref text) => {
                if text.len() > 8192 {
                    return Err("Texte du titre trop long".into());
                }
                self.title_mut(id)?.text.clone_from(text);
            }
            Graphic(id, graphic) => {
                let t = self.title_mut(id)?;
                graphic.validate()?;
                t.graphic = graphic;
            }
            Style(id, x, size, opacity) => {
                let t = self.title_mut(id)?;
                t.x = x;
                t.size = size;
                t.opacity = opacity;
            }
            SetY(id, y) => self.title_mut(id)?.y = y,
            EditProperty(target, ref edit) => self.edit_property(target, edit)?,
            SetKey(id, at, ..) | InsertKey(id, at) | RemoveKey(id, at) | ClearKeys(id, at) => {
                self.edit_y(id, at, action)?;
            }
        }
        if self.clips.len() > MAX_ITEMS
            || self.assets.len() > MAX_ITEMS
            || self.titles.len() > MAX_TITLES
        {
            return Err("Capacité du projet dépassée".into());
        }
        Ok(())
    }
}
