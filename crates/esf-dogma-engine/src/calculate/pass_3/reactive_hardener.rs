use esf_data::Info;

use super::super::Objects;
use super::super::item::{EffectOperator, Item, Object, Origin};
use super::{PENALTY_DENOMINATORS, Scratch};

/* The Reactive Armor and Shield Hardeners shift their own resistances over
 * time. Their effects from the SDE carry nothing but the four resonances.
 * Working out where they settle is done here. Both work the same, each on
 * its own layer, so they settle independently of each other. */

/// A kind of reactive hardener: the effect that marks it, and the resonances
/// it shifts.
pub struct Kind {
    effect_id: i32,
    resonances: [&'static str; 4],
}

pub const ARMOR: Kind = Kind {
    effect_id: 4928, // adaptiveArmorHardener
    resonances: [
        "armorEmDamageResonance",
        "armorExplosiveDamageResonance",
        "armorKineticDamageResonance",
        "armorThermalDamageResonance",
    ],
};

pub const SHIELD: Kind = Kind {
    effect_id: 13096, // adaptiveShieldHardener
    resonances: [
        "shieldEmDamageResonance",
        "shieldExplosiveDamageResonance",
        "shieldKineticDamageResonance",
        "shieldThermalDamageResonance",
    ],
};

/* Some combination don't settle, and can run for ever. Put on a cap
 * to prevent this from happening. */
const MAX_CYCLES: usize = 500;

/* A resonance is a sum of a few multiples of the shift amount, so anything
 * closer than this is the same state coming round again. */
const SAME_STATE: f64 = 1e-9;

struct Ids {
    resonance: [i32; 4],
    shift_amount: i32,
}

impl Ids {
    fn new(info: &impl Info, kind: &Kind) -> Option<Ids> {
        let mut resonance = [0; 4];

        for (index, name) in kind.resonances.iter().enumerate() {
            resonance[index] = info.attribute_name_to_id(name)?;
        }

        Some(Ids {
            resonance,
            shift_amount: info.attribute_name_to_id("resistanceShiftAmount")?,
        })
    }
}

/// Precomputed constant modifiers for one ship resonance attribute during the
/// reactive hardener loop, when the hardener contributes a single penalized
/// multiplicative factor and no later operator depends on its result.
struct PrecomputedResonance {
    /// Ship resonance before the penalized stacking group containing the hardener.
    pre_penalized: f64,
    /// Other penalized `< 1.0` factors in that operator, sorted ascending (at most 8).
    neg: [f64; 8],
    neg_len: usize,
    /// Other penalized `>= 1.0` factors in that operator, sorted descending (at most 8).
    pos: [f64; 8],
    pos_len: usize,
}

impl PrecomputedResonance {
    /// Evaluate the ship resonance with `hardener_factor` included, matching
    /// Pass 3's exact `apply_penalized` arithmetic.
    fn eval(&self, hardener_factor: f64) -> f64 {
        let combined = if hardener_factor < 1.0 {
            let neg = eval_penalized_with(&self.neg[..self.neg_len], Some(hardener_factor), true);
            let pos = eval_penalized_with(&self.pos[..self.pos_len], None, false);
            neg * pos
        } else {
            let neg = eval_penalized_with(&self.neg[..self.neg_len], None, true);
            let pos = eval_penalized_with(&self.pos[..self.pos_len], Some(hardener_factor), false);
            neg * pos
        };
        self.pre_penalized * combined
    }
}

fn eval_penalized_with(sorted: &[f64], extra: Option<f64>, ascending: bool) -> f64 {
    let mut combined = 1.0;
    let mut position = 0usize;
    let mut inserted = extra.is_none();

    for &factor in sorted {
        if position >= PENALTY_DENOMINATORS.len() {
            break;
        }
        if let Some(extra_factor) = extra
            && !inserted
            && ((ascending && extra_factor < factor) || (!ascending && extra_factor > factor))
        {
            combined *= 1.0 + (extra_factor - 1.0) / PENALTY_DENOMINATORS[position];
            position += 1;
            inserted = true;
            if position >= PENALTY_DENOMINATORS.len() {
                break;
            }
        }
        combined *= 1.0 + (factor - 1.0) / PENALTY_DENOMINATORS[position];
        position += 1;
    }

    if let Some(extra_factor) = extra
        && !inserted
        && position < PENALTY_DENOMINATORS.len()
    {
        combined *= 1.0 + (extra_factor - 1.0) / PENALTY_DENOMINATORS[position];
    }

    combined
}

/// Try to precompute constant modifiers for one ship resonance so each cycle
/// avoids re-running full Pass 3 over all other ship modifiers. Returns `None`
/// if any non-standard modifier shape is present, falling back to full Pass 3.
fn try_precompute(
    info: &impl Info,
    objects: &Objects,
    scratch: &Scratch,
    hardener_index: usize,
    attribute_id: i32,
) -> Option<PrecomputedResonance> {
    let meta = info.get_dogma_attribute_meta(attribute_id);
    if meta.is_some_and(|m| m.min_attribute_id != 0 || m.max_attribute_id != 0) {
        return None;
    }
    let ship_attr = objects.ship.attributes.get(attribute_id)?;
    let hardener_obj = Object::Item(hardener_index as u32);

    let mut hardener_op: Option<EffectOperator> = None;
    for effect in ship_attr.effects(&objects.effects) {
        if let Origin::Effect {
            source,
            source_category,
            attribute_id: src_attr,
            ..
        } = effect.origin
            && source.to_object() == hardener_obj
        {
            if !source_category.runs_at(objects.items[hardener_index].state)
                || !effect.penalty
                || effect.quantity != 1
                || effect.resistance.is_some()
                || src_attr != attribute_id
                || !matches!(
                    effect.operator,
                    EffectOperator::PreMul | EffectOperator::PostMul
                )
            {
                return None;
            }
            if hardener_op.is_some() {
                return None;
            }
            hardener_op = Some(effect.operator);
        }
    }
    let hardener_op = hardener_op?;

    /* Require no applied modifiers in operators after `hardener_op`, and collect
     * all other modifiers in `hardener_op` cleanly. */
    let mut has_earlier_ops = false;
    let mut has_char_groups = false;
    let mut unpenalized = Vec::new();
    let mut neg = Vec::new();
    let mut pos = Vec::new();

    for effect in ship_attr.effects(&objects.effects) {
        if let Origin::Effect { source, .. } = effect.origin
            && source.to_object() == hardener_obj
        {
            continue;
        }
        if effect.operator > hardener_op {
            return None;
        }
        if effect.operator < hardener_op {
            has_earlier_ops = true;
            continue;
        }

        let source_value = match effect.origin {
            Origin::Buff { index } => objects.buffs[index as usize].value,
            Origin::Effect {
                source,
                source_category,
                attribute_id: src_attr,
                ..
            } => {
                let Some(item) = objects.get(source.to_object()) else {
                    continue;
                };
                if !source_category.runs_at(item.state) {
                    continue;
                }
                let val = item.calculated_value(info, objects, scratch, src_attr);
                match effect.resistance {
                    Some(res_id) => {
                        val * objects
                            .ship
                            .calculated_value(info, objects, scratch, res_id.get())
                    }
                    None => val,
                }
            }
        };

        if effect.quantity == 0 {
            continue;
        }
        if effect.penalty {
            let bucket = if source_value < 1.0 {
                &mut neg
            } else {
                &mut pos
            };
            let kept = effect.quantity.min(PENALTY_DENOMINATORS.len() as u32);
            for _ in 0..kept {
                bucket.push(source_value);
            }
        } else if effect.selector.is_some() {
            has_char_groups = true;
        } else {
            unpenalized.push((source_value, effect.quantity));
        }
    }

    if has_earlier_ops || has_char_groups {
        return None;
    }

    let mut pre_penalized = ship_attr.base_value;
    for (multiplier, quantity) in unpenalized {
        if quantity == 1 {
            pre_penalized *= multiplier;
        } else {
            pre_penalized *= multiplier.powf(f64::from(quantity));
        }
    }

    neg.sort_by(|x, y| x.total_cmp(y));
    pos.sort_by(|x, y| y.total_cmp(x));

    let mut neg_arr = [0.0; 8];
    let neg_len = neg.len().min(8);
    neg_arr[..neg_len].copy_from_slice(&neg[..neg_len]);

    let mut pos_arr = [0.0; 8];
    let pos_len = pos.len().min(8);
    pos_arr[..pos_len].copy_from_slice(&pos[..pos_len]);

    Some(PrecomputedResonance {
        pre_penalized,
        neg: neg_arr,
        neg_len,
        pos: pos_arr,
        pos_len,
    })
}

/// Settle the reactive hardener of this kind on the resistances it ends up
/// holding, and write them to the module.
pub fn simulate(info: &impl Info, objects: &Objects, scratch: &Scratch, kind: &Kind) {
    /* Without damage to shift against it stays where it starts, which is what
     * EVE shows: a plain hardener. */
    let Some(profile) = objects.reactive_hardener else {
        return;
    };

    /* Check for an active module carrying this hardener effect before paying
     * for five attribute name lookups. */
    let has_candidate = objects.items.iter().any(|item| {
        item.state.is_active()
            && info
                .get_dogma_effects(item.type_id)
                .into_iter()
                .flatten()
                .any(|effect| effect.effect_id() == kind.effect_id)
    });
    if !has_candidate {
        return;
    }

    let Some(ids) = Ids::new(info, kind) else {
        return;
    };
    let Some((hardener_index, hardener)) = objects.items.iter().enumerate().find(|(_, item)| {
        item.state.is_active()
            && ids
                .resonance
                .iter()
                .all(|&attribute_id| item.attributes.contains_key(attribute_id))
            && info
                .get_dogma_effects(item.type_id)
                .into_iter()
                .flatten()
                .any(|effect| effect.effect_id() == kind.effect_id)
    }) else {
        return;
    };

    let shift_amount = hardener.calculated_value(info, objects, scratch, ids.shift_amount) / 100.0;
    if shift_amount <= 0.0 {
        return;
    }

    let start = ids
        .resonance
        .map(|attribute_id| hardener.calculated_value(info, objects, scratch, attribute_id));
    let mut resonances = start;

    let precomputed: [Option<PrecomputedResonance>; 4] = ids
        .resonance
        .map(|attribute_id| try_precompute(info, objects, scratch, hardener_index, attribute_id));

    /* Every state the module started a cycle in, oldest first. */
    let mut history: Vec<[f64; 4]> = Vec::new();

    let settled = loop {
        if history.len() >= MAX_CYCLES {
            break None;
        }
        /* Back where it has been: from here on it repeats. */
        if let Some(index) = history.iter().position(|seen| is_same(seen, &resonances)) {
            break Some(average(&history[index..]));
        }
        history.push(resonances);

        let ship = ship_resonances(
            info,
            objects,
            scratch,
            &ids,
            hardener,
            &precomputed,
            &resonances,
        );
        let damage = std::array::from_fn(|index| profile[index] * ship[index]);

        resonances = shifted(resonances, &damage, shift_amount);
    };

    let resonances = settled.unwrap_or_else(|| {
        /* Never settled, so take the run, minus the cycles it spent adapting.
         * That is over once the deepest resistance it started with could have
         * been given away, plus half as long again for the finer shifts. */
        let deepest = start.iter().copied().fold(1.0, f64::min);
        let adapting = (((1.0 - deepest) / shift_amount).ceil() * 1.5).ceil() as usize;

        average(&history[usize::min(adapting, history.len() / 2)..])
    });

    set_resonances(objects, &ids, hardener, &resonances);
}

/* What the ship's resonances of this layer come to while the module holds
 * these. Uses precomputed constant modifiers when possible, falling back to
 * full Pass 3 evaluation otherwise. */
fn ship_resonances(
    info: &impl Info,
    objects: &Objects,
    scratch: &Scratch,
    ids: &Ids,
    hardener: &Item,
    precomputed: &[Option<PrecomputedResonance>; 4],
    resonances: &[f64; 4],
) -> [f64; 4] {
    if precomputed.iter().all(Option::is_some) {
        return std::array::from_fn(|index| {
            precomputed[index].as_ref().unwrap().eval(resonances[index])
        });
    }

    set_resonances(objects, ids, hardener, resonances);

    ids.resonance.map(|attribute_id| {
        objects
            .ship
            .calculated_value(info, objects, scratch, attribute_id)
    })
}

/* Pin the module's resonances, and drop what the ship made of the previous
 * ones. Nothing else has been calculated off them yet, so they are all that
 * has to go. */
fn set_resonances(objects: &Objects, ids: &Ids, hardener: &Item, resonances: &[f64; 4]) {
    for (&attribute_id, &resonance) in ids.resonance.iter().zip(resonances) {
        if let Some(attribute) = hardener.attributes.get(attribute_id) {
            attribute.set_value(resonance);
        }
        if let Some(attribute) = objects.ship.attributes.get(attribute_id) {
            attribute.clear_value();
        }
    }
}

/* One cycle: the types taking the least damage give resistance to the types
 * taking the most, leaving the total untouched. */
fn shifted(resonances: [f64; 4], damage: &[f64; 4], shift_amount: f64) -> [f64; 4] {
    /* Two always give, and a type taking nothing at all gives as well. */
    let donors = usize::max(2, damage.iter().filter(|taken| **taken == 0.0).count());
    let recipients = 4 - donors;
    if recipients == 0 {
        return resonances;
    }

    /* Least damaged first; a tie keeps the order the types are listed in. */
    let mut order = [0, 1, 2, 3];
    order.sort_by(|left, right| damage[*left].total_cmp(&damage[*right]));

    let mut shifted = resonances;
    let mut given = 0.0;

    for index in &order[..donors] {
        /* None of them can give more resistance than it still has. */
        let give = f64::min(1.0 - resonances[*index], shift_amount);
        given += give;
        shifted[*index] = resonances[*index] + give;
    }
    for index in &order[donors..] {
        shifted[*index] = resonances[*index] - given / recipients as f64;
    }

    shifted
}

fn is_same(left: &[f64; 4], right: &[f64; 4]) -> bool {
    left.iter()
        .zip(right)
        .all(|(left, right)| (left - right).abs() < SAME_STATE)
}

fn average(states: &[[f64; 4]]) -> [f64; 4] {
    let mut total = [0.0; 4];

    for state in states {
        for (sum, resonance) in total.iter_mut().zip(state) {
            *sum += resonance;
        }
    }

    total.map(|sum| sum / states.len() as f64)
}
