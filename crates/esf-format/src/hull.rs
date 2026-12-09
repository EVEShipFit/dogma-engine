//! Which types can be the hull of a fit.

use std::collections::BTreeSet;

use esf_data::eve;
use esf_dogma_engine::{FitItem, Slot, State};

pub(crate) const CATEGORY_SHIP: i32 = 6;
const CATEGORY_DEPLOYABLE: i32 = 22;
pub(crate) const CATEGORY_STRUCTURE: i32 = 65;

const GROUP_CONTAINERS: [i32; 4] = [12, 340, 448, 649];

/// Whether the type is a ship or structure, a hull with fitting slots.
pub(crate) fn is_ship(r#type: &eve::Type) -> bool {
    matches!(r#type.category_id(), CATEGORY_SHIP | CATEGORY_STRUCTURE)
}

/// Whether the type is a container: a hull with only a cargo hold. That is a
/// type in the Cargo Container, Secure Cargo Container, Audit Log Secure
/// Container or Freight Container group, or in the Deployable category.
pub(crate) fn is_container(r#type: &eve::Type) -> bool {
    GROUP_CONTAINERS.contains(&r#type.group_id()) || r#type.category_id() == CATEGORY_DEPLOYABLE
}

/// What a container lists is what it holds: every item in the cargo, offline,
/// and a module's charge beside it, one for each module. Unmutated items of
/// the same type share a stack.
pub(crate) fn into_cargo(items: Vec<FitItem>) -> Vec<FitItem> {
    let mut held: Vec<FitItem> = Vec::new();
    let mut hold = |item: FitItem| {
        let stack = held.iter_mut().find(|stack| {
            stack.type_id == item.type_id && stack.mutation.is_none() && item.mutation.is_none()
        });
        match stack {
            Some(stack) => stack.quantity = stack.quantity.saturating_add(item.quantity),
            None => held.push(item),
        }
    };

    for item in items {
        if let Some(charge) = &item.charge {
            hold(cargo(charge.type_id, item.quantity));
        }
        hold(FitItem {
            slot: Slot::Cargo,
            state: State::Offline,
            charge: None,
            fighter_abilities: None,
            booster_side_effects: BTreeSet::new(),
            spool: None,
            ..item
        });
    }
    held
}

fn cargo(type_id: i32, quantity: u32) -> FitItem {
    FitItem {
        type_id,
        slot: Slot::Cargo,
        quantity,
        state: State::Offline,
        charge: None,
        mutation: None,
        fighter_abilities: None,
        booster_side_effects: BTreeSet::new(),
        spool: None,
    }
}
