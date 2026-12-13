use std::sync::OnceLock;

use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::PyBytes;
use pythonize::{depythonize, pythonize};

use esf_binding::Failure;
use esf_data::{Error, InfoNameSde, Names, Sde};
use esf_dogma_engine::{Character, Fit, Options};
use esf_format::esf;
use esf_format::esi::EsiFitting;
use esf_format::esi::EsiKillmail;

/// The SDE is handed over once and then read straight out of Rust memory, so
/// no lookup crosses back into Python.
static SDE: OnceLock<Sde> = OnceLock::new();

/// `names.dat` is only read for a name `sde.dat` does not know, so it stays
/// optional.
static NAMES: OnceLock<Names> = OnceLock::new();

/// Raise a failure as the `DogmaError` of `esf_dogma_engine.errors` it is.
fn raise(py: Python<'_>, failure: Failure) -> PyErr {
    let error = || -> PyResult<PyErr> {
        let errors = py.import("esf_dogma_engine.errors")?;
        let error = errors.call_method1("_from_native", (pythonize(py, &failure)?,))?;
        Ok(PyErr::from_value(error))
    };
    error().unwrap_or_else(|error| error)
}

fn sde() -> PyResult<&'static Sde> {
    SDE.get()
        .ok_or_else(|| PyRuntimeError::new_err("SDE is not loaded; call load_sde() first"))
}

/// Load `sde.dat`. Has to be called before `calculate`; calling it twice is an error.
#[pyfunction]
fn load_sde(py: Python<'_>, bytes: Vec<u8>) -> PyResult<i32> {
    if SDE.get().is_some() {
        return Err(PyRuntimeError::new_err("SDE is already loaded"));
    }

    let sde = Sde::new(bytes).map_err(|error| raise(py, error.into()))?;

    let build_number = sde.build_number();
    SDE.set(sde)
        .map_err(|_| PyRuntimeError::new_err("SDE is already loaded"))?;

    Ok(build_number)
}

/// Load `names.dat`, so an EFT written in another language than English also
/// imports. Optional; without it only English names match.
#[pyfunction]
fn load_names(py: Python<'_>, bytes: Vec<u8>) -> PyResult<i32> {
    let sde = sde()?;

    if NAMES.get().is_some() {
        return Err(PyRuntimeError::new_err("names are already loaded"));
    }

    let names = Names::new(bytes).map_err(|error| raise(py, error.into()))?;

    /* Reject a mismatched pair here, rather than on every load_eft(). */
    let build_number = names.build_number();
    if sde.build_number() != build_number {
        let error = Error::BuildMismatch {
            sde: sde.build_number(),
            names: build_number,
        };
        return Err(raise(py, error.into()));
    }

    NAMES
        .set(names)
        .map_err(|_| PyRuntimeError::new_err("names are already loaded"))?;

    Ok(build_number)
}

/// Import a fit from text in any format, as a user pastes it, flown by
/// `character`.
#[pyfunction]
#[pyo3(signature = (text, character = None))]
fn import_fit<'py>(
    py: Python<'py>,
    text: String,
    character: Option<&Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    let sde = sde()?;
    let names = NAMES.get();

    let character: Character = match character {
        Some(character) => {
            depythonize(character).map_err(|error| PyValueError::new_err(error.to_string()))?
        }
        None => Character::default(),
    };

    let imported = py
        .detach(|| {
            let info = InfoNameSde::new(sde, names)?;
            esf_format::import_fit(sde, &info, &text, character)
                .map_err(|error| Failure::import(sde, error))
        })
        .map_err(|failure| raise(py, failure))?;

    Ok(pythonize(py, &imported)?)
}

/// Load a fit from EFT, the text format EVE copies a fit to the clipboard in.
#[pyfunction]
fn load_eft(py: Python<'_>, eft: String) -> PyResult<Bound<'_, PyAny>> {
    let sde = sde()?;
    let names = NAMES.get();

    let fit = py
        .detach(|| {
            let info = InfoNameSde::new(sde, names)?;
            Ok(esf_format::eft::load_eft(&info, &eft)?)
        })
        .map_err(|failure: Failure| raise(py, failure))?;

    Ok(pythonize(py, &fit)?)
}

/// Write a fit as EFT, the text format EVE copies a fit to the clipboard in.
#[pyfunction]
fn save_eft(py: Python<'_>, fit: &Bound<'_, PyAny>) -> PyResult<String> {
    let sde = sde()?;

    let fit: Fit = depythonize(fit).map_err(|error| PyValueError::new_err(error.to_string()))?;

    py.detach(|| esf_format::eft::save_eft(sde, &fit))
        .map_err(|error| raise(py, error.into()))
}

/// Load a fit from an ESI fitting, the fits a character saves in game.
#[pyfunction]
fn load_esi_fitting<'py>(
    py: Python<'py>,
    fitting: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let sde = sde()?;

    let fitting: EsiFitting =
        depythonize(fitting).map_err(|error| PyValueError::new_err(error.to_string()))?;

    let fit = py.detach(|| esf_format::esi::load_esi_fitting(sde, &fitting));

    Ok(pythonize(py, &fit)?)
}

