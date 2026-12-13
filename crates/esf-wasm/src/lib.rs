use std::sync::OnceLock;

use js_sys::{Object, Reflect};
use tsify::{Ts, Tsify};
use wasm_bindgen::prelude::*;

use esf_binding::Failure;
use esf_data::{Error, InfoNameSde, Names, Sde};
use esf_dogma_engine::{Calculation, Character, Fit, Options, Projection};
use esf_format::esf;
use esf_format::esi::EsiFitting;
use esf_format::esi::EsiKillmail;
use esf_format::import::ImportedFit;

/// The SDE is handed over once and then read straight out of WASM memory, so
/// no lookup crosses back into JavaScript.
static SDE: OnceLock<Sde> = OnceLock::new();

/// `names.dat` is only read for a name `sde.dat` does not know, so it stays
/// optional; it is the bigger of the two files.
static NAMES: OnceLock<Names> = OnceLock::new();

#[wasm_bindgen(typescript_custom_section)]
const DOGMA_ERROR: &str = r#"
/**
 * Thrown for bad input: a fit, link or data file the engine cannot use. `code`
 * tells what is wrong, and the fields next to it what it is about. A call made
 * the wrong way, like one before `load_sde`, throws a plain `Error` instead.
 */
export type DogmaError = Error & { name: "DogmaError" } & (
  /** The input is not a fit in the format it should be in; `line` is the line that is wrong, when it is known. */
  | { code: "MALFORMED_FIT"; line?: number }
  /** An EVEShip.fit link of a version that was never written. */
  | { code: "UNKNOWN_LINK_VERSION"; version: string }
  /** An EVEShip.fit link to a killmail, which holds no fit. */
  | { code: "KILLMAIL_LINK" }
  /** A type the SDE does not know, by name or by id, when the input gave it. */
  | { code: "UNKNOWN_TYPE"; type_name?: string; type_id?: number }
  /** A type that fits in no slot. */
  | { code: "NO_SLOT"; type_name: string }
  /** A mutation that is malformed. */
  | { code: "MUTATION" }
  /** A mutaplasmid that cannot mutate its item, both by name. */
  | { code: "NOT_MUTABLE"; item: string; mutaplasmid: string }
  /** The fit is not of a ship, structure, container or deployable. */
  | { code: "NOT_A_HULL"; type_id?: number }
  /** A rack with more than 256 slots. */
  | { code: "TOO_MANY_SLOTS"; rack: string }
  /** The fit reads, but breaks a rule a fit has to keep. */
  | { code: "FIT_RULE" }
  /** `sde.dat` or `names.dat` is not one. */
  | { code: "DATA" }
  /** `sde.dat` and `names.dat` are of different builds. */
  | { code: "BUILD_MISMATCH"; sde: number; names: number }
  /** `sde.dat` is older than this engine reads. */
  | { code: "SDE_TOO_OLD"; found: number; needed: number }
);
"#;

/// Bad input, as the `DogmaError` the TypeScript type above describes.
fn fail(failure: Failure) -> JsValue {
    let error = js_sys::Error::new(&failure.message);
    let serializer = serde_wasm_bindgen::Serializer::new().serialize_maps_as_objects(true);
    if let Ok(fields) = serde::Serialize::serialize(&failure.kind, &serializer) {
        let fields: Object = fields.unchecked_into();
        /* `kind` becomes `code`, and `name` would overwrite the name of the error. */
        let moves = [("kind", "code"), ("name", "type_name")];
        for (from, to) in moves {
            let from = JsValue::from_str(from);
            if let Ok(value) = Reflect::get(&fields, &from)
                && !value.is_undefined()
            {
                let value = match value.as_string() {
                    Some(kind) if to == "code" => JsValue::from_str(&kind.to_uppercase()),
                    _ => value,
                };
                let _ = Reflect::set(&fields, &JsValue::from_str(to), &value);
                let _ = Reflect::delete_property(&fields, &from);
            }
        }
        Object::assign(&error, &fields);
    }
    error.set_name("DogmaError");
    error.into()
}

/// A call made the wrong way, as a plain `Error`.
fn js(error: impl std::error::Error) -> JsValue {
    JsError::from(error).into()
}

fn sde() -> Result<&'static Sde, JsError> {
    SDE.get()
        .ok_or_else(|| JsError::new("SDE is not loaded; call load_sde() first"))
}

#[wasm_bindgen(start)]
fn set_panic_hook() {
    std::panic::set_hook(Box::new(console_error_panic_hook::hook));
}

