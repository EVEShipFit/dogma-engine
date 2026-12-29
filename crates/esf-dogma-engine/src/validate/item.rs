use esf_data::Info;

use super::{
    CATEGORY_FIGHTER, CATEGORY_STRUCTURE, CATEGORY_STRUCTURE_MODULE, Context, GroupLimit, Item,
    Rule, SlotKind, Violation,
};
use crate::fit::State;

/// The attributes naming the ship types an item may go on.
const SHIP_TYPES: [&str; 13] = [
    "fitsToShipType",
    "canFitShipType1",
    "canFitShipType2",
    "canFitShipType3",
    "canFitShipType4",
    "canFitShipType5",
    "canFitShipType6",
    "canFitShipType7",
    "canFitShipType8",
    "canFitShipType9",
    "canFitShipType10",
    "canFitShipType11",
    "canFitShipType12",
];

/// The attributes naming the ship groups an item may go on.
const SHIP_GROUPS: [&str; 20] = [
    "canFitShipGroup01",
    "canFitShipGroup02",
    "canFitShipGroup03",
    "canFitShipGroup04",
    "canFitShipGroup05",
    "canFitShipGroup06",
    "canFitShipGroup07",
    "canFitShipGroup08",
    "canFitShipGroup09",
    "canFitShipGroup10",
    "canFitShipGroup11",
    "canFitShipGroup12",
    "canFitShipGroup13",
    "canFitShipGroup14",
    "canFitShipGroup15",
    "canFitShipGroup16",
    "canFitShipGroup17",
    "canFitShipGroup18",
    "canFitShipGroup19",
    "canFitShipGroup20",
];

/// A group limit, and the state it counts.
const GROUP_LIMITS: [(GroupLimit, &str); 3] = [
    (GroupLimit::Fitted, "maxGroupFitted"),
    (GroupLimit::Online, "maxGroupOnline"),
    (GroupLimit::Active, "maxGroupActive"),
];

/// Anything bigger than this is a capital module, and only a capital ship
/// takes one.
const CAPITAL_VOLUME: f64 = 3500.0;

/// A fighter squadron has no category telling a structure's apart from a
/// carrier's; these attributes do, one per role.
const STANDUP_FIGHTERS: [&str; 3] = [
    "fighterSquadronIsStandupLight",
    "fighterSquadronIsStandupSupport",
    "fighterSquadronIsStandupHeavy",
];

/// Cloaking devices, by group id.
const GROUP_CLOAKING_DEVICE: i32 = 330;

pub(super) fn validate<I: Info>(context: &Context<'_, I>, found: &mut Vec<Violation>) {
    rig_size(context, found);
    ship_restricted(context, found);
    capital_item(context, found);
    standup(context, found);
    group_limits(context, found);
    type_limit(context, found);
    cloaking(context, found);
    activation_blocked(context, found);
}

fn rig_size<I: Info>(context: &Context<'_, I>, found: &mut Vec<Violation>) {
    let Some(attribute_id) = context.attribute_id("rigSize") else {
        return;
    };
    let Some(ship) = context.value(context.ship(), attribute_id) else {
        return;
    };

    for item in context.fitted_items() {
        if item.rack() != Some(SlotKind::Rig) {
            continue;
        }
        let Some(size) = context.value(item.result, attribute_id) else {
            continue;
        };
        if size != ship {
            found.push(item.violation(Rule::RigSize {
                ship: ship as u8,
                item: size as u8,
            }));
        }
    }
}

