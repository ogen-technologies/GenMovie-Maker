//! La frontière QML reçoit des temps programme. Le contrôleur ne reçoit que
//! des opérations locales, toutes calculées depuis la révision du premier appui.
use super::*;
use gm_core::{Action, EditProperty as Edit, KeyId, Mode, PropertyRef, SequenceId};
use std::ops::Range;

pub(in crate::session) struct Gesture {
    session: u64,
    revision: u64,
    path: Vec<ClipId>,
    frame: u64,
    target: PropertyRef,
    ids: Option<Vec<KeyId>>,
    staged: Option<(Action, Project)>,
}

impl Gesture {
    pub(super) fn project(&self) -> Option<&Project> {
        self.staged.as_ref().map(|(_, p)| p)
    }
    pub(super) fn owner(&self) -> ClipId {
        self.target.owner
    }
    fn check(&self, s: &Session) -> Result<(), String> {
        if self.session != s.controller.session()
            || self.revision != s.snapshot.revision
            || self.path != s.chain
            || self.frame != s.frame
            || self.owner() != s.active_owner(self.target.kind)
        {
            return Err("Geste périmé · La sélection ou le montage a changé".into());
        }
        Ok(())
    }
}

fn target(v: &Value) -> Result<PropertyRef, String> {
    Ok(PropertyRef {
        owner: ClipId(v["id"].as_u64().ok_or("Objet manquant")?),
        kind: serde_json::from_value(v["property"].clone())
            .map_err(|_| "Propriété non reconnue")?,
    })
}

fn selection(v: &Value) -> Result<Option<Vec<KeyId>>, String> {
    let Some(raw) = v.get("ids") else {
        return Ok(None);
    };
    let ids = raw
        .as_array()
        .filter(|v| v.len() <= 100_000)
        .ok_or("Sélection incorrecte")?;
    let mut keys = ids
        .iter()
        .map(|v| v.as_u64().map(KeyId).ok_or("Clé incorrecte"))
        .collect::<Result<Vec<_>, _>>()?;
    keys.sort_unstable();
    if keys.windows(2).any(|p| p[0] == p[1]) {
        return Err("Clé sélectionnée deux fois".into());
    }
    Ok(Some(keys))
}

fn is_title(k: Kind) -> bool {
    matches!(k, Kind::X | Kind::Y | Kind::Size | Kind::Opacity)
}

fn same_control(a: Kind, b: Kind) -> bool {
    use Kind::*;
    a == b
        || matches!(
            (a, b),
            (X, Y) | (Y, X) | (PanX, PanY) | (PanY, PanX) | (MaskX, MaskY) | (MaskY, MaskX)
        )
}

struct Channel<'a> {
    curve: Curve<'a>,
    origin: i128,
    span: Range<u64>,
    sequence: Option<SequenceId>,
}

