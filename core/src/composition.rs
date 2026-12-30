//! Les définitions et leurs instances appartiennent au même document.
//! Temps local = entrée source + (temps parent − début de l'instance).
use crate::project::{MAX_EXACT, MAX_ITEMS, MAX_TITLES};
use crate::relations::has_links;
use crate::{
    Action, Asset, AssetId, Clip, ClipId, GraphicKind, KeyId, Layer, Project, SequenceId, Title,
    TitleRelations, Track, validate_dag,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const MAX_DEFINITIONS: usize = 1024;
pub(crate) const MAX_DEPTH: usize = 16;
pub(crate) const MAX_VISITS: usize = 65_536;
const MAX_DRAW_BYTES: usize = 16 * 1024 * 1024;
const MAX_PROJECT_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Composition {
    pub id: SequenceId,
    pub name: String,
    pub frames: u64,
    /// Les groupes graphiques conservent une liste de pistes vide.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<Track>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clips: Vec<Clip>,
    pub titles: Vec<Title>,
    pub instances: Vec<Instance>,
}

fn unity() -> f64 {
    1.0
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Instance {
    pub id: ClipId,
    pub composition: SequenceId,
    pub start: u64,
    pub end: u64,
    pub source_in: u64,
    #[serde(default = "unity")]
    pub gain: f64,
}

impl Instance {
    pub fn local_frame(&self, frame: u64) -> Option<u64> {
        if frame >= self.end {
            return None;
        }
        self.source_in.checked_add(frame.checked_sub(self.start)?)
    }

    pub fn parent_frame(&self, local: u64) -> Option<u64> {
        self.start
            .checked_add(local.checked_sub(self.source_in)?)
            .filter(|&n| n < self.end)
    }
}

impl Asset {
    pub(crate) fn bytes(&self) -> usize {
        size_of::<Self>()
            + self.name.len()
            + self.path.as_ref().map_or(0, |p| p.as_os_str().len())
            + self.fingerprint.as_ref().map_or(0, String::len)
    }
}

impl Composition {
    pub(crate) fn bytes(&self) -> usize {
        size_of::<Self>()
            + self.name.len()
            + self.tracks.len() * size_of::<Track>()
            + self.clips.iter().map(Clip::bytes).sum::<usize>()
            + self.titles.iter().map(Title::bytes).sum::<usize>()
            + self.instances.len() * size_of::<Instance>()
    }
}

#[derive(Default, Clone, Copy)]
struct Work {
    visits: usize,
    bytes: usize,
}

impl Work {
    fn reserve(&mut self, visits: usize, bytes: usize) -> Result<(), String> {
        if visits > MAX_VISITS - self.visits || bytes > MAX_DRAW_BYTES - self.bytes {
            return Err("Trop de calques après développement des compositions".into());
        }
        self.visits += visits;
        self.bytes += bytes;
        Ok(())
    }

    fn relations<'a>(&mut self, titles: &'a [Title]) -> Result<Option<TitleRelations<'a>>, String> {
        if !has_links(titles) {
            return Ok(None);
        }
        let relations = TitleRelations::new(titles)?;
        // Une forme partagée est matérialisée une fois par cible, même si
        // plusieurs cibles demandent le même cache au même instant.
        for matte in relations.matte_sources() {
            self.reserve(1, size_of::<Layer>() + matte.text.len())?;
        }
        Ok(Some(relations))
    }

    /// Une définition peut être instanciée plusieurs fois. Calculer le coût
    /// de l'arbre déplié sans jamais matérialiser cet arbre.
    fn estimate(
        instances: &[Instance],
        titles: &[Title],
        defs: &BTreeMap<SequenceId, &Composition>,
        memo: &mut BTreeMap<SequenceId, Work>,
    ) -> Result<Self, String> {
        let mut sum = Self::default();
        sum.reserve(
            instances.len() + titles.len(),
            titles.iter().map(|t| t.text.len()).sum(),
        )?;
        if let Some(relations) = sum.relations(titles)? {
            relations.validate_positions()?;
        }
        for instance in instances {
            let id = instance.composition;
            let cost = if let Some(work) = memo.get(&id) {
                *work
            } else {
                let child = defs.get(&id).ok_or("Définition inconnue")?;
                let work = Self::estimate(&child.instances, &child.titles, defs, memo)?;
                memo.insert(id, work);
                work
            };
            sum.reserve(cost.visits, cost.bytes)?;
        }
        Ok(sum)
    }
}

