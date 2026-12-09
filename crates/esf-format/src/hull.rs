//! Which types can be the hull of a fit.

use esf_data::eve;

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
