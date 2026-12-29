use std::collections::BTreeMap;
use std::fmt;
use std::ops::{Bound, Index, RangeBounds};

use serde::ser::SerializeMap;
use serde::{Serialize, Serializer};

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

/// Calculated attributes of an item, keyed by dogma attribute id and stored in
/// sorted key order.
#[derive(Default)]
pub struct AttributeMap {
    entries: Vec<(i32, AttributeValue)>,
}

impl AttributeMap {
    /// Creates an empty attribute map.
    pub fn new() -> AttributeMap {
        AttributeMap {
            entries: Vec::new(),
        }
    }

    fn from_sorted_vec(entries: Vec<(i32, AttributeValue)>) -> AttributeMap {
        debug_assert!(entries.windows(2).all(|pair| pair[0].0 < pair[1].0));
        AttributeMap { entries }
    }

    /// Returns the number of attributes in the map.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if the map contains no attributes.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns a reference to the attribute value for `attribute_id`, if present.
    #[inline]
    pub fn get(&self, attribute_id: &i32) -> Option<&AttributeValue> {
        let index = self
            .entries
            .binary_search_by_key(attribute_id, |(id, _)| *id)
            .ok()?;
        Some(&self.entries[index].1)
    }

    /// Returns a mutable reference to the attribute value for `attribute_id`, if present.
    #[inline]
    pub fn get_mut(&mut self, attribute_id: &i32) -> Option<&mut AttributeValue> {
        let index = self
            .entries
            .binary_search_by_key(attribute_id, |(id, _)| *id)
            .ok()?;
        Some(&mut self.entries[index].1)
    }

    /// Returns `true` if the map contains an entry for `attribute_id`.
    #[inline]
    pub fn contains_key(&self, attribute_id: &i32) -> bool {
        self.entries
            .binary_search_by_key(attribute_id, |(id, _)| *id)
            .is_ok()
    }

    /// Visits every `(&attribute_id, &AttributeValue)` pair in ascending id order.
    pub fn iter(
        &self,
    ) -> impl DoubleEndedIterator<Item = (&i32, &AttributeValue)> + ExactSizeIterator {
        self.entries.iter().map(|(id, value)| (id, value))
    }

    /// Visits every `(&attribute_id, &mut AttributeValue)` pair in ascending id order.
    pub fn iter_mut(
        &mut self,
    ) -> impl DoubleEndedIterator<Item = (&i32, &mut AttributeValue)> + ExactSizeIterator {
        self.entries.iter_mut().map(|(id, value)| (&*id, value))
    }

    /// Visits every attribute id in ascending order.
    pub fn keys(&self) -> impl DoubleEndedIterator<Item = &i32> + ExactSizeIterator {
        self.entries.iter().map(|(id, _)| id)
    }

    /// Visits every attribute value in ascending attribute id order.
    pub fn values(&self) -> impl DoubleEndedIterator<Item = &AttributeValue> + ExactSizeIterator {
        self.entries.iter().map(|(_, value)| value)
    }

    /// Visits every attribute value mutably in ascending attribute id order.
    pub fn values_mut(
        &mut self,
    ) -> impl DoubleEndedIterator<Item = &mut AttributeValue> + ExactSizeIterator {
        self.entries.iter_mut().map(|(_, value)| value)
    }

    /// Visits all entries whose attribute id falls within `range`, in ascending order.
    pub fn range<R: RangeBounds<i32>>(
        &self,
        range: R,
    ) -> impl DoubleEndedIterator<Item = (&i32, &AttributeValue)> + ExactSizeIterator {
        let start = match range.start_bound() {
            Bound::Included(&min) => self.entries.partition_point(|(id, _)| *id < min),
            Bound::Excluded(&min) => self.entries.partition_point(|(id, _)| *id <= min),
            Bound::Unbounded => 0,
        };
        let tail = &self.entries[start..];
        let count = match range.end_bound() {
            Bound::Included(&max) => tail.partition_point(|(id, _)| *id <= max),
            Bound::Excluded(&max) => tail.partition_point(|(id, _)| *id < max),
            Bound::Unbounded => tail.len(),
        };
        tail[..count].iter().map(|(id, value)| (id, value))
    }

    /// Keeps only the attributes for which `f` returns `true`.
    pub fn retain(&mut self, mut f: impl FnMut(&i32, &mut AttributeValue) -> bool) {
        self.entries.retain_mut(|(id, value)| f(&*id, value));
    }
}

impl fmt::Debug for AttributeMap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

impl Serialize for AttributeMap {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.entries.len()))?;
        for (id, value) in &self.entries {
            map.serialize_entry(id, value)?;
        }
        map.end()
    }
}

impl Index<&i32> for AttributeMap {
    type Output = AttributeValue;

