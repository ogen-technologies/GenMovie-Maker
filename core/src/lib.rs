//! Domaine et évaluation sans Qt, sans codec et sans accès aux médias.
#![forbid(unsafe_code)]
mod commands;
mod composition;
mod curve;
mod effects;
mod fixture;
mod geometry;
mod graphic;
mod history;
mod look;
mod model;
mod presets;
mod project;
mod property;
mod relations;
mod sequence;
mod speed;
mod time;
mod timecode;
mod tracks;
mod variant;

pub use commands::Action;
pub use composition::{Composition, Instance};
pub use effects::{EditEffects, Effect, EffectKind, EffectStack, MAX_EFFECTS};
pub use geometry::inverse_basis;
pub use graphic::{Graphic, GraphicKind, TextAlign};
pub use history::{Applied, Controller, Submit, SubmitError};
pub use look::{BlendMode, Look, MaskShape};
pub use model::*;
pub use presets::MotionPreset;
pub use project::{PROJECT_SCHEMA, validate_dag};
pub use property::stretch_at;
pub use relations::TitleRelations;
pub use sequence::SequenceView;
pub use speed::{MAX_SPEED_KEYS, SpeedKey};
pub use time::{Time, frame_at};
pub use timecode::Timecode;
pub use variant::{CropKey, Framing, MAX_CROP_KEYS, MAX_VARIANTS, OutputView, Variant};

#[cfg(test)]
mod tests;

#[cfg(test)]
mod effect_tests;

#[cfg(test)]
mod sequence_tests;

#[cfg(test)]
mod track_tests;

#[cfg(test)]
mod variant_tests;
