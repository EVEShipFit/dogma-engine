//! Importing a fit without knowing its format.

use esf_dogma_engine::{Character, Fit, State};
use esf_format::esf::{encode_base64url, from_fit, load_esf, main_fit, save_esf_binary, to_fit};
use esf_format::esi::{EsiFitting, load_esi_fitting};
use esf_format::esi::{EsiKillmail, load_esi_killmail};
use esf_format::import::{Error, FitFormat, ImportedFit, import_fit, read_fit};
use esf_format::{dna, post_load};

use crate::harness::{Skills, all, info, info_name, input, load_eft, none};

const ESF: &str = "\
%esf/1
Tristan \"Mine\"

1MN Afterburner II !off

5x Hobgoblin II
";

fn import(text: &str, skills: Skills) -> Result<ImportedFit, Error> {
    let character = Character {
        skills: skills.levels,
        ..Character::default()
    };
    import_fit(info(), &info_name(), text, character)
}

/* Fits do not compare, so their JSON stands in for them. */
fn json(fit: &Fit) -> serde_json::Value {
    serde_json::to_value(fit).unwrap()
}

/// What loading the text as its format, then setting it up, gives.
fn settled(mut fit: Fit, skills: Skills) -> Fit {
    fit.character.skills = skills.levels;
    post_load(info(), &mut fit);
    fit
}

fn assert_imports(text: &str, format: FitFormat, expected: Fit) {
    let imported = import(text, all(5)).unwrap();
    assert_eq!(imported.format, format);
    assert_eq!(json(&imported.fit), json(&expected));
}

#[test]
fn imports_eft() {
    let eft = "[Tristan, Mine]\n\n1MN Afterburner II\n\n\nHobgoblin II x5";
    assert_imports(eft, FitFormat::Eft, settled(load_eft(eft).unwrap(), all(5)));
}

#[test]
fn imports_dna_with_and_without_its_prefix() {
    for text in ["593:12068;1:2456;5::", "fitting:593:12068;1:2456;5::"] {
        let fit = dna::load_dna(info(), text).unwrap();
        assert_imports(text, FitFormat::Dna, settled(fit, all(5)));
    }
}

#[test]
fn imports_esf_as_written() {
    let fits = load_esf(info(), ESF.as_bytes()).unwrap();
    let mut fit = to_fit(info(), main_fit(&fits).unwrap()).unwrap();
    fit.character.skills = all(5).levels;
    assert_imports(ESF, FitFormat::Esf, fit.clone());

    /* esf/1 carries states, so the afterburner stays off. */
    assert_eq!(fit.items[0].state, State::Offline);
}

#[test]
fn imports_an_esf_link() {
    let fits = load_esf(info(), ESF.as_bytes()).unwrap();
    let mut fit = to_fit(info(), main_fit(&fits).unwrap()).unwrap();
    let binary = save_esf_binary(info(), &[from_fit(info(), &fit).unwrap()]).unwrap();
    let link = format!("esf1:{}", encode_base64url(&binary));

    fit.character.skills = all(5).levels;
    assert_imports(&link, FitFormat::EsfLink, fit);
}

#[test]
fn imports_an_esi_fitting() {
    let text = input("loki.esi.json");
    let fitting: EsiFitting = serde_json::from_str(&text).unwrap();
    let fit = load_esi_fitting(info(), &fitting);
    assert_imports(&text, FitFormat::EsiFitting, settled(fit, all(5)));
}

#[test]
fn imports_a_killmail() {
    let text = input("killmail-117923593.json");
    let killmail: EsiKillmail = serde_json::from_str(&text).unwrap();
    let fit = load_esi_killmail(info(), &killmail);
    assert_imports(&text, FitFormat::Killmail, settled(fit, all(5)));
}

#[test]
fn ignores_whitespace_around_the_text() {
    let imported = import("\n  593:2456;5::  \n", all(5)).unwrap();
    assert_eq!(imported.format, FitFormat::Dna);
}

#[test]
fn launches_the_drones_the_character_can() {
    let drones = |skills| {
        let fit = import("593:2456;5::", skills).unwrap().fit;
        fit.items
            .iter()
            .map(|item| (item.quantity, item.state))
            .collect::<Vec<_>>()
    };
    assert_eq!(drones(all(5)), [(5, State::Active)]);
    assert_eq!(drones(none()), [(5, State::Offline)]);
}

#[test]
fn reads_without_setting_up() {
    let text = "[Rifter, Cloak]\n\n\nPrototype Cloaking Device I";
    let read = read_fit(info(), &info_name(), text).unwrap();
    assert_eq!(read.format, FitFormat::Eft);
    assert!(!read.format.has_states());
    assert_eq!(json(&read.fit), json(&load_eft(text).unwrap()));

    let imported = import(text, all(5)).unwrap();
    assert_eq!(imported.fit.items[0].state, State::Online);
    assert_eq!(read.fit.items[0].state, State::Active);
}

#[test]
fn refuses_an_unknown_format() {
    for text in [
        "",
        "Rifter",
        "Rifter\n200mm AutoCannon II",
        "587:2873;3::\n587:2873;3::",
        "v3:abc",
    ] {
        assert_eq!(
            import(text, all(5)).unwrap_err(),
            Error::UnknownFormat,
            "{text:?}"
        );
    }
}

#[test]
fn says_which_format_failed() {
    let error = |text: &str| import(text, all(5)).unwrap_err().to_string();

    assert!(error("[Riftr, Mine]").starts_with("EFT: "));
    assert!(error("1:2;1::").starts_with("DNA: "));
    assert!(error("%esf/1\nRiftr\n").starts_with("esf/1: "));
    assert!(error("esf1:!").starts_with("esf/1 link: "));
    assert!(error("{\"name\": \"Mine\"}").starts_with("ESI fitting: "));
    assert!(error("{\"victim\": {}}").starts_with("killmail: "));
    assert!(error("{").starts_with("JSON: "));
}