/// Write a fit as an ESI fitting, the fits a character saves in game.
#[pyfunction]
fn save_esi_fitting<'py>(py: Python<'py>, fit: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let sde = sde()?;

    let fit: Fit = depythonize(fit).map_err(|error| PyValueError::new_err(error.to_string()))?;

    let fitting = py.detach(|| esf_format::esi::save_esi_fitting(sde, &fit));

    Ok(pythonize(py, &fitting)?)
}

/// Set the module, drone and fighter states the fit would get when imported
/// in-game, as EFT, ESI and DNA don't store them. Set the character's skills
/// first.
#[pyfunction]
fn post_load<'py>(py: Python<'py>, fit: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let sde = sde()?;

    let mut fit: Fit =
        depythonize(fit).map_err(|error| PyValueError::new_err(error.to_string()))?;

    py.detach(|| {
        esf_format::post_load(sde, &mut fit);
    });

    Ok(pythonize(py, &fit)?)
}

/// Load the fit of the ship that died from a killmail, as ESI returns it.
#[pyfunction]
fn load_esi_killmail<'py>(
    py: Python<'py>,
    killmail: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let sde = sde()?;

    let killmail: EsiKillmail =
        depythonize(killmail).map_err(|error| PyValueError::new_err(error.to_string()))?;

    let fit = py.detach(|| esf_format::esi::load_esi_killmail(sde, &killmail));

    Ok(pythonize(py, &fit)?)
}

/// Load a fit from DNA, the fits EVE links to in chat.
#[pyfunction]
fn load_dna(py: Python<'_>, dna: String) -> PyResult<Bound<'_, PyAny>> {
    let sde = sde()?;

    let fit = py
        .detach(|| esf_format::dna::load_dna(sde, &dna))
        .map_err(|error| raise(py, error.into()))?;

    Ok(pythonize(py, &fit)?)
}

/// Load a fit from an EVEShip.fit link, given its version and its payload
/// once unbase64'd and gunzipped.
#[pyfunction]
fn load_link<'py>(
    py: Python<'py>,
    version: String,
    payload: String,
) -> PyResult<Bound<'py, PyAny>> {
    let sde = sde()?;
    let names = NAMES.get();

    let fit = py
        .detach(|| {
            let info = InfoNameSde::new(sde, names)?;
            Ok(esf_format::link::load_link(&info, &version, &payload)?)
        })
        .map_err(|failure: Failure| raise(py, failure))?;

    Ok(pythonize(py, &fit)?)
}

fn load_esf_fit(sde: &'static Sde, data: &[u8]) -> Result<Fit, Failure> {
    let esf_error = |error| Failure::esf(sde, error);
    let fits = esf::load_esf(sde, data).map_err(esf_error)?;
    let fit = esf::main_fit(&fits).ok_or_else(Failure::no_fit)?;
    esf::to_fit(sde, fit).map_err(esf_error)
}

