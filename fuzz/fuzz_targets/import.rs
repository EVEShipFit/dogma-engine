#![no_main]

use esf_dogma_engine::Character;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &str| {
    let imported = esf_format::import_fit(
        esf_fuzz::info(),
        &esf_fuzz::info_name(),
        data,
        Character::default(),
    );
    match imported {
        Ok(imported) => esf_fuzz::check_loaded(imported.fit),
        Err(error) => drop(error.to_string()),
    }
});
