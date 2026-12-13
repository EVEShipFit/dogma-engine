//! esf/1, the EVEShip.fit format, as text and as binary.

mod catalog;
mod fit;
pub(crate) mod lookup;

use std::fmt;

use esf_data::InfoEsf;

pub use ::esf::{Entry, EsfFit, Location, State};
pub use fit::{from_fit, main_fit, to_fit};

use catalog::SdeCatalog;

/// Why a fit could not be read, written or turned into an engine fit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The document or fit breaks a rule of esf/1.
    Esf(::esf::Error),
    /// The fit is not of a ship, structure, container or deployable, so the
    /// dogma engine has nothing to calculate.
    NotAHull,
    /// An id does not fit the other side: above `i32::MAX` going into the
    /// dogma engine, or negative coming out of it.
    IdOutOfRange(i64),
    /// A rack has more than 256 slots.
    TooManySlots(Location),
    /// The mutaplasmid cannot mutate the item.
    NotMutable {
        /// The type id of the item.
        type_id: i32,
        /// The type id of the mutaplasmid.
        mutaplasmid: i32,
    },
}

impl From<::esf::Error> for Error {
    fn from(error: ::esf::Error) -> Self {
        Error::Esf(error)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Esf(error) => error.fmt(f),
            Error::NotAHull => write!(
                f,
                "only a fit of a ship, structure, container or deployable can be calculated"
            ),
            Error::IdOutOfRange(id) => write!(f, "ID {id} is out of range"),
            Error::TooManySlots(rack) => write!(f, "too many {rack} slots"),
            Error::NotMutable {
                type_id,
                mutaplasmid,
            } => write!(f, "mutaplasmid {mutaplasmid} does not apply to {type_id}"),
        }
    }
}

impl std::error::Error for Error {}

/// Whether a document is text, rather than binary.
pub fn is_text(data: &[u8]) -> bool {
    ::esf::is_text(data)
}

/// Load the fits of an esf/1 document, text or binary, in canonical form.
///
/// # Errors
///
/// [`Error::Esf`] if the document is not valid esf/1.
pub fn load_esf(info: &impl InfoEsf, data: &[u8]) -> Result<Vec<EsfFit>, Error> {
    Ok(::esf::load(data, &SdeCatalog::new(info))?)
}

/// Write fits as canonical esf/1 text.
///
/// # Errors
///
/// [`Error::Esf`] if a fit breaks a rule of esf/1, like naming a type `info`
/// does not know.
pub fn save_esf(info: &impl InfoEsf, fits: &[EsfFit]) -> Result<String, Error> {
    Ok(::esf::save(fits, &SdeCatalog::new(info))?)
}

/// Write fits as binary esf/1.
///
/// # Errors
///
/// [`Error::Esf`] if a fit breaks a rule of esf/1, like naming a type `info`
/// does not know.
pub fn save_esf_binary(info: &impl InfoEsf, fits: &[EsfFit]) -> Result<Vec<u8>, Error> {
    Ok(::esf::save_binary(fits, &SdeCatalog::new(info))?)
}

/// Bytes as base64url without padding.
pub fn encode_base64url(data: &[u8]) -> String {
    ::esf::to_base64url(data)
}

/// Bytes from base64url, with or without padding.
///
/// # Errors
///
/// [`Error::Esf`] if the text is not base64url.
pub fn decode_base64url(text: &str) -> Result<Vec<u8>, Error> {
    Ok(::esf::from_base64url(text)?)
}
