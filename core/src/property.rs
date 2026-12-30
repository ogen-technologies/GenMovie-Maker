//! Les clés sont attachées à la pose, indépendamment du média et de sa phase.
//! Les conversions depuis l'ancienne commande Y interviennent à la frontière.
use crate::project::{MAX_EXACT, MAX_ITEMS};
use crate::{
    Clip, Curve, EditProperty, Key, KeyId, Mode, Project, PropertyKind, PropertyRef, Title,
};
use serde::de::{Deserializer, Error, MapAccess, Visitor};
use std::collections::{BTreeMap, BTreeSet};

type Curves = BTreeMap<PropertyKind, Vec<Key>>;

/// Dilatation autour d'un pivot. Les demi-images sont arrondies en
/// s'éloignant du pivot pour préserver la symétrie des clés.
pub fn stretch_at(at: i64, pivot: i64, num: u32, den: u32) -> Result<i64, String> {
    if num == 0 || den == 0 {
        return Err("La dilatation exige un rapport positif".into());
    }
    if at.unsigned_abs() > MAX_EXACT || pivot.unsigned_abs() > MAX_EXACT {
        return Err("Clé ou pivot hors limites".into());
    }
    let delta = i128::from(at) - i128::from(pivot);
    let scale = i128::from(den);
    let span = (delta.abs() * i128::from(num) + scale / 2) / scale;
    let value = i128::from(pivot) + delta.signum() * span;
    i64::try_from(value)
        .ok()
        .filter(|v| v.unsigned_abs() <= MAX_EXACT)
        .ok_or_else(|| "Dilatation hors de la grille temporelle".into())
}

/// La désérialisation standard d'une map remplacerait la première courbe
/// silencieusement en présence de deux entrées pour la même propriété.
pub(crate) fn read_curves<'de, D: Deserializer<'de>>(d: D) -> Result<Curves, D::Error> {
    struct CurvesVisitor;
    impl<'de> Visitor<'de> for CurvesVisitor {
        type Value = Curves;
        fn expecting(&self, out: &mut std::fmt::Formatter) -> std::fmt::Result {
            out.write_str("une courbe par propriété")
        }
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Curves, A::Error> {
            let mut curves = Curves::new();
            while let Some(kind) = map.next_key::<PropertyKind>()? {
                if curves.contains_key(&kind) {
                    return Err(A::Error::custom("Propriété en double"));
                }
                curves.insert(kind, map.next_value()?);
            }
            Ok(curves)
        }
    }
    d.deserialize_map(CurvesVisitor)
}

impl PropertyKind {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::X => "position X",
            Self::Y => "position Y",
            Self::Size => "taille",
            Self::Opacity => "opacité",
            Self::PanX => "panoramique X",
            Self::PanY => "panoramique Y",
            Self::Zoom => "zoom",
            Self::ClipOpacity => "opacité du plan",
            Self::Gain => "gain du son lié",
            Self::Rotation => "rotation",
            Self::MaskX => "position X du masque",
            Self::MaskY => "position Y du masque",
        }
    }

    pub(crate) fn accepts(self, v: f64) -> bool {
        match self {
            Self::X | Self::Y => v.abs() <= 1e7,
            Self::Size => (1.0..=2048.0).contains(&v),
            Self::Opacity | Self::ClipOpacity | Self::MaskX | Self::MaskY => {
                (0.0..=1.0).contains(&v)
            }
            Self::Gain => (0.0..=16.0).contains(&v),
            Self::Rotation => v.abs() <= 3600.0,
            Self::PanX | Self::PanY => v.abs() <= 8192.0,
            Self::Zoom => (1.0..=4.0).contains(&v),
        }
    }

    fn check(self, v: f64) -> Result<(), String> {
        if self.accepts(v) {
            Ok(())
        } else {
            Err(format!("Valeur hors limites pour {}", self.label()))
        }
    }

    pub(crate) fn for_title(self) -> bool {
        matches!(self, Self::X | Self::Y | Self::Size | Self::Opacity)
    }
}

fn curve(curves: &Curves, kind: PropertyKind, rest: f64) -> Curve<'_> {
    Curve {
        rest,
        keys: curves.get(&kind).map(Vec::as_slice).unwrap_or_default(),
    }
}

