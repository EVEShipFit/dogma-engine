use std::cell::RefCell;

use super::attribute_ids::ATTRIBUTE_ROUND_TWO_DECIMALS;
use super::item::{Attribute, EffectOperator, Item, Modifier, NO_EFFECT, NO_SOURCES, Origin};
use super::output::{Source, SourceRef};
use super::{Info, Objects, Pass};

const OPERATORS: [EffectOperator; 9] = [
    EffectOperator::PreAssign,
    EffectOperator::PreMul,
    EffectOperator::PreDiv,
    EffectOperator::ModAdd,
    EffectOperator::ModSub,
    EffectOperator::PostMul,
    EffectOperator::PostDiv,
    EffectOperator::PostPercent,
    EffectOperator::PostAssign,
];

/// Pool of reusable `Values` scratch buffers across recursive
/// `Attribute::calculate_value` frames in Pass 3.
#[derive(Default)]
pub(super) struct Scratch {
    values: RefCell<Vec<Values>>,
}

impl Scratch {
    #[inline]
    fn take(&self) -> Values {
        self.values.borrow_mut().pop().unwrap_or_default()
    }

    #[inline]
    fn put(&self, values: Values) {
        self.values.borrow_mut().push(values);
    }
}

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

mod charge_reload;
mod reactive_hardener;

pub(super) const EFFECT_ADAPTIVE_ARMOR_HARDENER: i32 = reactive_hardener::ARMOR.effect_id;
pub(super) const EFFECT_ADAPTIVE_SHIELD_HARDENER: i32 = reactive_hardener::SHIELD.effect_id;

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

/* Inline up to 4 contributing type ids so character-modified attributes avoid
 * heap-allocating a Vec in the common multi-skill/implant case. */
#[derive(Debug)]
enum CharSources {
    Inline { ids: [i32; 4], len: u8 },
    Many(Vec<i32>),
}

impl CharSources {
    fn one(type_id: i32) -> Self {
        CharSources::Inline {
            ids: [type_id, 0, 0, 0],
            len: 1,
        }
    }

    fn as_slice(&self) -> &[i32] {
        match self {
            CharSources::Inline { ids, len } => &ids[..usize::from(*len)],
            CharSources::Many(ids) => ids,
        }
    }

    fn push(&mut self, type_id: i32) {
        match self {
            CharSources::Inline { ids, len } => {
                let count = usize::from(*len);
                if count < ids.len() {
                    ids[count] = type_id;
                    *len += 1;
                } else {
                    let mut vec = Vec::with_capacity(8);
                    vec.extend_from_slice(ids);
                    vec.push(type_id);
                    *self = CharSources::Many(vec);
                }
            }
            CharSources::Many(ids) => ids.push(type_id),
        }
    }
}