impl Project {
    pub fn composition(&self, id: SequenceId) -> Option<&Composition> {
        self.compositions.iter().find(|c| c.id == id)
    }

    /// Nombre d'occurrences dans le montage, y compris via des parents partagés.
    pub fn instance_count(&self, id: SequenceId) -> usize {
        let mut stack = vec![self.instances.iter()];
        let mut count = 0;
        for _ in 0..2 * MAX_VISITS + 1 {
            let Some(top) = stack.last_mut() else {
                break;
            };
            let Some(item) = top.next() else {
                stack.pop();
                continue;
            };
            if item.composition == id {
                count += 1;
            } else if stack.len() < MAX_DEPTH
                && let Some(child) = self.composition(item.composition)
            {
                stack.push(child.instances.iter());
            }
        }
        count
    }

    pub(crate) fn check_capacity(&self, extra_bytes: usize) -> Result<(), String> {
        if self.compositions.len() > MAX_DEFINITIONS || self.instances.len() > MAX_TITLES {
            return Err("Trop de compositions ou d’instances".into());
        }
        let bytes = self.assets.iter().map(Asset::bytes).sum::<usize>()
            + self.tracks.len() * size_of::<crate::Track>()
            + self
                .variants
                .iter()
                .map(crate::Variant::bytes)
                .sum::<usize>()
            + self.clips.iter().map(Clip::bytes).sum::<usize>()
            + self.instances.len() * size_of::<Instance>()
            + self.titles.iter().map(Title::bytes).sum::<usize>()
            + self
                .compositions
                .iter()
                .map(Composition::bytes)
                .sum::<usize>();
        if bytes > MAX_PROJECT_BYTES.saturating_sub(extra_bytes) || extra_bytes > MAX_PROJECT_BYTES
        {
            return Err("Budget mémoire du document dépassé".into());
        }
        Ok(())
    }

