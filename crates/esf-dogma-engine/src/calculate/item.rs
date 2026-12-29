use std::cell::Cell;
use std::collections::BTreeSet;
use std::fmt;
use std::num::NonZeroI32;

use serde::Serialize;
use strum_macros::EnumIter;

#[cfg(feature = "typescript")]
use tsify::Tsify;

use esf_data::eve;

use super::{CATEGORY_DRONE, CATEGORY_FIGHTER, CATEGORY_IMPLANT, is_module_category};
use crate::fit::{FitItem, Slot, State};

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum EffectCategory {
    Passive,
    Online,
    Active,
    Overload,
    Target,
    Area,
    Dungeon,
    System,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum ItemState {
    Passive,
    Online,
    Active,
    Overload,
    /// Not a state an item is put in; whatever holds it always runs.
    AlwaysOn,
}

/* Declaration order is the order pass 3 applies operators in; do not reorder. */
/// How a modifier changes an attribute. They are applied in this order.
#[cfg_attr(feature = "typescript", derive(Tsify))]
#[derive(Serialize, Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, EnumIter)]
#[serde(rename_all = "snake_case")]
pub enum EffectOperator {
    /// Set the value, before anything else.
    PreAssign,
    /// Multiply the value.
    PreMul,
    /// Divide the value.
    PreDiv,
    /// Add to the value.
    ModAdd,
    /// Subtract from the value.
    ModSub,
    /// Multiply the value, after adding.
    PostMul,
    /// Divide the value, after adding.
    PostDiv,
    /// Change the value by a percentage.
    PostPercent,
    /// Set the value, after everything else.
    PostAssign,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Object {
    Ship,
    Mode,
    Item(u32),
    Charge(u32),
    Skill(u32),
    Char,
    Projected(u32),
}

const OBJECT_INDEX_MASK: u32 = (1 << 29) - 1;
const OBJECT_TAG_SHIP: u32 = 0 << 29;
const OBJECT_TAG_MODE: u32 = 1 << 29;
const OBJECT_TAG_CHAR: u32 = 2 << 29;
const OBJECT_TAG_ITEM: u32 = 3 << 29;
const OBJECT_TAG_CHARGE: u32 = 4 << 29;
const OBJECT_TAG_SKILL: u32 = 5 << 29;
const OBJECT_TAG_PROJECTED: u32 = 6 << 29;
const OBJECT_TAG_MASK: u32 = 7 << 29;

/// Compact 4-byte encoding of [`Object`] for storage inside [`Origin`].
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct PackedObject(u32);

impl PackedObject {
    #[inline]
    pub fn from_object(object: Object) -> Self {
        let raw = match object {
            Object::Ship => OBJECT_TAG_SHIP,
            Object::Mode => OBJECT_TAG_MODE,
            Object::Char => OBJECT_TAG_CHAR,
            Object::Item(index) => {
                debug_assert!(index <= OBJECT_INDEX_MASK);
                OBJECT_TAG_ITEM | index
            }
            Object::Charge(index) => {
                debug_assert!(index <= OBJECT_INDEX_MASK);
                OBJECT_TAG_CHARGE | index
            }
            Object::Skill(index) => {
                debug_assert!(index <= OBJECT_INDEX_MASK);
                OBJECT_TAG_SKILL | index
            }
            Object::Projected(index) => {
                debug_assert!(index <= OBJECT_INDEX_MASK);
                OBJECT_TAG_PROJECTED | index
            }
        };
        PackedObject(raw)
    }

    #[inline]
    pub fn to_object(self) -> Object {
        let index = self.0 & OBJECT_INDEX_MASK;
        match self.0 & OBJECT_TAG_MASK {
            OBJECT_TAG_SHIP => Object::Ship,
            OBJECT_TAG_MODE => Object::Mode,
            OBJECT_TAG_CHAR => Object::Char,
            OBJECT_TAG_ITEM => Object::Item(index),
            OBJECT_TAG_CHARGE => Object::Charge(index),
            OBJECT_TAG_SKILL => Object::Skill(index),
            OBJECT_TAG_PROJECTED => Object::Projected(index),
            _ => unreachable!("invalid packed object tag"),
        }
    }
}

impl fmt::Debug for PackedObject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.to_object().fmt(f)
    }
}

