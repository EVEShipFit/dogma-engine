//! Import a fit without knowing its format, as a user pastes it.

use std::fmt;

use esf_data::{InfoEsf, InfoName};
use esf_dogma_engine::{Character, Fit};
use serde::{Deserialize, Serialize};

#[cfg(feature = "typescript")]
use tsify::Tsify;

use crate::esi::EsiFitting;
use crate::esi::EsiKillmail;
use crate::{dna, eft, esf, esi, post_load};

/// The formats [`import_fit()`] recognises.
#[cfg_attr(feature = "typescript", derive(Tsify))]
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum FitFormat {
    /// EFT, the text format EVE copies a fit to the clipboard in; it starts
    /// with `[<ship>, <name>]`.
    Eft,
    /// DNA, the fits EVE links to in chat, with or without its `fitting:`
    /// prefix.
    Dna,
    /// esf/1 text; it starts with `%esf/`.
    Esf,
    /// An esf/1 link: `esf1:` followed by binary esf/1 in base64url.
    EsfLink,
    /// An ESI fitting, as JSON.
    EsiFitting,
    /// An ESI killmail, as JSON.
    Killmail,
}

impl FitFormat {
    /// Whether the format stores the states of modules, drones and fighters;
    /// only esf/1 does.
    pub fn has_states(self) -> bool {
        matches!(self, FitFormat::Esf | FitFormat::EsfLink)
    }
}

impl fmt::Display for FitFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            FitFormat::Eft => "EFT",
            FitFormat::Dna => "DNA",
            FitFormat::Esf => "esf/1",
            FitFormat::EsfLink => "esf/1 link",
            FitFormat::EsiFitting => "ESI fitting",
            FitFormat::Killmail => "killmail",
        })
    }
}

/// A fit [`import_fit()`] read, and the format it was in.
#[cfg_attr(feature = "typescript", derive(Tsify))]
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ImportedFit {
    /// The fit, ready to calculate.
    pub fit: Fit,
    /// The format the fit was in.
    pub format: FitFormat,
}

/// Why a fit could not be imported.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// The text is in none of the formats of [`FitFormat`].
    UnknownFormat,
    /// The text starts as JSON, but is not valid JSON.
    Json(String),
    /// The text is EFT, but not a valid one.
    Eft(eft::Error),
    /// The text is DNA, but not a valid one.
    Dna(dna::Error),
    /// The text is esf/1 text or an esf/1 link, but not a valid one.
    Esf(FitFormat, esf::Error),
    /// The text is esf/1 text or an esf/1 link, but no fit in it stands on its
    /// own.
    NoFit(FitFormat),
    /// The text is JSON, but not an ESI fitting or killmail.
    Esi(FitFormat, String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::UnknownFormat => f.write_str(
                "not a fit in a known format; expected EFT, DNA, esf/1, an esf/1 link, an ESI fitting or a killmail",
            ),
            Error::Json(error) => write!(f, "JSON: {error}"),
            Error::Eft(error) => write!(f, "{}: {error}", FitFormat::Eft),
            Error::Dna(error) => write!(f, "{}: {error}", FitFormat::Dna),
            Error::Esf(format, error) => write!(f, "{format}: {error}"),
            Error::NoFit(format) => write!(f, "{format}: no fit stands on its own"),
            Error::Esi(format, error) => write!(f, "{format}: {error}"),
        }
    }
}

impl std::error::Error for Error {}

/// The format of the text, going by how it starts. JSON is taken for an ESI
/// fitting here; whether it is a killmail is only known once it is parsed.
fn detect(text: &str) -> Result<FitFormat, Error> {
    if text.starts_with('[') {
        return Ok(FitFormat::Eft);
    }
    if text.starts_with("%esf/") {
        return Ok(FitFormat::Esf);
    }
    if text.starts_with("esf1:") {
        return Ok(FitFormat::EsfLink);
    }
    if text.starts_with('{') {
        return Ok(FitFormat::EsiFitting);
    }

    let dna = text.strip_prefix("fitting:").unwrap_or(text);
    let ship = dna
        .split_once(':')
        .map(|(ship, _)| ship)
        .unwrap_or_default();
    if !text.contains('\n') && !ship.is_empty() && ship.bytes().all(|byte| byte.is_ascii_digit()) {
        return Ok(FitFormat::Dna);
    }
    Err(Error::UnknownFormat)
}

