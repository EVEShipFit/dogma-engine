//! A mutated item takes the dogma attributes of its base, then those of the
//! type it mutated into, then the rolled values. Effects and type-level
//! properties (mass, capacity, volume, radius) come from the mutated type
//! itself.

use esf_dogma_engine::{Options, ProjectedBuff};

use crate::harness::{all, calculate, info};

const FIT: &str = r#"%esf/1
Tristan "Mutations"

Warp Scrambler II +Unstable Warp Scrambler {capacitorNeed 7.5, cpu 30, maxRange 10500}

Hobgoblin II +Exigent Light Drone Firepower {armorHP 110, damageMultiplier 2.2, falloff 2100, hp 250, maxRange 2200, maxVelocity 3500, shieldCapacity 62, trackingSpeed 2.3}
2x Hobgoblin II
"#;

/* Mutating a faction module drops its faction rig-set effect, so a matching
 * Synchronizer rig gives only its own base bonus. */
const FACTION_SYNCHRONIZER: &str = r#"%esf/1
Moracha "Mutated faction module"

Federation Navy Small Plasma Smartbomb +Gravid {capacitorNeed 23.699598, cpu 27.053834, duration 10751.288111, empFieldRange 5274.770094, power 9.694062, thermalDamage 63.427921} !on

Medium Federation Navy Synchronizer
"#;

/* Mutating a module whose base carries extra requiredSkill attributes (here
 * Drones alongside Weapon Upgrades) drops the base skill requirements, so
 * modifiers targeting the dropped skill do not apply to the mutated item. */
const BASE_REQUIRED_SKILLS: &str = r#"%esf/1
Dominix "Mutated required skills"

Ion Blaster Cannon II :Antimatter Charge L
Federation Navy 'Khryseos' Magnetic Field Stabilizer +Glorified Unstable {cpu 28, damageMultiplier 1.1, speedMultiplier 0.9}
"#;

regression! {
    skills_0 = FIT, skills: all(0);
    skills_5 = FIT, skills: all(5);
    faction_synchronizer_skills_0 = FACTION_SYNCHRONIZER, skills: all(0);
    faction_synchronizer_skills_5 = FACTION_SYNCHRONIZER, skills: all(5);
    base_required_skills_dropped = BASE_REQUIRED_SKILLS, skills: all(5), edit: |fit| {
        fit.incoming.buffs.push(ProjectedBuff {
            id: 2103,
            value: 25.0,
        });
    };
}

/* Type-level properties (mass, radius) that are unset on the mutated type do
 * not fall back to the base type. */
const TYPE_PROPERTIES: &str = r#"%esf/1
Bestla "Mutated type properties"

Stasis Webifier I +Decayed {capacitorNeed 5, cpu 25, maxRange 10000, speedFactor -50} !on

Assault Damage Control I +Decayed {cpu 32.48, duration 9104.062762, hullEmDamageResonance 0.75375, hullExplosiveDamageResonance 0.75375, hullKineticDamageResonance 0.75375, hullThermalDamageResonance 0.75375} !on
"#;

#[test]
fn type_properties_come_from_mutated_type() {
    let options = Options {
        sources: false,
        validate: true,
    };
    let (_, calculation) = calculate(TYPE_PROPERTIES, all(5), |_| {}, &options);
    assert!(
        calculation
            .violations
            .as_deref()
            .unwrap_or_default()
            .is_empty(),
        "expected a valid fit"
    );

    let mass = info().attribute_name_to_id("mass").unwrap();
    let volume = info().attribute_name_to_id("volume").unwrap();
    let radius = info().attribute_name_to_id("radius").unwrap();

    /* Abyssal Stasis Webifier sets mass=1 and volume=5, and omits radius
     * (unlike Stasis Webifier I which has radius=500). */
    let web = &calculation.items[0].attributes;
    assert_eq!(web.get(&mass).map(|a| a.value), Some(1.0));
    assert_eq!(web.get(&volume).map(|a| a.value), Some(5.0));
    assert!(!web.contains_key(&radius));

    /* Abyssal Assault Damage Control sets volume=5 and omits mass
     * (unlike Assault Damage Control I which has mass=5000). */
    let adc = &calculation.items[1].attributes;
    assert!(!adc.contains_key(&mass));
    assert_eq!(adc.get(&volume).map(|a| a.value), Some(5.0));
}
