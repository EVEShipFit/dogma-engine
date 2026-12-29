//! Modifiers only change attributes the target actually carries, rather than
//! adding unrelated ones on top of default values.

use esf_dogma_engine::{Options, Slot};

use crate::harness::{all, calculate, info, none, outgoing};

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

/* An unmutated Abyssal template carries only skill requirements in Pass 1; its
 * own overload ItemModifier inserts `speedFactor` in Pass 2, which must not
 * expose it to the subsystem's LocationRequiredSkillModifier regardless of
 * item order. */
const TENGU_ABYSSAL_AB: &str = r#"%esf/1
Tengu "Pass 2 item order"

Tengu Core - Obfuscation Manifold
Tengu Defensive - Amplification Node
Tengu Offensive - Magnetic Infusion Basin
Tengu Propulsion - Fuel Catalyst

100MN Abyssal Afterburner
"#;

/* Genolution CA-1 does not carry `capRechargeBonus` in Pass 1; its own
 * LocationGroupModifier inserts it in Pass 2, which must not expose it to
 * Low-grade Rapture Omega's LocationRequiredSkillModifier regardless of item
 * order. */
const IMPLANTS: &str = r#"%esf/1
Dominix "Location group item order"

Genolution Core Augmentation CA-1
Low-grade Rapture Omega
"#;

#[test]
fn pass2_created_attributes_do_not_depend_on_item_order() {
    let sources = Options {
        sources: true,
        validate: false,
    };

    let speed_factor = attribute_id("speedFactor");
    let (fit_forward, forward) = calculate(TENGU_ABYSSAL_AB, none(), |_| {}, &sources);
    let (fit_reversed, reversed) = calculate(
        TENGU_ABYSSAL_AB,
        none(),
        |fit| fit.items.reverse(),
        &sources,
    );

    let ab_forward = fit_forward
        .items
        .iter()
        .position(|item| matches!(item.slot, Slot::Medium(_)))
        .unwrap();
    let ab_reversed = fit_reversed
        .items
        .iter()
        .position(|item| matches!(item.slot, Slot::Medium(_)))
        .unwrap();

    let forward_attr = &forward.items[ab_forward].attributes[&speed_factor];
    let reversed_attr = &reversed.items[ab_reversed].attributes[&speed_factor];
    assert_eq!(forward_attr.value, 1.0);
    assert_eq!(reversed_attr.value, 1.0);
    assert_eq!(forward_attr.sources.len(), 1);
    assert_eq!(reversed_attr.sources.len(), 1);

    let cap_recharge_bonus = attribute_id("capRechargeBonus");
    let (imp_forward, imp_calc_forward) = calculate(IMPLANTS, all(5), |_| {}, &sources);
    let (imp_reversed, imp_calc_reversed) =
        calculate(IMPLANTS, all(5), |fit| fit.items.reverse(), &sources);

    let ca1_forward = imp_forward
        .items
        .iter()
        .position(|item| item.slot == Slot::Implant(1))
        .unwrap();
    let ca1_reversed = imp_reversed
        .items
        .iter()
        .position(|item| item.slot == Slot::Implant(1))
        .unwrap();

    let ca1_attr_forward = &imp_calc_forward.items[ca1_forward].attributes[&cap_recharge_bonus];
    let ca1_attr_reversed = &imp_calc_reversed.items[ca1_reversed].attributes[&cap_recharge_bonus];
    assert_eq!(ca1_attr_forward.value, 0.0);
    assert_eq!(ca1_attr_reversed.value, 0.0);
    assert_eq!(ca1_attr_forward.sources.len(), 1);
    assert_eq!(ca1_attr_reversed.sources.len(), 1);
}
