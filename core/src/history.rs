use crate::{
    Action, Asset, Clip, Composition, Format, Instance, Project, SequenceId, Title, Track, Variant,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

static SESSION: AtomicU64 = AtomicU64::new(1);
const MAX_RECEIPTS: usize = 256;
const MAX_RECEIPT_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct Submit {
    pub session: u64,
    pub base_revision: u64,
    /// Numéro croissant du producteur dans la session. Les retours hors
    /// ordre restent acceptés dans la fenêtre des reçus conservés.
    pub command_id: u64,
    pub action: Action,
}

/// Refus de soumission exploitable sans interpréter le texte d'un diagnostic.
/// Une commande acceptée en mémoire ne constitue pas un reçu d'écriture.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum SubmitError {
    StaleSession { received: u64, current: u64 },
    StaleRevision { received: u64, current: u64 },
    CommandConflict { command_id: u64 },
    ExpiredReceipt { command_id: u64 },
    Rejected { reason: String },
}

impl std::fmt::Display for SubmitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::StaleSession { .. } => "Session périmée",
            Self::StaleRevision { .. } => "Révision obsolète, relire le projet",
            Self::CommandConflict { .. } => "Identifiant de commande déjà utilisé",
            Self::ExpiredReceipt { .. } => "Reçu de commande expiré, relire le projet",
            Self::Rejected { reason } => reason,
        })
    }
}
impl std::error::Error for SubmitError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Applied {
    pub revision: u64,
    /// Plages d'images du programme, triées et fusionnées, fin exclue.
    /// Incluent les répercussions des voix, des transitions et des instances.
    pub changed_ranges: Vec<Range<u64>>,
    /// Plage d'identifiants alloués sans recyclage par cette transaction.
    pub ids: Range<u64>,
}

impl Applied {
    /// Pour le passage de la révision précédente à celle du reçu uniquement.
    /// Les changements de média ou de qualité hors document restent à la
    /// charge du lecteur, tout comme l'abandon d'un aperçu de geste.
    pub fn affects(&self, frame: u64) -> bool {
        let i = self.changed_ranges.partition_point(|r| r.end <= frame);
        self.changed_ranges
            .get(i)
            .is_some_and(|r| r.contains(&frame))
    }
}

impl Action {
    /// La transaction est déjà validée, donc sa profondeur et son nombre de
    /// commandes sont bornés. Compter la capacité réservée, même si une chaîne
    /// ou un groupe ne contient presque rien.
    fn heap_bytes(&self) -> usize {
        use crate::EditProperty as Edit;
        match self {
            Self::Group(items) => {
                items.capacity() * size_of::<Self>()
                    + items.iter().map(Self::heap_bytes).sum::<usize>()
            }
            Self::InSequence(_, child) | Self::OnTrack(_, child) => {
                size_of::<Self>() + child.heap_bytes()
            }
            Self::Rename(text) | Self::Text(_, text) | Self::AddTitle(text, ..) => text.capacity(),
            Self::Import(asset) | Self::Relink(_, asset) => {
                asset.name.capacity()
                    + asset.path.as_ref().map_or(0, |p| p.capacity())
                    + asset.fingerprint.as_ref().map_or(0, String::capacity)
            }
            Self::Speed(_, keys) => keys.capacity() * size_of::<crate::SpeedKey>(),
            Self::Nest(ids) => ids.capacity() * size_of::<crate::ClipId>(),
            Self::EditProperty(_, edit) => match edit {
                Edit::Remove(ids)
                | Edit::Move(ids, ..)
                | Edit::Duplicate(ids, ..)
                | Edit::Stretch(ids, ..)
                | Edit::Reverse(ids)
                | Edit::SetMode(ids, ..) => ids.capacity() * size_of::<crate::KeyId>(),
                Edit::Rest(_) | Edit::Set(..) | Edit::Insert(_) | Edit::Clear(_) => 0,
            },
            Self::AddTrack
            | Self::RemoveTrack(_)
            | Self::SetTrack(_)
            | Self::MoveToTrack(..)
            | Self::Opacity(..)
            | Self::AudioOffset(..)
            | Self::Transition(..)
            | Self::SetFormat(..)
            | Self::SelectVariant(_)
            | Self::SetFraming(..)
            | Self::ClearFraming(_)
            | Self::DeleteVariant
            | Self::Lock(..)
            | Self::Insert(..)
            | Self::Overwrite(..)
            | Self::RippleInsert(..)
            | Self::Split(..)
            | Self::Move(..)
            | Self::Trim(..)
            | Self::RippleTrim(..)
            | Self::EditClipRange { .. }
            | Self::Slip(..)
            | Self::Roll(..)
            | Self::Slide(..)
            | Self::Remove(..)
            | Self::Gain(..)
            | Self::Look(..)
            | Self::EditEffects(..)
            | Self::Graphic(..)
            | Self::Style(..)
            | Self::SetY(..)
            | Self::SetKey(..)
            | Self::InsertKey(..)
            | Self::RemoveKey(..)
            | Self::ClearKeys(..)
            | Self::NestSequence
            | Self::DuplicateInstance(..)
            | Self::MakeIndependent(_) => 0,
        }
    }
}

