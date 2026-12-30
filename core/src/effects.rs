//! Pile de corrections par plan, dans l'ordre d'évaluation. Chaque opération
//! ne lit que le pixel courant, sa position et l’indice source. La capacité borne le coût par image et la
//! taille de la pile dans un plan de rendu, sans allocation supplémentaire.
use crate::{ClipId, EffectId, Project, project::MAX_EXACT};
use serde::de::{Error, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

pub const MAX_EFFECTS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EffectKind {
    Exposure,
    Saturation,
    Contrast,
    Temperature,
    Vignette,
    Shadows,
    Highlights,
    BlackPoint,
    Vibrance,
    Tint,
    Hue,
    SplitTone,
    Silver,
    Sepia,
    Bleach,
    Grain,
    Dust,
    LightLeak,
    Flare,
    Letterbox,
    Scanlines,
    Halftone,
    Posterize,
}

impl EffectKind {
    /// Valeurs de départ en unités du moteur. L’interface ne convertit en
    /// pourcentages qu’à l’affichage. Aucune valeur ne dépend de la langue.
    pub const CATALOG: [(Self, f64); 23] = [
        (Self::Exposure, 0.3),
        (Self::Contrast, 1.1),
        (Self::Temperature, 0.1),
        (Self::Saturation, 1.1),
        (Self::Vignette, 0.25),
        (Self::Shadows, 0.30),
        (Self::Highlights, -0.30),
        (Self::BlackPoint, 0.20),
        (Self::Vibrance, 0.40),
        (Self::Tint, 0.15),
        (Self::Hue, 30.),
        (Self::SplitTone, 0.60),
        (Self::Silver, 1.),
        (Self::Sepia, 0.75),
        (Self::Bleach, 0.65),
        (Self::Grain, 0.25),
        (Self::Dust, 0.35),
        (Self::LightLeak, 0.30),
        (Self::Flare, 0.40),
        (Self::Letterbox, 0.50),
        (Self::Scanlines, 0.30),
        (Self::Halftone, 0.65),
        (Self::Posterize, 0.75),
    ];

    pub const fn since_schema(self) -> u32 {
        match self {
            Self::Exposure
            | Self::Saturation
            | Self::Contrast
            | Self::Temperature
            | Self::Vignette => 6,
            _ => 7,
        }
    }

    pub const fn bounds(self) -> (f64, f64) {
        match self {
            Self::Exposure => (-3., 3.),
            Self::Saturation | Self::Contrast => (0., 2.),
            Self::Temperature
            | Self::Shadows
            | Self::Highlights
            | Self::BlackPoint
            | Self::Vibrance
            | Self::Tint => (-1., 1.),
            Self::Hue => (-180., 180.),
            Self::Vignette
            | Self::SplitTone
            | Self::Silver
            | Self::Sepia
            | Self::Bleach
            | Self::Grain
            | Self::Dust
            | Self::LightLeak
            | Self::Flare
            | Self::Letterbox
            | Self::Scanlines
            | Self::Halftone
            | Self::Posterize => (0., 1.),
        }
    }

    pub const fn neutral(self) -> f64 {
        match self {
            Self::Saturation | Self::Contrast => 1.,
            _ => 0.,
        }
    }

    pub(crate) fn accepts(self, amount: f64) -> bool {
        let (min, max) = self.bounds();
        (min..=max).contains(&amount)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Effect {
    pub id: EffectId,
    pub kind: EffectKind,
    pub amount: f64,
    pub enabled: bool,
}

impl Effect {
    const EMPTY: Self = Self {
        id: EffectId(0),
        kind: EffectKind::Exposure,
        amount: 0.,
        enabled: false,
    };

    pub fn is_active(&self) -> bool {
        self.enabled && self.amount != self.kind.neutral()
    }

    fn validate(&self) -> Result<(), String> {
        if !(1..=MAX_EXACT).contains(&self.id.0) {
            return Err("Identifiant d’effet invalide".into());
        }
        if !self.kind.accepts(self.amount) {
            return Err("Intensité de l’effet hors limites".into());
        }
        Ok(())
    }
}

/// Seules les occurrences utilisées sont sérialisées. Toute construction
/// vérifie les bornes, même pour les effets temporairement désactivés.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectStack {
    slots: [Effect; MAX_EFFECTS],
    len: usize,
}

impl Default for EffectStack {
    fn default() -> Self {
        Self {
            slots: [Effect::EMPTY; MAX_EFFECTS],
            len: 0,
        }
    }
}

impl EffectStack {
    pub fn new(effects: &[Effect]) -> Result<Self, String> {
        let mut stack = Self::default();
        for &effect in effects {
            stack.push(effect)?;
        }
        Ok(stack)
    }

    pub fn as_slice(&self) -> &[Effect] {
        &self.slots[..self.len]
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Effect> {
        self.as_slice().iter()
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn is_active(&self) -> bool {
        self.iter().any(Effect::is_active)
    }

    fn push(&mut self, effect: Effect) -> Result<(), String> {
        if self.len == MAX_EFFECTS {
            return Err(format!("Limite de {MAX_EFFECTS} effets par plan atteinte"));
        }
        effect.validate()?;
        if self.iter().any(|e| e.id == effect.id) {
            return Err("Identifiant d’effet dupliqué".into());
        }
        self.slots[self.len] = effect;
        self.len += 1;
        Ok(())
    }

    fn index(&self, id: EffectId) -> Result<usize, String> {
        self.iter()
            .position(|e| e.id == id)
            .ok_or_else(|| "Effet introuvable sur ce plan".to_string())
    }

    fn relocate(&mut self, from: usize, to: usize) -> Result<(), String> {
        if to >= self.len {
            return Err("Position de l’effet hors de la pile".into());
        }
        if from < to {
            self.slots[from..=to].rotate_left(1);
        } else if from > to {
            self.slots[to..=from].rotate_right(1);
        }
        Ok(())
    }
}

impl<'a> IntoIterator for &'a EffectStack {
    type Item = &'a Effect;
    type IntoIter = std::slice::Iter<'a, Effect>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl Serialize for EffectStack {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.as_slice().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for EffectStack {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Bounded;
        impl<'de> Visitor<'de> for Bounded {
            type Value = EffectStack;

            fn expecting(&self, out: &mut std::fmt::Formatter) -> std::fmt::Result {
                write!(out, "une pile de {MAX_EFFECTS} effets au maximum")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut stack = EffectStack::default();
                while let Some(effect) = seq.next_element()? {
                    stack.push(effect).map_err(A::Error::custom)?;
                }
                Ok(stack)
            }
        }
        d.deserialize_seq(Bounded)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EditEffects {
    Add(EffectKind, f64),
    Set(EffectId, f64),
    Enable(EffectId, bool),
    /// Position absolue après déplacement, à partir de zéro.
    Move(EffectId, usize),
    Remove(EffectId),
    Duplicate(EffectId),
    /// Collage complet avec de nouveaux identifiants. Une pile vide efface tout.
    Replace(EffectStack),
}

impl Project {
    pub(crate) fn remap_effects(&mut self, stack: &mut EffectStack) -> Result<(), String> {
        for effect in &mut stack.slots[..stack.len] {
            effect.id = EffectId(self.allocate()?);
        }
        Ok(())
    }

    pub(crate) fn edit_effects(&mut self, id: ClipId, edit: EditEffects) -> Result<(), String> {
        use EditEffects::*;
        let clip = self.video_index(id)?;
        let mut stack = self.clips[clip].look.effects;
        match edit {
            Add(kind, amount) => stack.push(Effect {
                id: EffectId(self.allocate()?),
                kind,
                amount,
                enabled: true,
            })?,
            Set(id, amount) => {
                let index = stack.index(id)?;
                stack.slots[index].amount = amount;
                stack.slots[index].validate()?;
            }
            Enable(id, enabled) => {
                let index = stack.index(id)?;
                stack.slots[index].enabled = enabled;
            }
            Move(id, target) => stack.relocate(stack.index(id)?, target)?,
            Remove(id) => {
                let index = stack.index(id)?;
                stack.slots.copy_within(index + 1..stack.len, index);
                stack.len -= 1;
                stack.slots[stack.len] = Effect::EMPTY;
            }
            Duplicate(id) => {
                let index = stack.index(id)?;
                stack.push(Effect {
                    id: EffectId(self.allocate()?),
                    ..stack.slots[index]
                })?;
                stack.relocate(stack.len - 1, index + 1)?;
            }
            Replace(mut copy) => {
                if copy != stack {
                    self.remap_effects(&mut copy)?;
                    stack = copy;
                }
            }
        }
        self.clips[clip].look.effects = stack;
        Ok(())
    }
}