    pub(crate) fn validate_graph(
        &self,
        assets: &BTreeMap<AssetId, &Asset>,
        poses: &mut BTreeSet<ClipId>,
    ) -> Result<(), String> {
        self.check_capacity(0)?;
        let mut definitions = BTreeMap::new();
        let mut titles = self.titles.len();
        let mut instances = self.instances.len();
        let mut clips = self.clips.len();
        for c in &self.compositions {
            if c.id == self.sequence
                || c.id.0 == 0
                || c.id.0 >= self.next_id
                || c.frames == 0
                || c.frames > MAX_EXACT
                || c.name.trim().is_empty()
                || c.name.len() > 4096
                || definitions.insert(c.id, c).is_some()
            {
                return Err("Définition de composition invalide ou dupliquée".into());
            }
            titles += c.titles.len();
            instances += c.instances.len();
            clips += c.clips.len();
            if clips > MAX_ITEMS {
                return Err("Trop de plans dans les séquences".into());
            }
            if !c.tracks.is_empty() || !c.clips.is_empty() {
                let view = self.root_view().child(c, 0, 0);
                view.format.validate()?;
                view.validate_clips(assets, self.next_id, poses)?;
            }
        }
        if titles > MAX_TITLES || instances > MAX_TITLES {
            return Err("Trop de calques dans les compositions".into());
        }
        let mut edges = Vec::with_capacity(instances);
        let mut keys = BTreeSet::<KeyId>::new();
        let mut effects = BTreeSet::new();
        for clip in self.all_clips() {
            crate::property::validate_curves(&clip.curves, false, self.next_id, &mut keys)?;
            for effect in &clip.look.effects {
                if effect.id.0 >= self.next_id || !effects.insert(effect.id) {
                    return Err("Identifiant d’effet invalide ou dupliqué".into());
                }
            }
        }
        let root = (
            self.sequence,
            self.format.frames,
            &self.titles,
            &self.instances,
        );
        for (parent, duration, layers, placed) in std::iter::once(root).chain(
            self.compositions
                .iter()
                .map(|c| (c.id, c.frames, &c.titles, &c.instances)),
        ) {
            for t in layers {
                t.validate_layer(duration, self.next_id, poses, &mut keys)?;
            }
            for item in placed {
                let target = definitions
                    .get(&item.composition)
                    .ok_or("Composition liée introuvable")?;
                if item.id.0 == 0
                    || item.id.0 >= self.next_id
                    || !poses.insert(item.id)
                    || item.start >= item.end
                    || !(0.0..=1.0).contains(&item.gain)
                    || item.end > duration
                    || item
                        .source_in
                        .checked_add(item.end - item.start)
                        .is_none_or(|n| n > target.frames)
                {
                    return Err("Identité ou bornes d’instance incorrectes".into());
                }
                edges.push((parent, item.composition));
            }
        }
        self.validate_variants(&mut keys)?;
        validate_dag(&edges, MAX_DEPTH)?;
        let mut memo = BTreeMap::new();
        Work::estimate(&self.instances, &self.titles, &definitions, &mut memo)?;
        for c in &self.compositions {
            if !memo.contains_key(&c.id) {
                let cost = Work::estimate(&c.instances, &c.titles, &definitions, &mut memo)?;
                memo.insert(c.id, cost);
            }
        }
        Ok(())
    }

    pub(crate) fn layers_at(&self, frame: u64) -> Result<Vec<Layer>, String> {
        let mut layers = Vec::new();
        self.flatten(
            (&self.instances, &self.titles),
            frame,
            1,
            &mut Work::default(),
            &mut layers,
        )?;
        Ok(layers)
    }

    fn flatten(
        &self,
        (instances, titles): (&[Instance], &[Title]),
        frame: u64,
        depth: usize,
        work: &mut Work,
        layers: &mut Vec<Layer>,
    ) -> Result<(), String> {
        if depth > MAX_DEPTH {
            return Err("Imbrication trop profonde ou cyclique".into());
        }
        work.reserve(instances.len() + titles.len(), 0)?;
        for item in instances {
            if let Some(local) = item.local_frame(frame) {
                let child = self
                    .composition(item.composition)
                    .ok_or("Composition liée absente")?;
                if local >= child.frames {
                    return Err("Image hors de la composition".into());
                }
                self.flatten(
                    (&child.instances, &child.titles),
                    local,
                    depth + 1,
                    work,
                    layers,
                )?;
            }
        }
        let links = work.relations(titles)?;
        for (i, title) in titles.iter().enumerate() {
            if !(title.start..title.end).contains(&frame) || title.graphic.kind == GraphicKind::Null
            {
                continue;
            }
            work.reserve(0, title.text.len())?;
            if let Some(relations) = &links {
                if let Some(layer) = relations.resolve(i, frame)? {
                    layers.push(layer);
                }
            } else {
                layers.push(title.projected(frame)?);
            }
        }
        Ok(())
    }