impl Channel<'_> {
    fn contains(&self, local: i64) -> bool {
        u64::try_from(self.origin + i128::from(local)).is_ok_and(|at| self.span.contains(&at))
    }

    fn edit(&self, v: &Value, head: Option<u64>) -> Result<Edit, String> {
        let local = || {
            let frame = v["frame"].as_u64().ok_or("Image manquante")?;
            if !self.span.contains(&frame) || head.is_some_and(|f| f != frame) {
                return Err("Placer la tête dans la pose active");
            }
            i64::try_from(i128::from(frame) - self.origin).map_err(|_| "Temps local hors limites")
        };
        let delta = || v["delta"].as_i64().ok_or("Décalage temporel manquant");
        let ids = |shift: i64| -> Result<Vec<KeyId>, String> {
            let selected = selection(v)?
                .filter(|s| !s.is_empty())
                .ok_or("Choisir au moins une clé")?;
            let found = self
                .curve
                .keys
                .iter()
                .filter(|k| {
                    selected.binary_search(&k.id).is_ok()
                        && self.contains(k.at)
                        && k.at.checked_add(shift).is_some_and(|t| self.contains(t))
                })
                .count();
            if found != selected.len() {
                return Err("Clé absente ou hors de la plage de cette instance".into());
            }
            Ok(selected)
        };
        let mode = || {
            serde_json::from_value::<Mode>(v["mode"].clone())
                .map_err(|_| "Interpolation non reconnue")
        };
        let value = |key: &str| {
            v[key]
                .as_f64()
                .filter(|x| x.is_finite())
                .ok_or("Valeur incorrecte")
        };
        Ok(
            match v["op"].as_str().ok_or("Action de courbe manquante")? {
                "set" => {
                    let frame = local()?;
                    let y = value("value")?;
                    if self.curve.keys.is_empty() {
                        Edit::Rest(y)
                    } else {
                        let interpolation = if v["mode"].is_null() {
                            self.curve
                                .keys
                                .iter()
                                .rev()
                                .find(|k| k.at <= frame)
                                .map_or(Mode::Smooth, |k| k.mode)
                        } else {
                            mode()?
                        };
                        Edit::Set(frame, y, interpolation)
                    }
                }
                "insert" => {
                    let frame = local()?;
                    if let Some(key) = self.curve.keys.iter().rev().find(|k| k.at < frame)
                        && !self.contains(key.at)
                        && self.curve.keys.last().is_some_and(|k| k.at > frame)
                        && matches!(key.mode, Mode::Bezier { .. } | Mode::Smooth)
                    {
                        return Err("Le début de la courbe est masqué dans cette instance".into());
                    }
                    Edit::Insert(frame)
                }
                "clear" => {
                    if self.curve.keys.iter().any(|k| !self.contains(k.at)) {
                        return Err("Des clés sont masquées dans cette instance".into());
                    }
                    Edit::Clear(local()?)
                }
                "remove" => Edit::Remove(ids(0)?),
                "reverse" => Edit::Reverse(ids(0)?),
                "stretch" => {
                    let keys = ids(0)?;
                    let pivot = local()?;
                    let ratio = |name: &str| {
                        v[name]
                            .as_u64()
                            .and_then(|n| u32::try_from(n).ok())
                            .filter(|n| *n > 0)
                            .ok_or("Rapport de dilatation invalide")
                    };
                    let (num, den) = (ratio("num")?, ratio("den")?);
                    for k in self
                        .curve
                        .keys
                        .iter()
                        .filter(|k| keys.binary_search(&k.id).is_ok())
                    {
                        if !self.contains(gm_core::stretch_at(k.at, pivot, num, den)?) {
                            return Err(
                                "La dilatation ferait sortir une clé de la plage de montage".into(),
                            );
                        }
                    }
                    Edit::Stretch(keys, pivot, num, den)
                }
                "mode" => Edit::SetMode(ids(0)?, mode()?),
                "duplicate" => Edit::Duplicate(ids(delta()?)?, delta()?),
                "move" => {
                    let d = delta()?;
                    Edit::Move(
                        ids(d)?,
                        d,
                        if v.get("deltaValue").is_some() {
                            value("deltaValue")?
                        } else {
                            0.
                        },
                    )
                }
                _ => return Err("Action de courbe inconnue".into()),
            },
        )
    }
}

impl Session {
    fn active_owner(&self, kind: Kind) -> ClipId {
        if is_title(kind) {
            self.title
        } else {
            self.clip
        }
    }

