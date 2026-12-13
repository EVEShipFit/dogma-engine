//! What the bindings throw when the input is bad, whichever Rust error it came
//! from.
//!
//! Each Rust error becomes a [`Failure`]: its message, unchanged, and a
//! [`Kind`] that tells what is wrong in a way a caller can act on. Each binding
//! turns a failure into the exception of its own language.
//!
//! A call made the wrong way, like a fit whose numbers do not fit the engine or
//! a call before the SDE is loaded, is not a failure; the bindings keep
//! throwing their language's own exception for that.

use serde::Serialize;

use esf_data::Info;
use esf_format::{dna, eft, esf, import, link};

/// Bad input, as the bindings hand it to their language.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Failure {
    /// What is wrong, as the Rust error words it.
    pub message: String,
    /// What kind of bad input it is.
    #[serde(flatten)]
    pub kind: Kind,
}

/// What kind of bad input a [`Failure`] is. Serialized with the name of the
/// variant as `kind`, in snake case, next to its fields.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Kind {
    /// The input is not a fit in the format it should be in.
    MalformedFit {
        /// The line that is wrong, counting from 1, when it is known.
        line: Option<usize>,
    },
    /// An EVEShip.fit link of a version that was never written.
    UnknownLinkVersion {
        /// The version.
        version: String,
    },
    /// An EVEShip.fit link to a killmail, which holds no fit.
    KillmailLink,
    /// A type the SDE does not know, by name or by id. For esf/1 this also
    /// covers a name that matches more than one type, and an attribute name
    /// the SDE does not know; neither field is set then.
    UnknownType {
        /// The name, when the fit named it.
        name: Option<String>,
        /// The id, when the fit gave one.
        type_id: Option<i32>,
    },
    /// A type that fits in no slot.
    NoSlot {
        /// The name of the type.
        name: String,
    },
    /// A mutation that is malformed.
    Mutation,
    /// A mutaplasmid that cannot mutate its item.
    NotMutable {
        /// The name of the item.
        item: String,
        /// The name of the mutaplasmid.
        mutaplasmid: String,
    },
    /// The fit is not of a ship, structure, container or deployable.
    NotAHull {
        /// The type the fit is of, when it has one.
        type_id: Option<i32>,
    },
    /// A rack has more than 256 slots.
    TooManySlots {
        /// The rack.
        rack: String,
    },
    /// The fit reads, but breaks a rule a fit has to keep.
    FitRule,
    /// `sde.dat` or `names.dat` is not one.
    Data,
    /// `sde.dat` and `names.dat` are of different builds.
    BuildMismatch {
        /// The build of the SDE.
        sde: i32,
        /// The build of the names.
        names: i32,
    },
    /// `sde.dat` is older than this engine reads.
    SdeTooOld {
        /// Its major version.
        found: i32,
        /// The lowest major version this engine reads.
        needed: i32,
    },
}

impl Failure {
    fn new(message: impl ToString, kind: Kind) -> Failure {
        Failure {
            message: message.to_string(),
            kind,
        }
    }

    /// An esf/1 document in which no fit stands on its own.
    pub fn no_fit() -> Failure {
        Failure::new("no fit stands on its own", Kind::FitRule)
    }

    /// An esf/1 error. `info` names the types of a mutaplasmid that does not
    /// apply.
    pub fn esf(info: &impl Info, error: esf::Error) -> Failure {
        Failure::new(&error, esf_kind(info, &error))
    }

    /// An error of [`import_fit()`](esf_format::import_fit). `info` names the
    /// types of a mutaplasmid that does not apply.
    pub fn import(info: &impl Info, error: import::Error) -> Failure {
        let kind = match &error {
            import::Error::Eft(error) => eft_kind(error),
            import::Error::Dna(error) => dna_kind(error),
            import::Error::Esf(_, error) => esf_kind(info, error),
            import::Error::NoFit(_) => Kind::FitRule,
            import::Error::UnknownFormat | import::Error::Json(_) | import::Error::Esi(..) => {
                Kind::MalformedFit { line: None }
            }
            _ => Kind::FitRule,
        };
        Failure::new(&error, kind)
    }
}

