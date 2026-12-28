use strum::IntoEnumIterator;

use super::attribute_ids::ATTRIBUTE_ROUND_TWO_DECIMALS;
use super::item::{Attribute, EffectOperator, Item, Origin};
use super::output::{Source, SourceRef};
use super::{Info, Objects, Pass};

/* Penalty factor: 1 / math.exp((1 / 2.67) ** 2) */
const PENALTY_FACTOR: f64 = 0.8691199808003974;
/* How many bonuses, and separately maluses, count; the rest is dropped. */
const PENALTY_MAX_STACK: usize = 8;

const OPERATOR_HAS_PENALTY: [EffectOperator; 5] = [
    EffectOperator::PreMul,
    EffectOperator::PostMul,
    EffectOperator::PostPercent,
    EffectOperator::PreDiv,
    EffectOperator::PostDiv,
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
    unpenalized: Vec<(f64, u32)>,
    /* Paired with the index into the recorded sources, to fill in the penalty once sorted. */
    positive: Vec<(f64, Option<usize>)>,
    negative: Vec<(f64, Option<usize>)>,
}

fn apply_penalized(
    mut current_value: f64,
    values: &mut [(f64, Option<usize>)],
    sources: &mut [Source],
) -> f64 {
    /* The highest absolute value goes first. */
    values.sort_by(|x, y| y.0.abs().partial_cmp(&x.0.abs()).unwrap());

    for (position, (value, source_index)) in values.iter().enumerate() {
        let penalty = if position < PENALTY_MAX_STACK {
            PENALTY_FACTOR.powi((position * position) as i32)
        } else {
            0.0
        };
        current_value *= 1.0 + value * penalty;

        if let Some(source_index) = source_index {
            sources[*source_index].penalty = Some(penalty);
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

        let mut current_value = self.base_value;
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
                let (from, source_value, applied) = match effect.origin {
                    Origin::Buff { buff_id, value } => {
                        (SourceRef::Buff { id: buff_id }, value, true)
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

                        (SourceRef::new(source, item.type_id), value, applied)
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

                /* Simplify the values so we can do the math easier later on. */
                let source_value = match operator {
                    EffectOperator::PreAssign => source_value,
                    EffectOperator::PreMul => source_value - 1.0,
                    EffectOperator::PreDiv => 1.0 / source_value - 1.0,
                    EffectOperator::ModAdd => source_value,
                    EffectOperator::ModSub => -source_value,
                    EffectOperator::PostMul => source_value - 1.0,
                    EffectOperator::PostDiv => 1.0 / source_value - 1.0,
                    EffectOperator::PostPercent => source_value / 100.0,
                    EffectOperator::PostAssign => source_value,
                };

                if !effect.penalty || !OPERATOR_HAS_PENALTY.contains(&effect.operator) {
                    if effect.quantity > 0 {
                        values.unpenalized.push((source_value, effect.quantity));
                    }
                    if objects.sources {
                        sources.push(to_source(effect.quantity, None));
                    }
                    continue;
                }

                /* Check whether stacking penalty counts; negative and positive values have their own penalty. */
                let bucket = if source_value < 0.0 {
                    &mut values.negative
                } else {
                    &mut values.positive
                };
                let kept = effect.quantity.min(PENALTY_MAX_STACK as u32);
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

            if values.unpenalized.is_empty()
                && values.positive.is_empty()
                && values.negative.is_empty()
            {
                continue;
            }

            /* Apply the operator on the values. */
            match operator {
                EffectOperator::PreAssign | EffectOperator::PostAssign => {
                    let high_is_good = info
                        .get_dogma_attribute(attribute_id)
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

                EffectOperator::PreMul
                | EffectOperator::PreDiv
                | EffectOperator::PostMul
                | EffectOperator::PostDiv
                | EffectOperator::PostPercent => {
                    for (value, quantity) in values.unpenalized {
                        current_value *= (1.0 + value).powf(f64::from(quantity));
                    }

                    current_value =
                        apply_penalized(current_value, &mut values.positive, &mut sources);
                    current_value =
                        apply_penalized(current_value, &mut values.negative, &mut sources);
                }

                EffectOperator::ModAdd | EffectOperator::ModSub => {
                    for (value, quantity) in values.unpenalized {
                        current_value += value * f64::from(quantity);
                    }

                    assert!(values.positive.is_empty());
                    assert!(values.negative.is_empty());
                }
            }
        }

        /* An attribute can name two others as its floor and its cap, both read
         * off the same item. */
        if let Some(dogma_attribute) = info.get_dogma_attribute(attribute_id) {
            if dogma_attribute.min_attribute_id() != 0 {
                let min = owner.calculated_value(info, objects, dogma_attribute.min_attribute_id());
                current_value = current_value.max(min);
            }
            if dogma_attribute.max_attribute_id() != 0 {
                let max = owner.calculated_value(info, objects, dogma_attribute.max_attribute_id());
                current_value = current_value.min(max);
            }
        }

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
                    dogma_attribute.default_value() as f64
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
    fn rounds_half_away_from_zero() {
        /* Exact binary midpoints: round half away from zero, not half to even. */
        assert_eq!(round_two_decimals(0.125), 0.13);
        assert_eq!(round_two_decimals(0.375), 0.38);
        assert_eq!(round_two_decimals(0.625), 0.63);
        assert_eq!(round_two_decimals(0.875), 0.88);
        assert_eq!(round_two_decimals(17.625), 17.63);
        assert_eq!(round_two_decimals(193.125), 193.13);
        assert_eq!(round_two_decimals(983.125), 983.13);
        assert_eq!(round_two_decimals(-0.125), -0.13);
        assert_eq!(round_two_decimals(-0.375), -0.38);
        assert_eq!(round_two_decimals(-17.625), -17.63);
        assert_eq!(round_two_decimals(-983.125), -983.13);
    }

    #[test]
    fn avoids_double_rounding_around_midpoints() {
        /* 11 * 90 / 100 * 105 / 100 has exact binary value 10.39499999999999957...
         * Naive (val * 100.0).round() / 100.0 multiplies to 1039.5 and wrongly
         * rounds up to 10.40 instead of 10.39. */
        let below: f64 = 11.0 * 90.0 / 100.0 * 105.0 / 100.0;
        assert_eq!((below * 100.0).round() / 100.0, 10.40);
        assert_eq!(round_two_decimals(below), 10.39);
        assert_eq!(round_two_decimals(-below), -10.39);

        /* Floats strictly below .xx5 whose * 100.0 rounds up to .5. */
        assert_eq!(round_two_decimals(10.395), 10.39);
        assert_eq!(round_two_decimals(-10.395), -10.39);
        assert_eq!(round_two_decimals(178.605), 178.60);
        assert_eq!(round_two_decimals(2.675), 2.67);

        /* Floats strictly above .xx5 round away from zero. */
        let above = below.next_up();
        assert_eq!(round_two_decimals(above), 10.40);
        assert_eq!(round_two_decimals(-above), -10.40);
        assert_eq!(round_two_decimals(169.155), 169.16);
        assert_eq!(round_two_decimals(-169.155), -169.16);
        assert_eq!(round_two_decimals(78.275), 78.28);
        assert_eq!(round_two_decimals(0.005), 0.01);
        assert_eq!(round_two_decimals(-0.005), -0.01);
        assert_eq!(round_two_decimals(0.005_f64.next_down()), 0.0);
    }

    #[test]
    fn preserves_sign_and_already_rounded_values() {
        for value in [0.0, 0.01, 10.39, 10.40, 123_456.78] {
            assert_eq!(round_two_decimals(value), value);
            assert_eq!(round_two_decimals(-value), -value);
        }

        assert!(round_two_decimals(0.0).is_sign_positive());
        assert!(round_two_decimals(-0.0).is_sign_negative());
        assert_eq!(round_two_decimals(-0.004), 0.0);
        assert!(round_two_decimals(-0.004).is_sign_negative());
        assert_eq!(round_two_decimals(0.004), 0.0);
        assert!(round_two_decimals(0.004).is_sign_positive());
    }

    #[test]
    fn handles_large_and_non_finite_values() {
        /* Between 2^52 / 100 and 2^46, p = a * 100 is an integer with |e| <= 0.5. */
        assert_eq!(
            round_two_decimals(45_035_996_273_705.125),
            45_035_996_273_705.13
        );
        assert_eq!(
            round_two_decimals(-45_035_996_273_705.125),
            -45_035_996_273_705.13
        );
        assert_eq!(
            round_two_decimals(45_035_996_273_705.375),
            45_035_996_273_705.38
        );

        /* At and above 2^46 (including >= 1e14), values are unchanged. */
        for value in [
            (1u64 << 46) as f64,
            95_000_000_000_000.0 + 0.03125,
            1e14,
            -1e14,
            1e15,
            1e20,
            f64::MAX,
            f64::MIN,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ] {
            assert_eq!(round_two_decimals(value), value);
        }

        assert!(round_two_decimals(f64::NAN).is_nan());
    }
}