    pub(crate) fn nest_sequence(&mut self) -> Result<(), String> {
        self.titles_free()?;
        if self.clips.is_empty() && self.titles.is_empty() && self.instances.is_empty() {
            return Err("La séquence principale est vide".into());
        }
        if self.compositions.len() >= MAX_DEFINITIONS {
            return Err("Trop de définitions".into());
        }
        if self.locked[0]
            || self.locked[1]
            || self.tracks.iter().any(|t| t.locked_audio || t.locked_video)
        {
            return Err("Déverrouillez les pistes avant de regrouper la séquence".into());
        }
        let composition = self.allocate_sequence()?;
        let id = ClipId(self.allocate()?);
        let frames = self.format.frames;
        // Conserver l'origine zéro, les vides, les réserves de fondu et les
        // sons décalés. La nouvelle racine reprend une paire de pistes libre.
        self.clips.sort_by_key(|c| (c.track, c.start));
        self.compositions.push(Composition {
            id: composition,
            name: format!("Séquence {}", self.compositions.len() + 1),
            frames,
            tracks: std::mem::replace(&mut self.tracks, vec![Track::default()]),
            clips: std::mem::take(&mut self.clips),
            titles: std::mem::take(&mut self.titles),
            instances: std::mem::take(&mut self.instances),
        });
        self.instances.push(Instance {
            id,
            composition,
            start: 0,
            end: frames,
            source_in: 0,
            gain: 1.,
        });
        Ok(())
    }

    pub(crate) fn nest(&mut self, ids: &[ClipId]) -> Result<(), String> {
        self.titles_free()?;
        if ids.is_empty()
            || ids.len() > self.titles.len() + self.instances.len()
            || self.compositions.len() >= MAX_DEFINITIONS
        {
            return Err("Sélection ou nombre de compositions invalide".into());
        }
        let selected: BTreeSet<_> = ids.iter().copied().collect();
        if selected.len() != ids.len() {
            return Err("Élément sélectionné en double".into());
        }
        // Les instances précèdent les titres. Le groupe remplace la première
        // instance sélectionnée ou, sans instance, se place juste avant les titres.
        let position = self
            .instances
            .iter()
            .position(|v| selected.contains(&v.id))
            .unwrap_or(self.instances.len());
        let links = has_links(&self.titles)
            .then(|| TitleRelations::new(&self.titles))
            .transpose()?;
        // Union des intervalles des calques qui précèdent la sélection.
        // Chaque intervalle inséré est fusionné au plus une fois.
        let mut barriers = BTreeMap::<u64, u64>::new();
        let (mut start, mut end) = (u64::MAX, 0);
        let mut found = 0;
        for (id, a, b, printed) in self
            .instances
            .iter()
            .skip(position)
            .map(|v| (v.id, v.start, v.end, true))
            .chain(self.titles.iter().enumerate().map(|(i, v)| {
                let printed = links
                    .as_ref()
                    .map_or(v.graphic.kind != GraphicKind::Null, |r| r.printed(i));
                (v.id, v.start, v.end, printed)
            }))
        {
            if selected.contains(&id) {
                if printed && barriers.range(..b).next_back().is_some_and(|(_, &e)| a < e) {
                    return Err("Le regroupement inverserait deux calques visibles ensemble".into());
                }
                start = start.min(a);
                end = end.max(b);
                found += 1;
            } else if printed {
                let (mut start, mut end) = (a, b);
                while let Some((&s, &e)) = barriers.range(..=end).next_back() {
                    if e < start {
                        break;
                    }
                    barriers.remove(&s);
                    start = start.min(s);
                    end = end.max(e);
                }
                barriers.insert(start, end);
            }
        }
        if found != ids.len() {
            return Err("Sélection de composition introuvable".into());
        }
        let mut titles: Vec<_> = self
            .titles
            .extract_if(.., |t| selected.contains(&t.id))
            .collect();
        let mut instances: Vec<_> = self
            .instances
            .extract_if(.., |t| selected.contains(&t.id))
            .collect();
        // Une clé temporairement masquée par un trim peut précéder le groupe.
        // Préserver ce préroulage et compenser avec l'entrée de l'instance.
        let origin = titles
            .iter()
            .flat_map(|t| {
                t.curves.values().filter_map(move |keys| {
                    keys.first().map(|k| t.start.saturating_add_signed(k.at))
                })
            })
            .fold(start, u64::min);
        for t in &mut titles {
            t.start -= origin;
            t.end -= origin;
        }
        for item in &mut instances {
            item.start -= origin;
            item.end -= origin;
        }
        let composition = self.allocate_sequence()?;
        let id = ClipId(self.allocate()?);
        self.compositions.push(Composition {
            id: composition,
            name: format!("Composition {}", self.compositions.len() + 1),
            frames: end - origin,
            tracks: Vec::new(),
            clips: Vec::new(),
            titles,
            instances,
        });
        self.instances.insert(
            position,
            Instance {
                id,
                composition,
                start,
                end,
                source_in: start - origin,
                gain: 1.0,
            },
        );
        Ok(())
    }

