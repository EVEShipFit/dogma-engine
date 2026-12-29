use std::collections::BTreeMap;

use serde::Serialize;

#[cfg(feature = "typescript")]
use tsify::Tsify;

use super::Objects;
use super::item::{EffectOperator, Item, NO_SOURCES, Object};
use crate::fit::State;
use crate::projection::{ProjectedBuff, Projection};
use crate::validate::Violation;

/// The result of [`calculate()`](crate::calculate).
#[cfg_attr(feature = "typescript", derive(Tsify))]
#[derive(Serialize, Debug)]
pub struct Calculation {
    /// The ship.
    pub ship: ItemResult,
    /// The active mode, if the ship has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<ItemResult>,
    /// Index-parallel to `Fit::items`: same length, same order.
    pub items: Vec<ItemResult>,
    /// The character.
    pub character: ItemResult,
    /// The buffs that landed, ordered by id: those of `Fit::incoming`, plus
    /// the ones the fit's own bursts hand out. What is missing lost to another
    /// source of the same buff, or the SDE has no such buff.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "typescript", tsify(optional))]
    pub buffs: Vec<ProjectedBuff>,
    /// All outgoing projections (effects and buffs).
    #[serde(skip_serializing_if = "Projection::is_empty")]
    #[cfg_attr(feature = "typescript", tsify(optional))]
    pub outgoing: Projection,
    /// The fitting rules the fit breaks; only with `Options::validate`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", tsify(optional))]
    pub violations: Option<Vec<Violation>>,
}

/// The calculated attributes of the ship, its mode, the character, or one item.
#[cfg_attr(feature = "typescript", derive(Tsify))]
#[derive(Serialize, Debug)]
pub struct ItemResult {
    /// Every attribute, by attribute id.
    pub attributes: BTreeMap<i32, AttributeValue>,
    /// The state actually reached, which may be below what was requested.
    pub state: State,
    /// The highest state the item can reach.
    pub max_state: State,
    /// The charge loaded in the module, if any.
    pub charge: Option<Box<ItemResult>>,
}

/// One attribute, before and after the effects on it.
#[cfg_attr(feature = "typescript", derive(Tsify))]
#[derive(Serialize, Debug)]
pub struct AttributeValue {
    /// The value from the SDE.
    pub base: f64,
    /// The value after every effect is applied.
    pub value: f64,
    /// In the order pass 3 applied them; empty unless `Options::sources` is set.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "typescript", tsify(optional))]
    pub sources: Vec<Source>,
}

/// One modifier on an attribute, and where it came from.
#[cfg_attr(feature = "typescript", derive(Tsify))]
#[derive(Serialize, Debug, Clone)]
pub struct Source {
    /// The object the effect belongs to.
    pub from: SourceRef,
    /// The effect that holds the modifier; `None` for a buff, which has none.
    pub effect_id: Option<i32>,
    /// The attribute on the source that holds `value`; `None` for a buff,
    /// which carries its own strength.
    pub source_attribute_id: Option<i32>,
    /// How `value` changes the attribute.
    pub operator: EffectOperator,
    /// The source attribute's value, as pass 3 used it.
    pub value: f64,
    /// A penalised stack is split into one entry per counted item, plus one for the rest.
    pub quantity: u32,
    /// The stacking penalty factor applied; `None` when not penalised.
    pub penalty: Option<f64>,
    /// False when the source's state is too low for the effect.
    pub applied: bool,
}

/// `Item` and `Charge` index into `Fit::items`, `Projected` into
/// `Fit::incoming.effects`. A skill and a buff are not in the result, so they
/// carry their own id.
#[cfg_attr(feature = "typescript", derive(Tsify))]
#[derive(Serialize, Debug, Clone, Copy, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SourceRef {
    /// The ship.
    Ship,
    /// The active mode of the ship.
    Mode,
    /// The character.
    Character,
    /// An item of the fit.
    Item {
        /// The position in `Fit::items`.
        index: usize,
    },
    /// The charge in an item of the fit.
    Charge {
        /// The position in `Fit::items` of the item holding the charge.
        index: usize,
    },
    /// A skill of the character.
    Skill {
        /// The type id of the skill.
        type_id: i32,
    },
    /// An effect aimed at the fit.
    Projected {
        /// The position in `Fit::incoming.effects`.
        index: usize,
    },
    /// A buff handed to the fit.
    Buff {
        /// The id of the buff.
        id: i32,
    },
}

impl SourceRef {
    pub(super) fn new(object: Object, type_id: i32) -> SourceRef {
        match object {
            Object::Ship => SourceRef::Ship,
            Object::Mode => SourceRef::Mode,
            Object::Char => SourceRef::Character,
            Object::Item(index) => SourceRef::Item {
                index: index as usize,
            },
            Object::Charge(index) => SourceRef::Charge {
                index: index as usize,
            },
            Object::Skill(_) => SourceRef::Skill { type_id },
            Object::Projected(index) => SourceRef::Projected {
                index: index as usize,
            },
        }
    }
}

impl ItemResult {
    fn new(item: Item, sources_pool: &mut [Vec<Source>]) -> ItemResult {
        ItemResult {
            attributes: item
                .attributes
                .into_iter()
                .map(|(attribute_id, attribute)| {
                    let base = attribute.base_value;
                    let value = attribute.value().unwrap_or(base);
                    let idx = attribute.sources_index();
                    let sources = if idx != NO_SOURCES {
                        std::mem::take(&mut sources_pool[idx as usize])
                    } else {
                        Vec::new()
                    };
                    (
                        attribute_id,
                        AttributeValue {
                            base,
                            value,
                            sources,
                        },
                    )
                })
                .collect(),
            state: item.state.into(),
            max_state: item.max_state.into(),
            charge: item
                .charge
                .map(|charge| Box::new(ItemResult::new(*charge, sources_pool))),
        }
    }
}

impl Calculation {
    pub(super) fn new(objects: Objects, outgoing: Projection) -> Calculation {
        let mut sources_pool = objects.sources_pool.into_inner();
        Calculation {
            ship: ItemResult::new(objects.ship, &mut sources_pool),
            mode: objects
                .mode
                .map(|mode| ItemResult::new(mode, &mut sources_pool)),
            items: objects
                .items
                .into_iter()
                .map(|item| ItemResult::new(item, &mut sources_pool))
                .collect(),
            character: ItemResult::new(objects.char, &mut sources_pool),
            buffs: objects.buffs,
            outgoing,
            violations: None,
        }
    }
}
