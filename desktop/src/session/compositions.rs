//! Les temps de la vue sont toujours ceux de la séquence principale.
//! Seule la frontière de commande traduit une position vers la définition.
use super::*;
use gm_core::{Action, Clip, Instance, SequenceId, Track};
use std::ops::Range;

pub(super) struct Scope<'p> {
    pub(super) tracks: &'p [Track],
    pub(super) clips: &'p [Clip],
    pub(super) titles: &'p [Title],
    instances: &'p [Instance],
    pub(super) sequence: Option<SequenceId>,
    pub(super) offset: i128,
    pub(super) visible: Range<u64>,
    pub(super) depth: usize,
    pub(super) breadcrumb: String,
}

impl<'p> Scope<'p> {
    pub(super) fn new(project: &'p Project, path: &[ClipId]) -> Self {
        let mut scope = Self {
            tracks: &project.tracks,
            clips: &project.clips,
            titles: &project.titles,
            instances: &project.instances,
            sequence: None,
            offset: 0,
            visible: 0..project.format.frames,
            depth: 0,
            breadcrumb: String::new(),
        };
        for id in path {
            let Some(i) = scope.instances.iter().find(|i| i.id == *id) else {
                break;
            };
            let Some(child) = project.composition(i.composition) else {
                break;
            };
            let Some(range) = scope.projected(i.start, i.end) else {
                break;
            };
            scope.offset += i128::from(i.start) - i128::from(i.source_in);
            scope.visible = range;
            scope.tracks = &child.tracks;
            scope.clips = &child.clips;
            scope.titles = &child.titles;
            scope.instances = &child.instances;
            scope.sequence = Some(child.id);
            if scope.depth != 0 {
                scope.breadcrumb.push_str("  ›  ");
            }
            scope.breadcrumb.push_str(&child.name);
            scope.depth += 1;
        }
        scope
    }

    pub(super) fn projected(&self, start: u64, end: u64) -> Option<Range<u64>> {
        let clip = |x: u64| {
            (i128::from(x) + self.offset).clamp(self.visible.start.into(), self.visible.end.into())
                as u64
        };
        let range = clip(start)..clip(end);
        (!range.is_empty()).then_some(range)
    }

    pub(super) fn local(&self, n: u64) -> u64 {
        (i128::from(n) - self.offset).max(0) as u64
    }

