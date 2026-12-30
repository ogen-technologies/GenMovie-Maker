//! Une variante recadre le résultat de la séquence principale. Elle partage
//! l'horloge, les médias et les calques de cette séquence, sans les dupliquer.
use crate::project::{MAX_EXACT, MAX_ITEMS};
use crate::{Format, FramePlan, KeyId, Mode, Project, SequenceId};
use serde::de::{Deserializer, Error, IgnoredAny, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, marker::PhantomData};

pub const MAX_VARIANTS: usize = 8;
pub const MAX_CROP_KEYS: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Framing {
    /// Fractions du débattement disponible après remplissage puis zoom.
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
}

impl Default for Framing {
    fn default() -> Self {
        Self {
            x: 0.5,
            y: 0.5,
            zoom: 1.0,
        }
    }
}

impl Framing {
    pub fn validate(&self) -> Result<(), String> {
        if !(0.0..=1.0).contains(&self.x)
            || !(0.0..=1.0).contains(&self.y)
            || !(1.0..=4.0).contains(&self.zoom)
        {
            return Err("Cadrage hors limites, positions de 0 à 1 et zoom de 1 à 4".into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CropKey {
    pub id: KeyId,
    /// Image absolue dans la séquence principale, même après un rognage.
    pub frame: u64,
    pub pose: Framing,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Variant {
    pub id: SequenceId,
    pub source: SequenceId,
    pub width: u32,
    pub height: u32,
    #[serde(deserialize_with = "read_keys")]
    pub keys: Vec<CropKey>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct OutputView {
    pub width: u32,
    pub height: u32,
    pub pose: Framing,
}

fn dimensions(width: u32, height: u32) -> Result<(), String> {
    Format::validate_dimensions(width, height)?;
    if !width.is_multiple_of(2) || !height.is_multiple_of(2) {
        return Err("La largeur et la hauteur d’une variante doivent être paires".into());
    }
    Ok(())
}

impl OutputView {
    pub fn validate(&self) -> Result<(), String> {
        dimensions(self.width, self.height)?;
        self.pose.validate()
    }
}

impl FramePlan {
    pub fn output_format(&self) -> Format {
        self.output.map_or(self.format, |v| Format {
            width: v.width,
            height: v.height,
            ..self.format
        })
    }
}

impl Variant {
    pub(crate) fn bytes(&self) -> usize {
        size_of::<Self>() + self.keys.len() * size_of::<CropKey>()
    }

    pub fn at(&self, frame: u64) -> Framing {
        let i = self.keys.partition_point(|key| key.frame <= frame);
        if i == 0 {
            return self.keys.first().map_or_else(Framing::default, |k| k.pose);
        }
        let a = self.keys[i - 1];
        let Some(b) = self.keys.get(i) else {
            return a.pose;
        };
        let u = (frame - a.frame) as f64 / (b.frame - a.frame) as f64;
        let t = Mode::Smooth.progress(u).clamp(0.0, 1.0);
        let lerp = |a: f64, b: f64| a + (b - a) * t;
        Framing {
            x: lerp(a.pose.x, b.pose.x),
            y: lerp(a.pose.y, b.pose.y),
            zoom: lerp(a.pose.zoom, b.pose.zoom),
        }
    }
}

impl Project {
    pub fn variant(&self) -> Option<&Variant> {
        let id = self.active_variant?;
        self.variants.iter().find(|v| v.id == id)
    }

    pub fn output_format(&self) -> Format {
        self.variant().map_or(self.format, |v| Format {
            width: v.width,
            height: v.height,
            ..self.format
        })
    }

    pub(crate) fn output_at(&self, frame: u64) -> Result<Option<OutputView>, String> {
        if self.active_variant.is_none() {
            return Ok(None);
        }
        let v = self.variant().ok_or("Variante active introuvable")?;
        let view = OutputView {
            width: v.width,
            height: v.height,
            pose: v.at(frame),
        };
        view.validate()?;
        Ok(Some(view))
    }

    pub(crate) fn validate_variants(&self, keys: &mut BTreeSet<KeyId>) -> Result<(), String> {
        if self.variants.len() > MAX_VARIANTS {
            return Err("Au plus 8 variantes par projet".into());
        }
        if self.active_variant.is_some() && self.variant().is_none() {
            return Err("Variante active introuvable".into());
        }
        for (i, v) in self.variants.iter().enumerate() {
            if v.source != self.sequence
                || v.id == self.sequence
                || v.id.0 == 0
                || v.id.0 >= self.next_id
                || self.composition(v.id).is_some()
                || self.variants[..i].iter().any(|other| other.id == v.id)
            {
                return Err("Identifiant ou source de variante invalide".into());
            }
            dimensions(v.width, v.height)?;
            if self.variants[..i]
                .iter()
                .any(|other| (other.width, other.height) == (v.width, v.height))
            {
                return Err("Deux variantes ont les mêmes dimensions".into());
            }
            if v.keys.len() > MAX_CROP_KEYS || v.keys.len() > MAX_ITEMS - keys.len() {
                return Err("Trop de clés de cadrage dans la variante ou le projet".into());
            }
            let mut last = None;
            for key in &v.keys {
                if key.id.0 == 0
                    || key.id.0 >= self.next_id
                    || !keys.insert(key.id)
                    || key.frame >= MAX_EXACT
                    || last.is_some_and(|frame| frame >= key.frame)
                {
                    return Err("Identifiant ou image de clé de cadrage invalide ou répété".into());
                }
                key.pose.validate()?;
                last = Some(key.frame);
            }
        }
        Ok(())
    }

    pub(crate) fn select_variant(&mut self, size: Option<[u32; 2]>) -> Result<(), String> {
        let Some([width, height]) = size else {
            self.active_variant = None;
            return Ok(());
        };
        dimensions(width, height)?;
        if let Some(v) = self
            .variants
            .iter()
            .find(|v| (v.width, v.height) == (width, height))
        {
            self.active_variant = Some(v.id);
            return Ok(());
        }
        if self.variants.len() >= MAX_VARIANTS {
            return Err("Au plus 8 variantes par projet".into());
        }
        let id = self.allocate_sequence()?;
        self.variants.push(Variant {
            id,
            source: self.sequence,
            width,
            height,
            keys: vec![],
        });
        self.active_variant = Some(id);
        Ok(())
    }

    fn variant_index(&self) -> Result<usize, String> {
        self.variants
            .iter()
            .position(|v| Some(v.id) == self.active_variant)
            .ok_or_else(|| "Sélectionnez une variante de sortie".into())
    }

    pub(crate) fn delete_variant(&mut self) -> Result<(), String> {
        let index = self.variant_index()?;
        self.variants.remove(index);
        self.active_variant = None;
        Ok(())
    }

    pub(crate) fn edit_framing(&mut self, frame: u64, pose: Option<Framing>) -> Result<(), String> {
        let index = self.variant_index()?;
        if frame >= self.format.frames {
            return Err("Clé de cadrage masquée ou image hors de la séquence".into());
        }
        if let Some(pose) = pose {
            pose.validate()?;
        }
        let keys = &mut self.variants[index].keys;
        match (keys.binary_search_by_key(&frame, |k| k.frame), pose) {
            (Ok(i), Some(pose)) => keys[i].pose = pose,
            (Ok(i), None) => {
                keys.remove(i);
            }
            (Err(_), None) => return Err("Aucune clé de cadrage à cette image".into()),
            (Err(i), Some(pose)) => {
                if keys.len() >= MAX_CROP_KEYS {
                    return Err("Au plus 4096 clés de cadrage par variante".into());
                }
                let id = KeyId(self.allocate()?);
                self.variants[index]
                    .keys
                    .insert(i, CropKey { id, frame, pose });
            }
        }
        Ok(())
    }
}

// Borner chaque tableau dès sa lecture, sans allouer la longueur annoncée.
struct Bounded<T, const MAX: usize>(PhantomData<T>);

impl<'de, T: Deserialize<'de>, const MAX: usize> Visitor<'de> for Bounded<T, MAX> {
    type Value = Vec<T>;

    fn expecting(&self, out: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(out, "une liste de {MAX} éléments au plus")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<T>, A::Error> {
        let mut items = Vec::new();
        while items.len() < MAX {
            let Some(item) = seq.next_element()? else {
                return Ok(items);
            };
            items.push(item);
        }
        if seq.next_element::<IgnoredAny>()?.is_some() {
            return Err(A::Error::invalid_length(MAX + 1, &self));
        }
        Ok(items)
    }
}

pub(crate) fn read_variants<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Variant>, D::Error> {
    d.deserialize_seq(Bounded::<Variant, MAX_VARIANTS>(PhantomData))
}

fn read_keys<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<CropKey>, D::Error> {
    d.deserialize_seq(Bounded::<CropKey, MAX_CROP_KEYS>(PhantomData))
}
