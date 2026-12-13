use std::any::Any;
use std::fmt;
use std::sync::OnceLock;

use jni::errors::ErrorPolicy;
use jni::objects::{JByteArray, JClass, JString, JThrowable, JValue};
use jni::strings::JNIString;
use jni::sys::jint;
use jni::{Env, EnvUnowned, jni_mangle, jni_sig, jni_str};
use serde::Serialize;
use serde::de::DeserializeOwned;

use esf_binding::Failure;
use esf_data::{InfoNameSde, Names, Sde};
use esf_dogma_engine::{Character, Fit, Options};
use esf_format::esf;
use esf_format::esi::EsiFitting;
use esf_format::esi::EsiKillmail;

static SDE: OnceLock<Sde> = OnceLock::new();
static NAMES: OnceLock<Names> = OnceLock::new();

#[derive(Debug)]
enum Error {
    /// Bad input; thrown as a `DogmaException`.
    Failure(Failure),
    /// A call made the wrong way; thrown as `IllegalArgumentException`.
    Argument(String),
    /// Thrown as `IllegalStateException`.
    State(String),
    Jni(jni::errors::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::Failure(failure) => formatter.write_str(&failure.message),
            Error::Argument(message) | Error::State(message) => formatter.write_str(message),
            Error::Jni(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for Error {}

impl From<jni::errors::Error> for Error {
    fn from(error: jni::errors::Error) -> Self {
        Error::Jni(error)
    }
}

impl From<Failure> for Error {
    fn from(failure: Failure) -> Self {
        Error::Failure(failure)
    }
}

/// Throw a failure as the `DogmaException` that `Native.failure` makes of it.
fn throw_failure(env: &mut Env, failure: &Failure) -> Result<(), Box<dyn std::error::Error>> {
    let json = env.new_string(serde_json::to_string(failure)?)?;
    let exception = env
        .call_static_method(
            jni_str!("fit/eveship/dogma/Native"),
            jni_str!("failure"),
            jni_sig!("(Ljava/lang/String;)Ljava/lang/Throwable;"),
            &[JValue::Object(&json)],
        )?
        .l()?;
    let exception = env.cast_local::<JThrowable>(exception)?;
    /* Throwing reports itself as an error; whether it worked shows as a pending exception. */
    let _ = env.throw(exception);
    Ok(())
}

fn argument(error: impl ToString) -> Error {
    Error::Argument(error.to_string())
}

struct Throw;

impl<T: Default> ErrorPolicy<T, Error> for Throw {
    type Captures<'unowned_env_local: 'native_method, 'native_method> = ();

    fn on_error<'unowned_env_local: 'native_method, 'native_method>(
        env: &mut Env<'unowned_env_local>,
        _captures: &mut (),
        error: Error,
    ) -> jni::errors::Result<T> {
        if env.exception_check() {
            return Ok(T::default());
        }
        if let Error::Failure(failure) = &error {
            if throw_failure(env, failure).is_ok() && env.exception_check() {
                return Ok(T::default());
            }
            /* Making the exception failed; throw what is wrong all the same. */
            env.exception_clear();
        }
        let class = match error {
            Error::Failure(_) => jni_str!("java/lang/IllegalArgumentException"),
            Error::Argument(_) => jni_str!("java/lang/IllegalArgumentException"),
            Error::State(_) => jni_str!("java/lang/IllegalStateException"),
            Error::Jni(_) => jni_str!("java/lang/RuntimeException"),
        };
        let _ = env.throw_new(class, JNIString::new(error.to_string()));
        Ok(T::default())
    }

    fn on_panic<'unowned_env_local: 'native_method, 'native_method>(
        env: &mut Env<'unowned_env_local>,
        _captures: &mut (),
        payload: Box<dyn Any + Send + 'static>,
    ) -> jni::errors::Result<T> {
        let message = match payload.downcast::<&'static str>() {
            Ok(message) => message.to_string(),
            Err(payload) => match payload.downcast::<String>() {
                Ok(message) => *message,
                Err(_) => "unknown panic".to_string(),
            },
        };
        let _ = env.throw_new(
            jni_str!("java/lang/RuntimeException"),
            JNIString::new(format!("dogma-engine panicked: {message}")),
        );
        Ok(T::default())
    }
}

fn sde() -> Result<&'static Sde, Error> {
    SDE.get()
        .ok_or_else(|| Error::State("SDE is not loaded; call loadSde() first".to_string()))
}

fn from_json<T: DeserializeOwned>(env: &Env, json: &JString) -> Result<T, Error> {
    serde_json::from_str(&json.try_to_string(env)?).map_err(argument)
}

fn to_json(value: &impl Serialize) -> Result<String, Error> {
    serde_json::to_string(value).map_err(|error| Error::State(error.to_string()))
}