    pub(super) fn track(&self, id: TrackId) -> Option<&'p Track> {
        self.tracks.iter().find(|t| t.id == id)
    }

    pub(super) fn projected_titles(&self) -> Value {
        Value::Array(
            self.titles
                .iter()
                .filter_map(|title| {
                    let span = self.projected(title.start, title.end)?;
                    let mut item = json!(title);
                    item["start"] = json!(span.start);
                    item["end"] = json!(span.end);
                    animation::project_keys(
                        &mut item["curves"],
                        i128::from(title.start) + self.offset,
                    );
                    item["keys"] = item["curves"]
                        .get("y")
                        .cloned()
                        .unwrap_or_else(|| json!([]));
                    Some(item)
                })
                .collect(),
        )
    }

    pub(super) fn projected_instances(&self, p: &Project) -> Value {
        let definitions: BTreeMap<_, _> = p.compositions.iter().map(|c| (c.id, c)).collect();
        let mut counts = BTreeMap::new();
        // Une seule visite du graphe validé et borné par gm-core.
        let mut levels = vec![p.instances.iter()];
        while let Some(it) = levels.last_mut() {
            if let Some(i) = it.next() {
                *counts.entry(i.composition).or_insert(0_u64) += 1;
                if let Some(c) = definitions.get(&i.composition) {
                    levels.push(c.instances.iter());
                }
            } else {
                levels.pop();
            }
        }
        let instances = self.instances.iter().filter_map(|i| {
            let range = self.projected(i.start,i.end)?;
            let def = definitions.get(&i.composition)?;
            Some(json!({"id":i.id,"composition":i.composition,"name":def.name,
                "start":range.start,"end":range.end,"source_in":i.local_frame(self.local(range.start))?,
                "count":counts.get(&i.composition),"gain":i.gain,"audiovisual":!def.tracks.is_empty()}))
        }).collect::<Vec<_>>();
        json!(instances)
    }

    fn route(&self, action: Action) -> Result<Action, String> {
        use Action::*;
        let Some(sequence) = self.sequence else {
            return Ok(action);
        };
        match action {
            InSequence(id, _) if id != sequence => Err("La composition active a changé".into()),
            InSequence(..)
            | Rename(..)
            | SetFormat(..)
            | SelectVariant(..)
            | SetFraming(..)
            | ClearFraming(..)
            | DeleteVariant
            | Relink(..)
            | Import(..)
            | Lock(2, _) => Ok(action),
            NestSequence => Err("Revenir au montage principal pour regrouper ses pistes".into()),
            _ => Ok(InSequence(sequence, Box::new(self.local_command(action)?))),
        }
    }

    fn local_command(&self, action: Action) -> Result<Action, String> {
        use Action::*;
        let local = |at| {
            if self.visible.contains(&at) {
                Ok(self.local(at))
            } else {
                Err("Placez la tête dans l’instance active")
            }
        };
        let boundary = |at| {
            if at == self.visible.end {
                Ok(self.local(at))
            } else {
                local(at)
            }
        };
        let window = self.local(self.visible.start)..self.local(self.visible.end);
        let partial = |id| {
            self.clips
                .iter()
                .any(|clip| clip.id == id && (clip.start < window.start || clip.end > window.end))
        };
        let insertion = |at, len| {
            let start = local(at)?;
            if len > self.visible.end - at {
                return Err("L’insertion dépasserait la fin de l’instance");
            }
            Ok(start)
        };
        let placement = |id, at| -> Result<u64, String> {
            let start = self
                .clips
                .iter()
                .find(|c| c.id == id)
                .map(|c| c.start)
                .or_else(|| self.instances.iter().find(|c| c.id == id).map(|c| c.start))
                .or_else(|| self.titles.iter().find(|c| c.id == id).map(|c| c.start))
                .ok_or("Objet absent de la composition")?;
            // Un bord masqué par l'entrée de l'instance reste hors champ.
            let hidden = self.local(self.visible.start).saturating_sub(start);
            local(at)?
                .checked_sub(hidden)
                .ok_or_else(|| "Déplacement avant le début de la composition".into())
        };
        let trim = |id, start, end| -> Result<_, String> {
            let mut left = local(start)?;
            let mut right = boundary(end)?;
            if let Some((a, b)) = self
                .clips
                .iter()
                .find(|c| c.id == id)
                .map(|c| (c.start, c.end))
                .or_else(|| {
                    self.instances
                        .iter()
                        .find(|c| c.id == id)
                        .map(|c| (c.start, c.end))
                })
                .or_else(|| {
                    self.titles
                        .iter()
                        .find(|c| c.id == id)
                        .map(|c| (c.start, c.end))
                })
            {
                if start == self.visible.start {
                    left = left.min(a);
                }
                if end == self.visible.end {
                    right = right.max(b);
                }
            }
            Ok((left, right))
        };
        Ok(match action {
            Group(actions) => Group(
                actions
                    .into_iter()
                    .map(|a| self.local_command(a))
                    .collect::<Result<_, _>>()?,
            ),
            OnTrack(id, action) => OnTrack(id, Box::new(self.local_command(*action)?)),
            AddTitle(text, at, end) => {
                AddTitle(text, local(at)?, self.local(end.min(self.visible.end)))
            }
            SetKey(id, at, y, mode) => SetKey(id, local(at)?, y, mode),
            InsertKey(id, at) => InsertKey(id, local(at)?),
            RemoveKey(id, at) => RemoveKey(id, local(at)?),
            ClearKeys(id, at) => ClearKeys(id, local(at)?),
            DuplicateInstance(id, at) => DuplicateInstance(id, local(at)?),
            Move(id, at) => Move(id, placement(id, at)?),
            MoveToTrack(id, track, at) => MoveToTrack(id, track, placement(id, at)?),
            Split(id, at) => Split(id, local(at)?),
            Roll(id, at) => Roll(id, boundary(at)?),
            Slide(id, at) => Slide(id, placement(id, at)?),
            Trim(id, start, end) | RippleTrim(id, start, end) if partial(id) => EditClipRange {
                id,
                window: window.clone(),
                keep: Some(local(start)?..boundary(end)?),
                ripple: matches!(action, RippleTrim(..)),
            },
            Remove(id, ripple) if partial(id) => EditClipRange {
                id,
                window: window.clone(),
                keep: None,
                ripple,
            },
            Trim(id, start, end) => {
                let (a, b) = trim(id, start, end)?;
                Trim(id, a, b)
            }
            RippleTrim(id, start, end) => {
                let (a, b) = trim(id, start, end)?;
                RippleTrim(id, a, b)
            }
            Insert(id, at, source, len) => Insert(id, insertion(at, len)?, source, len),
            Overwrite(id, at, source, len) => Overwrite(id, insertion(at, len)?, source, len),
            RippleInsert(id, at, source, len) => RippleInsert(id, insertion(at, len)?, source, len),
            _ => action,
        })
    }
}

impl Session {
    pub(super) fn scope(&self) -> Scope<'_> {
        Scope::new(&self.snapshot, &self.chain)
    }
    pub(super) fn route(&self, action: Action) -> Result<Action, String> {
        if self.chain.is_empty() {
            Ok(action)
        } else {
            self.scope().route(action)
        }
    }

    pub(super) fn open_instance(&mut self, id: Option<ClipId>) -> Result<(), String> {
        if self.importing.is_some() {
            return Err("Terminer l’import avant de changer de composition".into());
        }
        if let Some(id) = id {
            let mut path = self.chain.clone();
            path.push(id);
            if Scope::new(&self.snapshot, &path).depth != path.len() {
                return Err("Instance absente de la séquence courante".into());
            }
            self.chain = path;
        } else {
            self.chain.pop();
        }
        let scope = self.scope();
        let at = if scope.visible.contains(&self.frame) {
            self.frame
        } else {
            scope.visible.start
        };
        let title = scope
            .titles
            .iter()
            .find(|t| scope.projected(t.start, t.end).is_some())
            .map_or(ClipId(0), |t| t.id);
        let (track, clip) = scope
            .clips
            .iter()
            .filter(|c| scope.projected(c.start, c.end).is_some())
            .min_by_key(|c| !(c.start..c.end).contains(&scope.local(at)))
            .map_or((TrackId(1), ClipId(0)), |c| (c.track, c.id));
        self.status = if let Some(seq) = scope.sequence {
            Notice::Shared(self.snapshot.instance_count(seq))
        } else {
            Notice::MainSequence
        };
        self.title = title;
        self.clip = clip;
        self.track = track;
        self.clips_update = true;
        self.full_update = true;
        self.seek(at)
    }
}