impl Title {
    pub fn curve(&self, kind: PropertyKind) -> Option<Curve<'_>> {
        let rest = match kind {
            PropertyKind::X => self.x,
            PropertyKind::Y => self.y,
            PropertyKind::Size => self.size,
            PropertyKind::Opacity => self.opacity,
            _ => return None,
        };
        Some(curve(&self.curves, kind, rest))
    }

    /// Ancienne API Y, en images de la séquence contenant le titre.
    pub fn value_at(&self, frame: u64) -> f64 {
        curve(&self.curves, PropertyKind::Y, self.y).value_at(self.local(frame))
    }

    pub fn velocity_at(&self, frame: u64, fps: [u32; 2]) -> Option<f64> {
        curve(&self.curves, PropertyKind::Y, self.y).velocity_at(self.local(frame), fps)
    }

    fn local(&self, frame: u64) -> i64 {
        (i128::from(frame) - i128::from(self.start)).clamp(i64::MIN.into(), i64::MAX.into()) as i64
    }

    pub(crate) fn bytes(&self) -> usize {
        size_of::<Self>() + self.text.len() + curve_bytes(&self.curves)
    }
}

impl Clip {
    pub fn curve(&self, kind: PropertyKind) -> Option<Curve<'_>> {
        let rest = match kind {
            PropertyKind::PanX => self.look.pan_x,
            PropertyKind::PanY => self.look.pan_y,
            PropertyKind::Zoom => self.look.zoom,
            PropertyKind::Rotation => self.look.rotation,
            PropertyKind::MaskX => self.look.mask_x,
            PropertyKind::MaskY => self.look.mask_y,
            PropertyKind::ClipOpacity => self.opacity,
            PropertyKind::Gain if self.linked_audio.is_some() => self.gain,
            PropertyKind::X
            | PropertyKind::Y
            | PropertyKind::Size
            | PropertyKind::Opacity
            | PropertyKind::Gain => return None,
        };
        Some(curve(&self.curves, kind, rest))
    }

    pub(crate) fn bytes(&self) -> usize {
        size_of::<Self>()
            + self.speed.len() * size_of::<crate::SpeedKey>()
            + curve_bytes(&self.curves)
    }
}

fn curve_bytes(curves: &Curves) -> usize {
    // Au plus huit propriétés par plan ou quatre par titre dans une feuille.
    let leaf = if curves.is_empty() { 0 } else { 320 };
    leaf + curves
        .values()
        .map(|keys| keys.len() * size_of::<Key>())
        .sum::<usize>()
}

pub(crate) fn validate_curves(
    curves: &Curves,
    title: bool,
    next: u64,
    ids: &mut BTreeSet<KeyId>,
) -> Result<(), String> {
    for (&kind, keys) in curves {
        if kind.for_title() != title {
            return Err("Propriété incompatible avec cet élément".into());
        }
        if keys.len() > MAX_ITEMS - ids.len() {
            return Err("Trop de clés dans le projet".into());
        }
        for key in keys {
            if key.id.0 == 0
                || key.id.0 >= next
                || !ids.insert(key.id)
                || key.at.unsigned_abs() > MAX_EXACT
            {
                return Err("Identifiant de clé répété ou temps invalide".into());
            }
            kind.check(key.value)?;
            key.mode.validate()?;
        }
        for segment in keys.windows(2) {
            let (a, b) = (&segment[0], &segment[1]);
            if a.at >= b.at {
                return Err("Deux clés à la même image ou ordre invalide".into());
            }
            a.mode.validate_segment(kind, a.value, b.value)?;
        }
    }
    Ok(())
}

/// Un changement d'entrée retire le même delta aux temps des clés, y compris
/// celles que le nouveau rognage masque. Un simple déplacement n'appelle pas ceci.
pub(crate) fn rebase(curves: &mut Curves, delta: i128) -> Result<(), String> {
    for key in curves.values_mut().flatten() {
        key.at = i64::try_from(i128::from(key.at) - delta)
            .map_err(|_| "Décalage des clés hors limites")?;
    }
    Ok(())
}

pub(crate) fn resize_curves(curves: &mut Curves, sx: f64, sy: f64) {
    for (kind, keys) in curves {
        for key in keys.iter_mut() {
            key.value = match kind {
                PropertyKind::X | PropertyKind::PanX => key.value * sx,
                PropertyKind::Y | PropertyKind::PanY => key.value * sy,
                PropertyKind::Size => (key.value * sx.min(sy)).max(1.0),
                PropertyKind::Opacity
                | PropertyKind::ClipOpacity
                | PropertyKind::Zoom
                | PropertyKind::Rotation
                | PropertyKind::MaskX
                | PropertyKind::MaskY
                | PropertyKind::Gain => key.value,
            };
        }
    }
}

impl Project {
    pub(crate) fn remap_keys(&mut self, curves: &mut Curves) -> Result<(), String> {
        for key in curves.values_mut().flatten() {
            key.id = KeyId(self.allocate()?);
        }
        Ok(())
    }