/// Load `sde.dat`. Has to be called before `calculate`; calling it twice is an error.
///
/// @throws {Error} The SDE is already loaded.
/// @throws {DogmaError} The bytes are not an SDE, or one older than this engine
///   reads.
#[wasm_bindgen]
pub fn load_sde(bytes: Vec<u8>) -> Result<i32, JsValue> {
    if SDE.get().is_some() {
        return Err(JsError::new("SDE is already loaded").into());
    }

    let sde = Sde::new(bytes).map_err(|error| fail(error.into()))?;

    let build_number = sde.build_number();
    SDE.set(sde)
        .map_err(|_| JsError::new("SDE is already loaded"))?;

    Ok(build_number)
}

/// Load `names.dat`, so an EFT written in another language than English also
/// imports. Optional; without it only English names match. Has to be called
/// after `load_sde`, and calling it twice is an error.
///
/// @throws {Error} The SDE is not loaded, or the names already are.
/// @throws {DogmaError} The bytes are not a names file, or are of another build than
///   the SDE.
#[wasm_bindgen]
pub fn load_names(bytes: Vec<u8>) -> Result<i32, JsValue> {
    let sde = sde()?;

    if NAMES.get().is_some() {
        return Err(JsError::new("names are already loaded").into());
    }

    let names = Names::new(bytes).map_err(|error| fail(error.into()))?;

    /* Reject a mismatched pair here, rather than on every load_eft(). */
    let build_number = names.build_number();
    if sde.build_number() != build_number {
        return Err(fail(
            Error::BuildMismatch {
                sde: sde.build_number(),
                names: build_number,
            }
            .into(),
        ));
    }

    NAMES
        .set(names)
        .map_err(|_| JsError::new("names are already loaded"))?;

    Ok(build_number)
}

/// Import a fit from text in any format, as a user pastes it, flown by
/// `character`: EFT, DNA (with or without its `fitting:` prefix), esf/1 text
/// (starting with `%esf/`), an esf/1 link (`esf1:` followed by binary esf/1 in
/// base64url), an ESI fitting or an ESI killmail (both as JSON). Returns the
/// fit and the format it was in.
///
/// A format that does not store module states, all but esf/1, gets the ones an
/// in-game import gives; how many drones are launched depends on the skills of
/// `character`. `character` may be left out; it then has no skills.
///
/// When you know which format you have, each one has a `load_*` function of
/// its own; follow it with `post_load` for the states.
///
/// @throws {Error} The SDE is not loaded.
/// @throws {Error} The character does not match the `Character` type.
/// @throws {DogmaError} The text is in none of the formats, or is not a fit this can
///   read in the format it is in; the message starts with that format.
#[wasm_bindgen]
pub fn import_fit(
    text: &str,
    character: Option<Ts<Character>>,
) -> Result<Ts<ImportedFit>, JsValue> {
    let sde = sde()?;

    let info = InfoNameSde::new(sde, NAMES.get()).map_err(|error| fail(error.into()))?;
    let character: Character = match character {
        Some(character) => character.to_rust().map_err(js)?,
        None => Character::default(),
    };

    let imported = esf_format::import_fit(sde, &info, text, character)
        .map_err(|error| fail(Failure::import(sde, error)))?;
    imported.into_ts().map_err(js)
}

/// Load a fit from EFT, the text format EVE copies a fit to the clipboard in.
///
/// @throws {Error} The SDE is not loaded.
/// @throws {DogmaError} The text is not an EFT this can read: it is empty, its first
///   line is not `[<ship>, <name>]`, a name matches no type, a module fits no
///   slot, or a mutation is malformed or does not apply to its item.
#[wasm_bindgen]
pub fn load_eft(eft: &str) -> Result<Ts<Fit>, JsValue> {
    let sde = sde()?;

    let info = InfoNameSde::new(sde, NAMES.get()).map_err(|error| fail(error.into()))?;

    let fit = esf_format::eft::load_eft(&info, eft).map_err(|error| fail(error.into()))?;
    fit.into_ts().map_err(js)
}

/// Write a fit as EFT, the text format EVE copies a fit to the clipboard in.
///
/// @throws {Error} The SDE is not loaded.
/// @throws {DogmaError} The fit names a type the SDE does not know.
/// @throws {Error} The fit does not match the `Fit` type, or a number in it is
///   outside what the engine takes, like a negative quantity or a slot index
///   above 255 (65535 for a booster).
#[wasm_bindgen]
pub fn save_eft(fit: Ts<Fit>) -> Result<String, JsValue> {
    let sde = sde()?;

    let fit: Fit = fit.to_rust().map_err(js)?;

    esf_format::eft::save_eft(sde, &fit).map_err(|error| fail(error.into()))
}