    pub(crate) fn duplicate_instance(&mut self, id: ClipId, start: u64) -> Result<(), String> {
        self.titles_free()?;
        if self.instances.len() >= MAX_TITLES {
            return Err("Trop d’instances".into());
        }
        let mut item = *self
            .instances
            .iter()
            .find(|item| item.id == id)
            .ok_or("Instance introuvable")?;
        item.id = ClipId(self.allocate()?);
        item.end = start
            .checked_add(item.end - item.start)
            .ok_or("Durée hors limites")?;
        item.start = start;
        self.format.frames = self.format.frames.max(item.end);
        self.instances.push(item);
        Ok(())
    }

    pub(crate) fn independent(&mut self, id: ClipId) -> Result<(), String> {
        self.titles_free()?;
        let position = self
            .instances
            .iter()
            .position(|v| v.id == id)
            .ok_or("Instance introuvable")?;
        let root = self.instances[position].composition;
        let mut stack = vec![root];
        let mut mapping = BTreeMap::new();
        let mut extra = 0;
        while let Some(node) = stack.pop() {
            if mapping.contains_key(&node) {
                continue;
            }
            if self.compositions.len() + mapping.len() >= MAX_DEFINITIONS {
                return Err("Trop de définitions".into());
            }
            let original = self.composition(node).ok_or("Définition introuvable")?;
            extra += original.bytes();
            stack.extend(original.instances.iter().map(|v| v.composition));
            mapping.insert(node, self.allocate_sequence()?);
        }
        self.check_capacity(extra)?;
        for (&old, &new) in &mapping {
            let mut def = self
                .composition(old)
                .ok_or("Définition introuvable")?
                .clone();
            def.id = new;
            if old == root {
                def.name.push_str(" · Copie");
            }
            let mut tracks = BTreeMap::new();
            for track in &mut def.tracks {
                let old = track.id;
                if old != crate::TrackId(1) {
                    track.id = crate::TrackId(self.allocate()?);
                }
                tracks.insert(old, track.id);
            }
            for clip in &mut def.clips {
                clip.id = ClipId(self.allocate()?);
                if clip.linked_audio.is_some() {
                    clip.linked_audio = Some(ClipId(self.allocate()?));
                }
                clip.track = *tracks
                    .get(&clip.track)
                    .ok_or("Piste absente dans la copie")?;
                self.remap_keys(&mut clip.curves)?;
                self.remap_effects(&mut clip.look.effects)?;
            }
            def.clips.sort_by_key(|c| (c.track, c.start));
            let mut ids = BTreeMap::new();
            for title in &mut def.titles {
                let fresh = ClipId(self.allocate()?);
                ids.insert(title.id, fresh);
                title.id = fresh;
                self.remap_keys(&mut title.curves)?;
            }
            // Les références locales peuvent désigner une pose située plus
            // loin dans l'ordre de composition. Résoudre après l'allocation.
            for title in &mut def.titles {
                let g = &mut title.graphic;
                for link in [&mut g.parent, &mut g.matte].into_iter().flatten() {
                    *link = *ids
                        .get(link)
                        .ok_or("Relation de calque absente dans la copie")?;
                }
            }
            for child in &mut def.instances {
                child.id = ClipId(self.allocate()?);
                child.composition = *mapping
                    .get(&child.composition)
                    .ok_or("Lien interne introuvable")?;
            }
            self.compositions.push(def);
        }
        self.instances[position].composition = *mapping.get(&root).ok_or("Copie incomplète")?;
        Ok(())
    }