/// Where a modifier comes from, and where its strength is read.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Origin {
    /// A dogma effect on an object, reading its strength off an attribute there.
    Effect {
        effect_id: i32,
        source: PackedObject,
        source_category: EffectCategory,
        attribute_id: i32,
    },
    /// A buff in `Objects::buffs`, by index.
    Buff { index: u32 },
}

/* Variant names mirror the dogma modifier names used by EVE. */
#[allow(clippy::enum_variant_names)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Modifier {
    LocationRequiredSkillModifier(i32),
    LocationGroupModifier(i32),
    LocationModifier,
    OwnerRequiredSkillModifier(i32),
    ItemModifier,
}

/// Sentinel indicating the end of an attribute's intrusive effect list.
pub const NO_EFFECT: u32 = (1 << 29) - 1;

/// Sentinel indicating an attribute has no recorded sources in `Objects::sources_pool`.
pub const NO_SOURCES: u32 = u32::MAX;

#[derive(Debug)]
pub struct Effect {
    pub origin: Origin,
    pub operator: EffectOperator,
    pub selector: Option<Modifier>,
    pub penalty: bool,
    pub quantity: u32,
    pub resistance: Option<NonZeroI32>,
    /// Next effect index in `Objects::effects`, or [`NO_EFFECT`].
    pub next: u32,
}

impl Origin {
    /// The effect that holds the modifier; `None` for a buff, which has none.
    pub fn effect_id(self) -> Option<i32> {
        match self {
            Origin::Effect { effect_id, .. } => Some(effect_id),
            Origin::Buff { .. } => None,
        }
    }

    /// The attribute the strength is read off; `None` for a buff, which carries it.
    pub fn source_attribute_id(self) -> Option<i32> {
        match self {
            Origin::Effect { attribute_id, .. } => Some(attribute_id),
            Origin::Buff { .. } => None,
        }
    }
}

const FLAG_OWNED: u32 = 1 << 29;
const FLAG_CALCULATED: u32 = 1 << 30;
const FLAG_PINNED: u32 = 1 << 31;
const HEAD_MASK: u32 = NO_EFFECT;

pub struct Attribute {
    pub id: i32,
    /// Low 29 bits hold the head index into `Objects::effects` (or `NO_EFFECT`);
    /// top 3 bits hold `FLAG_OWNED`, `FLAG_CALCULATED`, and `FLAG_PINNED`.
    head_and_flags: Cell<u32>,
    /// Index into `Objects::sources_pool`, or [`NO_SOURCES`] when empty.
    sources_index: Cell<u32>,
    pub base_value: f64,
    value: Cell<f64>,
}

impl fmt::Debug for Attribute {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Attribute")
            .field("id", &self.id)
            .field("base_value", &self.base_value)
            .field("value", &self.value())
            .field("effects_head", &self.effects_head())
            .field("owned", &self.is_owned())
            .finish()
    }
}

/// Attributes of an item, kept sorted by attribute id in a flat contiguous
/// buffer rather than a `BTreeMap` to avoid per-item tree node allocations.
#[derive(Debug, Default)]
pub struct AttributeMap {
    entries: Vec<Attribute>,
}

impl AttributeMap {
    pub fn new() -> AttributeMap {
        AttributeMap {
            entries: Vec::new(),
        }
    }

    pub fn reserve(&mut self, additional: usize) {
        self.entries.reserve(additional);
    }

    #[inline]
    pub fn contains_key(&self, id: i32) -> bool {
        self.entries
            .binary_search_by_key(&id, |attribute| attribute.id)
            .is_ok()
    }

    #[inline]
    pub fn get(&self, id: i32) -> Option<&Attribute> {
        let index = self
            .entries
            .binary_search_by_key(&id, |attribute| attribute.id)
            .ok()?;
        Some(&self.entries[index])
    }

    #[inline]
    pub fn get_mut(&mut self, id: i32) -> Option<&mut Attribute> {
        let index = self
            .entries
            .binary_search_by_key(&id, |attribute| attribute.id)
            .ok()?;
        Some(&mut self.entries[index])
    }

    #[inline]
    pub fn insert(&mut self, id: i32, mut attribute: Attribute) {
        attribute.id = id;
        if self.entries.last().is_none_or(|last| last.id < id) {
            self.entries.push(attribute);
            return;
        }
        match self.entries.binary_search_by_key(&id, |entry| entry.id) {
            Ok(index) => self.entries[index] = attribute,
            Err(index) => self.entries.insert(index, attribute),
        }
    }