/// Run `body` and hand its string back to the JVM, or throw what it failed with.
fn string<'local>(
    mut unowned_env: EnvUnowned<'local>,
    body: impl FnOnce(&mut Env<'local>) -> Result<String, Error>,
) -> JString<'local> {
    unowned_env
        .with_env(|env| -> Result<JString<'local>, Error> {
            let value = body(env)?;
            Ok(JString::from_str(env, value)?)
        })
        .resolve::<Throw>()
}

/// Run `body` and hand its bytes back to the JVM, or throw what it failed with.
fn byte_array<'local>(
    mut unowned_env: EnvUnowned<'local>,
    body: impl FnOnce(&mut Env<'local>) -> Result<Vec<u8>, Error>,
) -> JByteArray<'local> {
    unowned_env
        .with_env(|env| -> Result<JByteArray<'local>, Error> {
            let value = body(env)?;
            Ok(env.byte_array_from_slice(&value)?)
        })
        .resolve::<Throw>()
}

fn int(mut unowned_env: EnvUnowned, body: impl FnOnce(&mut Env) -> Result<jint, Error>) -> jint {
    unowned_env.with_env(body).resolve::<Throw>()
}

#[jni_mangle("fit.eveship.dogma.Native")]
pub fn load_sde<'local>(
    unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    bytes: JByteArray<'local>,
) -> jint {
    int(unowned_env, |env| {
        if SDE.get().is_some() {
            return Err(Error::State("SDE is already loaded".to_string()));
        }

        let sde = Sde::new(env.convert_byte_array(&bytes)?).map_err(Failure::from)?;
        let build_number = sde.build_number();
        SDE.set(sde)
            .map_err(|_| Error::State("SDE is already loaded".to_string()))?;

        Ok(build_number)
    })
}

#[jni_mangle("fit.eveship.dogma.Native")]
pub fn load_names<'local>(
    unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    bytes: JByteArray<'local>,
) -> jint {
    int(unowned_env, |env| {
        let sde = sde()?;
        if NAMES.get().is_some() {
            return Err(Error::State("names are already loaded".to_string()));
        }

        let names = Names::new(env.convert_byte_array(&bytes)?).map_err(Failure::from)?;
        let build_number = names.build_number();
        if sde.build_number() != build_number {
            return Err(Failure::from(esf_data::Error::BuildMismatch {
                sde: sde.build_number(),
                names: build_number,
            })
            .into());
        }
        NAMES
            .set(names)
            .map_err(|_| Error::State("names are already loaded".to_string()))?;

        Ok(build_number)
    })
}

fn info_name_sde() -> Result<InfoNameSde<'static>, Error> {
    InfoNameSde::new(sde()?, NAMES.get()).map_err(|error| Error::State(error.to_string()))
}

#[jni_mangle("fit.eveship.dogma.Native")]
pub fn import_fit<'local>(
    unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    text: JString<'local>,
    character: JString<'local>,
) -> JString<'local> {
    string(unowned_env, |env| {
        let text = text.try_to_string(env)?;
        let character: Character = from_json(env, &character)?;
        let sde = sde()?;
        let imported = esf_format::import_fit(sde, &info_name_sde()?, &text, character)
            .map_err(|error| Failure::import(sde, error))?;
        to_json(&imported)
    })
}

#[jni_mangle("fit.eveship.dogma.Native")]
pub fn load_eft<'local>(
    unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    eft: JString<'local>,
) -> JString<'local> {
    string(unowned_env, |env| {
        let eft = eft.try_to_string(env)?;
        let fit = esf_format::eft::load_eft(&info_name_sde()?, &eft).map_err(Failure::from)?;
        to_json(&fit)
    })
}

#[jni_mangle("fit.eveship.dogma.Native")]
pub fn save_eft<'local>(
    unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    fit: JString<'local>,
) -> JString<'local> {
    string(unowned_env, |env| {
        let fit: Fit = from_json(env, &fit)?;
        Ok(esf_format::eft::save_eft(sde()?, &fit).map_err(Failure::from)?)
    })
}

#[jni_mangle("fit.eveship.dogma.Native")]
pub fn load_esi_fitting<'local>(
    unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    fitting: JString<'local>,
) -> JString<'local> {
    string(unowned_env, |env| {
        let fitting: EsiFitting = from_json(env, &fitting)?;
        to_json(&esf_format::esi::load_esi_fitting(sde()?, &fitting))
    })
}

#[jni_mangle("fit.eveship.dogma.Native")]
pub fn save_esi_fitting<'local>(
    unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    fit: JString<'local>,
) -> JString<'local> {
    string(unowned_env, |env| {
        let fit: Fit = from_json(env, &fit)?;
        to_json(&esf_format::esi::save_esi_fitting(sde()?, &fit))
    })
}

#[jni_mangle("fit.eveship.dogma.Native")]
pub fn post_load<'local>(
    unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    fit: JString<'local>,
) -> JString<'local> {
    string(unowned_env, |env| {
        let mut fit: Fit = from_json(env, &fit)?;
        esf_format::post_load(sde()?, &mut fit);
        to_json(&fit)
    })
}