/// Load a fit from an esf/1 document, as text.
#[pyfunction]
fn load_esf(py: Python<'_>, text: String) -> PyResult<Bound<'_, PyAny>> {
    let sde = sde()?;

    let fit = py
        .detach(|| load_esf_fit(sde, text.as_bytes()))
        .map_err(|failure| raise(py, failure))?;

    Ok(pythonize(py, &fit)?)
}

/// Load a fit from an esf/1 link: the binary form, in base64url.
#[pyfunction]
fn load_esf_link(py: Python<'_>, link: String) -> PyResult<Bound<'_, PyAny>> {
    let sde = sde()?;

    let fit = py
        .detach(|| {
            let data = esf::decode_base64url(&link).map_err(|error| Failure::esf(sde, error))?;
            load_esf_fit(sde, &data)
        })
        .map_err(|failure| raise(py, failure))?;

    Ok(pythonize(py, &fit)?)
}

/// Load a fit from an esf/1 document, in its binary form.
#[pyfunction]
fn load_esf_binary(py: Python<'_>, data: Vec<u8>) -> PyResult<Bound<'_, PyAny>> {
    let sde = sde()?;

    let fit = py
        .detach(|| load_esf_fit(sde, &data))
        .map_err(|failure| raise(py, failure))?;

    Ok(pythonize(py, &fit)?)
}

/// Write a fit as an esf/1 document, as text.
#[pyfunction]
fn save_esf(py: Python<'_>, fit: &Bound<'_, PyAny>) -> PyResult<String> {
    let sde = sde()?;

    let fit: Fit = depythonize(fit).map_err(|error| PyValueError::new_err(error.to_string()))?;

    py.detach(|| {
        let esf_fit = esf::from_fit(sde, &fit)?;
        esf::save_esf(sde, &[esf_fit])
    })
    .map_err(|error| raise(py, Failure::esf(sde, error)))
}

/// Write a fit as an esf/1 link: the binary form, in base64url.
#[pyfunction]
fn save_esf_link(py: Python<'_>, fit: &Bound<'_, PyAny>) -> PyResult<String> {
    let sde = sde()?;

    let fit: Fit = depythonize(fit).map_err(|error| PyValueError::new_err(error.to_string()))?;

    py.detach(|| {
        let esf_fit = esf::from_fit(sde, &fit)?;
        let binary = esf::save_esf_binary(sde, &[esf_fit])?;
        Ok(esf::encode_base64url(&binary))
    })
    .map_err(|error| raise(py, Failure::esf(sde, error)))
}

/// Write a fit as an esf/1 document, in its binary form.
#[pyfunction]
fn save_esf_binary<'py>(py: Python<'py>, fit: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyBytes>> {
    let sde = sde()?;

    let fit: Fit = depythonize(fit).map_err(|error| PyValueError::new_err(error.to_string()))?;

    let binary = py
        .detach(|| {
            let esf_fit = esf::from_fit(sde, &fit)?;
            esf::save_esf_binary(sde, &[esf_fit])
        })
        .map_err(|error| raise(py, Failure::esf(sde, error)))?;

    Ok(PyBytes::new(py, &binary))
}

/// Calculate every attribute of the ship, its items and the character.
#[pyfunction]
#[pyo3(signature = (fit, options = None))]
fn calculate<'py>(
    py: Python<'py>,
    fit: &Bound<'py, PyAny>,
    options: Option<&Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    let sde = sde()?;

    let fit: Fit = depythonize(fit).map_err(|error| PyValueError::new_err(error.to_string()))?;
    let options: Options = match options {
        None => Options::default(),
        Some(options) if options.is_none() => Options::default(),
        Some(options) => {
            depythonize(options).map_err(|error| PyValueError::new_err(error.to_string()))?
        }
    };

    let calculation = py.detach(|| esf_dogma_engine::calculate(sde, &fit, &options));

    Ok(pythonize(py, &calculation)?)
}

/// What a beacon in space hands to every fit in there with it. Put the result
/// in `incoming` of a fit to have it applied.
#[pyfunction]
fn beacon(py: Python<'_>, type_id: i32) -> PyResult<Bound<'_, PyAny>> {
    let sde = sde()?;

    let projection = py.detach(|| esf_dogma_engine::beacon(sde, type_id));

    Ok(pythonize(py, &projection)?)
}

#[pymodule]
fn _esf_dogma_engine(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(load_sde, module)?)?;
    module.add_function(wrap_pyfunction!(load_names, module)?)?;
    module.add_function(wrap_pyfunction!(import_fit, module)?)?;
    module.add_function(wrap_pyfunction!(load_eft, module)?)?;
    module.add_function(wrap_pyfunction!(save_eft, module)?)?;
    module.add_function(wrap_pyfunction!(load_esi_fitting, module)?)?;
    module.add_function(wrap_pyfunction!(save_esi_fitting, module)?)?;
    module.add_function(wrap_pyfunction!(post_load, module)?)?;
    module.add_function(wrap_pyfunction!(load_esi_killmail, module)?)?;
    module.add_function(wrap_pyfunction!(load_dna, module)?)?;
    module.add_function(wrap_pyfunction!(load_link, module)?)?;
    module.add_function(wrap_pyfunction!(load_esf, module)?)?;
    module.add_function(wrap_pyfunction!(load_esf_link, module)?)?;
    module.add_function(wrap_pyfunction!(load_esf_binary, module)?)?;
    module.add_function(wrap_pyfunction!(save_esf, module)?)?;
    module.add_function(wrap_pyfunction!(save_esf_link, module)?)?;
    module.add_function(wrap_pyfunction!(save_esf_binary, module)?)?;
    module.add_function(wrap_pyfunction!(calculate, module)?)?;
    module.add_function(wrap_pyfunction!(beacon, module)?)?;
    Ok(())
}