fn esf_fit(info: &impl InfoEsf, format: FitFormat, data: &[u8]) -> Result<Fit, Error> {
    let fits = esf::load_esf(info, data).map_err(|error| Error::Esf(format, error))?;
    let fit = esf::main_fit(&fits).ok_or(Error::NoFit(format))?;
    esf::to_fit(info, fit).map_err(|error| Error::Esf(format, error))
}

fn from_json<T: for<'de> Deserialize<'de>>(
    format: FitFormat,
    json: serde_json::Value,
) -> Result<T, Error> {
    serde_json::from_value(json).map_err(|error| Error::Esi(format, error.to_string()))
}

/// Read a fit from text in any of the formats of [`FitFormat`], and tell
/// which format it was, without setting it up: it has no skills, and the
/// states are as the format stores them. [`import_fit()`] sets it up too.
///
/// Whitespace around the text is ignored, so a line number in an error counts
/// from the first line that is not blank.
///
/// # Errors
///
/// [`Error::UnknownFormat`] if the text is in none of the formats; otherwise
/// the error of the format it is in.
pub fn read_fit(
    info: &impl InfoEsf,
    names: &impl InfoName,
    text: &str,
) -> Result<ImportedFit, Error> {
    let text = text.trim();
    let mut format = detect(text)?;

    let fit = match format {
        FitFormat::Eft => eft::load_eft(names, text).map_err(Error::Eft)?,
        FitFormat::Dna => dna::load_dna(info, text).map_err(Error::Dna)?,
        FitFormat::Esf => esf_fit(info, format, text.as_bytes())?,
        FitFormat::EsfLink => {
            let link = text.strip_prefix("esf1:").unwrap_or_default();
            let data = esf::decode_base64url(link).map_err(|error| Error::Esf(format, error))?;
            esf_fit(info, format, &data)?
        }
        FitFormat::EsiFitting | FitFormat::Killmail => {
            let json: serde_json::Value =
                serde_json::from_str(text).map_err(|error| Error::Json(error.to_string()))?;
            if json.get("victim").is_some() {
                format = FitFormat::Killmail;
                esi::load_esi_killmail(info, &from_json::<EsiKillmail>(format, json)?)
            } else {
                esi::load_esi_fitting(info, &from_json::<EsiFitting>(format, json)?)
            }
        }
    };
    Ok(ImportedFit { fit, format })
}

/// Import a fit from text in any of the formats of [`FitFormat`], as a user
/// pastes it, and tell which format it was.
///
/// The fit is flown by `character`. A format that carries no states, all but
/// esf/1, gets the ones EVE gives an imported fit, through [`post_load()`];
/// that is why the character comes along, as how many drones are launched
/// depends on the skills. The environment is the default one; to set up the
/// fit for another, use [`read_fit()`], set the character and environment, and
/// call [`post_load()`] when the format [has no states](FitFormat::has_states).
///
/// `info` reads type ids and esf/1; `names` reads the names of EFT, which can
/// be in any language EVE supports.
///
/// Whitespace around the text is ignored, so a line number in an error counts
/// from the first line that is not blank. To read one format only, or a fitting
/// or killmail already parsed from JSON, use the `load_*` function of that
/// format, followed by [`post_load()`].
///
/// # Errors
///
/// [`Error::UnknownFormat`] if the text is in none of the formats; otherwise
/// the error of the format it is in.
pub fn import_fit(
    info: &impl InfoEsf,
    names: &impl InfoName,
    text: &str,
    character: Character,
) -> Result<ImportedFit, Error> {
    let mut imported = read_fit(info, names, text)?;
    imported.fit.character = character;
    if !imported.format.has_states() {
        post_load(info, &mut imported.fit);
    }
    Ok(imported)
}
