use std::collections::{BTreeMap, BTreeSet};

use esf_data::{Info, eve, sde_decimal};

use super::attribute_ids::{ATTRIBUTE_REMOTE_RESISTANCE_ID, ATTRIBUTE_WARFARE_BUFFS};
use super::item::{EffectCategory, Item, ItemState};
use super::pass_2::get_effect_category;
use super::{CATEGORY_SHIP, Objects};
use crate::fit::Slot;
use crate::projection::{ProjectedBuff, ProjectedEffect, Projection};

/// What a beacon in space hands to every fit in there with it.
///
/// A beacon has no fit of its own, so nothing about it is calculated; it is
/// the type as the SDE has it. Put the result in
/// [`Fit::incoming`](crate::Fit::incoming).
pub fn beacon(info: &impl Info, type_id: i32) -> Projection {
    let mut item = Item::new_projected(type_id);
    item.set_attributes(info);

    /* A beacon aims everything it has: there is no ship under it to keep. */
    let mut projection = Projection::default();
    let mut self_buffs = Vec::new();
    collect(
        info,
        &item,
        ItemState::AlwaysOn,
        true,
        |_| true,
        &mut projection,
        &mut self_buffs,
    );
    projection.buffs = self_buffs;
    projection
}

/* What the fit hands to others (`outgoing`) and the buffs it hands to itself
 * (`self_buffs`). Both only count while the item is running; a charge runs
 * while its module does. */
pub(super) fn outgoing(info: &impl Info, objects: &Objects) -> (Projection, Vec<ProjectedBuff>) {
    let mut projection = Projection::default();
    let mut self_buffs = Vec::new();
    let piloted = objects.ship.category_id == CATEGORY_SHIP;

    let active_items = objects
        .items
        .iter()
        .filter(|item| item.is_calculated() && (piloted || !item.is_on_char()));

    let charges = active_items.clone().filter_map(|item| {
        (item.quantity > 0)
            .then_some(item.charge.as_deref().map(|charge| (charge, item.state)))
            .flatten()
    });
    for (item, state) in [&objects.ship]
        .into_iter()
        .chain(objects.mode.as_ref())
        .map(|item| (item, item.state))
        .chain(active_items.map(|item| (item, item.state)))
        .chain(charges)
    {
        collect(
            info,
            item,
            state,
            item.has_outgoing_effects,
            aims_at_target,
            &mut projection,
            &mut self_buffs,
        );
    }

    (projection, self_buffs)
}

pub(super) fn effect_buff_value(item: &Item, buff: &eve::EffectBuff) -> f64 {
    let attribute_id = buff.modifying_attribute_id();
    if attribute_id != 0 {
        item.value_of(attribute_id)
    } else {
        sde_decimal(buff.value())
    }
}

fn aims_at_target(effect: &eve::DogmaEffect) -> bool {
    effect.modifiers().into_iter().flatten().any(|modifier| {
        matches!(
            modifier.domain(),
            eve::ModifierDomain::Target | eve::ModifierDomain::TargetID
        )
    }) || effect
        .buffs()
        .into_iter()
        .flatten()
        .any(|buff| buff.domain() == eve::BuffDomain::Target)
}

fn effect_runs_fields(
    item: &Item,
    state: ItemState,
    effect_id: i32,
    is_default: bool,
    effect_category: eve::EffectCategory,
    fitting_usage_chance_attribute_id: i32,
) -> bool {
    if item.quantity == 0 {
        return false;
    }

    let is_rig = matches!(item.slot, Some(Slot::Rig(_)));
    let category = match get_effect_category(effect_category) {
        /* A rig can be taken offline; then it does nothing. */
        EffectCategory::Passive if is_rig => EffectCategory::Online,
        category => category,
    };
    if !category.runs_at(state) {
        return false;
    }

    if item.is_fighter() && category != EffectCategory::Passive {
        let used = match &item.fighter_abilities {
            Some(abilities) => abilities.contains(&effect_id),
            None => is_default,
        };
        if !used {
            return false;
        }
    }

    state == ItemState::AlwaysOn
        || fitting_usage_chance_attribute_id == 0
        || item.booster_side_effects.contains(&effect_id)
}

