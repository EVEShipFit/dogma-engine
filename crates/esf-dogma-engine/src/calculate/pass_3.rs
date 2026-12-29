use esf_data::sde_decimal;
use strum::IntoEnumIterator;

use super::attribute_ids::ATTRIBUTE_ROUND_TWO_DECIMALS;
use super::item::{Attribute, EffectOperator, Item, Object, Origin};
use super::output::{Source, SourceRef};
use super::{Info, Objects, Pass};

/* Stacking penalty denominators: exp((i / 2.67)^2) for i in 0..8.
 * Hardcoded rather than computed via exp() or powi() so every native target
 * and WASM divides by the exact same IEEE-754 values without compounded
 * rounding drift. Modifiers beyond the 8th are dropped. */
const PENALTY_DENOMINATORS: [f64; 8] = [
    1.0,
    1.1505891270375252,
    1.7525929592791982,
    3.534128945104115,
    9.434616479798228,
    33.34315118721123,
    156.0017836720985,
    966.2578108622836,
];

mod reactive_hardener;

/* At or above 2^46, ulp(value) >= 2^-6 = 0.015625 > 2 * 0.005, so every f64 is
 * already closer to itself than to any other f64 after 2-decimal rounding. */
const MAX_ROUNDABLE_TWO_DECIMALS: f64 = (1u64 << 46) as f64;

/* Round half away from zero to 2 decimal places on the exact IEEE-754 value.
 * Scaling naively by 100.0 double-rounds values just below a midpoint; using
 * FMA gives the exact error-free product a * 100 == p + e. */
fn round_two_decimals(value: f64) -> f64 {
    let a = value.abs();
    if !value.is_finite() || a >= MAX_ROUNDABLE_TWO_DECIMALS {
        return value;
    }

    let p = a * 100.0;
    let e = a.mul_add(100.0, -p);
    let floor = p.floor();
    let frac = p - floor;
    let rounded = if frac > 0.5 || (frac == 0.5 && e >= 0.0) || e >= 0.5 {
        floor + 1.0
    } else {
        floor
    };

    (rounded / 100.0).copysign(value)
}

pub struct PassThree {}

#[derive(Default)]
struct Values {
    /* Character skill and implant PostPercent modifiers, combined before applying. */
    char_percent: Vec<(f64, u32)>,
    unpenalized: Vec<(f64, u32)>,
    /* Paired with the index into the recorded sources, to fill in the penalty once sorted. */
    positive: Vec<(f64, Option<usize>)>,
    negative: Vec<(f64, Option<usize>)>,
}

fn apply_unpenalized_mul(mut value: f64, modifiers: &[(f64, u32)]) -> f64 {
    for &(multiplier, quantity) in modifiers {
        if quantity == 1 {
            value *= multiplier;
        } else {
            value *= multiplier.powf(f64::from(quantity));
        }
    }
    value
}

fn apply_unpenalized_div(mut value: f64, modifiers: &[(f64, u32)]) -> f64 {
    for &(divisor, quantity) in modifiers {
        if quantity == 1 {
            value /= divisor;
        } else {
            value /= divisor.powf(f64::from(quantity));
        }
    }
    value
}

fn apply_post_percent(mut value: f64, modifiers: &[(f64, u32)]) -> f64 {
    for &(pct, quantity) in modifiers {
        if quantity == 1 {
            value = value * (100.0 + pct) / 100.0;
        } else {
            value *= (1.0 + pct / 100.0).powf(f64::from(quantity));
        }
    }
    value
}

/* Skills and implants are cached together on the character and applied to the
 * ship as a single PostPercent modifier, combined pairwise as
 * ((100 + a) / 100) * ((100 + b) / 100) * 100 - 100. */
fn apply_char_post_percent(value: f64, modifiers: &[(f64, u32)]) -> f64 {
    let mut combined = None;
    for &(pct, quantity) in modifiers {
        if quantity == 0 {
            continue;
        }
        let next = if quantity == 1 {
            pct
        } else {
            ((100.0 + pct) / 100.0).powf(f64::from(quantity)) * 100.0 - 100.0
        };
        combined = Some(match combined {
            None => next,
            Some(prev) => ((100.0 + prev) / 100.0) * ((100.0 + next) / 100.0) * 100.0 - 100.0,
        });
    }
    match combined {
        None => value,
        Some(combined) => value * (100.0 + combined) / 100.0,
    }
}

