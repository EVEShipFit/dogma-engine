//! A module holds whole charges (`floor(capacity / charge.volume)`) and fires
//! whole cycles per clip (`floor(charges / chargeRate)`). Reload speed uses
//! that integer cycle count and the calculated reload time, stays zero when no
//! charge is loaded or the module is inactive, and zeroes reload DPS and
//! capacitor injection when a loaded charge does not fit.

use esf_dogma_engine::Options;

use crate::harness::{all, calculate, info, none};

/* capacity = 0.1875, charge volume = 0.005 -> 37.5 floored to 37 rockets. */
const FRACTIONAL_ROCKET: &str = r#"%esf/1
Breacher "Fractional rocket clip"

N-1 Neon Type Rocket Bay :Guristas Mjolnir Rocket
"#;

/* capacity = 2.3, charge volume = 0.05 -> IEEE-754 45.999999999999993 floored
 * to 45 torpedoes, matching EVE's integer truncation. */
const IEEE754_TORPEDO: &str = r#"%esf/1
Raven "IEEE-754 torpedo clip"

Caldari Navy Torpedo Launcher :Mjolnir Torpedo
"#;

/* Jackdaw bonuses launcher reloadTime from 10000 ms to 2500 ms at skill V;
 * Rocket Launcher I holds floor(0.1875 / 0.005) = 37 rockets -> 2500 / 37 ms. */
const BONUSED_RELOAD: &str = r#"%esf/1
Jackdaw "Bonused reload time"

Rocket Launcher I :Guristas Mjolnir Rocket
"#;

/* Standup Point Defense Battery I has capacity 600, charge volume 1 and
 * chargeRate 200 -> 3 cycles per clip, speedOfReload = 180000 / 3 = 60000 ms. */
const POINT_DEFENSE: &str = r#"%esf/1
Fortizar "Point defense chargeRate"

Standup Point Defense Battery I :Standup Flak Round I
"#;

/* An online (inactive) loaded launcher still reports its integer clip size,
 * while its active-only speedOfReload stays 0. */
const INACTIVE_LOADED: &str = r#"%esf/1
Breacher "Inactive loaded launcher"

N-1 Neon Type Rocket Bay :Guristas Mjolnir Rocket !on
"#;

/* Oversized charge (0.3 m3 > 0.1875 m3 capacity): 0 shots fit. */
const OVERSIZED_WEAPON: &str = r#"%esf/1
Breacher "Oversized weapon charge"

N-1 Neon Type Rocket Bay :Mjolnir XL Torpedo
"#;

/* Oversized cap booster charge (128 m3 > 40 m3 capacity): 0 charges fit. */
const OVERSIZED_CAP_BOOSTER: &str = r#"%esf/1
Vexor "Oversized cap booster charge"

Medium Capacitor Booster II :Cap Booster 3200
"#;

regression! {
    fractional_rocket_clip = FRACTIONAL_ROCKET, skills: none();
    ieee754_torpedo_clip = IEEE754_TORPEDO, skills: none();
    bonused_reload_time = BONUSED_RELOAD, skills: all(5);
    charge_rate_point_defense = POINT_DEFENSE, skills: none();
    inactive_loaded_weapon = INACTIVE_LOADED, skills: none();
}

#[test]
fn oversized_weapon_charge_zeroes_reload_dps() {
    let sde = info();
    let (_, calculation) = calculate(OVERSIZED_WEAPON, none(), |_| {}, &Options::default());

    let charge_amount = sde.attribute_name_to_id("chargeAmount").unwrap();
    let speed = sde.attribute_name_to_id("speed").unwrap();
    let speed_of_reload = sde.attribute_name_to_id("speedOfReload").unwrap();
    let speed_with_reload = sde.attribute_name_to_id("speedWithReload").unwrap();
    let dps_with_reload = sde
        .attribute_name_to_id("damagePerSecondWithReload")
        .unwrap();

    let item = &calculation.items[0].attributes;
    assert_eq!(item[&charge_amount].value, 0.0);
    assert_eq!(item[&speed_of_reload].value, 0.0);
    assert_eq!(item[&speed_with_reload].value, item[&speed].value);
    assert_eq!(item[&dps_with_reload].value, 0.0);
    assert_eq!(calculation.ship.attributes[&dps_with_reload].value, 0.0);
}

#[test]
fn oversized_cap_booster_charge_zeroes_injection() {
    let sde = info();
    let (_, calculation) = calculate(OVERSIZED_CAP_BOOSTER, none(), |_| {}, &Options::default());

    let charge_amount = sde.attribute_name_to_id("chargeAmount").unwrap();
    let injection = sde
        .attribute_name_to_id("capacitorInjectionAmount")
        .unwrap();
    let peak_load = sde.attribute_name_to_id("capacitorPeakLoad").unwrap();

    let item = &calculation.items[0].attributes;
    assert_eq!(item[&charge_amount].value, 0.0);
    assert_eq!(item[&injection].value, 0.0);
    assert_eq!(item[&peak_load].value, 0.0);
    assert_eq!(calculation.ship.attributes[&peak_load].value, 0.0);
}