    pub(crate) fn edit_local(
        &mut self,
        id: SequenceId,
        action: &Action,
        depth: usize,
        budget: &mut usize,
    ) -> Result<(), String> {
        self.titles_free()?;
        let i = self
            .compositions
            .iter()
            .position(|c| c.id == id)
            .ok_or("Composition introuvable")?;
        action.local_only(depth, !self.compositions[i].tracks.is_empty())?;
        // Même moteur de commandes. Échanger les vecteurs dans la copie
        // transactionnelle évite la duplication d'un modèle de composition.
        let swap = |p: &mut Project| {
            let local = &mut p.compositions[i];
            std::mem::swap(&mut p.tracks, &mut local.tracks);
            std::mem::swap(&mut p.clips, &mut local.clips);
            std::mem::swap(&mut p.titles, &mut local.titles);
            std::mem::swap(&mut p.instances, &mut local.instances);
        };
        let duration = self.format.frames;
        let locked = self.locked;
        self.format.frames = self.compositions[i].frames;
        swap(self);
        if let Some(first) = self.tracks.first() {
            self.locked = [first.locked_video, first.locked_audio, false];
        }
        let result = self.edit(action, depth, budget);
        self.clips.sort_by_key(|c| (c.track, c.start));
        swap(self);
        self.locked = locked;
        self.format.frames = duration;
        result
    }
}

impl Action {
    fn local_only(&self, depth: usize, audiovisual: bool) -> Result<(), String> {
        if depth > 16 {
            return Err("Groupe de commandes trop profond".into());
        }
        use Action::*;
        match self {
            Group(actions) => {
                for action in actions {
                    action.local_only(depth + 1, audiovisual)?;
                }
                Ok(())
            }
            OnTrack(_, action) if audiovisual => action.local_only(depth + 1, true),
            AddTrack
            | RemoveTrack(_)
            | SetTrack(_)
            | Lock(0 | 1, _)
            | MoveToTrack(..)
            | Insert(..)
            | Overwrite(..)
            | RippleInsert(..)
            | RippleTrim(..)
            | EditClipRange { .. }
            | Slip(..)
            | Speed(..)
            | Roll(..)
            | Slide(..)
            | Gain(..)
            | AudioOffset(..)
            | Transition(..)
            | Opacity(..)
            | Look(..)
            | EditEffects(..)
                if audiovisual =>
            {
                Ok(())
            }
            Nest(_)
            | DuplicateInstance(..)
            | MakeIndependent(_)
            | Remove(..)
            | Split(..)
            | Move(..)
            | Trim(..)
            | AddTitle(..)
            | Text(..)
            | Graphic(..)
            | Style(..)
            | EditProperty(..)
            | SetY(..)
            | SetKey(..)
            | InsertKey(..)
            | RemoveKey(..)
            | ClearKeys(..) => Ok(()),
            _ => Err("Commande indisponible dans cette composition".into()),
        }
    }
}

impl Title {
    fn validate_layer(
        &self,
        duration: u64,
        next: u64,
        poses: &mut BTreeSet<ClipId>,
        keys: &mut BTreeSet<KeyId>,
    ) -> Result<(), String> {
        let coord = |v: f64| v.is_finite() && v.abs() <= 1e7;
        if self.id.0 == 0
            || self.id.0 >= next
            || !poses.insert(self.id)
            || self.start >= self.end
            || self.end > duration
            || self.text.len() > 8192
            || !coord(self.x)
            || !coord(self.y)
            || !(1.0..=2048.0).contains(&self.size)
            || !(0.0..=1.0).contains(&self.opacity)
        {
            return Err("Titre invalide ou hors limites".into());
        }
        self.graphic.validate()?;
        crate::property::validate_curves(&self.curves, true, next, keys)
    }
}