impl PartialEq for CharSources {
    fn eq(&self, other: &Self) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl Eq for CharSources {}

/* Character skill and implant modifiers targeting the same selector are folded
 * together per operator; distinct selectors whose folded result carries the
 * exact same contributing sources and combined value collapse into one. */
struct CharGroup {
    id: u32,
    selector: Modifier,
    type_ids: CharSources,
    value: f64,
}

#[derive(Default)]
struct Values {
    char_groups: Vec<CharGroup>,
    /* Sources belonging to `char_groups`, tagged by `CharGroup::id`, kept in a
     * single flat buffer to avoid a Vec allocation per CharGroup when
     * `Options::sources` is enabled. */
    char_sources: Vec<(u32, Option<Source>)>,
    unpenalized: Vec<(f64, u32)>,
    /* Penalized factors (`< 1.0` in `negative`, `>= 1.0` in `positive`),
     * paired with the index into the recorded sources to fill in the penalty once sorted. */
    positive: Vec<(f64, Option<usize>)>,
    negative: Vec<(f64, Option<usize>)>,
}

fn canonical_bits(value: f64) -> u64 {
    if value == 0.0 {
        0.0_f64.to_bits()
    } else {
        value.to_bits()
    }
}

fn scale_char_value(operator: EffectOperator, value: f64, quantity: u32) -> f64 {
    if quantity == 1 {
        return value;
    }
    match operator {
        EffectOperator::PreAssign | EffectOperator::PostAssign => value,
        EffectOperator::PreMul
        | EffectOperator::PostMul
        | EffectOperator::PreDiv
        | EffectOperator::PostDiv => value.powf(f64::from(quantity)),
        EffectOperator::ModAdd | EffectOperator::ModSub => value * f64::from(quantity),
        EffectOperator::PostPercent => {
            ((100.0 + value) / 100.0).powf(f64::from(quantity)) * 100.0 - 100.0
        }
    }
}

fn combine_char_value(operator: EffectOperator, high_is_good: bool, prev: f64, next: f64) -> f64 {
    match operator {
        EffectOperator::PreAssign | EffectOperator::PostAssign => {
            if high_is_good {
                prev.max(next)
            } else {
                prev.min(next)
            }
        }
        EffectOperator::PreMul
        | EffectOperator::PostMul
        | EffectOperator::PreDiv
        | EffectOperator::PostDiv => prev * next,
        EffectOperator::ModAdd | EffectOperator::ModSub => prev + next,
        EffectOperator::PostPercent => {
            ((100.0 + prev) / 100.0) * ((100.0 + next) / 100.0) * 100.0 - 100.0
        }
    }
}

impl Values {
    fn clear(&mut self) {
        self.char_groups.clear();
        self.char_sources.clear();
        self.unpenalized.clear();
        self.positive.clear();
        self.negative.clear();
    }

    #[allow(clippy::too_many_arguments)]
    fn push_char_group(
        &mut self,
        selector: Modifier,
        operator: EffectOperator,
        high_is_good: bool,
        type_id: i32,
        value: f64,
        quantity: u32,
        source: Option<Source>,
    ) {
        let next = scale_char_value(operator, value, quantity);
        if let Some(group) = self
            .char_groups
            .iter_mut()
            .find(|group| group.selector == selector)
        {
            group.type_ids.push(type_id);
            group.value = combine_char_value(operator, high_is_good, group.value, next);
            if let Some(source) = source {
                self.char_sources.push((group.id, Some(source)));
            }
        } else {
            let id = self.char_groups.len() as u32;
            if let Some(source) = source {
                self.char_sources.push((id, Some(source)));
            }
            self.char_groups.push(CharGroup {
                id,
                selector,
                type_ids: CharSources::one(type_id),
                value: next,
            });
        }
    }