    #[inline]
    pub fn or_insert_with(
        &mut self,
        id: i32,
        default: impl FnOnce() -> Attribute,
    ) -> &mut Attribute {
        match self.entries.binary_search_by_key(&id, |entry| entry.id) {
            Ok(index) => &mut self.entries[index],
            Err(index) => {
                let mut attribute = default();
                attribute.id = id;
                self.entries.insert(index, attribute);
                &mut self.entries[index]
            }
        }
    }

    pub fn remove(&mut self, id: i32) {
        if let Ok(index) = self.entries.binary_search_by_key(&id, |entry| entry.id) {
            self.entries.remove(index);
        }
    }

    pub fn last_id(&self) -> Option<i32> {
        self.entries.last().map(|entry| entry.id)
    }

    /// Copy base attribute values for Pass 1 deduplication of identical items.
    /// Caller must ensure no effects or sources have been attached yet.
    pub fn clone_base(&self) -> AttributeMap {
        let mut entries = Vec::with_capacity(self.entries.len());
        for attr in &self.entries {
            let mut copy = Attribute::new(attr.base_value);
            copy.id = attr.id;
            entries.push(copy);
        }
        AttributeMap { entries }
    }

    pub fn iter(&self) -> impl Iterator<Item = (i32, &Attribute)> {
        self.entries
            .iter()
            .map(|attribute| (attribute.id, attribute))
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Attribute> {
        self.entries.iter_mut()
    }
}

impl IntoIterator for AttributeMap {
    type Item = (i32, Attribute);
    type IntoIter =
        std::iter::Map<std::vec::IntoIter<Attribute>, fn(Attribute) -> (i32, Attribute)>;

    fn into_iter(self) -> Self::IntoIter {
        self.entries
            .into_iter()
            .map(|attribute| (attribute.id, attribute))
    }
}

#[derive(Debug)]
pub struct Item {
    pub type_id: i32,
    pub group_id: i32,
    pub category_id: i32,

    pub slot: Option<Slot>,
    pub quantity: u32,
    pub charge: Option<Box<Item>>,
    pub state: ItemState,
    pub max_state: ItemState,
    pub has_outgoing_effects: bool,
    pub attributes: AttributeMap,
    pub fighter_abilities: Option<BTreeSet<i32>>,
    pub booster_side_effects: BTreeSet<i32>,
}

impl Attribute {
    pub fn new(value: f64) -> Attribute {
        Attribute {
            id: 0,
            head_and_flags: Cell::new(FLAG_OWNED | NO_EFFECT),
            sources_index: Cell::new(NO_SOURCES),
            base_value: value,
            value: Cell::new(0.0),
        }
    }

    pub fn unowned(value: f64) -> Attribute {
        Attribute {
            head_and_flags: Cell::new(NO_EFFECT),
            ..Attribute::new(value)
        }
    }

    pub fn pinned(base_value: f64, value: f64) -> Attribute {
        Attribute {
            id: 0,
            head_and_flags: Cell::new(FLAG_OWNED | FLAG_CALCULATED | FLAG_PINNED | NO_EFFECT),
            sources_index: Cell::new(NO_SOURCES),
            base_value,
            value: Cell::new(value),
        }
    }

    #[inline]
    pub fn effects_head(&self) -> u32 {
        self.head_and_flags.get() & HEAD_MASK
    }

    #[inline]
    pub fn set_effects_head(&mut self, head: u32) {
        debug_assert!(head <= NO_EFFECT);
        let flags = self.head_and_flags.get() & !HEAD_MASK;
        self.head_and_flags.set(flags | head);
    }

