//! Modifiers only change attributes the target actually carries, rather than
//! adding unrelated ones on top of default values.

use esf_dogma_engine::Options;

use crate::harness::{all, calculate, info, outgoing};

const LESHAK: &str = r#"%esf/1
Leshak "Unowned attributes"

Supratidal Entropic Disintegrator II :Occult L
Damage Control II
Large Trimark Armor Pump I

5x Hornet EC-300
"#;

const BURST: &str = r#"%esf/1
Claymore "Burst charge"

Shield Command Burst II :Shield Harmonizing Charge
"#;

const CARRIER: &str = r#"%esf/1
Thanatos "Support fighter"

3x Dromi II
"#;

fn attribute_id(name: &str) -> i32 {
    info().attribute_name_to_id(name).unwrap()
}

#[test]
fn ship_skips_unowned_skill_bonuses() {
    let (_, calculation) = calculate(LESHAK, all(5), |_| {}, &Options::default());

    assert!(
        !calculation
            .ship
            .attributes
            .contains_key(&attribute_id("shipBonusOreDestroyer1"))
    );
    assert!(
        !calculation
            .ship
            .attributes
            .contains_key(&attribute_id("jumpDriveConsumptionAmount"))
    );
    assert!(
        calculation
            .ship
            .attributes
            .contains_key(&attribute_id("shipBonusPBS1"))
    );
    assert!(
        calculation
            .ship
            .attributes
            .contains_key(&attribute_id("ehp"))
    );
    assert!(
        calculation
            .ship
            .attributes
            .contains_key(&attribute_id("upgradeLoad"))
    );
    assert!(
        calculation
            .character
            .attributes
            .contains_key(&attribute_id("maxActiveDrones"))
    );
}

#[test]
fn location_modifier_skips_unowned_attributes() {
    let (_, calculation) = calculate(LESHAK, all(5), |_| {}, &Options::default());
    let heat_damage = attribute_id("heatDamage");

    assert!(!calculation.ship.attributes.contains_key(&heat_damage));
    assert!(calculation.items[0].attributes.contains_key(&heat_damage));
    assert!(
        !calculation.items[0]
            .charge
            .as_ref()
            .unwrap()
            .attributes
            .contains_key(&heat_damage)
    );
    assert!(!calculation.items[2].attributes.contains_key(&heat_damage));
}

#[test]
fn required_skill_modifiers_skip_unowned_attributes() {
    let (_, leshak) = calculate(LESHAK, all(5), |_| {}, &Options::default());
    assert!(
        !leshak.items[0]
            .attributes
            .contains_key(&attribute_id("falloff"))
    );
    assert!(
        !leshak.items[0]
            .charge
            .as_ref()
            .unwrap()
            .attributes
            .contains_key(&attribute_id("damageMultiplier"))
    );
    assert!(
        !leshak.items[3]
            .attributes
            .contains_key(&attribute_id("damageMultiplier"))
    );

    let (_, burst) = calculate(BURST, all(5), |_| {}, &Options::default());
    let charge = burst.items[0].charge.as_ref().unwrap();
    assert!(!charge.attributes.contains_key(&attribute_id("reloadTime")));
    assert!(
        !charge
            .attributes
            .contains_key(&attribute_id("maxGroupActive"))
    );
    assert!(
        !charge
            .attributes
            .contains_key(&attribute_id("maxGroupOnline"))
    );
    assert!(
        burst.items[0]
            .attributes
            .contains_key(&attribute_id("warfareBuff1ID"))
    );
    assert!(!outgoing(BURST, all(5)).buffs.is_empty());

    let (_, carrier) = calculate(CARRIER, all(5), |_| {}, &Options::default());
    assert!(
        !carrier.items[0]
            .attributes
            .contains_key(&attribute_id("fighterAbilityAfterburnerSpeedBonus"))
    );
}