#[derive(Default)]
struct Receipts {
    entries: BTreeMap<u64, (Submit, Applied)>,
    bytes: usize,
    expired_through: Option<u64>,
}

impl Clone for Receipts {
    fn clone(&self) -> Self {
        // Une copie de Vec ou de String ne réserve pas nécessairement la
        // capacité du producteur. Faire porter le budget sur la copie réelle.
        let entries = self.entries.clone();
        let bytes = entries.values().map(|(r, a)| Self::bytes(r, a)).sum();
        Self {
            entries,
            bytes,
            expired_through: self.expired_through,
        }
    }
}

impl Receipts {
    fn get(&self, request: &Submit) -> Result<Option<Applied>, SubmitError> {
        let id = request.command_id;
        if let Some((cached, receipt)) = self.entries.get(&id) {
            if cached != request {
                return Err(SubmitError::CommandConflict { command_id: id });
            }
            return Ok(Some(receipt.clone()));
        }
        if self.expired_through.is_some_and(|last| id <= last) {
            return Err(SubmitError::ExpiredReceipt { command_id: id });
        }
        Ok(None)
    }

    fn bytes(request: &Submit, applied: &Applied) -> usize {
        size_of::<(u64, Submit, Applied)>()
            + request.action.heap_bytes()
            + applied.changed_ranges.capacity() * size_of::<Range<u64>>()
    }

    fn remember(&mut self, request: Submit, applied: &Applied) {
        let id = request.command_id;
        let receipt = applied.clone();
        let bytes = Self::bytes(&request, &receipt);
        // Une commande géante reste exécutable. Son reçu est rendu une fois
        // et son numéro expire sans évincer les autres transactions.
        if bytes > MAX_RECEIPT_BYTES {
            self.expired_through = Some(id);
            return;
        }
        while self.entries.len() >= MAX_RECEIPTS || self.bytes + bytes > MAX_RECEIPT_BYTES {
            let Some((old, (request, receipt))) = self.entries.pop_first() else {
                break;
            };
            self.bytes -= Self::bytes(&request, &receipt);
            self.expired_through = Some(self.expired_through.map_or(old, |last| last.max(old)));
        }
        self.entries.insert(id, (request, receipt));
        self.bytes += bytes;
    }
}

#[derive(Clone)]
struct Changes<T> {
    before: Vec<(usize, T)>,
    after: Vec<(usize, T)>,
}

impl<T: Clone + PartialEq> Changes<T> {
    fn between<K: Ord>(before: &[T], after: &[T], id: impl Fn(&T) -> K) -> Self {
        let changed = |a: &[T], b: &[T]| {
            let reference: BTreeMap<_, _> = b.iter().map(|item| (id(item), item)).collect();
            a.iter()
                .enumerate()
                .filter(|(_, item)| reference.get(&id(item)).copied() != Some(item))
                .map(|(index, item)| (index, item.clone()))
                .collect()
        };
        Self {
            before: changed(before, after),
            after: changed(after, before),
        }
    }