/// Load a fit from an ESI fitting, the fits a character saves in game.
///
/// @throws {Error} The SDE is not loaded.
/// @throws {Error} The fitting does not match the `EsiFitting` type, or a
///   quantity is negative.
#[wasm_bindgen]
pub fn load_esi_fitting(fitting: Ts<EsiFitting>) -> Result<Ts<Fit>, JsValue> {
    let sde = sde()?;

    let fitting: EsiFitting = fitting.to_rust().map_err(js)?;

    let fit = esf_format::esi::load_esi_fitting(sde, &fitting);
    fit.into_ts().map_err(js)
}

/// Write a fit as an ESI fitting, the fits a character saves in game.
///
/// @throws {Error} The SDE is not loaded.
/// @throws {Error} The fit does not match the `Fit` type, or a number in it is
///   outside what the engine takes, like a negative quantity or a slot index
///   above 255 (65535 for a booster).
#[wasm_bindgen]
pub fn save_esi_fitting(fit: Ts<Fit>) -> Result<Ts<EsiFitting>, JsValue> {
    let sde = sde()?;

    let fit: Fit = fit.to_rust().map_err(js)?;

    let fitting = esf_format::esi::save_esi_fitting(sde, &fit);
    fitting.into_ts().map_err(js)
}

/// Set the module, drone and fighter states the fit would get when imported
/// in-game, as EFT, ESI and DNA don't store them. Set the character's skills
/// first.
///
/// @throws {Error} The SDE is not loaded.
/// @throws {Error} The fit does not match the `Fit` type, or a number in it is
///   outside what the engine takes, like a negative quantity or a slot index
///   above 255 (65535 for a booster).
#[wasm_bindgen]
pub fn post_load(fit: Ts<Fit>) -> Result<Ts<Fit>, JsValue> {
    let sde = sde()?;

    let mut fit: Fit = fit.to_rust().map_err(js)?;

    esf_format::post_load(sde, &mut fit);
    fit.into_ts().map_err(js)
}

/// Load the fit of the ship that died from a killmail, as ESI returns it.
///
/// @throws {Error} The SDE is not loaded.
/// @throws {Error} The killmail does not match the `EsiKillmail` type, or a
///   quantity is negative.
#[wasm_bindgen]
pub fn load_esi_killmail(killmail: Ts<EsiKillmail>) -> Result<Ts<Fit>, JsValue> {
    let sde = sde()?;

    let killmail: EsiKillmail = killmail.to_rust().map_err(js)?;

    let fit = esf_format::esi::load_esi_killmail(sde, &killmail);
    fit.into_ts().map_err(js)
}

/// Load a fit from DNA, the fits EVE links to in chat.
///
/// @throws {Error} The SDE is not loaded.
/// @throws {DogmaError} The DNA has no ship, its ship is not a ship, structure,
///   container or deployable, a type or quantity is not a number, or a type is
///   unknown.
#[wasm_bindgen]
pub fn load_dna(dna: &str) -> Result<Ts<Fit>, JsValue> {
    let sde = sde()?;

    let fit = esf_format::dna::load_dna(sde, dna).map_err(|error| fail(error.into()))?;
    fit.into_ts().map_err(js)
}

/// Load a fit from an EVEShip.fit link, given its version and its payload
/// once unbase64'd and gunzipped.
///
/// @throws {Error} The SDE is not loaded.
/// @throws {DogmaError} The version is not one ever written, or is `killmail` (which
///   holds no fit), or the payload is not a fit of that version.
#[wasm_bindgen]
pub fn load_link(version: &str, payload: &str) -> Result<Ts<Fit>, JsValue> {
    let sde = sde()?;

    let info = InfoNameSde::new(sde, NAMES.get()).map_err(|error| fail(error.into()))?;

    let fit =
        esf_format::link::load_link(&info, version, payload).map_err(|error| fail(error.into()))?;
    fit.into_ts().map_err(js)
}

fn esf_error(sde: &Sde) -> impl Fn(esf::Error) -> JsValue {
    move |error| fail(Failure::esf(sde, error))
}

fn load_esf_fit(data: &[u8]) -> Result<Ts<Fit>, JsValue> {
    let sde = sde()?;

    let fits = esf::load_esf(sde, data).map_err(esf_error(sde))?;
    let fit = esf::main_fit(&fits).ok_or_else(|| fail(Failure::no_fit()))?;
    esf::to_fit(sde, fit)
        .map_err(esf_error(sde))?
        .into_ts()
        .map_err(js)
}

fn save_esf_fit(fit: Ts<Fit>) -> Result<(&'static Sde, esf::EsfFit), JsValue> {
    let sde = sde()?;

    let fit: Fit = fit.to_rust().map_err(js)?;
    let esf_fit = esf::from_fit(sde, &fit).map_err(esf_error(sde))?;
    Ok((sde, esf_fit))
}

