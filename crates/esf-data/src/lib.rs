//! Reads the EVE Online static data (SDE) the dogma engine calculates with.
//!
//! The data comes as flatbuffers built by
//! [sde-patched](https://github.com/EVEShipFit/sde-patched). Load `sde.dat` into
//! [`Sde`], and hand it to the engine.

#![warn(missing_docs)]
#![warn(clippy::missing_errors_doc)]

mod decimal;
mod error;
mod fold;
mod info;
mod sde;

pub use decimal::sde_decimal;
pub use error::Error;
pub use fold::{fold_case, fold_char};
pub use info::{
    DogmaAttributeMeta, DogmaEffectMeta, DogmaModifier, Info, InfoEsf, InfoExport, InfoName,
};
pub use sde::{
    InfoNameSde, MIN_SDE_VERSION, Names, Sde, SkillData, SkillIndex, SkillModifier, eve,
};

/// The traits hand out flatbuffers types; implementing them needs this exact
/// version.
pub use flatbuffers;