fn ship_restricted<I: Info>(context: &Context<'_, I>, found: &mut Vec<Violation>) {
    let mut type_limits = [0i32; SHIP_TYPES.len()];
    let mut type_len = 0usize;
    let mut min_id = i32::MAX;
    let mut max_id = i32::MIN;
    for name in SHIP_TYPES {
        if let Some(id) = context.attribute_id(name) {
            type_limits[type_len] = id;
            type_len += 1;
            min_id = min_id.min(id);
            max_id = max_id.max(id);
        }
    }
    let type_limits = &type_limits[..type_len];

    let mut group_limits = [0i32; SHIP_GROUPS.len()];
    let mut group_len = 0usize;
    for name in SHIP_GROUPS {
        if let Some(id) = context.attribute_id(name) {
            group_limits[group_len] = id;
            group_len += 1;
            min_id = min_id.min(id);
            max_id = max_id.max(id);
        }
    }
    let group_limits = &group_limits[..group_len];

    if min_id > max_id {
        return;
    }

    let ship_type_id = context.fit.ship.type_id;
    let ship_group_id = context.ship_group_id();

    /* Scan only the attribute range covering the restriction attribute ids:
     * one range seek per fitted module instead of up to 33 separate lookups. */
    for item in context.fitted_items() {
        let mut restricted = false;
        let mut allowed = false;
        for (&attribute_id, attribute) in item.result.attributes.range(min_id..=max_id) {
            if type_limits.contains(&attribute_id) {
                restricted = true;
                if attribute.value as i32 == ship_type_id {
                    allowed = true;
                    break;
                }
            } else if group_limits.contains(&attribute_id) {
                restricted = true;
                if attribute.value as i32 == ship_group_id {
                    allowed = true;
                    break;
                }
            }
        }

        if restricted && !allowed {
            found.push(item.violation(Rule::ShipRestricted));
        }
    }
}

fn capital_item<I: Info>(context: &Context<'_, I>, found: &mut Vec<Violation>) {
    let (Some(volume), Some(capital)) = (
        context.attribute_id("volume"),
        context.attribute_id("isCapitalSize"),
    ) else {
        return;
    };

    if context.value(context.ship(), capital).unwrap_or(0.0) != 0.0 {
        return;
    }
    if context.ship_category_id() == CATEGORY_STRUCTURE {
        return;
    }

    for item in context.fitted_items() {
        /* A capital rig is held apart by its rig size instead. */
        if item.rack() == Some(SlotKind::Rig) {
            continue;
        }
        if context.amount(item.result, volume) > CAPITAL_VOLUME {
            found.push(item.violation(Rule::CapitalItem));
        }
    }
}

fn standup<I: Info>(context: &Context<'_, I>, found: &mut Vec<Violation>) {
    let structure = context.ship_category_id() == CATEGORY_STRUCTURE;
    let has_fighters = context
        .items
        .iter()
        .any(|item| item.is_on_hull() && item.category_id == CATEGORY_FIGHTER);
    let markers = if has_fighters {
        STANDUP_FIGHTERS.map(|name| context.attribute_id(name))
    } else {
        [None; STANDUP_FIGHTERS.len()]
    };

    for item in &context.items {
        if !item.is_on_hull() {
            continue;
        }

        let standup = item.category_id == CATEGORY_STRUCTURE_MODULE
            || (item.category_id == CATEGORY_FIGHTER
                && markers
                    .into_iter()
                    .flatten()
                    .any(|attribute_id| context.amount(item.result, attribute_id) != 0.0));

        match (structure, standup) {
            (false, true) => found.push(item.violation(Rule::StructureItem)),
            (true, false) => found.push(item.violation(Rule::ShipItem)),
            _ => {}
        }
    }
}

fn group_limits<I: Info>(context: &Context<'_, I>, found: &mut Vec<Violation>) {
    let ship_active = ship_active_group_limit(context);

    for (limit, attribute_name) in GROUP_LIMITS {
        let Some(attribute_id) = context.attribute_id(attribute_name) else {
            continue;
        };

        for item in context.fitted_items() {
            if !counts(item, limit) {
                continue;
            }

            let mut allowed = context.value(item.result, attribute_id).unwrap_or(0.0);
            if limit == GroupLimit::Active
                && let Some((group_id, ship_allowed)) = ship_active
                && item.group_id == group_id
            {
                allowed = allowed.max(ship_allowed);
            }
            /* In EVE, 0 means no limit. */
            if allowed <= 0.0 {
                continue;
            }

            let used = context
                .fitted_items()
                .filter(|other| other.group_id == item.group_id && counts(other, limit))
                .count() as u32;

            let allowed = allowed as u32;
            if used > allowed {
                found.push(item.violation(Rule::MaxGroup {
                    group_id: item.group_id,
                    limit,
                    used,
                    allowed,
                }));
            }
        }
    }
}