    fn channel(&self, property: PropertyRef) -> Result<Channel<'_>, String> {
        let PropertyRef { owner, kind } = property;
        if self.read_only() {
            return Err("Enregistrer une copie pour modifier cette animation".into());
        }
        if self.active_owner(kind) != owner {
            return Err("La sélection a changé".into());
        }
        if is_title(kind) {
            if self.snapshot.locked[2] {
                return Err("Piste des titres verrouillée".into());
            }
            let scope = self.scope();
            let title = scope
                .titles
                .iter()
                .find(|t| t.id == owner)
                .ok_or("Titre absent")?;
            Ok(Channel {
                curve: title.curve(kind).ok_or("Propriété de titre incorrecte")?,
                span: scope
                    .projected(title.start, title.end)
                    .ok_or("Pose hors de l’instance")?,
                origin: scope.offset + i128::from(title.start),
                sequence: scope.sequence,
            })
        } else {
            let scope = self.scope();
            let clip = scope
                .clips
                .iter()
                .find(|c| c.id == owner)
                .ok_or("Plan absent")?;
            let track = scope.track(clip.track).ok_or("Piste absente")?;
            if kind == Kind::Gain {
                if clip.linked_audio.is_none() || track.locked_audio {
                    return Err("Piste audio absente ou verrouillée".into());
                }
            } else if track.locked_video {
                return Err("Piste vidéo verrouillée".into());
            }
            Ok(Channel {
                curve: clip.curve(kind).ok_or("Propriété de plan incorrecte")?,
                span: scope
                    .projected(clip.start, clip.end)
                    .ok_or("Plan hors de l’instance")?,
                origin: scope.offset + i128::from(clip.start),
                sequence: scope.sequence,
            })
        }
    }

    fn edits(&self, payload: &Value, gesture: Option<&Gesture>) -> Result<Action, String> {
        let batch = match payload.get("edits") {
            None => std::slice::from_ref(payload),
            Some(v) => v
                .as_array()
                .filter(|a| (1..=8).contains(&a.len()))
                .ok_or("Lot de propriétés incorrect")?,
        };
        let mut actions = Vec::with_capacity(batch.len());
        let mut seen = Vec::with_capacity(batch.len());
        let mut sequence = None;
        let owner = target(&batch[0])?.owner;
        for v in batch {
            let property = target(v)?;
            if owner != property.owner || seen.contains(&property.kind) {
                return Err("Choisir des propriétés distinctes du même objet".into());
            }
            seen.push(property.kind);
            let channel = self.channel(property)?;
            sequence = channel.sequence;
            let edit = channel.edit(v, gesture.map(|g| g.frame))?;
            if let Some(g) = gesture {
                let same = match (&edit, &g.ids) {
                    (Edit::Rest(_) | Edit::Set(..), None) => {
                        same_control(g.target.kind, property.kind)
                    }
                    (Edit::Move(ids, ..) | Edit::SetMode(ids, _), Some(frozen)) => {
                        g.target.kind == property.kind && ids == frozen
                    }
                    _ => false,
                };
                if owner != g.owner() || !same {
                    return Err("La cible du geste a changé".into());
                }
            }
            actions.push(Action::EditProperty(property, edit));
        }
        let action = Action::Group(actions);
        Ok(if let Some(seq) = sequence {
            Action::InSequence(seq, Box::new(action))
        } else {
            action
        })
    }

    pub(in crate::session) fn edit_property(&mut self, v: &Value) -> Result<(), String> {
        self.commit(Some(self.edits(v, None)?), false)
    }

    pub(in crate::session) fn begin_gesture(&mut self, v: &Value) -> Result<(), String> {
        let target = target(v)?;
        self.channel(target)?;
        if self.playback.take().is_some() {
            self.schedule(true)?;
        }
        self.gesture = Some(Gesture {
            session: self.controller.session(),
            revision: self.snapshot.revision,
            path: self.chain.clone(),
            frame: self.frame,
            target,
            ids: selection(v)?.filter(|ids| !ids.is_empty()),
            staged: None,
        });
        Ok(())
    }

    pub(in crate::session) fn preview_gesture(&mut self, v: &Value) -> Result<(), String> {
        let mut g = self.gesture.take().ok_or("Le geste a été interrompu")?;
        g.check(self)?;
        g.staged = None;
        self.path_update |= is_title(g.target.kind);
        let result = self.edits(v, Some(&g)).and_then(|action| {
            let preview = self.controller.preview(&action)?;
            g.staged = Some((action, preview));
            Ok(())
        });
        // Un échantillon invalide efface l'ancien aperçu. Relâcher ici
        // ne doit surtout pas appliquer le dernier déplacement valide.
        self.gesture = Some(g);
        self.schedule(true)?;
        result
    }

    pub(in crate::session) fn commit_gesture(&mut self) -> Result<(), String> {
        let g = self.gesture.take().ok_or("Le geste a été interrompu")?;
        self.path_update |= is_title(g.target.kind);
        let result = g.check(self).and_then(|_| match g.staged {
            Some((action, _)) => self.commit(Some(action), false),
            None => Ok(()),
        });
        if result.is_err() {
            self.schedule(true)?;
        }
        result
    }

    pub(in crate::session) fn cancel_gesture(&mut self) -> Result<(), String> {
        if let Some(g) = self.gesture.take() {
            self.path_update |= is_title(g.target.kind);
            self.schedule(true)?;
        }
        Ok(())
    }
}