    #[inline]
    pub fn effects<'a>(&self, arena: &'a [Effect]) -> EffectIter<'a> {
        EffectIter {
            arena,
            next: self.effects_head(),
        }
    }

    #[inline]
    pub fn is_owned(&self) -> bool {
        self.head_and_flags.get() & FLAG_OWNED != 0
    }

    #[inline]
    pub fn value(&self) -> Option<f64> {
        (self.head_and_flags.get() & FLAG_CALCULATED != 0).then(|| self.value.get())
    }

    #[inline]
    pub fn set_value(&self, value: f64) {
        self.value.set(value);
        self.head_and_flags
            .set(self.head_and_flags.get() | FLAG_CALCULATED);
    }

    #[inline]
    pub fn clear_value(&self) {
        self.head_and_flags
            .set(self.head_and_flags.get() & !FLAG_CALCULATED);
    }

    pub fn reset_for_recalculation(&mut self, arena: &mut [Effect], base_effects_len: u32) {
        let mut head = self.effects_head();
        if head != NO_EFFECT {
            if head >= base_effects_len {
                self.set_effects_head(NO_EFFECT);
            } else {
                while head != NO_EFFECT {
                    let next = arena[head as usize].next;
                    if next != NO_EFFECT && next >= base_effects_len {
                        arena[head as usize].next = NO_EFFECT;
                        break;
                    }
                    head = next;
                }
            }
        }
        if self.head_and_flags.get() & FLAG_PINNED == 0 {
            self.clear_value();
            self.sources_index.set(NO_SOURCES);
        }
    }

    #[inline]
    pub fn sources_index(&self) -> u32 {
        self.sources_index.get()
    }

    #[inline]
    pub fn set_sources_index(&self, index: u32) {
        self.sources_index.set(index);
    }
}

pub struct EffectIter<'a> {
    arena: &'a [Effect],
    next: u32,
}

impl<'a> Iterator for EffectIter<'a> {
    type Item = &'a Effect;

    #[inline]
    fn next(&mut self) -> Option<&'a Effect> {
        if self.next == NO_EFFECT {
            return None;
        }
        let effect = &self.arena[self.next as usize];
        self.next = effect.next;
        Some(effect)
    }
}

impl ItemState {
    pub fn is_active(self) -> bool {
        self >= ItemState::Active
    }
}

impl EffectCategory {
    pub fn required_state(self) -> Option<ItemState> {
        match self {
            EffectCategory::Passive => Some(ItemState::Passive),
            EffectCategory::Online => Some(ItemState::Online),
            EffectCategory::Active => Some(ItemState::Active),
            EffectCategory::Overload => Some(ItemState::Overload),
            EffectCategory::Target
            | EffectCategory::Area
            | EffectCategory::Dungeon
            | EffectCategory::System => None,
        }
    }

    /// The lowest item state at which an effect of this category runs.
    pub fn min_state(self) -> ItemState {
        /* Categories without an explicit state run the moment the item is active. */
        self.required_state().unwrap_or(ItemState::Active)
    }

    /// Whether an effect of this category runs on an item in `state`.
    pub fn runs_at(self, state: ItemState) -> bool {
        state >= self.min_state()
    }
}

impl From<State> for ItemState {
    fn from(state: State) -> ItemState {
        match state {
            State::Offline => ItemState::Passive,
            State::Online => ItemState::Online,
            State::Active => ItemState::Active,
            State::Overload => ItemState::Overload,
        }
    }
}

impl From<ItemState> for State {
    fn from(state: ItemState) -> State {
        match state {
            ItemState::Passive => State::Offline,
            ItemState::Online => State::Online,
            ItemState::Active => State::Active,
            ItemState::Overload => State::Overload,
            /* Only a beacon is always-on, and beacons are not in the result. */
            ItemState::AlwaysOn => unreachable!("an always-on item has no fit state"),
        }
    }
}

impl Item {
    #[inline]
    pub fn is_module(&self) -> bool {
        matches!(
            self.slot,
            Some(
                Slot::High(_) | Slot::Medium(_) | Slot::Low(_) | Slot::Rig(_) | Slot::Subsystem(_)
            )
        ) && is_module_category(self.category_id)
    }

    /* Drones are owned by the character, but not located in the ship. */
    #[inline]
    pub fn is_in_ship(&self) -> bool {
        self.is_module()
            || (matches!(self.slot, Some(Slot::Service(_))) && is_module_category(self.category_id))
    }

    #[inline]
    pub fn is_drone(&self) -> bool {
        self.slot == Some(Slot::DroneBay) && self.category_id == CATEGORY_DRONE
    }

    #[inline]
    pub fn is_fighter(&self) -> bool {
        matches!(self.slot, Some(Slot::FighterTube(_) | Slot::FighterBay))
            && self.category_id == CATEGORY_FIGHTER
    }

    #[inline]
    pub fn is_implant(&self) -> bool {
        matches!(self.slot, Some(Slot::Implant(_))) && self.category_id == CATEGORY_IMPLANT
    }