/// A ship-level override that can raise `maxGroupActive` for one module group.
fn ship_active_group_limit<I: Info>(context: &Context<'_, I>) -> Option<(i32, f64)> {
    let group_id = context
        .attribute_id("maxShipGroupActiveID")
        .and_then(|attribute_id| context.value(context.ship(), attribute_id))?
        as i32;
    let allowed = context
        .attribute_id("maxShipGroupActive")
        .and_then(|attribute_id| context.value(context.ship(), attribute_id))?;
    (group_id > 0 && allowed > 0.0).then_some((group_id, allowed))
}

fn type_limit<I: Info>(context: &Context<'_, I>, found: &mut Vec<Violation>) {
    let Some(attribute_id) = context.attribute_id("maxTypeFitted") else {
        return;
    };

    for item in context.fitted_items() {
        let Some(allowed) = context.value(item.result, attribute_id) else {
            continue;
        };
        /* In EVE, 0 means no limit. */
        if allowed <= 0.0 {
            continue;
        }

        let used = context
            .fitted_items()
            .filter(|other| other.fit.type_id == item.fit.type_id)
            .count() as u32;

        let allowed = allowed as u32;
        if used > allowed {
            found.push(item.violation(Rule::MaxType {
                type_id: item.fit.type_id,
                used,
                allowed,
            }));
        }
    }
}

fn cloaking<I: Info>(context: &Context<'_, I>, found: &mut Vec<Violation>) {
    let active_cloaks = context
        .fitted_items()
        .filter(|item| item.group_id == GROUP_CLOAKING_DEVICE && item.result.state >= State::Active)
        .count();

    if active_cloaks == 0 {
        return;
    }

    let disallowed = context
        .attribute_id("canCloak")
        .and_then(|attribute_id| context.value(context.ship(), attribute_id))
        .is_some_and(|value| value == 0.0)
        || context
            .attribute_id("disallowCloaking")
            .is_some_and(|attribute_id| context.amount(context.ship(), attribute_id) != 0.0);

    if disallowed {
        for item in context.fitted_items() {
            if item.group_id == GROUP_CLOAKING_DEVICE && item.result.state >= State::Active {
                found.push(item.violation(Rule::CannotCloak));
            }
        }
    }

    for item in context.fitted_items() {
        if item.result.state < State::Active {
            continue;
        }
        if item.group_id == GROUP_CLOAKING_DEVICE {
            if active_cloaks > 1 {
                found.push(item.violation(Rule::ActiveWhileCloaked));
            }
        } else if item.rack() != Some(SlotKind::Rig) {
            found.push(item.violation(Rule::ActiveWhileCloaked));
        }
    }
}

fn activation_blocked<I: Info>(context: &Context<'_, I>, found: &mut Vec<Violation>) {
    let Some(attribute_id) = context.attribute_id("activationBlocked") else {
        return;
    };

    for item in context.fitted_items() {
        if item.result.state < State::Active {
            continue;
        }
        if context.amount(item.result, attribute_id) > 0.0 {
            found.push(item.violation(Rule::ActivationBlocked));
        }
    }
}

/// Whether an item counts towards a limit that only looks at one state.
fn counts(item: &Item<'_>, limit: GroupLimit) -> bool {
    match limit {
        GroupLimit::Fitted => true,
        GroupLimit::Online => item.result.state >= State::Online,
        GroupLimit::Active => item.result.state >= State::Active,
    }
}