/// Load a fit from an esf/1 document, as text.
///
/// @throws {Error} The SDE is not loaded.
/// @throws {DogmaError} The document is not valid esf/1, no fit in it stands on its
///   own, or that fit is not of a ship, structure, container or deployable, or
///   has a mutaplasmid that does not apply to its item.
#[wasm_bindgen]
pub fn load_esf(text: &str) -> Result<Ts<Fit>, JsValue> {
    load_esf_fit(text.as_bytes())
}

/// Load a fit from an esf/1 link: the binary form, in base64url.
///
/// @throws {Error} The SDE is not loaded.
/// @throws {DogmaError} The link is not base64url or not valid esf/1, no fit in it
///   stands on its own, or that fit is not of a ship, structure, container or
///   deployable, or has a mutaplasmid that does not apply to its item.
#[wasm_bindgen]
pub fn load_esf_link(link: &str) -> Result<Ts<Fit>, JsValue> {
    load_esf_fit(&esf::decode_base64url(link).map_err(esf_error(sde()?))?)
}

/// Load a fit from an esf/1 document, in its binary form.
///
/// @throws {Error} The SDE is not loaded.
/// @throws {DogmaError} The data is not valid esf/1, no fit in it stands on its
///   own, or that fit is not of a ship, structure, container or deployable, or
///   has a mutaplasmid that does not apply to its item.
#[wasm_bindgen]
pub fn load_esf_binary(data: &[u8]) -> Result<Ts<Fit>, JsValue> {
    load_esf_fit(data)
}

/// Write a fit as an esf/1 document, as text.
///
/// @throws {Error} The SDE is not loaded.
/// @throws {DogmaError} The fit names a type the SDE does not know.
/// @throws {Error} The fit does not match the `Fit` type, or a number in it is
///   outside what the engine takes, like a negative quantity or a slot index
///   above 255 (65535 for a booster).
#[wasm_bindgen]
pub fn save_esf(fit: Ts<Fit>) -> Result<String, JsValue> {
    let (sde, esf_fit) = save_esf_fit(fit)?;
    esf::save_esf(sde, &[esf_fit]).map_err(esf_error(sde))
}

/// Write a fit as an esf/1 link: the binary form, in base64url.
///
/// @throws {Error} The SDE is not loaded.
/// @throws {DogmaError} The fit names a type the SDE does not know.
/// @throws {Error} The fit does not match the `Fit` type, or a number in it is
///   outside what the engine takes, like a negative quantity or a slot index
///   above 255 (65535 for a booster).
#[wasm_bindgen]
pub fn save_esf_link(fit: Ts<Fit>) -> Result<String, JsValue> {
    let (sde, esf_fit) = save_esf_fit(fit)?;
    let binary = esf::save_esf_binary(sde, &[esf_fit]).map_err(esf_error(sde))?;
    Ok(esf::encode_base64url(&binary))
}

/// Write a fit as an esf/1 document, in its binary form: the most compact way
/// to store a fit.
///
/// @throws {Error} The SDE is not loaded.
/// @throws {DogmaError} The fit names a type the SDE does not know.
/// @throws {Error} The fit does not match the `Fit` type, or a number in it is
///   outside what the engine takes, like a negative quantity or a slot index
///   above 255 (65535 for a booster).
#[wasm_bindgen]
pub fn save_esf_binary(fit: Ts<Fit>) -> Result<Vec<u8>, JsValue> {
    let (sde, esf_fit) = save_esf_fit(fit)?;
    esf::save_esf_binary(sde, &[esf_fit]).map_err(esf_error(sde))
}

/// Calculate every attribute of the ship, its items and the character.
/// `options` may be left out; it then uses the defaults.
///
/// @throws {Error} The SDE is not loaded.
/// @throws {Error} The fit does not match the `Fit` type, or a number in it is
///   outside what the engine takes, like a negative quantity or a slot index
///   above 255 (65535 for a booster); or the options do not match the `Options`
///   type.
#[wasm_bindgen]
pub fn calculate(fit: Ts<Fit>, options: Option<Ts<Options>>) -> Result<Ts<Calculation>, JsValue> {
    let sde = sde()?;

    let fit: Fit = fit.to_rust().map_err(js)?;
    let options: Options = match options {
        Some(options) => options.to_rust().map_err(js)?,
        None => Options::default(),
    };

    let calculation = esf_dogma_engine::calculate(sde, &fit, &options);
    calculation.into_ts().map_err(js)
}

/// What a beacon in space hands to every fit in there with it. Put the result
/// in `incoming` of a fit to have it applied.
///
/// @throws {Error} The SDE is not loaded.
#[wasm_bindgen]
pub fn beacon(type_id: i32) -> Result<Ts<Projection>, JsValue> {
    let sde = sde()?;

    let projection = esf_dogma_engine::beacon(sde, type_id);
    projection.into_ts().map_err(js)
}