    pub(crate) fn edit_property(
        &mut self,
        target: PropertyRef,
        edit: &EditProperty,
    ) -> Result<(), String> {
        let PropertyRef { owner, kind } = target;
        if let EditProperty::Duplicate(ids, _) = edit {
            if ids.len() > MAX_ITEMS {
                return Err("Trop de clés sélectionnées".into());
            }
            self.check_capacity(ids.len() * size_of::<Key>())?;
        }
        let (rest, curves, span) = if kind.for_title() {
            self.titles_free()?;
            let t = self
                .titles
                .iter_mut()
                .find(|t| t.id == owner)
                .ok_or("Titre ou propriété introuvable")?;
            let rest = match kind {
                PropertyKind::X => &mut t.x,
                PropertyKind::Y => &mut t.y,
                PropertyKind::Opacity => &mut t.opacity,
                PropertyKind::Size => &mut t.size,
                _ => return Err("Propriété de titre invalide".into()),
            };
            (rest, &mut t.curves, t.start..t.end)
        } else {
            let i = if kind == PropertyKind::Gain {
                self.audio_index(owner)?
            } else {
                self.video_index(owner)?
            };
            let c = &mut self.clips[i];
            let rest = match kind {
                PropertyKind::PanX => &mut c.look.pan_x,
                PropertyKind::PanY => &mut c.look.pan_y,
                PropertyKind::Zoom => &mut c.look.zoom,
                PropertyKind::Rotation => &mut c.look.rotation,
                PropertyKind::MaskX => &mut c.look.mask_x,
                PropertyKind::MaskY => &mut c.look.mask_y,
                PropertyKind::ClipOpacity => &mut c.opacity,
                PropertyKind::Gain => &mut c.gain,
                PropertyKind::X | PropertyKind::Y | PropertyKind::Size | PropertyKind::Opacity => {
                    return Err("Propriété de plan invalide".into());
                }
            };
            (rest, &mut c.curves, c.start..c.end)
        };
        let duration = span
            .end
            .checked_sub(span.start)
            .filter(|&n| n <= MAX_EXACT)
            .ok_or("Durée hors limites")? as i64;
        let keys = curves.entry(kind).or_default();
        let mut editor = Editor {
            kind,
            rest,
            keys,
            duration,
            next: &mut self.next_id,
        };
        editor.apply(edit)?;
        if keys.is_empty() {
            curves.remove(&kind);
        }
        Ok(())
    }
}

struct Editor<'a> {
    kind: PropertyKind,
    rest: &'a mut f64,
    keys: &'a mut Vec<Key>,
    duration: i64,
    next: &'a mut u64,
}