    #[inline]
    pub fn is_on_char(&self) -> bool {
        matches!(self.slot, Some(Slot::Implant(_) | Slot::Booster(_)))
            && self.category_id == CATEGORY_IMPLANT
    }

    #[inline]
    pub fn is_owner_modifiable(&self) -> bool {
        self.is_fighter() || self.is_drone()
    }

    #[inline]
    pub fn is_calculated(&self) -> bool {
        self.is_in_ship() || self.is_fighter() || self.is_on_char() || self.is_drone()
    }

    pub fn reset_for_buffs(&mut self, arena: &mut [Effect], base_effects_len: u32) {
        for attribute in self.attributes.iter_mut() {
            attribute.reset_for_recalculation(arena, base_effects_len);
        }
        if let Some(charge) = &mut self.charge {
            charge.reset_for_buffs(arena, base_effects_len);
        }
    }

    pub fn new_charge(type_id: i32) -> Item {
        Item {
            type_id,
            group_id: 0,
            category_id: 0,
            slot: None,
            quantity: 1,
            charge: None,
            state: ItemState::Active,
            max_state: ItemState::Active,
            has_outgoing_effects: false,
            attributes: AttributeMap::new(),
            fighter_abilities: None,
            booster_side_effects: BTreeSet::new(),
        }
    }

    pub fn new_fit(fit_item: &FitItem, r#type: Option<eve::Type<'_>>) -> Item {
        Item::new_fit_ids(
            fit_item,
            r#type.map_or(0, |r#type| r#type.group_id()),
            r#type.map_or(0, |r#type| r#type.category_id()),
        )
    }

    pub fn new_fit_ids(fit_item: &FitItem, group_id: i32, category_id: i32) -> Item {
        let mut item = Item {
            type_id: fit_item.type_id,
            group_id,
            category_id,
            slot: Some(fit_item.slot),
            quantity: fit_item.quantity,
            charge: fit_item
                .charge
                .as_ref()
                .map(|charge| Box::new(Item::new_charge(charge.type_id))),
            state: fit_item.state.into(),
            max_state: ItemState::Passive,
            has_outgoing_effects: false,
            attributes: AttributeMap::new(),
            fighter_abilities: fit_item.fighter_abilities.clone(),
            booster_side_effects: fit_item.booster_side_effects.clone(),
        };

        match item.slot {
            Some(Slot::DroneBay | Slot::FighterTube(_)) if item.is_calculated() => {
                if item.state != ItemState::Passive {
                    item.state = ItemState::Active;
                }
                item.max_state = ItemState::Active;
            }
            Some(Slot::FighterBay) => item.state = ItemState::Passive,
            _ if !item.is_calculated() => item.state = ItemState::Passive,
            _ => {}
        }

        item
    }

    pub fn new_projected(type_id: i32) -> Item {
        Item {
            state: ItemState::AlwaysOn,
            max_state: ItemState::AlwaysOn,
            ..Item::new_fake(type_id)
        }
    }

    pub fn new_fake(type_id: i32) -> Item {
        Item {
            type_id,
            group_id: 0,
            category_id: 0,
            slot: None,
            quantity: 1,
            charge: None,
            state: ItemState::Active,
            max_state: ItemState::Active,
            has_outgoing_effects: false,
            attributes: AttributeMap::new(),
            fighter_abilities: None,
            booster_side_effects: BTreeSet::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Attribute, Effect, EffectOperator};
    use strum::IntoEnumIterator;

    #[test]
    fn compact_internal_layouts() {
        assert_eq!(std::mem::size_of::<Attribute>(), 32);
        assert!(!std::mem::needs_drop::<Attribute>());
        assert_eq!(std::mem::size_of::<Effect>(), 40);
    }

    #[test]
    fn effect_operator_iterates_in_application_order() {
        assert_eq!(
            EffectOperator::iter().collect::<Vec<_>>(),
            [
                EffectOperator::PreAssign,
                EffectOperator::PreMul,
                EffectOperator::PreDiv,
                EffectOperator::ModAdd,
                EffectOperator::ModSub,
                EffectOperator::PostMul,
                EffectOperator::PostDiv,
                EffectOperator::PostPercent,
                EffectOperator::PostAssign,
            ]
        );
    }
}