fn eft_kind(error: &eft::Error) -> Kind {
    match error {
        eft::Error::UnknownType(name) => Kind::UnknownType {
            name: Some(name.clone()),
            type_id: None,
        },
        eft::Error::UnknownTypeId(type_id) => Kind::UnknownType {
            name: None,
            type_id: Some(*type_id),
        },
        eft::Error::NoSlot(name) => Kind::NoSlot { name: name.clone() },
        eft::Error::UnknownMutation(_)
        | eft::Error::InvalidMutation(_)
        | eft::Error::MissingRoll { .. } => Kind::Mutation,
        eft::Error::NotMutable { item, mutaplasmid } => Kind::NotMutable {
            item: item.clone(),
            mutaplasmid: mutaplasmid.clone(),
        },
        eft::Error::Empty | eft::Error::InvalidHeader | eft::Error::InvalidEmptySlot(_) => {
            Kind::MalformedFit { line: None }
        }
        _ => Kind::MalformedFit { line: None },
    }
}

fn dna_kind(error: &dna::Error) -> Kind {
    match error {
        dna::Error::UnknownTypeId(type_id) => Kind::UnknownType {
            name: None,
            type_id: Some(*type_id),
        },
        dna::Error::NotAShip(type_id) => Kind::NotAHull {
            type_id: Some(*type_id),
        },
        dna::Error::NoShip | dna::Error::InvalidNumber(_) => Kind::MalformedFit { line: None },
        _ => Kind::MalformedFit { line: None },
    }
}

fn link_kind(error: &link::Error) -> Kind {
    match error {
        link::Error::UnknownVersion(version) => Kind::UnknownLinkVersion {
            version: version.clone(),
        },
        link::Error::Killmail => Kind::KillmailLink,
        link::Error::Eft(error) => eft_kind(error),
        link::Error::InvalidNumber(_) => Kind::MalformedFit { line: None },
        _ => Kind::MalformedFit { line: None },
    }
}

fn type_name(info: &impl Info, type_id: i32) -> String {
    info.get_type(type_id)
        .map_or_else(|| type_id.to_string(), |r#type| r#type.name().to_string())
}

fn esf_kind(info: &impl Info, error: &esf::Error) -> Kind {
    match error {
        esf::Error::Esf(error) => match error.kind {
            ::esf::ErrorKind::Format => Kind::MalformedFit { line: error.line },
            ::esf::ErrorKind::Catalog => Kind::UnknownType {
                name: None,
                type_id: None,
            },
            _ => Kind::FitRule,
        },
        esf::Error::NotAHull => Kind::NotAHull { type_id: None },
        esf::Error::TooManySlots(rack) => Kind::TooManySlots {
            rack: rack.to_string(),
        },
        esf::Error::NotMutable {
            type_id,
            mutaplasmid,
        } => Kind::NotMutable {
            item: type_name(info, *type_id),
            mutaplasmid: type_name(info, *mutaplasmid),
        },
        esf::Error::IdOutOfRange(_) => Kind::FitRule,
    }
}

impl From<eft::Error> for Failure {
    fn from(error: eft::Error) -> Failure {
        Failure::new(&error, eft_kind(&error))
    }
}

impl From<dna::Error> for Failure {
    fn from(error: dna::Error) -> Failure {
        Failure::new(&error, dna_kind(&error))
    }
}

impl From<link::Error> for Failure {
    fn from(error: link::Error) -> Failure {
        Failure::new(&error, link_kind(&error))
    }
}

impl From<esf_data::Error> for Failure {
    fn from(error: esf_data::Error) -> Failure {
        let kind = match &error {
            esf_data::Error::BuildMismatch { sde, names } => Kind::BuildMismatch {
                sde: *sde,
                names: *names,
            },
            esf_data::Error::SdeTooOld { found, needed } => Kind::SdeTooOld {
                found: *found,
                needed: *needed,
            },
            _ => Kind::Data,
        };
        Failure::new(&error, kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_the_kind_next_to_its_fields() {
        let failure = Failure::from(eft::Error::UnknownType("Shuttle".to_string()));
        assert_eq!(
            serde_json::to_value(&failure).unwrap(),
            serde_json::json!({
                "kind": "unknown_type",
                "message": "unknown type Shuttle",
                "name": "Shuttle",
                "type_id": null,
            })
        );
    }

    #[test]
    fn serializes_a_kind_without_fields() {
        let failure = Failure::from(link::Error::Killmail);
        assert_eq!(
            serde_json::to_value(&failure).unwrap(),
            serde_json::json!({
                "kind": "killmail_link",
                "message": "a killmail link holds no fit",
            })
        );
    }

    #[test]
    fn keeps_the_message_of_a_wrapped_error() {
        let failure = Failure::from(link::Error::Eft(eft::Error::InvalidHeader));
        assert_eq!(failure.message, "invalid EFT in link: invalid EFT header");
        assert_eq!(failure.kind, Kind::MalformedFit { line: None });
    }
}