    fn index(&self, attribute_id: &i32) -> &AttributeValue {
        self.get(attribute_id).expect("no entry found for key")
    }
}

impl IntoIterator for AttributeMap {
    type Item = (i32, AttributeValue);
    type IntoIter = std::vec::IntoIter<(i32, AttributeValue)>;

    fn into_iter(self) -> Self::IntoIter {
        self.entries.into_iter()
    }
}

impl<'a> IntoIterator for &'a AttributeMap {
    type Item = (&'a i32, &'a AttributeValue);
    type IntoIter = std::iter::Map<
        std::slice::Iter<'a, (i32, AttributeValue)>,
        fn(&'a (i32, AttributeValue)) -> (&'a i32, &'a AttributeValue),
    >;

    fn into_iter(self) -> Self::IntoIter {
        self.entries.iter().map(|(id, value)| (id, value))
    }
}

impl<'a> IntoIterator for &'a mut AttributeMap {
    type Item = (&'a i32, &'a mut AttributeValue);
    type IntoIter = std::iter::Map<
        std::slice::IterMut<'a, (i32, AttributeValue)>,
        fn(&'a mut (i32, AttributeValue)) -> (&'a i32, &'a mut AttributeValue),
    >;

    fn into_iter(self) -> Self::IntoIter {
        self.entries.iter_mut().map(|(id, value)| (&*id, value))
    }
}

impl From<AttributeMap> for BTreeMap<i32, AttributeValue> {
    fn from(map: AttributeMap) -> BTreeMap<i32, AttributeValue> {
        map.entries.into_iter().collect()
    }
}

/// The calculated attributes of the ship, its mode, the character, or one item.
#[cfg_attr(feature = "typescript", derive(Tsify))]
#[derive(Serialize, Debug)]
pub struct ItemResult {
    /// Every attribute, by attribute id.
    #[cfg_attr(feature = "typescript", tsify(type = "Map<number, AttributeValue>"))]
    pub attributes: AttributeMap,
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
        let entries: Vec<(i32, AttributeValue)> = item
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
            .collect();
        ItemResult {
            attributes: AttributeMap::from_sorted_vec(entries),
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

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::ops::Bound;

    use super::{AttributeMap, AttributeValue};

    fn val(v: f64) -> AttributeValue {
        AttributeValue {
            base: v,
            value: v * 2.0,
            sources: Vec::new(),
        }
    }

    #[test]
    fn attribute_map_lookup_range_retain_and_serialize() {
        let mut map = AttributeMap::from_sorted_vec(vec![
            (i32::MIN, val(1.0)),
            (10, val(2.0)),
            (20, val(3.0)),
            (30, val(4.0)),
            (i32::MAX, val(5.0)),
        ]);

        assert_eq!(map.len(), 5);
        assert!(!map.is_empty());
        assert!(map.contains_key(&20));
        assert!(!map.contains_key(&25));
        assert_eq!(map.get(&20).unwrap().value, 6.0);
        assert_eq!(map[&30].base, 4.0);
        assert!(map.get(&25).is_none());

        map.get_mut(&20).unwrap().value = 99.0;
        assert_eq!(map[&20].value, 99.0);

        let keys =
            |r: Vec<(&i32, &AttributeValue)>| r.into_iter().map(|(&k, _)| k).collect::<Vec<_>>();
        assert_eq!(keys(map.range(10..=30).collect()), vec![10, 20, 30]);
        assert_eq!(keys(map.range(10..30).collect()), vec![10, 20]);
        assert_eq!(
            keys(
                map.range((Bound::Excluded(10), Bound::Excluded(30)))
                    .collect()
            ),
            vec![20]
        );
        assert_eq!(
            keys(
                map.range((Bound::Excluded(i32::MAX), Bound::Unbounded))
                    .collect()
            ),
            Vec::<i32>::new()
        );
        assert_eq!(
            keys(
                map.range((Bound::Unbounded, Bound::Excluded(i32::MIN)))
                    .collect()
            ),
            Vec::<i32>::new()
        );
        assert_eq!(
            keys(
                map.range((Bound::Included(30), Bound::Included(10)))
                    .collect()
            ),
            Vec::<i32>::new()
        );

        map.retain(|&id, _| id == 10 || id == 30);
        assert_eq!(map.keys().copied().collect::<Vec<_>>(), vec![10, 30]);

        let json = serde_json::to_string(&map).unwrap();
        assert_eq!(
            json,
            r#"{"10":{"base":2.0,"value":4.0},"30":{"base":4.0,"value":8.0}}"#
        );

        let btree: BTreeMap<i32, AttributeValue> = map.into();
        assert_eq!(btree.keys().copied().collect::<Vec<_>>(), vec![10, 30]);
    }
}
