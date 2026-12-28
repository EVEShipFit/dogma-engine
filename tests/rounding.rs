//! Power and CPU attributes round to 2 decimal places per attribute.

use esf_dogma_engine::{Fit, Mutation, Options};

use crate::harness::{all, calculate, info};

#[test]
fn rounded_attribute_ids_match_sde() {
    let expected = [
        ("powerOutput", 11),
        ("powerLoad", 15),
        ("power", 30),
        ("cpuOutput", 48),
        ("cpuLoad", 49),
        ("cpu", 50),
    ];

    for (name, id) in expected {
        assert_eq!(info().attribute_name_to_id(name), Some(id), "{name}");
    }
}

const RUPTURE_TURRETS: &str = r#"%esf/1
Rupture "Power rounding"

4x 220mm Medium Prototype Automatic Cannon

Medium Projectile Ambit Extension I
Medium Projectile Burst Aerator I
"#;

#[test]
fn module_power_rounds_before_summing_into_power_load() {
    let (_, calculation) = calculate(RUPTURE_TURRETS, all(5), |_| {}, &Options::default());
    let power = info().attribute_name_to_id("power").unwrap();
    let power_load = info().attribute_name_to_id("powerLoad").unwrap();

    /* Each cannon is 100 * 1.05 * 1.05 * 0.9 = 99.22500000000001 -> 99.23.
     * Summing the 4 rounded values gives 396.92 rather than 4 * 99.225 = 396.90. */
    for item in &calculation.items[..4] {
        assert_eq!(item.attributes[&power].value, 99.23);
    }
    assert_eq!(calculation.ship.attributes[&power_load].value, 396.92);
}

const STABBER_ACR: &str = r#"%esf/1
Stabber "Power output rounding"

Medium Ancillary Current Router I
"#;

#[test]
fn power_output_rounds_half_away_from_zero() {
    let (_, calculation) = calculate(STABBER_ACR, all(5), |_| {}, &Options::default());
    let power_output = info().attribute_name_to_id("powerOutput").unwrap();

    /* 715 * 1.25 * 1.1 = 983.125 exact -> 983.13 (half away from zero). */
    assert_eq!(calculation.ship.attributes[&power_output].value, 983.13);
}

const MUTATED_CPU: &str = r#"%esf/1
Rifter "CPU rounding"

2x 1MN Afterburner II

Co-Processor II
Small Processor Overclocking Unit I
"#;

fn mutate_cpu(fit: &mut Fit) {
    let cpu = info().attribute_name_to_id("cpu").unwrap();
    for item in &mut fit.items[..2] {
        item.mutation = Some(Mutation {
            base: item.type_id,
            attributes: [(cpu, 10.3949)].into_iter().collect(),
        });
    }
}

#[test]
fn cpu_attributes_round_to_two_decimals() {
    let (_, calculation) = calculate(MUTATED_CPU, all(5), mutate_cpu, &Options::default());
    let cpu = info().attribute_name_to_id("cpu").unwrap();
    let cpu_load = info().attribute_name_to_id("cpuLoad").unwrap();
    let cpu_output = info().attribute_name_to_id("cpuOutput").unwrap();

    /* Mutated afterburner cpu 10.3949 rounds to 10.39 before summing into cpuLoad. */
    assert_eq!(calculation.items[0].attributes[&cpu].value, 10.39);
    assert_eq!(calculation.items[1].attributes[&cpu].value, 10.39);
    let co_processor_cpu = calculation.items[2].attributes[&cpu].value;
    assert_eq!(
        calculation.ship.attributes[&cpu_load].value,
        (20.78 + co_processor_cpu)
    );

    let output = calculation.ship.attributes[&cpu_output].value;
    assert_eq!((output * 100.0).round() / 100.0, output);
}
