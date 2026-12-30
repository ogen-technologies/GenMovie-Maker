use crate::{
    Asset, AssetId, Clip, ClipId, Format, FramePlan, Key, KeyId, Mode, Project, ProjectId,
    PropertyKind, SequenceId, Title,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::hash::{BuildHasher, RandomState};

pub const PROJECT_SCHEMA: u32 = 7;
pub(crate) const MAX_ITEMS: usize = 100_000;
pub(crate) const MAX_TITLES: usize = 16_384;
pub(crate) const MAX_EXACT: u64 = (1 << 53) - 1;

/// Tri topologique itératif. L'entrée contient les liens (parent, enfant).
/// Les séquences sans arête sont validées avec leur document.
pub fn validate_dag(edges: &[(SequenceId, SequenceId)], max_depth: usize) -> Result<(), String> {
    if edges.len() > MAX_ITEMS {
        return Err("Trop de liens de composition".into());
    }
    let mut children = BTreeMap::<SequenceId, Vec<SequenceId>>::new();
    let mut incoming = BTreeMap::<SequenceId, usize>::new();
    for &(parent, child) in edges {
        if parent.0 == 0 || child.0 == 0 {
            return Err("Séquence absente".into());
        }
        children.entry(parent).or_default().push(child);
        incoming.entry(parent).or_default();
        *incoming.entry(child).or_default() += 1;
    }
    let mut ready: VecDeque<_> = incoming
        .iter()
        .filter(|(_, count)| **count == 0)
        .map(|(&id, _)| (id, 1usize))
        .collect();
    let mut seen = 0;
    while let Some((id, depth)) = ready.pop_front() {
        if depth > max_depth {
            return Err("Imbrication trop profonde".into());
        }
        seen += 1;
        if let Some(nodes) = children.get(&id) {
            for next in nodes {
                let count = incoming.get_mut(next).ok_or("Séquence inconnue")?;
                *count -= 1;
                // La file FIFO visite chaque niveau avant le suivant.
                if *count == 0 {
                    ready.push_back((*next, depth + 1));
                }
            }
        }
    }
    if seen != incoming.len() {
        return Err("Cycle de compositions interdit".into());
    }
    Ok(())
}

impl Format {
    pub(crate) fn validate_dimensions(width: u32, height: u32) -> Result<(), String> {
        if !(1..=8192).contains(&width)
            || !(1..=8192).contains(&height)
            || u64::from(width) * u64::from(height) > 16_777_216
        {
            return Err("Dimensions hors limites de rendu".into());
        }
        Ok(())
    }

    pub fn validate(&self) -> Result<(), String> {
        Self::validate_dimensions(self.width, self.height)?;
        let [n, d] = self.fps;
        if d == 0 || n < d || u64::from(n) > 240 * u64::from(d) || self.audio_hz != 48000 {
            return Err("Cadence attendue de 1 à 240 i/s et son 48 kHz".into());
        }
        if self.frames == 0 || self.frames > MAX_EXACT {
            return Err("Durée de séquence hors limites".into());
        }
        self.sample_at(self.frames)?;
        self.time_at(self.frames)?;
        Ok(())
    }
}

impl Title {
    pub(crate) fn new(id: ClipId, text: String, start: u64, end: u64, fmt: Format) -> Self {
        Self {
            id,
            text,
            graphic: Default::default(),
            start,
            end,
            x: f64::from(fmt.width) / 2.0,
            y: f64::from(fmt.height) / 2.0,
            size: (134.0 * f64::from(fmt.height) / 1080.0).max(1.0),
            opacity: 1.0,
            curves: BTreeMap::new(),
        }
    }
}

impl Project {
    pub fn empty() -> Self {
        Self {
            schema: PROJECT_SCHEMA,
            id: ProjectId(RandomState::new().hash_one("GenMovie") % MAX_EXACT + 1),
            sequence: SequenceId(1),
            name: "Sans titre".into(),
            revision: 0,
            next_id: 1,
            format: Format::default(),
            variants: Vec::new(),
            active_variant: None,
            assets: Vec::new(),
            tracks: vec![crate::Track::default()],
            clips: Vec::new(),
            titles: Vec::new(),
            compositions: Vec::new(),
            instances: Vec::new(),
            locked: [false; 3],
        }
    }

    /// Démo synthétique intégrée, indépendante des fichiers de passation.
    pub fn demo() -> Self {
        let mut project = Self {
            name: "Horizon".into(),
            next_id: 10,
            ..Self::empty()
        };
        for (i, name) in ["Crêtes du soir", "Haute mer"].into_iter().enumerate() {
            let i = i as u64;
            let asset = AssetId(i + 1);
            project.assets.push(Asset {
                id: asset,
                name: name.into(),
                path: None,
                frames: 125,
                has_audio: true,
                hdr: false,
                fingerprint: None,
            });
            project.clips.push(Clip {
                speed: Vec::new(),
                track: crate::TrackId(1),
                opacity: 1.0,
                audio_offset: 0,
                transition: 0,
                id: ClipId(i * 2 + 3),
                asset,
                start: i * 100,
                end: (i + 1) * 100,
                source_in: i * 10,
                linked_audio: Some(ClipId(i * 2 + 4)),
                gain: 1.0,
                look: Default::default(),
                curves: BTreeMap::new(),
            });
        }
        let mut title = Title::new(ClipId(7), "HORIZON".into(), 0, 200, project.format);
        title.curves.insert(
            PropertyKind::Y,
            vec![
                Key {
                    id: KeyId(8),
                    at: 25,
                    value: 810.0,
                    mode: Mode::Smooth,
                },
                Key {
                    id: KeyId(9),
                    at: 75,
                    value: 324.0,
                    mode: Mode::Hold,
                },
            ],
        );
        project.titles.push(title);
        project
    }

    /// Même montage et même son que Horizon, avec les sept propriétés animées.
    pub fn motion() -> Self {
        use PropertyKind::*;
        let mut project = Self::demo();
        project.name = "Mouvement".into();
        for (kind, a, b) in [
            (X, 720.0, 1200.0),
            (Size, 100.0, 160.0),
            (Opacity, 0.6, 1.0),
            (PanX, -48.0, 48.0),
            (PanY, 24.0, -24.0),
            (Zoom, 1.0, 1.2),
        ] {
            let curves = if kind.for_title() {
                &mut project.titles[0].curves
            } else {
                &mut project.clips[0].curves
            };
            let id = project.next_id;
            project.next_id += 2;
            curves.insert(
                kind,
                vec![
                    Key {
                        id: KeyId(id),
                        at: 25,
                        value: a,
                        mode: Mode::Smooth,
                    },
                    Key {
                        id: KeyId(id + 1),
                        at: 75,
                        value: b,
                        mode: Mode::Hold,
                    },
                ],
            );
        }
        project
    }

    pub fn track(&self, id: crate::TrackId) -> Option<&crate::Track> {
        self.tracks.iter().find(|t| t.id == id)
    }

    /// Raccord en fondu sur V1, deuxième plan translucide et son retardé de 5 ms.
    pub fn multitrack() -> Self {
        let mut p = Self::demo();
        p.name = "Superposition".into();
        p.tracks.push(crate::Track {
            id: crate::TrackId(2),
            ..Default::default()
        });
        p.clips[0].transition = 12;
        p.clips.push(Clip {
            speed: Vec::new(),
            id: ClipId(10),
            track: crate::TrackId(2),
            opacity: 0.45,
            audio_offset: 240,
            transition: 0,
            asset: AssetId(2),
            start: 40,
            end: 140,
            source_in: 5,
            linked_audio: Some(ClipId(11)),
            gain: 0.5,
            look: Default::default(),
            curves: BTreeMap::new(),
        });
        p.next_id = 12;
        p
    }

    /// Deux déclinaisons du même montage. Le carré reste centré.
    pub fn portrait() -> Self {
        use crate::{CropKey, Framing, Variant};

        let mut p = Self::multitrack();
        p.name = "Portrait".into();
        p.titles[0].text = "CAP".into();
        let key = |id, frame, x, zoom| CropKey {
            id: KeyId(id),
            frame,
            pose: Framing { x, y: 0.5, zoom },
        };
        let portrait = Variant {
            id: SequenceId(12),
            source: p.sequence,
            width: 1080,
            height: 1920,
            keys: vec![key(13, 25, 0.45, 1.), key(14, 75, 0.55, 1.2)],
        };
        let square = Variant {
            id: SequenceId(15),
            source: p.sequence,
            width: 1080,
            height: 1080,
            keys: vec![],
        };
        p.active_variant = Some(portrait.id);
        p.variants = vec![portrait, square];
        p.next_id = 16;
        p
    }

    pub(crate) fn allocate(&mut self) -> Result<u64, String> {
        let id = self.next_id;
        self.next_id = id.checked_add(1).ok_or("Identifiants épuisés")?;
        Ok(id)
    }

    pub(crate) fn allocate_sequence(&mut self) -> Result<SequenceId, String> {
        // La séquence principale existe avant le premier identifiant alloué.
        if self.next_id == self.sequence.0 {
            self.allocate()?;
        }
        Ok(SequenceId(self.allocate()?))
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema != PROJECT_SCHEMA {
            return Err("Version de projet non prise en charge".into());
        }
        if self.id.0 == 0
            || self.sequence.0 == 0
            || self.sequence.0 > MAX_EXACT
            || self.next_id == 0
            || self.next_id > MAX_EXACT
            || self.revision > MAX_EXACT
            || self.name.trim().is_empty()
            || self.name.len() > 4096
        {
            return Err("Identité, révision ou nom de projet invalide".into());
        }
        self.format.validate()?;
        if self.assets.len() > MAX_ITEMS
            || self.clips.len() > MAX_ITEMS
            || self.titles.len() > MAX_TITLES
        {
            return Err("Trop d’éléments dans le projet".into());
        }
        let valid = |id| id > 0 && id < self.next_id;
        let mut assets = BTreeMap::new();
        for asset in &self.assets {
            if !valid(asset.id.0)
                || assets.insert(asset.id, asset).is_some()
                || asset.frames == 0
                || asset.frames > MAX_EXACT
                || asset.name.trim().is_empty()
                || asset.name.len() > 4096
                || asset
                    .fingerprint
                    .as_ref()
                    .is_some_and(|s| s.is_empty() || s.len() > 1024)
            {
                return Err("Identifiant ou métadonnées de média invalides".into());
            }
            match &asset.path {
                Some(path)
                    if path.as_os_str().is_empty()
                        || path.as_os_str().len() > 65536
                        || path.as_os_str().as_encoded_bytes().contains(&0) =>
                {
                    return Err("Chemin de média invalide".into());
                }
                None if !matches!(asset.id.0, 1 | 2)
                    || asset.hdr
                    || asset.fingerprint.is_some() =>
                {
                    return Err("Média synthétique inconnu".into());
                }
                _ => {}
            }
            self.format.sample_at(asset.frames)?;
        }
        let mut poses = BTreeSet::new();
        self.root_view()
            .validate_clips(&assets, self.next_id, &mut poses)?;
        self.validate_graph(&assets, &mut poses)?;
        self.validate_occurrences()
    }

    /// Un document est validé à l'ouverture et à chaque transaction. La recherche
    /// au fil de la lecture ne reparcourt pas les plans précédents.
    pub fn plan(&self, frame: u64) -> Result<FramePlan, String> {
        self.format.validate()?;
        if frame >= self.format.frames {
            return Err("Image hors de la séquence".into());
        }
        let audio_start = self.format.sample_at(frame)?;
        let mut plan = FramePlan {
            format: self.format,
            output: self.output_at(frame)?,
            revision: self.revision,
            frame,
            clip: None,
            asset: None,
            synthetic: false,
            source_frame: 0,
            audio_start,
            audio_end: self.format.sample_at(frame + 1)?,
            source_sample: 0,
            gain: 0.0,
            look: Default::default(),
            video: Vec::with_capacity(self.tracks.len().min(crate::MAX_TRACKS)),
            audio: Vec::with_capacity(self.tracks.len().min(crate::MAX_TRACKS)),
            layers: Vec::new(),
        };
        self.plan_tracks(&mut plan)?;
        plan.layers = self.layers_at(frame)?;
        Ok(plan)
    }
}

impl crate::SequenceView<'_> {
    pub(crate) fn validate_clips(
        &self,
        assets: &BTreeMap<AssetId, &Asset>,
        next_id: u64,
        poses: &mut BTreeSet<ClipId>,
    ) -> Result<(), String> {
        let valid = |id| id > 0 && id < next_id;
        for clip in self.clips {
            let source = assets.get(&clip.asset).ok_or("Média du plan introuvable")?;
            if !valid(clip.id.0) || !poses.insert(clip.id) {
                return Err("Identifiant de plan invalide ou répété".into());
            }
            if clip.start >= clip.end || clip.end > self.format.frames {
                return Err("Bornes du plan hors de la séquence ou de l’original".into());
            }
            clip.validate_path(clip.start..clip.end, source.frames)?;
            if let Some(audio) = clip.linked_audio
                && (!source.has_audio || !valid(audio.0) || !poses.insert(audio))
            {
                return Err("Lien audio invalide".into());
            }
            if !clip.gain.is_finite() || !(0.0..=16.0).contains(&clip.gain) {
                return Err("Gain en dehors de la plage 0–16".into());
            }
            if clip.linked_audio.is_none() && clip.curves.contains_key(&PropertyKind::Gain) {
                return Err("Courbe de gain sans son lié".into());
            }
            clip.look.validate()?;
            if clip.look.end > source.frames
                || clip.linked_audio.is_none()
                    && (clip.look.audio_in > 0 || clip.look.audio_out > 0)
            {
                return Err("Bornes de fondu hors de l’original ou son lié absent".into());
            }
        }
        self.validate_tracks(assets, next_id)
    }
}