    fn items(&self) -> impl Iterator<Item = &T> {
        self.before.iter().chain(&self.after).map(|(_, item)| item)
    }

    fn restore(&self, items: &mut Vec<T>, redo: bool) -> Result<(), String> {
        let (remove, add) = if redo {
            (&self.before, &self.after)
        } else {
            (&self.after, &self.before)
        };
        if remove.is_empty() && add.is_empty() {
            return Ok(());
        }
        let mut unchanged = items.iter().enumerate().peekable();
        let mut restore = Vec::with_capacity(items.len().saturating_sub(remove.len()) + add.len());
        let mut add = add.iter().peekable();
        let mut remove = remove.iter().peekable();
        while unchanged.peek().is_some() || add.peek().is_some() {
            if add.peek().is_some_and(|(pos, _)| *pos == restore.len()) {
                let (_, item) = add.next().ok_or("Historique incomplet")?;
                restore.push(item.clone());
            } else {
                let (index, item) = unchanged.next().ok_or("Position d’historique incorrecte")?;
                if remove.peek().is_some_and(|(pos, _)| *pos == index) {
                    let (_, expected) = remove.next().ok_or("Historique incomplet")?;
                    if expected != item {
                        return Err("Historique en conflit avec le projet".into());
                    }
                } else {
                    restore.push(item.clone());
                }
            }
        }
        *items = restore;
        Ok(())
    }
}

#[derive(Clone)]
struct Settings {
    name: String,
    format: Format,
    active_variant: Option<SequenceId>,
    locked: [bool; 3],
    tracks: Vec<Track>,
}

impl From<&Project> for Settings {
    fn from(p: &Project) -> Self {
        Self {
            name: p.name.clone(),
            format: p.format,
            active_variant: p.active_variant,
            locked: p.locked,
            tracks: p.tracks.clone(),
        }
    }
}

/// Diff réversible indexé par objet. Le compteur d'identifiants et la révision
/// ne sont volontairement jamais restaurés par l'historique.
#[derive(Clone)]
struct Diff {
    before: Settings,
    after: Settings,
    assets: Changes<Asset>,
    clips: Changes<Clip>,
    titles: Changes<Title>,
    compositions: Changes<Composition>,
    instances: Changes<Instance>,
    variants: Changes<Variant>,
}

fn topology(p: &Project) -> impl Iterator<Item = (SequenceId, crate::ClipId, SequenceId)> + '_ {
    std::iter::once((p.sequence, &p.instances))
        .chain(p.compositions.iter().map(|c| (c.id, &c.instances)))
        .flat_map(|(id, instances)| instances.iter().map(move |i| (id, i.id, i.composition)))
}

impl Diff {
    fn between(a: &Project, b: &Project) -> Self {
        Self {
            before: a.into(),
            after: b.into(),
            assets: Changes::between(&a.assets, &b.assets, |v| v.id),
            clips: Changes::between(&a.clips, &b.clips, |v| v.id),
            titles: Changes::between(&a.titles, &b.titles, |v| v.id),
            compositions: Changes::between(&a.compositions, &b.compositions, |v| v.id),
            instances: Changes::between(&a.instances, &b.instances, |v| v.id),
            variants: Changes::between(&a.variants, &b.variants, |v| v.id),
        }
    }

    fn restore(&self, project: &mut Project, redo: bool) -> Result<(), String> {
        let data = if redo { &self.after } else { &self.before };
        project.name.clone_from(&data.name);
        project.format = data.format;
        project.active_variant = data.active_variant;
        project.locked = data.locked;
        project.tracks.clone_from(&data.tracks);
        self.assets.restore(&mut project.assets, redo)?;
        self.clips.restore(&mut project.clips, redo)?;
        self.titles.restore(&mut project.titles, redo)?;
        self.compositions.restore(&mut project.compositions, redo)?;
        self.instances.restore(&mut project.instances, redo)?;
        self.variants.restore(&mut project.variants, redo)
    }

