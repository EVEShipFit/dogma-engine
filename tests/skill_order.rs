//! Pass 2 collects character skills before items, so skills consistently
//! precede implants, boosters, rigs, and modules within each operator.

use esf_dogma_engine::{EffectOperator, ItemResult, Options, Source, SourceRef};

use crate::harness::{all, calculate, info};

const SOURCES: Options = Options {
    sources: true,
    validate: true,
};

const VEXOR: &str = r#"%esf/1
Vexor "Skill order"

Drone Link Augmentor I

Small Cap Battery II

Power Diagnostic System II

Medium Semiconductor Memory Cell I

Inherent Implants 'Squire' Capacitor Management EM-805
Standard Mindflood Booster
"#;

/* Base powerOutput = 41, Power Grid Management V (+25%), rig (+15%), implant (+4%):
 * skill-first: 41 * 125 / 100 * 115 / 100 * 104 / 100 = 61.295_f64 (> 61.295) -> 61.30 MW,
 * item-first:  41 * 115 / 100 * 104 / 100 * 125 / 100 = 61.294999999999994 -> 61.29 MW. */
const RIFTER_THREE_MODIFIERS: &str = r#"%esf/1
Rifter "Three modifiers"

Small Ancillary Current Router II

Inherent Implants 'Squire' Power Grid Management EG-604
"#;

fn assert_skills_before_items(sources: &[Source]) {
    let mut current_operator: Option<EffectOperator> = None;
    let mut seen_item = false;

    for source in sources {
        if current_operator != Some(source.operator) {
            current_operator = Some(source.operator);
            seen_item = false;
        }

        match source.from {
            SourceRef::Item { .. } | SourceRef::Charge { .. } => seen_item = true,
            SourceRef::Skill { .. } => assert!(
                !seen_item,
                "skill {:?} appeared after an item for operator {:?}",
                source.from, source.operator
            ),
            _ => {}
        }
    }
}

fn assert_item_skills_before_items(item: &ItemResult) {
    for attribute in item.attributes.values() {
        assert_skills_before_items(&attribute.sources);
    }
    if let Some(charge) = &item.charge {
        assert_item_skills_before_items(charge);
    }
}

#[test]
fn skills_precede_items_in_sources() {
    let (_, calculation) = calculate(VEXOR, all(5), |_| {}, &SOURCES);
    assert!(calculation.violations.as_deref().unwrap().is_empty());

    assert_item_skills_before_items(&calculation.ship);
    assert_item_skills_before_items(&calculation.character);
    for item in &calculation.items {
        assert_item_skills_before_items(item);
    }

    /* PostPercent on ship: skill before rig, implant, and booster. */
    let capacitor_capacity = info().attribute_name_to_id("capacitorCapacity").unwrap();
    let cap_sources: Vec<SourceRef> = calculation.ship.attributes[&capacitor_capacity]
        .sources
        .iter()
        .filter(|source| source.operator == EffectOperator::PostPercent)
        .map(|source| source.from)
        .collect();
    assert_eq!(cap_sources.len(), 4);
    assert!(matches!(cap_sources[0], SourceRef::Skill { .. }));
    assert!(
        cap_sources[1..]
            .iter()
            .all(|from| matches!(from, SourceRef::Item { .. }))
    );

    /* ModAdd on character (non-PostPercent): skills before module. */
    let drone_control_distance = info().attribute_name_to_id("droneControlDistance").unwrap();
    let drone_sources: Vec<SourceRef> = calculation.character.attributes[&drone_control_distance]
        .sources
        .iter()
        .filter(|source| source.operator == EffectOperator::ModAdd)
        .map(|source| source.from)
        .collect();
    assert_eq!(drone_sources.len(), 3);
    assert!(matches!(drone_sources[0], SourceRef::Skill { .. }));
    assert!(matches!(drone_sources[1], SourceRef::Skill { .. }));
    assert!(matches!(drone_sources[2], SourceRef::Item { .. }));
}

#[test]
fn three_modifier_power_output_folds_skill_first() {
    let (_, calculation) = calculate(RIFTER_THREE_MODIFIERS, all(5), |_| {}, &SOURCES);
    assert!(calculation.violations.as_deref().unwrap().is_empty());

    let power_output = info().attribute_name_to_id("powerOutput").unwrap();
    let attribute = &calculation.ship.attributes[&power_output];

    assert_eq!(attribute.value, 61.30);

    let sources: Vec<SourceRef> = attribute
        .sources
        .iter()
        .filter(|source| source.operator == EffectOperator::PostPercent)
        .map(|source| source.from)
        .collect();
    assert_eq!(sources.len(), 3);
    assert!(matches!(sources[0], SourceRef::Skill { .. }));
    assert!(matches!(sources[1], SourceRef::Item { .. }));
    assert!(matches!(sources[2], SourceRef::Item { .. }));
}