    fn dedup_char_groups(&mut self) {
        if self.char_groups.len() <= 1 {
            return;
        }
        let mut kept = 0;
        for index in 0..self.char_groups.len() {
            let value_bits = canonical_bits(self.char_groups[index].value);
            let duplicate = self.char_groups[..kept].iter().any(|existing| {
                existing.type_ids == self.char_groups[index].type_ids
                    && canonical_bits(existing.value) == value_bits
            });
            if !duplicate {
                if kept != index {
                    self.char_groups.swap(kept, index);
                }
                kept += 1;
            }
        }
        self.char_groups.truncate(kept);
    }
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

fn accumulate_penalized(
    mut combined: f64,
    factors: &mut [(f64, Option<usize>)],
    ascending: bool,
    sources: &mut [Source],
) -> f64 {
    /* Strongest modifier goes first: smallest factor for penalties (`< 1.0`),
     * largest factor for bonuses (`>= 1.0`). */
    if ascending {
        factors.sort_by(|x, y| x.0.total_cmp(&y.0));
    } else {
        factors.sort_by(|x, y| y.0.total_cmp(&x.0));
    }

    for (position, &(factor, source_index)) in factors.iter().enumerate() {
        let denominator = PENALTY_DENOMINATORS.get(position).copied();
        if let Some(denominator) = denominator {
            combined *= 1.0 + (factor - 1.0) / denominator;
        }

        if let Some(source_index) = source_index {
            sources[source_index].penalty = Some(denominator.map_or(0.0, |d| 1.0 / d));
        }
    }

    combined
}

fn apply_penalized(
    current_value: f64,
    negative: &mut [(f64, Option<usize>)],
    positive: &mut [(f64, Option<usize>)],
    sources: &mut [Source],
) -> f64 {
    if negative.is_empty() && positive.is_empty() {
        return current_value;
    }

    let combined = accumulate_penalized(1.0, negative, true, sources);
    let combined = accumulate_penalized(combined, positive, false, sources);
    current_value * combined
}

impl Attribute {
    fn calculate_value(
        &self,
        info: &impl Info,
        objects: &Objects,
        scratch: &Scratch,
        owner: &Item,
        attribute_id: i32,
    ) -> f64 {
        if let Some(value) = self.value() {
            return value;
        }
        /* A modifier that reads the attribute it changes gets its base value. */
        self.set_value(self.base_value);

        /* An attribute can name two others as its cap and its floor, both read
         * off the same item. Both clamp the base value before modifiers run and
         * clamp the result again afterwards, with the cap applied before the
         * floor each time. */
        let dogma_attribute = info.get_dogma_attribute_meta(attribute_id);
        let (cap, floor) = match dogma_attribute {
            Some(dogma_attribute) => (
                (dogma_attribute.max_attribute_id != 0).then(|| {
                    owner.calculated_value(info, objects, scratch, dogma_attribute.max_attribute_id)
                }),
                (dogma_attribute.min_attribute_id != 0).then(|| {
                    owner.calculated_value(info, objects, scratch, dogma_attribute.min_attribute_id)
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
        let head = self.effects_head();
        if head == NO_EFFECT {
            if ATTRIBUTE_ROUND_TWO_DECIMALS.contains(&attribute_id) {
                current_value = round_two_decimals(current_value);
            }
            self.set_value(current_value);
            return current_value;
        }

        /* Fast path for the common single-effect case when sources are not requested:
         * avoids borrowing/clearing scratch buffers or scanning operators. */
        let first_effect = &objects.effects[head as usize];
        if first_effect.next == NO_EFFECT && !objects.sources && first_effect.quantity <= 1 {
            if first_effect.quantity == 1 {
                let source_value = match first_effect.origin {
                    Origin::Buff { index } => Some(objects.buffs[index as usize].value),
                    Origin::Effect {
                        source,
                        source_category,
                        attribute_id,
                        ..
                    } => objects.get(source.to_object()).and_then(|item| {
                        if !source_category.runs_at(item.state) {
                            return None;
                        }
                        let value = item.calculated_value(info, objects, scratch, attribute_id);
                        Some(match first_effect.resistance {
                            Some(resistance_id) => {
                                value
                                    * objects.ship.calculated_value(
                                        info,
                                        objects,
                                        scratch,
                                        resistance_id.get(),
                                    )
                            }
                            None => value,
                        })
                    }),
                };

                if let Some(source_value) = source_value {
                    if first_effect.penalty {
                        match first_effect.operator {
                            EffectOperator::PreMul | EffectOperator::PostMul => {
                                current_value *= 1.0 + (source_value - 1.0);
                            }
                            EffectOperator::PreDiv | EffectOperator::PostDiv => {
                                current_value *= 1.0 + (1.0 / source_value - 1.0);
                            }
                            EffectOperator::PostPercent => {
                                let factor = (100.0 + source_value) / 100.0;
                                current_value *= 1.0 + (factor - 1.0);
                            }
                            EffectOperator::PreAssign | EffectOperator::PostAssign => {
                                current_value = source_value;
                            }
                            EffectOperator::ModAdd => current_value += source_value,
                            EffectOperator::ModSub => current_value -= source_value,
                        }
                    } else {
                        match first_effect.operator {
                            EffectOperator::PreAssign | EffectOperator::PostAssign => {
                                current_value = source_value;
                            }
                            EffectOperator::PreMul | EffectOperator::PostMul => {
                                current_value *= source_value;
                            }
                            EffectOperator::PreDiv | EffectOperator::PostDiv => {
                                current_value /= source_value;
                            }
                            EffectOperator::PostPercent => {
                                current_value = current_value * (100.0 + source_value) / 100.0;
                            }
                            EffectOperator::ModAdd => current_value += source_value,
                            EffectOperator::ModSub => current_value -= source_value,
                        }
                    }
                }
            }

            current_value = clamp(current_value);
            if ATTRIBUTE_ROUND_TWO_DECIMALS.contains(&attribute_id) {
                current_value = round_two_decimals(current_value);
            }
            self.set_value(current_value);
            return current_value;
        }

        let high_is_good =
            dogma_attribute.is_some_and(|dogma_attribute| dogma_attribute.high_is_good);
        current_value = self.calculate_multi(info, objects, scratch, current_value, high_is_good);

        current_value = clamp(current_value);

        if ATTRIBUTE_ROUND_TWO_DECIMALS.contains(&attribute_id) {
            current_value = round_two_decimals(current_value);
        }

        self.set_value(current_value);
        current_value
    }

    #[inline(never)]
    fn calculate_multi(
        &self,
        info: &impl Info,
        objects: &Objects,
        scratch: &Scratch,
        mut current_value: f64,
        high_is_good: bool,
    ) -> f64 {
        let mut present_ops: u16 = 0;
        let mut effect_count: usize = 0;
        for effect in self.effects(&objects.effects) {
            present_ops |= 1u16 << (effect.operator as u8);
            effect_count += 1;
        }

        let mut sources = if objects.sources {
            Vec::with_capacity(effect_count)
        } else {
            Vec::new()
        };
        let mut values = scratch.take();

        let mut remaining_ops = present_ops;
        while remaining_ops != 0 {
            let op_index = remaining_ops.trailing_zeros() as usize;
            remaining_ops &= remaining_ops - 1;
            let operator = OPERATORS[op_index];

            values.clear();
            let op_source_start = sources.len();

            /* Collect all the values for this operator. */
            for effect in self.effects(&objects.effects) {
                if effect.operator != operator {
                    continue;
                }

                /* A buff has already won, so it always applies, and it carries
                 * its own strength rather than reading one off an object. */
                let (from, source_type_id, source_value, applied) = match effect.origin {
                    Origin::Buff { index } => {
                        let buff = objects.buffs[index as usize];
                        (SourceRef::Buff { id: buff.id }, 0, buff.value, true)
                    }
                    Origin::Effect {
                        source,
                        source_category,
                        attribute_id,
                        ..
                    } => {
                        let source = source.to_object();
                        let Some(item) = objects.get(source) else {
                            continue;
                        };

                        let applied = source_category.runs_at(item.state);
                        if !applied && !objects.sources {
                            continue;
                        }

                        let value = item.calculated_value(info, objects, scratch, attribute_id);
                        let value = match effect.resistance {
                            Some(resistance_id) => {
                                value
                                    * objects.ship.calculated_value(
                                        info,
                                        objects,
                                        scratch,
                                        resistance_id.get(),
                                    )
                            }
                            None => value,
                        };

                        (
                            SourceRef::new(source, item.type_id),
                            item.type_id,
                            value,
                            applied,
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

                let penalized_factor = if effect.penalty {
                    match operator {
                        EffectOperator::PreMul | EffectOperator::PostMul => Some(source_value),
                        EffectOperator::PreDiv | EffectOperator::PostDiv => {
                            Some(1.0 / source_value)
                        }
                        EffectOperator::PostPercent => Some((100.0 + source_value) / 100.0),
                        EffectOperator::PreAssign
                        | EffectOperator::ModAdd
                        | EffectOperator::ModSub
                        | EffectOperator::PostAssign => None,
                    }
                } else {
                    None
                };

                let Some(factor) = penalized_factor else {
                    if let Some(selector) = effect.selector {
                        if effect.quantity > 0 {
                            let source = objects.sources.then(|| to_source(effect.quantity, None));
                            values.push_char_group(
                                selector,
                                operator,
                                high_is_good,
                                source_type_id,
                                source_value,
                                effect.quantity,
                                source,
                            );
                        } else if objects.sources {
                            sources.push(to_source(0, None));
                        }
                        continue;
                    }
                    if effect.quantity > 0 {
                        values.unpenalized.push((source_value, effect.quantity));
                    }
                    if objects.sources {
                        sources.push(to_source(effect.quantity, None));
                    }
                    continue;
                };

                /* Check whether stacking penalty counts; penalties (`< 1.0`) and bonuses (`>= 1.0`) have their own penalty. */
                let bucket = if factor < 1.0 {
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
                    bucket.push((factor, source_index));
                }
                let dropped = effect.quantity - kept;
                if dropped > 0 && objects.sources {
                    sources.push(to_source(dropped, Some(0.0)));
                }
            }

            values.dedup_char_groups();

            if objects.sources && !values.char_sources.is_empty() {
                let prev_len = sources.len();
                for group in &values.char_groups {
                    for (id, source) in &mut values.char_sources {
                        if *id == group.id
                            && let Some(source) = source.take()
                        {
                            sources.push(source);
                        }
                    }
                }
                let char_source_count = sources.len() - prev_len;
                if char_source_count > 0 {
                    sources[op_source_start..].rotate_right(char_source_count);
                    for (_, source_index) in
                        values.positive.iter_mut().chain(values.negative.iter_mut())
                    {
                        if let Some(index) = source_index {
                            *index += char_source_count;
                        }
                    }
                }
            }

            if values.char_groups.is_empty()
                && values.unpenalized.is_empty()
                && values.positive.is_empty()
                && values.negative.is_empty()
            {
                continue;
            }

            /* Apply the operator on the values. */
            match operator {
                EffectOperator::PreAssign | EffectOperator::PostAssign => {
                    let all = values
                        .char_groups
                        .iter()
                        .map(|group| group.value)
                        .chain(values.unpenalized.iter().map(|(value, _)| *value));

                    current_value = if high_is_good {
                        all.max_by(|x, y| x.partial_cmp(y).unwrap()).unwrap()
                    } else {
                        all.min_by(|x, y| x.partial_cmp(y).unwrap()).unwrap()
                    };

                    assert!(values.positive.is_empty());
                    assert!(values.negative.is_empty());
                }

                EffectOperator::PreMul | EffectOperator::PostMul => {
                    for group in &values.char_groups {
                        current_value *= group.value;
                    }
                    current_value = apply_unpenalized_mul(current_value, &values.unpenalized);
                    current_value = apply_penalized(
                        current_value,
                        &mut values.negative,
                        &mut values.positive,
                        &mut sources,
                    );
                }

                EffectOperator::PreDiv | EffectOperator::PostDiv => {
                    for group in &values.char_groups {
                        current_value /= group.value;
                    }
                    current_value = apply_unpenalized_div(current_value, &values.unpenalized);
                    current_value = apply_penalized(
                        current_value,
                        &mut values.negative,
                        &mut values.positive,
                        &mut sources,
                    );
                }

                EffectOperator::PostPercent => {
                    for group in &values.char_groups {
                        current_value = current_value * (100.0 + group.value) / 100.0;
                    }
                    current_value = apply_post_percent(current_value, &values.unpenalized);
                    current_value = apply_penalized(
                        current_value,
                        &mut values.negative,
                        &mut values.positive,
                        &mut sources,
                    );
                }

                EffectOperator::ModAdd => {
                    for group in &values.char_groups {
                        current_value += group.value;
                    }
                    for &(value, quantity) in &values.unpenalized {
                        current_value += value * f64::from(quantity);
                    }

                    assert!(values.positive.is_empty());
                    assert!(values.negative.is_empty());
                }

                EffectOperator::ModSub => {
                    for group in &values.char_groups {
                        current_value -= group.value;
                    }
                    for &(value, quantity) in &values.unpenalized {
                        current_value -= value * f64::from(quantity);
                    }

                    assert!(values.positive.is_empty());
                    assert!(values.negative.is_empty());
                }
            }
        }

        scratch.put(values);

        if objects.sources {
            if sources.is_empty() {
                self.set_sources_index(NO_SOURCES);
            } else {
                let index = objects.store_sources(self.sources_index(), sources);
                self.set_sources_index(index);
            }
        }
        current_value
    }
}

impl Item {
    /* Force an attribute, calculating it when pass 3 has not reached it yet,
     * and fall back to what the SDE says an attribute starts at. */
    fn calculated_value(
        &self,
        info: &impl Info,
        objects: &Objects,
        scratch: &Scratch,
        attribute_id: i32,
    ) -> f64 {
        match self.attributes.get(attribute_id) {
            Some(attribute) => {
                attribute.calculate_value(info, objects, scratch, self, attribute_id)
            }
            None => info
                .get_dogma_attribute_meta(attribute_id)
                .map_or(0.0, |dogma_attribute| dogma_attribute.default_value),
        }
    }

    fn calculate_values(&self, info: &impl Info, objects: &Objects, scratch: &Scratch) {
        for (attribute_id, attribute) in self.attributes.iter() {
            attribute.calculate_value(info, objects, scratch, self, attribute_id);
        }
    }
}

impl Pass for PassThree {
    fn pass(info: &impl Info, objects: &mut Objects) {
        let scratch = Scratch::default();

        reactive_hardener::simulate(info, objects, &scratch, &reactive_hardener::ARMOR);
        reactive_hardener::simulate(info, objects, &scratch, &reactive_hardener::SHIELD);
        charge_reload::calculate(info, objects, &scratch);

        /* Skills and projected items are not part of the calculation output;
         * any attribute an effect reads off them is calculated on demand by
         * `Item::calculated_value`. */
        objects.ship.calculate_values(info, objects, &scratch);
        if let Some(mode) = &objects.mode {
            mode.calculate_values(info, objects, &scratch);
        }
        objects.char.calculate_values(info, objects, &scratch);
        for item in &objects.items {
            item.calculate_values(info, objects, &scratch);
            if let Some(charge) = &item.charge {
                charge.calculate_values(info, objects, &scratch);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stack(count: usize) -> f64 {
        let mut positive = vec![(1.1, None); count];
        apply_penalized(1.0, &mut [], &mut positive, &mut [])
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

        let factor = (100.0 + 10.0) / 100.0;
        let mut positive: Vec<(f64, Option<usize>)> = (0..9).map(|i| (factor, Some(i))).collect();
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

        let result = apply_penalized(1.0, &mut [], &mut positive, &mut sources);
        let expected = PENALTY_DENOMINATORS
            .iter()
            .fold(1.0, |acc, &d| acc * (1.0 + (factor - 1.0) / d));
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

    #[test]
    fn char_sources_inline_and_spill() {
        let mut a = CharSources::one(10);
        assert_eq!(a.as_slice(), &[10]);
        for id in [20, 30, 40] {
            a.push(id);
        }
        assert!(matches!(a, CharSources::Inline { len: 4, .. }));
        assert_eq!(a.as_slice(), &[10, 20, 30, 40]);

        let b = CharSources::Many(vec![10, 20, 30, 40]);
        assert_eq!(a, b);

        a.push(50);
        assert!(matches!(a, CharSources::Many(_)));
        assert_eq!(a.as_slice(), &[10, 20, 30, 40, 50]);
        assert_ne!(a, b);
    }
}
