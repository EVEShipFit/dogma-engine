//! Imports and exports EVE Online ship fits as an [`esf_dogma_engine::Fit`].
//!
//! [`import_fit()`] imports a fit as a user pastes it, in any format it
//! recognises (see [`import::FitFormat`]), and sets the states EVE gives an
//! imported fit. To read or write one format only:
//!
//! - esf/1, EVEShip.fit's own format, as text and as binary; see
//!   [`esf::load_esf`], [`esf::save_esf`] and [`esf::save_esf_binary`].
//! - EFT, the text format EVE copies fits to; see [`eft::load_eft`] and
//!   [`eft::save_eft`].
//! - ESI fittings, the fits a character saves in game; see
//!   [`esi::load_esi_fitting`] and [`esi::save_esi_fitting`].
//! - ESI killmails, the ship that died as it was fitted; see
//!   [`esi::load_esi_killmail`].
//! - EVEShip.fit links, of the versions before `v4`; see [`link::load_link`].
//! - DNA, the fits EVE links to in chat; see [`dna::load_dna`].
//!
//! EFT, ESI fittings and DNA carry no states; [`post_load()`] sets the ones EVE
//! would.
//!
//! Only EFT names its items; the other formats use type ids. English names
//! are found in `sde.dat`; add `names.dat` to also match names in the other
//! languages EVE supports when importing. An export is always English.
//!
//! ```no_run
//! use esf_data::{InfoNameSde, Sde};
//! use esf_dogma_engine::Character;
//! use esf_format::eft::save_eft;
//! use esf_format::import_fit;
//!
//! let sde = Sde::new(std::fs::read("sde.dat").unwrap()).unwrap();
//! let names = InfoNameSde::new(&sde, None).unwrap();
//!
//! let text = "[Rifter, My Rifter]\n200mm AutoCannon I";
//! let imported = import_fit(&sde, &names, text, Character::default()).unwrap();
//! let eft = save_eft(&sde, &imported.fit).unwrap();
//! ```

#![warn(missing_docs)]
#![warn(clippy::missing_errors_doc)]

pub mod dna;
pub mod eft;
pub mod esf;
pub mod esi;
pub mod import;
pub mod link;

mod flags;
mod hull;
mod listed;
mod post_load;

pub use import::import_fit;
pub use post_load::post_load;