fn apply_penalized(
    mut current_value: f64,
    values: &mut [(f64, Option<usize>)],
    sources: &mut [Source],
) -> f64 {
    /* The highest absolute value goes first. */
    values.sort_by(|x, y| y.0.abs().partial_cmp(&x.0.abs()).unwrap());

    for (position, (value, source_index)) in values.iter().enumerate() {
        let denominator = PENALTY_DENOMINATORS.get(position).copied();
        if let Some(denominator) = denominator {
            current_value *= 1.0 + value / denominator;
        }

        if let Some(source_index) = source_index {
            sources[*source_index].penalty = Some(denominator.map_or(0.0, |d| 1.0 / d));
        }
    }

    current_value
}

impl Attribute {
    fn calculate_value(
        &self,
        info: &impl Info,
        objects: &Objects,
        owner: &Item,
        attribute_id: i32,
    ) -> f64 {
        if let Some(value) = self.value.get() {
            return value;
        }
        /* A modifier that reads the attribute it changes gets its base value. */
        self.value.set(Some(self.base_value));

        /* An attribute can name two others as its cap and its floor, both read
         * off the same item. Both clamp the base value before modifiers run and
         * clamp the result again afterwards, with the cap applied before the
         * floor each time. */
        let dogma_attribute = info.get_dogma_attribute(attribute_id);
        let (cap, floor) = match dogma_attribute {
            Some(dogma_attribute) => (
                (dogma_attribute.max_attribute_id() != 0).then(|| {
                    owner.calculated_value(info, objects, dogma_attribute.max_attribute_id())
                }),
                (dogma_attribute.min_attribute_id() != 0).then(|| {
                    owner.calculated_value(info, objects, dogma_attribute.min_attribute_id())
                }),
            ),
            None => (None, None),
        };
        let clamp = |mut value: f64| {
            if let Some(max) = cap {
                value = value.min(max);
            }
            if let Some(min) = floor {
                value = value.max(min);
            }
            value
        };

        let mut current_value = clamp(self.base_value);
        let mut sources = Vec::new();

        for operator in EffectOperator::iter() {
            let mut values = Values::default();

            /* Collect all the values for this operator. */
            for effect in &self.effects {
                if effect.operator != operator {
                    continue;
                }

                /* A buff has already won, so it always applies, and it carries
                 * its own strength rather than reading one off an object. */
                let (from, source_value, applied, from_char) = match effect.origin {
                    Origin::Buff { buff_id, value } => {
                        (SourceRef::Buff { id: buff_id }, value, true, false)
                    }
                    Origin::Effect {
                        source,
                        source_category,
                        attribute_id,
                        ..
                    } => {
                        let Some(item) = objects.get(source) else {
                            continue;
                        };

                        let applied = source_category.runs_at(item.state);
                        if !applied && !objects.sources {
                            continue;
                        }

                        let value = item.calculated_value(info, objects, attribute_id);
                        let value = match effect.resistance {
                            Some(resistance_id) => {
                                value * objects.ship.calculated_value(info, objects, resistance_id)
                            }
                            None => value,
                        };
                        let from_char = matches!(source, Object::Skill(_)) || item.is_implant();

                        (
                            SourceRef::new(source, item.type_id),
                            value,
                            applied,
                            from_char,
                        )
                    }
                };

                let to_source = |quantity, penalty| Source {
                    from,
                    effect_id: effect.origin.effect_id(),
                    source_attribute_id: effect.origin.source_attribute_id(),
                    operator,
                    value: source_value,
                    quantity,
                    penalty,
                    applied,
                };

                if !applied {
                    sources.push(to_source(effect.quantity, None));
                    continue;
                }

                let penalized_value = if effect.penalty {
                    match operator {
                        EffectOperator::PreMul | EffectOperator::PostMul => {
                            Some(source_value - 1.0)
                        }
                        EffectOperator::PreDiv | EffectOperator::PostDiv => {
                            Some(1.0 / source_value - 1.0)
                        }
                        EffectOperator::PostPercent => Some(source_value / 100.0),
                        EffectOperator::PreAssign
                        | EffectOperator::ModAdd
                        | EffectOperator::ModSub
                        | EffectOperator::PostAssign => None,
                    }
                } else {
                    None
                };

                let Some(source_value) = penalized_value else {
                    if effect.quantity > 0 {
                        if from_char && operator == EffectOperator::PostPercent {
                            values.char_percent.push((source_value, effect.quantity));
                        } else {
                            values.unpenalized.push((source_value, effect.quantity));
                        }
                    }
                    if objects.sources {
                        sources.push(to_source(effect.quantity, None));
                    }
                    continue;
                };

                /* Check whether stacking penalty counts; negative and positive values have their own penalty. */
                let bucket = if source_value < 0.0 {
                    &mut values.negative
                } else {
                    &mut values.positive
                };
                let kept = effect.quantity.min(PENALTY_DENOMINATORS.len() as u32);
                for _ in 0..kept {
                    let source_index = objects.sources.then(|| {
                        sources.push(to_source(1, None));
                        sources.len() - 1
                    });
                    bucket.push((source_value, source_index));
                }
                let dropped = effect.quantity - kept;
                if dropped > 0 && objects.sources {
                    sources.push(to_source(dropped, Some(0.0)));
                }
            }

            if values.char_percent.is_empty()
                && values.unpenalized.is_empty()
                && values.positive.is_empty()
                && values.negative.is_empty()
            {
                continue;
            }

            /* Apply the operator on the values. */
            match operator {
                EffectOperator::PreAssign | EffectOperator::PostAssign => {
                    let high_is_good = dogma_attribute
                        .is_some_and(|dogma_attribute| dogma_attribute.high_is_good());

                    current_value = if high_is_good {
                        values
                            .unpenalized
                            .iter()
                            .map(|(value, _)| *value)
                            .max_by(|x, y| x.partial_cmp(y).unwrap())
                            .unwrap()
                    } else {
                        values
                            .unpenalized
                            .iter()
                            .map(|(value, _)| *value)
                            .min_by(|x, y| x.partial_cmp(y).unwrap())
                            .unwrap()
                    };

                    assert!(values.positive.is_empty());
                    assert!(values.negative.is_empty());
                }

                EffectOperator::PreMul | EffectOperator::PostMul => {
                    current_value = apply_unpenalized_mul(current_value, &values.unpenalized);
                    current_value =
                        apply_penalized(current_value, &mut values.positive, &mut sources);
                    current_value =
                        apply_penalized(current_value, &mut values.negative, &mut sources);
                }

                EffectOperator::PreDiv | EffectOperator::PostDiv => {
                    current_value = apply_unpenalized_div(current_value, &values.unpenalized);
                    current_value =
                        apply_penalized(current_value, &mut values.positive, &mut sources);
                    current_value =
                        apply_penalized(current_value, &mut values.negative, &mut sources);
                }

                EffectOperator::PostPercent => {
                    current_value = apply_char_post_percent(current_value, &values.char_percent);
                    current_value = apply_post_percent(current_value, &values.unpenalized);
                    current_value =
                        apply_penalized(current_value, &mut values.positive, &mut sources);
                    current_value =
                        apply_penalized(current_value, &mut values.negative, &mut sources);
                }

                EffectOperator::ModAdd => {
                    for (value, quantity) in values.unpenalized {
                        current_value += value * f64::from(quantity);
                    }

                    assert!(values.positive.is_empty());
                    assert!(values.negative.is_empty());
                }

                EffectOperator::ModSub => {
                    for (value, quantity) in values.unpenalized {
                        current_value -= value * f64::from(quantity);
                    }

                    assert!(values.positive.is_empty());
                    assert!(values.negative.is_empty());
                }
            }
        }

        current_value = clamp(current_value);

        if ATTRIBUTE_ROUND_TWO_DECIMALS.contains(&attribute_id) {
            current_value = round_two_decimals(current_value);
        }

        self.value.set(Some(current_value));
        if objects.sources {
            self.sources.replace(sources);
        }
        current_value
    }
}