impl Editor<'_> {
    fn allocate(&mut self) -> Result<KeyId, String> {
        let id = KeyId(*self.next);
        *self.next = self
            .next
            .checked_add(1)
            .filter(|&n| n <= MAX_EXACT)
            .ok_or("Identifiants épuisés")?;
        Ok(id)
    }

    fn visible(&self, at: i64) -> Result<(), String> {
        if (0..self.duration).contains(&at) {
            Ok(())
        } else {
            Err("Clé masquée ou image hors de la pose".into())
        }
    }

    fn value_at(&self, at: i64) -> f64 {
        Curve {
            rest: *self.rest,
            keys: self.keys,
        }
        .value_at(at)
    }

    fn apply(&mut self, edit: &EditProperty) -> Result<(), String> {
        use EditProperty::*;
        match *edit {
            Rest(value) => {
                self.kind.check(value)?;
                *self.rest = value;
            }
            Set(at, value, mode) => {
                self.visible(at)?;
                self.kind.check(value)?;
                mode.validate()?;
                match self.keys.binary_search_by_key(&at, |k| k.at) {
                    Ok(i) => {
                        self.keys[i].value = value;
                        self.keys[i].mode = mode;
                    }
                    Err(i) => self.insert(i, at, value, mode)?,
                }
            }
            Insert(at) => {
                self.visible(at)?;
                let i = self
                    .keys
                    .binary_search_by_key(&at, |k| k.at)
                    .err()
                    .ok_or("Une clé existe déjà à cet instant")?;
                let value = self.value_at(at);
                let mut mode = if self.keys.is_empty() {
                    Mode::Smooth
                } else {
                    Mode::Hold
                };
                if i > 0 && i < self.keys.len() {
                    let a = &self.keys[i - 1];
                    let u = (at - a.at) as f64 / (self.keys[i].at - a.at) as f64;
                    let (left, right) = a.mode.split(u)?;
                    if left != a.mode {
                        self.visible(a.at)?;
                    }
                    self.keys[i - 1].mode = left;
                    mode = right;
                }
                self.insert(i, at, value, mode)?;
            }
            Clear(at) => {
                self.visible(at)?;
                for key in self.keys.iter() {
                    self.visible(key.at)?;
                }
                *self.rest = self.value_at(at);
                self.keys.clear();
            }
            Remove(ref ids) => {
                let indices = self.selection(ids)?;
                if indices.len() == self.keys.len() {
                    *self.rest = self.keys[0].value;
                }
                let mut remove = indices.into_iter().peekable();
                let mut i = 0;
                self.keys.retain(|_| {
                    let keep = remove.next_if_eq(&i).is_none();
                    i += 1;
                    keep
                });
            }
            Move(ref ids, dt, dv) => {
                for i in self.selection(ids)? {
                    let at = self.translated(self.keys[i].at, dt)?;
                    let value = self.keys[i].value + dv;
                    self.kind.check(value)?;
                    self.keys[i].at = at;
                    self.keys[i].value = value;
                }
                self.sort()?;
            }
            Duplicate(ref ids, dt) => {
                let selection = self.selection(ids)?;
                if selection.len() > MAX_ITEMS - self.keys.len() {
                    return Err("Trop de clés".into());
                }
                for i in selection {
                    let mut copy = self.keys[i].clone();
                    copy.at = self.translated(copy.at, dt)?;
                    copy.id = self.allocate()?;
                    self.keys.push(copy);
                }
                self.sort()?;
            }
            Stretch(ref ids, pivot, num, den) => {
                for i in self.selection(ids)? {
                    let at = stretch_at(self.keys[i].at, pivot, num, den)?;
                    self.visible(at)?;
                    self.keys[i].at = at;
                }
                self.sort()?;
            }
            Reverse(ref ids) => {
                let indices = self.selection(ids)?;
                let (first, last) = (indices[0], indices[indices.len() - 1]);
                if first == last || last - first + 1 != indices.len() {
                    return Err("Sélectionnez au moins deux clés consécutives".into());
                }
                reverse(&mut self.keys[first..=last], self.kind)?;
            }
            SetMode(ref ids, mode) => {
                mode.validate()?;
                for i in self.selection(ids)? {
                    self.keys[i].mode = mode;
                }
            }
        }
        Ok(())
    }

    fn insert(&mut self, i: usize, at: i64, value: f64, mode: Mode) -> Result<(), String> {
        if self.keys.len() >= MAX_ITEMS {
            return Err("Trop de clés".into());
        }
        let id = self.allocate()?;
        self.keys.insert(
            i,
            Key {
                id,
                at,
                value,
                mode,
            },
        );
        Ok(())
    }

    fn selection(&self, ids: &[KeyId]) -> Result<Vec<usize>, String> {
        if ids.is_empty() || ids.len() > self.keys.len() {
            return Err("Sélection de clés vide ou périmée".into());
        }
        let selected: BTreeSet<_> = ids.iter().copied().collect();
        if selected.len() != ids.len() {
            return Err("Clé sélectionnée plusieurs fois".into());
        }
        let mut indices = Vec::with_capacity(ids.len());
        for (index, key) in self.keys.iter().enumerate() {
            if selected.contains(&key.id) {
                self.visible(key.at)?;
                indices.push(index);
            }
        }
        if indices.len() != ids.len() {
            return Err("Une clé n’appartient plus à cette propriété".into());
        }
        Ok(indices)
    }

    fn translated(&self, at: i64, delta: i64) -> Result<i64, String> {
        let target = at
            .checked_add(delta)
            .ok_or("Décalage de clé hors limites")?;
        self.visible(target)?;
        Ok(target)
    }

    fn sort(&mut self) -> Result<(), String> {
        self.keys.sort_unstable_by_key(|k| k.at);
        if self.keys.windows(2).any(|p| p[0].at == p[1].at) {
            return Err("Deux clés à la même image".into());
        }
        Ok(())
    }
}

/// Les modes décrivent les segments sortants. La dernière sortie, extérieure
/// à l'intervalle inversé, garde son mode. Les identifiants suivent les valeurs.
fn reverse(keys: &mut [Key], kind: PropertyKind) -> Result<(), String> {
    let last = keys.len() - 1;
    let sum = keys[0].at + keys[last].at;
    let tail = keys[last].mode;
    for i in (1..=last).rev() {
        let a = &keys[i - 1];
        let b = &keys[i];
        if a.mode == Mode::Hold
            && a.value != b.value
            && (kind == PropertyKind::Gain || b.at - a.at > 1)
        {
            return Err("Inversion exacte impossible pour un maintien non constant".into());
        }
        keys[i].mode = a.mode.reversed();
    }
    keys[0].mode = tail;
    for k in keys.iter_mut() {
        k.at = sum - k.at;
    }
    keys.reverse();
    Ok(())
}