    fn bytes(&self) -> usize {
        size_of::<Self>()
            + self.before.name.len()
            + self.after.name.len()
            + (self.before.tracks.len() + self.after.tracks.len()) * size_of::<Track>()
            + self.assets.items().map(Asset::bytes).sum::<usize>()
            + self.clips.items().map(Clip::bytes).sum::<usize>()
            + self.titles.items().map(Title::bytes).sum::<usize>()
            + self
                .compositions
                .items()
                .map(Composition::bytes)
                .sum::<usize>()
            + self.instances.items().count() * size_of::<Instance>()
            + self.variants.items().map(Variant::bytes).sum::<usize>()
    }

    fn ranges(&self, previous: &Project, project: &Project) -> Vec<Range<u64>> {
        let before = self.before.format;
        let after = self.after.format;
        let mut ranges = Vec::new();
        if before != after || previous.variant() != project.variant() {
            ranges.push(0..before.frames.max(after.frames));
            return ranges;
        }
        let linked: BTreeSet<_> = self.assets.items().map(|a| a.id).collect();
        let touched: BTreeSet<_> = self.clips.items().map(|c| c.id).collect();
        let solo = |p: &Project| p.tracks.iter().any(|t| t.solo);
        let solo_changed = solo(previous) != solo(project);
        // Une modification du raccord affecte également les lectures dans les
        // marges des deux voisins. Les offsets peuvent sortir de la pose vidéo.
        for (p, other) in [(previous, project), (project, previous)] {
            for t in &p.tracks {
                let whole_track = solo_changed
                    || other.track(t.id).is_none_or(|o| {
                        (o.hidden, o.muted, o.solo, o.gain) != (t.hidden, t.muted, t.solo, t.gain)
                    });
                if !whole_track && linked.is_empty() && touched.is_empty() {
                    continue;
                }
                let mut incoming = 0;
                for c in p.track_clips(t.id) {
                    if whole_track || linked.contains(&c.asset) || touched.contains(&c.id) {
                        let from = c.start - incoming;
                        let to = c.end + c.transition.div_ceil(2);
                        ranges.push(from..to);
                        if c.audio_offset != 0
                            && let Ok(samples) = c.audio_range(&p.format)
                            && !samples.is_empty()
                        {
                            let [n, d] = p.format.fps;
                            let hz = u128::from(d) * u128::from(p.format.audio_hz);
                            let scale = |s: u64| u128::from(s) * u128::from(n);
                            let first = (scale(samples.start + 1) - 1) / hz;
                            let end = scale(samples.end).div_ceil(hz);
                            ranges.push(first as u64..end as u64);
                        }
                    }
                    incoming = c.transition / 2;
                }
            }
        }
        if self.titles.items().next().is_some() {
            let mut ids = BTreeSet::new();
            let mut affected = Vec::new();
            for t in self.titles.items() {
                // L'ajout ou le retrait d'un lien change aussi la visibilité
                // de la forme seule, y compris au-delà de la plage de la cible.
                for id in [Some(t.id), t.graphic.matte].into_iter().flatten() {
                    if ids.insert(id) {
                        affected.push(id);
                    }
                }
            }
            let mut children = BTreeMap::<_, Vec<_>>::new();
            let titles = || previous.titles.iter().chain(&project.titles);
            for t in titles() {
                for id in [t.graphic.parent, t.graphic.matte].into_iter().flatten() {
                    children.entry(id).or_default().push(t.id);
                }
            }
            // Une dernière position tenue peut affecter les enfants longtemps
            // après la fin du parent. Visiter aussi les liens supprimés.
            while let Some(id) = affected.pop() {
                if let Some(items) = children.get(&id) {
                    for &child in items {
                        if ids.insert(child) {
                            affected.push(child);
                        }
                    }
                }
            }
            ranges.extend(
                titles()
                    .filter(|t| ids.contains(&t.id))
                    .map(|t| t.start..t.end),
            );
        }
        let occurrences = || previous.instances.iter().chain(&project.instances);
        if (self.instances.items().next().is_some() || self.compositions.items().next().is_some())
            && topology(previous).ne(topology(project))
        {
            // Une branche même invisible participe à la numérotation des
            // lecteurs. Couvrir aussi les occurrences suivantes renumérotées.
            ranges.extend(occurrences().map(|v| v.start..v.end));
        } else {
            ranges.extend(self.instances.items().map(|item| item.start..item.end));
            let mut dirty: BTreeSet<_> = self.compositions.items().map(|c| c.id).collect();
            if !linked.is_empty() || !dirty.is_empty() {
                // L'union des deux graphes vaut dans les deux sens de
                // l'historique, y compris pour un lien tout juste retiré.
                let mut parents = BTreeMap::<_, Vec<_>>::new();
                for c in previous.compositions.iter().chain(&project.compositions) {
                    if !linked.is_empty() && c.clips.iter().any(|clip| linked.contains(&clip.asset))
                    {
                        dirty.insert(c.id);
                    }
                    for child in &c.instances {
                        parents.entry(child.composition).or_default().push(c.id);
                    }
                }
                let mut pending = dirty.iter().copied().collect::<Vec<_>>();
                while let Some(id) = pending.pop() {
                    if let Some(dependents) = parents.get(&id) {
                        for &parent in dependents {
                            if dirty.insert(parent) {
                                pending.push(parent);
                            }
                        }
                    }
                }
                ranges.extend(
                    occurrences()
                        .filter(|v| dirty.contains(&v.composition))
                        .map(|v| v.start..v.end),
                );
            }
        }
        ranges.sort_unstable_by_key(|r| r.start);
        let mut out: Vec<Range<u64>> = Vec::new();
        for range in ranges {
            if let Some(last) = out.last_mut()
                && range.start <= last.end
            {
                last.end = last.end.max(range.end);
            } else {
                out.push(range);
            }
        }
        out
    }
}