fn collect(
    info: &impl Info,
    item: &Item,
    state: ItemState,
    check_effects: bool,
    aims: impl Fn(&eve::DogmaEffect) -> bool,
    projection: &mut Projection,
    self_buffs: &mut Vec<ProjectedBuff>,
) {
    /* Earliest warfareBuff id is 2468; skip all four lookups when the item's
     * highest attribute id is below that. */
    if item.quantity > 0
        && state.is_active()
        && item
            .attributes
            .last_id()
            .is_some_and(|last| last >= ATTRIBUTE_WARFARE_BUFFS[0].0)
    {
        for (id_attr, value_attr) in ATTRIBUTE_WARFARE_BUFFS {
            let id = item.value_of(id_attr) as i32;
            if id != 0 {
                let value = item.value_of(value_attr);
                if value != 0.0 {
                    let buff = ProjectedBuff { id, value };
                    projection.buffs.push(buff);
                    self_buffs.push(buff);
                }
            }
        }
    }

    if !check_effects {
        return;
    }

    for type_dogma_effect in info.get_dogma_effects(item.type_id).into_iter().flatten() {
        let effect_id = type_dogma_effect.effect_id();
        if let Some((meta, _)) = info.get_dogma_effect_meta(effect_id) {
            if !effect_runs_fields(
                item,
                state,
                effect_id,
                type_dogma_effect.is_default(),
                meta.effect_category,
                meta.fitting_usage_chance_attribute_id,
            ) {
                continue;
            }
            if state != ItemState::AlwaysOn && !meta.has_buffs && !meta.aims_at_target {
                continue;
            }
        }

        let Some(effect) = info.get_dogma_effect(effect_id) else {
            continue;
        };
        if !effect_runs_fields(
            item,
            state,
            effect_id,
            type_dogma_effect.is_default(),
            effect.effect_category(),
            effect.fitting_usage_chance_attribute_id(),
        ) {
            continue;
        }

        for buff in effect.buffs().into_iter().flatten() {
            let projected = ProjectedBuff {
                id: buff.buff_id(),
                value: effect_buff_value(item, buff),
            };
            match buff.domain() {
                eve::BuffDomain::Burst => {
                    projection.buffs.push(projected);
                    self_buffs.push(projected);
                }
                eve::BuffDomain::Ship => {
                    self_buffs.push(projected);
                }
                /* Target buffs travel on the projected effect and are extracted
                 * on the receiving fit. */
                eve::BuffDomain::Target => {}
                domain => panic!("Unknown buff domain: {:?}", domain),
            }
        }

        if aims(&effect) {
            projection.effects.push(ProjectedEffect {
                type_id: item.type_id,
                effect_id,
                attributes: attributes_read(item, &effect),
                quantity: item.quantity,
            });
        }
    }
}

/* Everything relevant to calculate the effect's strength:
 * - The values of all attributes involved in the effect (modifiers and target buffs).
 * - The values of range/fallof (if set).
 * - The value of the resistance attribute. */
fn attributes_read(item: &Item, effect: &eve::DogmaEffect) -> BTreeMap<i32, f64> {
    let mut attribute_ids: BTreeSet<i32> = effect
        .modifiers()
        .into_iter()
        .flatten()
        .map(|modifier| modifier.modifying_attribute_id())
        .collect();
    for buff in effect.buffs().into_iter().flatten() {
        if buff.domain() == eve::BuffDomain::Target && buff.modifying_attribute_id() != 0 {
            attribute_ids.insert(buff.modifying_attribute_id());
        }
    }
    attribute_ids.insert(effect.range_attribute_id());
    attribute_ids.insert(effect.falloff_attribute_id());
    attribute_ids.insert(ATTRIBUTE_REMOTE_RESISTANCE_ID);

    attribute_ids
        .into_iter()
        .filter(|attribute_id| item.attributes.contains_key(*attribute_id))
        .map(|attribute_id| (attribute_id, item.value_of(attribute_id)))
        .collect()
}
