//! Exact `f64` overrides in the SDE (`dogma_attributes_precise`,
//! `*_precise` type properties, and `DogmaAttribute.default_value_precise`)
//! take precedence over `sde_decimal(f32)` whenever present.

use esf_data::{Info, InfoName};
use esf_dogma_engine::{
    Character, Environment, Fit, Options, Projection, Ship, calculate as engine_calculate,
};

use crate::harness::{all, calculate, info, info_name};

/* Dual 650mm Repeating Cannon I has `damageMultiplier` = 2.444203042 in
 * `dogma_attributes_precise` (vs `f32` 2.4442031), which skills scale up. */
const DUAL_650MM_TEMPEST: &str = r#"%esf/1
Tempest "Precise damageMultiplier"

Dual 650mm Repeating Cannon I
"#;

/* Tholos has precise overrides on its hull attributes (`1259`, `1261`) and
 * `maxDirectionalScanRange` (`5796` = 2147483647000.0). */
const THOLOS: &str = r#"%esf/1
Tholos "Precise hull attributes"
"#;

regression! {
    dual_650mm_tempest = DUAL_650MM_TEMPEST, skills: all(5);
    tholos = THOLOS, skills: all(5);
}

#[test]
fn loads_exact_f64_overrides() {
    let sde = info();

    /* `dogma_attributes_precise`: `maxDirectionalScanRange` (5796) on Rifter
     * and `damageMultiplier` (64) on Dual 650mm Repeating Cannon I. */
    let max_dscan = sde.attribute_name_to_id("maxDirectionalScanRange").unwrap();
    let damage_multiplier = sde.attribute_name_to_id("damageMultiplier").unwrap();

    let (_, tempest) = calculate(DUAL_650MM_TEMPEST, all(5), |_| {}, &Options::default());
    assert_eq!(
        tempest.ship.attributes[&max_dscan].base,
        2_147_483_647_000.0
    );
    assert_eq!(
        tempest.ship.attributes[&max_dscan].value,
        2_147_483_647_000.0
    );
    assert_eq!(
        tempest.items[0].attributes[&damage_multiplier].base,
        2.444203042
    );

    /* `Info` and `InfoName` lookup/iterator helpers also return exact `f64`
     * overrides without duplicating attribute ids. */
    let cannon_id = sde
        .type_name_to_id("Dual 650mm Repeating Cannon I")
        .unwrap();
    assert_eq!(
        sde.get_dogma_attribute_value(cannon_id, damage_multiplier),
        Some(2.444203042)
    );
    let cannon_attrs: Vec<(i32, f64)> = sde.dogma_attribute_values(cannon_id).collect();
    let dm_entries: Vec<f64> = cannon_attrs
        .iter()
        .filter(|(id, _)| *id == damage_multiplier)
        .map(|(_, value)| *value)
        .collect();
    assert_eq!(dm_entries, vec![2.444203042]);

    let names = info_name();
    assert_eq!(
        names.get_dogma_attribute_value(cannon_id, damage_multiplier),
        Some(2.444203042)
    );
    assert_eq!(
        names
            .dogma_attribute_values(cannon_id)
            .filter(|(id, _)| *id == damage_multiplier)
            .map(|(_, value)| value)
            .collect::<Vec<_>>(),
        vec![2.444203042]
    );

    /* `Type` property overrides (`capacity_precise`, `mass_precise`,
     * `radius_precise`, `volume_precise`), including Pass 1 `set_type_properties`. */
    let gantry = sde.get_type(3962).unwrap();
    assert_eq!(gantry.capacity_f64(), Some(19_500_001.0));
    assert_eq!(sde.get_type(56491).unwrap().mass_f64(), Some(6666.666667));
    assert_eq!(sde.get_type(56487).unwrap().radius_f64(), Some(13.33333333));
    assert_eq!(
        sde.get_type(21094).unwrap().volume_f64(),
        Some(65_449_847.0)
    );

    let capacity = sde.attribute_name_to_id("capacity").unwrap();
    let cockroach_fit = Fit {
        name: None,
        ship: Ship {
            type_id: 11019,
            mode: None,
        },
        items: Vec::new(),
        character: Character::default(),
        environment: Environment::default(),
        incoming: Projection::default(),
    };
    let cockroach = engine_calculate(sde, &cockroach_fit, &Options::default());
    assert_eq!(cockroach.ship.attributes[&capacity].base, 999_999_999.0);
    assert_eq!(cockroach.ship.attributes[&capacity].value, 999_999_999.0);

    /* `DogmaAttribute.default_value_precise` (5796 = maxDirectionalScanRange,
     * -1 = alignTime). */
    let dscan_attr = sde.get_dogma_attribute(5796).unwrap();
    assert_eq!(dscan_attr.default_value_f64(), 2_147_483_648_000.0);
    let align_attr = sde.get_dogma_attribute(-1).unwrap();
    assert_eq!(align_attr.default_value_f64(), 1.3862943611198907e-6);
}