#[jni_mangle("fit.eveship.dogma.Native")]
pub fn load_esi_killmail<'local>(
    unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    killmail: JString<'local>,
) -> JString<'local> {
    string(unowned_env, |env| {
        let killmail: EsiKillmail = from_json(env, &killmail)?;
        to_json(&esf_format::esi::load_esi_killmail(sde()?, &killmail))
    })
}

#[jni_mangle("fit.eveship.dogma.Native")]
pub fn load_dna<'local>(
    unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    dna: JString<'local>,
) -> JString<'local> {
    string(unowned_env, |env| {
        let dna = dna.try_to_string(env)?;
        let fit = esf_format::dna::load_dna(sde()?, &dna).map_err(Failure::from)?;
        to_json(&fit)
    })
}

#[jni_mangle("fit.eveship.dogma.Native")]
pub fn load_link<'local>(
    unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    version: JString<'local>,
    payload: JString<'local>,
) -> JString<'local> {
    string(unowned_env, |env| {
        let version = version.try_to_string(env)?;
        let payload = payload.try_to_string(env)?;
        let fit = esf_format::link::load_link(&info_name_sde()?, &version, &payload)
            .map_err(Failure::from)?;
        to_json(&fit)
    })
}

fn load_esf_fit(data: &[u8]) -> Result<Fit, Error> {
    let sde = sde()?;

    let fits = esf::load_esf(sde, data).map_err(|error| Failure::esf(sde, error))?;
    let fit = esf::main_fit(&fits).ok_or_else(Failure::no_fit)?;
    Ok(esf::to_fit(sde, fit).map_err(|error| Failure::esf(sde, error))?)
}

fn to_esf_fit(sde: &Sde, env: &Env, fit: &JString) -> Result<esf::EsfFit, Error> {
    let fit: Fit = from_json(env, fit)?;
    Ok(esf::from_fit(sde, &fit).map_err(|error| Failure::esf(sde, error))?)
}

#[jni_mangle("fit.eveship.dogma.Native")]
pub fn load_esf<'local>(
    unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    text: JString<'local>,
) -> JString<'local> {
    string(unowned_env, |env| {
        let text = text.try_to_string(env)?;
        to_json(&load_esf_fit(text.as_bytes())?)
    })
}

#[jni_mangle("fit.eveship.dogma.Native")]
pub fn load_esf_link<'local>(
    unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    link: JString<'local>,
) -> JString<'local> {
    string(unowned_env, |env| {
        let sde = sde()?;
        let link = link.try_to_string(env)?;
        let data = esf::decode_base64url(&link).map_err(|error| Failure::esf(sde, error))?;
        to_json(&load_esf_fit(&data)?)
    })
}

#[jni_mangle("fit.eveship.dogma.Native")]
pub fn load_esf_binary<'local>(
    unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    data: JByteArray<'local>,
) -> JString<'local> {
    string(unowned_env, |env| {
        let data = env.convert_byte_array(&data)?;
        to_json(&load_esf_fit(&data)?)
    })
}

#[jni_mangle("fit.eveship.dogma.Native")]
pub fn save_esf<'local>(
    unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    fit: JString<'local>,
) -> JString<'local> {
    string(unowned_env, |env| {
        let sde = sde()?;
        let esf_fit = to_esf_fit(sde, env, &fit)?;
        Ok(esf::save_esf(sde, &[esf_fit]).map_err(|error| Failure::esf(sde, error))?)
    })
}

#[jni_mangle("fit.eveship.dogma.Native")]
pub fn save_esf_link<'local>(
    unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    fit: JString<'local>,
) -> JString<'local> {
    string(unowned_env, |env| {
        let sde = sde()?;
        let esf_fit = to_esf_fit(sde, env, &fit)?;
        let binary =
            esf::save_esf_binary(sde, &[esf_fit]).map_err(|error| Failure::esf(sde, error))?;
        Ok(esf::encode_base64url(&binary))
    })
}

#[jni_mangle("fit.eveship.dogma.Native")]
pub fn save_esf_binary<'local>(
    unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    fit: JString<'local>,
) -> JByteArray<'local> {
    byte_array(unowned_env, |env| {
        let sde = sde()?;
        let esf_fit = to_esf_fit(sde, env, &fit)?;
        Ok(esf::save_esf_binary(sde, &[esf_fit]).map_err(|error| Failure::esf(sde, error))?)
    })
}

#[jni_mangle("fit.eveship.dogma.Native")]
pub fn calculate<'local>(
    unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    fit: JString<'local>,
    options: JString<'local>,
) -> JString<'local> {
    string(unowned_env, |env| {
        let fit: Fit = from_json(env, &fit)?;
        let options: Options = from_json(env, &options)?;
        to_json(&esf_dogma_engine::calculate(sde()?, &fit, &options))
    })
}

#[jni_mangle("fit.eveship.dogma.Native")]
pub fn beacon<'local>(
    unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    type_id: jint,
) -> JString<'local> {
    string(unowned_env, |_env| {
        to_json(&esf_dogma_engine::beacon(sde()?, type_id))
    })
}