impl Item {
    /* Force an attribute, calculating it when pass 3 has not reached it yet,
     * and fall back to what the SDE says an attribute starts at. */
    fn calculated_value(&self, info: &impl Info, objects: &Objects, attribute_id: i32) -> f64 {
        match self.attributes.get(&attribute_id) {
            Some(attribute) => attribute.calculate_value(info, objects, self, attribute_id),
            None => info
                .get_dogma_attribute(attribute_id)
                .map_or(0.0, |dogma_attribute| {
                    sde_decimal(dogma_attribute.default_value())
                }),
        }
    }

    fn calculate_values(&self, info: &impl Info, objects: &Objects) {
        for (attribute_id, attribute) in &self.attributes {
            attribute.calculate_value(info, objects, self, *attribute_id);
        }
    }
}

impl Pass for PassThree {
    fn pass(info: &impl Info, objects: &mut Objects) {
        reactive_hardener::simulate(info, objects, &reactive_hardener::ARMOR);
        reactive_hardener::simulate(info, objects, &reactive_hardener::SHIELD);

        objects.ship.calculate_values(info, objects);
        for projected in &objects.projected {
            projected.item.calculate_values(info, objects);
        }
        if let Some(mode) = &objects.mode {
            mode.calculate_values(info, objects);
        }
        objects.char.calculate_values(info, objects);
        for item in &objects.items {
            item.calculate_values(info, objects);
            if let Some(charge) = &item.charge {
                charge.calculate_values(info, objects);
            }
        }
        for skill in &objects.skills {
            skill.calculate_values(info, objects);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stack(count: usize) -> f64 {
        let mut values = vec![(0.1, None); count];
        apply_penalized(1.0, &mut values, &mut [])
    }

    #[test]
    fn penalized_stack_counts_eight() {
        assert!(stack(8) > stack(7));
        assert_eq!(stack(9), stack(8));
        assert_eq!(stack(1_000_000), stack(8));
    }

    #[test]
    fn penalty_denominators_match_formula_and_divide_directly() {
        for (i, &denominator) in PENALTY_DENOMINATORS.iter().enumerate() {
            let expected = (f64::from(i as u32) / 2.67_f64).powi(2).exp();
            assert!((denominator - expected).abs() <= 1e-15 * expected);
        }

        let mut values: Vec<(f64, Option<usize>)> = (0..9).map(|i| (0.1, Some(i))).collect();
        let mut sources: Vec<Source> = (0..9)
            .map(|_| Source {
                from: SourceRef::Ship,
                effect_id: None,
                source_attribute_id: None,
                operator: EffectOperator::PostPercent,
                value: 10.0,
                quantity: 1,
                penalty: None,
                applied: true,
            })
            .collect();

        let result = apply_penalized(1.0, &mut values, &mut sources);
        let expected = PENALTY_DENOMINATORS
            .iter()
            .fold(1.0, |acc, &d| acc * (1.0 + 0.1 / d));
        assert_eq!(result, expected);

        for (i, &denominator) in PENALTY_DENOMINATORS.iter().enumerate() {
            assert_eq!(sources[i].penalty, Some(1.0 / denominator));
        }
        assert_eq!(sources[8].penalty, Some(0.0));
    }

    #[test]
    fn round_two_decimals_edge_cases() {
        /* 11 * 90 / 100 * 105 / 100 is 10.39499999999999957...; naive scaling
         * by 100.0 double-rounds to 1039.5 and wrongly gives 10.40. */
        let below: f64 = 11.0 * 90.0 / 100.0 * 105.0 / 100.0;
        assert_eq!((below * 100.0).round() / 100.0, 10.40);
        assert_eq!(round_two_decimals(below), 10.39);
        assert_eq!(round_two_decimals(-below), -10.39);
        assert_eq!(round_two_decimals(below.next_up()), 10.40);

        /* Negative ties and sign preservation around zero. */
        assert_eq!(round_two_decimals(-17.625), -17.63);
        assert!(round_two_decimals(-0.0).is_sign_negative());
        assert!(round_two_decimals(-0.004).is_sign_negative());

        /* Between 2^52 / 100 and 2^46, p = a * 100 is an integer with |e| <= 0.5. */
        assert_eq!(
            round_two_decimals(45_035_996_273_705.125),
            45_035_996_273_705.13
        );

        /* At or above 2^46 (including >= 1e14) and non-finite values stay unchanged. */
        for value in [
            (1u64 << 46) as f64,
            95_000_000_000_000.0 + 0.03125,
            1e14,
            -1e14,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ] {
            assert_eq!(round_two_decimals(value), value);
        }
        assert!(round_two_decimals(f64::NAN).is_nan());
    }

    #[test]
    fn char_post_percent_combines_skills_and_implants() {
        /* Combined character PostPercent matches in-game rounding regardless of
         * skill vs implant order. */
        assert_eq!(
            round_two_decimals(apply_char_post_percent(62.0, &[(25.0, 1), (5.0, 1)])),
            81.38
        );
        assert_eq!(
            round_two_decimals(apply_char_post_percent(62.0, &[(5.0, 1), (25.0, 1)])),
            81.38
        );
        assert_eq!(
            round_two_decimals(apply_char_post_percent(575.0, &[(25.0, 1), (2.0, 1)])),
            733.12
        );
        assert_eq!(
            round_two_decimals(apply_char_post_percent(375.0, &[(25.0, 1), (2.0, 1)])),
            478.12
        );
        /* A single modifier skips the 1.0 round-trip so exact percentages stay exact. */
        assert_eq!(
            apply_char_post_percent(100.0, &[(15.0, 1)]),
            100.0 * 115.0 / 100.0
        );
    }

    #[test]
    fn unpenalized_div_avoids_large_divisor_cancellation() {
        /* Large divisors (such as ship mass) lose precision if converted to
         * (1.0 / divisor - 1.0) and added back to 1.0. */
        let divisor = 144_680_000.0;
        let round_tripped = divisor * (1.0 + (1.0 / divisor - 1.0));
        assert_ne!(round_tripped, 1.0);
        assert_eq!(apply_unpenalized_div(divisor, &[(divisor, 1)]), 1.0);

        /* Multi-item stacks divide by divisor^quantity across the full u32 range. */
        assert_eq!(apply_unpenalized_div(100.0, &[(2.0, 3)]), 12.5);
        assert_eq!(apply_unpenalized_div(100.0, &[(2.0, u32::MAX)]), 0.0);
    }
}