type Validator = dyn Fn(&Project) -> Result<(), String> + Send + Sync;

#[derive(Clone)]
pub struct Controller {
    session: u64,
    project: Project,
    past: VecDeque<Diff>,
    future: Vec<Diff>,
    receipts: Receipts,
    past_bytes: usize,
    validator: Option<Arc<Validator>>,
}

impl Controller {
    pub fn new(project: Project) -> Result<Self, String> {
        project.validate()?;
        let session = SESSION
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |v| v.checked_add(1))
            .map_err(|_| "Générations de session épuisées")?;
        Ok(Self {
            session,
            project,
            past: VecDeque::new(),
            future: Vec::new(),
            receipts: Receipts::default(),
            past_bytes: 0,
            validator: None,
        })
    }

    /// Vérifie la révision définitive avant de modifier le document, les reçus
    /// ou l'historique. Remplacer le contrôle lors d'un changement de dossier.
    /// Les aperçus transitoires n'empruntent pas cette voie.
    pub fn set_validator(
        &mut self,
        validator: impl Fn(&Project) -> Result<(), String> + Send + Sync + 'static,
    ) {
        self.validator = Some(Arc::new(validator));
    }

    fn validate_commit(&self, next: &Project) -> Result<(), String> {
        if let Some(validate) = &self.validator {
            validate(next)?;
        }
        Ok(())
    }

    pub fn session(&self) -> u64 {
        self.session
    }

    pub fn project(&self) -> &Project {
        &self.project
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    /// Accès pour un producteur asynchrone ou susceptible de rejouer une commande.
    pub fn submit(&mut self, request: Submit) -> Result<Applied, String> {
        self.submit_checked(request)
            .map_err(|error| error.to_string())
    }

    pub fn submit_checked(&mut self, request: Submit) -> Result<Applied, SubmitError> {
        if request.session != self.session {
            return Err(SubmitError::StaleSession {
                received: request.session,
                current: self.session,
            });
        }
        if let Some(receipt) = self.receipts.get(&request)? {
            return Ok(receipt);
        }
        if request.base_revision != self.project.revision {
            return Err(SubmitError::StaleRevision {
                received: request.base_revision,
                current: self.project.revision,
            });
        }
        let applied = self
            .commit(&request.action)
            .map_err(|reason| SubmitError::Rejected { reason })?;
        self.receipts.remember(request, &applied);
        Ok(applied)
    }

    /// Pour la boucle locale synchrone qui détient déjà la révision courante.
    pub fn apply(&mut self, action: Action) -> Result<(), String> {
        self.apply_with_receipt(action).map(|_| ())
    }

    pub fn apply_with_receipt(&mut self, action: Action) -> Result<Applied, String> {
        self.commit(&action)
    }

    /// Aperçu provisoire d'un geste. La révision, le compteur d'identifiants
    /// et l'historique du projet durable restent inchangés.
    pub fn preview(&self, action: &Action) -> Result<Project, String> {
        let mut next = self.project.clone();
        // Un import d'au plus 10 000 sous-titres regroupe quatre commandes
        // par pose (création, nature, style et position) en une transaction.
        let mut budget = 40_001;
        next.edit(action, 0, &mut budget)?;
        next.clips.sort_by_key(|c| (c.track, c.start));
        next.validate()?;
        Ok(next)
    }

    fn commit(&mut self, action: &Action) -> Result<Applied, String> {
        let mut next = self.preview(action)?;
        let ids = self.project.next_id..next.next_id;
        if self.project == next {
            return Ok(Applied {
                revision: next.revision,
                changed_ranges: Vec::new(),
                ids,
            });
        }
        next.revision = next
            .revision
            .checked_add(1)
            .filter(|n| *n <= crate::project::MAX_EXACT)
            .ok_or("Révision épuisée")?;
        self.validate_commit(&next)?;
        let diff = Diff::between(&self.project, &next);
        let changed_ranges = diff.ranges(&self.project, &next);
        self.future.clear();
        self.past_bytes += diff.bytes();
        while self.past.len() >= 128 || self.past_bytes > 64 * 1024 * 1024 {
            let Some(expired) = self.past.pop_front() else {
                break;
            };
            self.past_bytes = self.past_bytes.saturating_sub(expired.bytes());
        }
        self.past.push_back(diff);
        self.project = next;
        Ok(Applied {
            revision: self.project.revision,
            changed_ranges,
            ids,
        })
    }

    pub fn undo(&mut self) -> Result<(), String> {
        self.undo_with_receipt().map(|_| ())
    }

    pub fn redo(&mut self) -> Result<(), String> {
        self.redo_with_receipt().map(|_| ())
    }

    pub fn undo_with_receipt(&mut self) -> Result<Applied, String> {
        self.navigate(false)
    }

    pub fn redo_with_receipt(&mut self) -> Result<Applied, String> {
        self.navigate(true)
    }

    fn navigate(&mut self, redo: bool) -> Result<Applied, String> {
        let diff = if redo {
            self.future.last().ok_or("Aucune commande à rétablir")?
        } else {
            self.past.back().ok_or("Aucune commande à annuler")?
        };
        let mut next = self.project.clone();
        diff.restore(&mut next, redo)?;
        next.revision = next.revision.checked_add(1).ok_or("Révision épuisée")?;
        next.validate()?;
        self.validate_commit(&next)?;
        let receipt = Applied {
            revision: next.revision,
            changed_ranges: diff.ranges(&self.project, &next),
            ids: self.project.next_id..next.next_id,
        };
        if redo {
            self.past_bytes += diff.bytes();
            self.past
                .push_back(self.future.pop().ok_or("Historique vide")?);
        } else {
            self.past_bytes = self.past_bytes.saturating_sub(diff.bytes());
            self.future
                .push(self.past.pop_back().ok_or("Historique vide")?);
        }
        self.project = next;
        Ok(receipt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(c: &Controller, id: u64, action: Action) -> Submit {
        Submit {
            session: c.session(),
            command_id: id,
            base_revision: c.project().revision,
            action,
        }
    }

    #[test]
    fn typed_refusals_do_not_consume_a_revision_or_replay_an_edit() {
        let mut c = Controller::new(Project::empty()).unwrap();
        let rename = request(&c, 1, Action::Rename("Raccord".into()));
        let mut r = rename.clone();
        r.session += 1;
        assert!(matches!(
            c.submit_checked(r),
            Err(SubmitError::StaleSession { .. })
        ));
        let ack = c.submit_checked(rename.clone()).unwrap();
        assert_eq!(c.submit_checked(rename.clone()), Ok(ack));
        let conflict = request(&c, 1, Action::Rename("Autre".into()));
        assert_eq!(
            c.submit_checked(conflict),
            Err(SubmitError::CommandConflict { command_id: 1 })
        );
        let stale = Submit {
            command_id: 2,
            ..rename
        };
        let error = c.submit_checked(stale).unwrap_err();
        assert_eq!(
            serde_json::to_value(error).unwrap(),
            serde_json::json!({"code":"stale_revision","received":0,"current":1})
        );
        assert_eq!(c.project().revision, 1);
    }

    #[test]
    fn receipt_window_expires_even_noops_and_cannot_reapply_old_ids() -> Result<(), String> {
        let mut c = Controller::new(Project::empty())?;
        let first = request(&c, 1, Action::Group(vec![]));
        c.submit(first.clone())?;
        for id in 2..=MAX_RECEIPTS as u64 {
            c.submit(request(&c, id, Action::Group(vec![])))?;
        }
        assert_eq!(c.receipts.entries.len(), MAX_RECEIPTS);
        assert_eq!(c.submit(first.clone())?.revision, 0);
        let latest = request(
            &c,
            MAX_RECEIPTS as u64 + 1,
            Action::Rename("Dernier".into()),
        );
        let receipt = c.submit(latest.clone())?;
        assert_eq!(c.receipts.entries.len(), MAX_RECEIPTS);
        assert!(c.submit(first).unwrap_err().contains("expiré"));
        let replay = request(&c, 1, Action::Rename("Ancienne branche".into()));
        assert!(c.submit(replay).unwrap_err().contains("expiré"));
        assert_eq!(c.project().name, "Dernier");
        c.undo()?;
        assert_eq!(c.submit(latest)?, receipt);
        assert_eq!(c.project().revision, 2);
        assert!(c.can_redo());
        Ok(())
    }

    #[test]
    fn receipt_memory_counts_reserved_capacity_in_nested_groups() -> Result<(), String> {
        let mut c = Controller::new(Project::empty())?;
        let large = |name: &str, capacity| {
            let mut text = String::with_capacity(capacity);
            text.push_str(name);
            Action::Group(vec![Action::Rename(text)])
        };
        let first = request(&c, 1, large("A", MAX_RECEIPT_BYTES / 2));
        let replay = first.clone();
        c.submit(first)?;
        assert!(c.receipts.bytes > MAX_RECEIPT_BYTES / 2);
        assert!(c.clone().receipts.bytes < MAX_RECEIPT_BYTES / 2);
        let second = request(&c, 2, large("B", MAX_RECEIPT_BYTES / 2));
        let retained = second.clone();
        let accepted = c.submit(second)?;
        assert_eq!(c.receipts.entries.len(), 1);
        assert!(c.receipts.bytes <= MAX_RECEIPT_BYTES);
        assert!(c.submit(replay).unwrap_err().contains("expiré"));
        let oversize = request(&c, 3, large("C", MAX_RECEIPT_BYTES));
        let expired = oversize.clone();
        assert_eq!(c.submit(oversize)?.revision, 3);
        assert!(c.submit(expired).unwrap_err().contains("expiré"));
        assert_eq!(c.submit(retained)?, accepted);
        assert_eq!(c.project().name, "C");
        assert!(c.receipts.bytes <= MAX_RECEIPT_BYTES);
        Ok(())
    }
}
