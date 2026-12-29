//! The lookups the engine and the importers do, as traits, so the data does
//! not have to come from [`Sde`](crate::Sde).

use std::collections::BTreeMap;

use flatbuffers::Vector;

use crate::sde::{SkillIndex, eve};

/// Pre-decoded modifier entry from a dogma effect.
#[derive(Debug, Clone, Copy)]
pub struct DogmaModifier {
    /// Target domain of the modifier.
    pub domain: eve::ModifierDomain,
    /// Modifier function kind.
    pub func: eve::ModifierFunc,
    /// Operation applied by the modifier.
    pub operation: eve::ModifierOperation,
    /// Required skill type id for skill-filtered modifiers (`-1` for self).
    pub skill_type_id: i32,
    /// Target group id for group-filtered modifiers.
    pub group_id: i32,
    /// Attribute id on the source item holding the modifier's strength.
    pub modifying_attribute_id: i32,
    /// Attribute id on the target item being modified.
    pub modified_attribute_id: i32,
}

/// Compact, pre-decoded metadata for a dogma effect.
#[derive(Debug, Clone, Copy)]
pub struct DogmaEffectMeta {
    /// Category determining the minimum item state at which the effect runs.
    pub effect_category: eve::EffectCategory,
    /// Attribute id for booster side-effect chance, or `0` if none.
    pub fitting_usage_chance_attribute_id: i32,
    /// Resistance attribute id on the target hull, or `0` if none.
    pub resistance_attribute_id: i32,
    /// Whether this effect carries any warfare/effect buffs.
    pub has_buffs: bool,
    /// Whether this effect has any target-domain modifier or target buff.
    pub aims_at_target: bool,
}

/// Compact, pre-decoded metadata for a dogma attribute.
#[derive(Debug, Clone, Copy)]
pub struct DogmaAttributeMeta {
    /// Default value as an exact `f64`.
    pub default_value: f64,
    /// Lower-bound attribute id on the same item, or `0` if none.
    pub min_attribute_id: i32,
    /// Upper-bound attribute id on the same item, or `0` if none.
    pub max_attribute_id: i32,
    /// Whether higher values are better.
    pub high_is_good: bool,
    /// Whether modifiers on this attribute are exempt from stacking penalties.
    pub stackable: bool,
}

/// What the dogma engine looks up while calculating a fit.
///
/// [`Sde`](crate::Sde) answers these from `sde.dat`.
pub trait Info {
    /// The attribute values a type starts with.
    fn get_dogma_attributes(&self, type_id: i32) -> Option<Vector<'_, eve::TypeDogmaAttribute>>;
    /// Exact `f64` overrides for starting attributes on a type whose `f32`
    /// value cannot losslessly reconstruct the raw SDE value.
    fn get_dogma_attributes_precise(
        &self,
        type_id: i32,
    ) -> Option<Vector<'_, eve::TypeDogmaAttributePrecise>> {
        self.get_type(type_id)?.dogma_attributes_precise()
    }
    /// The starting `f64` value of `attribute_id` on `type_id`, preferring
    /// `dogma_attributes_precise` over `dogma_attributes`.
    fn get_dogma_attribute_value(&self, type_id: i32, attribute_id: i32) -> Option<f64> {
        crate::sde::dogma_attribute_value(
            self.get_dogma_attributes(type_id),
            self.get_dogma_attributes_precise(type_id),
            attribute_id,
        )
    }
    /// Every starting attribute of `type_id` as `(attribute_id, value)`, with
    /// `dogma_attributes_precise` overriding `dogma_attributes`.
    fn dogma_attribute_values(&self, type_id: i32) -> impl Iterator<Item = (i32, f64)> {
        crate::sde::dogma_attribute_values(
            self.get_dogma_attributes(type_id),
            self.get_dogma_attributes_precise(type_id),
        )
    }
    /// An attribute by id.
    fn get_dogma_attribute(&self, attribute_id: i32) -> Option<eve::DogmaAttribute<'_>>;
    /// Pre-decoded metadata for `attribute_id`, avoiding repeated flatbuffer
    /// table reads and `f32` decimal conversions when cached by the backing
    /// store.
    fn get_dogma_attribute_meta(&self, attribute_id: i32) -> Option<DogmaAttributeMeta> {
        let attribute = self.get_dogma_attribute(attribute_id)?;
        Some(DogmaAttributeMeta {
            default_value: attribute.default_value_f64(),
            min_attribute_id: attribute.min_attribute_id(),
            max_attribute_id: attribute.max_attribute_id(),
            high_is_good: attribute.high_is_good(),
            stackable: attribute.stackable(),
        })
    }
    /// Pre-indexed skill modifier targets and prerequisites, if available.
    fn skill_index(&self) -> Option<&SkillIndex> {
        None
    }
    /// The effects a type has.
    fn get_dogma_effects(&self, type_id: i32) -> Option<Vector<'_, eve::TypeDogmaEffect>>;
    /// An effect by id.
    fn get_dogma_effect(&self, effect_id: i32) -> Option<eve::DogmaEffect<'_>>;
    /// Pre-decoded metadata and modifiers for `effect_id`, if cached by the
    /// backing store.
    fn get_dogma_effect_meta(
        &self,
        _effect_id: i32,
    ) -> Option<(DogmaEffectMeta, &[DogmaModifier])> {
        None
    }
    /// A type by id.
    fn get_type(&self, type_id: i32) -> Option<eve::Type<'_>>;
    /// A buff by id.
    fn get_dbuff_collection(&self, buff_id: i32) -> Option<eve::DbuffCollection<'_>>;
    /// The id of the attribute with exactly this name, like `"cycleTime"`.
    fn attribute_name_to_id(&self, name: &str) -> Option<i32>;
}

/// What an exporter looks up on top of [`Info`] to write a fit back out.
///
/// [`Sde`](crate::Sde) answers it from `sde.dat`.
pub trait InfoExport: Info {
    /// The type id of a mutaplasmid that turns `base` into `result` with
    /// these rolled attribute values. Several mutaplasmids may, differing
    /// only in how far they roll, so this answers the narrowest one the rolls
    /// fit in; when none of them hold every roll, the widest.
    fn find_mutaplasmid(&self, base: i32, result: i32, rolls: &BTreeMap<i32, f64>) -> Option<i32>;
}

/// What an importer looks up to turn a fit written with names into type ids.
///
/// [`InfoNameSde`](crate::InfoNameSde) answers these from `sde.dat`, and
/// optionally `names.dat`.
pub trait InfoName {
    /// The effects a type has.
    fn get_dogma_effects(&self, type_id: i32) -> Option<Vector<'_, eve::TypeDogmaEffect>>;
    /// The attribute values a type starts with.
    fn get_dogma_attributes(&self, type_id: i32) -> Option<Vector<'_, eve::TypeDogmaAttribute>>;
    /// Exact `f64` overrides for starting attributes on a type whose `f32`
    /// value cannot losslessly reconstruct the raw SDE value.
    fn get_dogma_attributes_precise(
        &self,
        type_id: i32,
    ) -> Option<Vector<'_, eve::TypeDogmaAttributePrecise>> {
        self.get_type(type_id)?.dogma_attributes_precise()
    }
    /// The starting `f64` value of `attribute_id` on `type_id`, preferring
    /// `dogma_attributes_precise` over `dogma_attributes`.
    fn get_dogma_attribute_value(&self, type_id: i32, attribute_id: i32) -> Option<f64> {
        crate::sde::dogma_attribute_value(
            self.get_dogma_attributes(type_id),
            self.get_dogma_attributes_precise(type_id),
            attribute_id,
        )
    }
    /// Every starting attribute of `type_id` as `(attribute_id, value)`, with
    /// `dogma_attributes_precise` overriding `dogma_attributes`.
    fn dogma_attribute_values(&self, type_id: i32) -> impl Iterator<Item = (i32, f64)> {
        crate::sde::dogma_attribute_values(
            self.get_dogma_attributes(type_id),
            self.get_dogma_attributes_precise(type_id),
        )
    }
    /// A type by id.
    fn get_type(&self, type_id: i32) -> Option<eve::Type<'_>>;
    /// The id of the type with this name.
    fn type_name_to_id(&self, name: &str) -> Option<i32>;
    /// The id of the attribute with exactly this name, like `"cycleTime"`.
    fn attribute_name_to_id(&self, name: &str) -> Option<i32>;
    /// A mutaplasmid by its type id.
    fn get_mutaplasmid(&self, type_id: i32) -> Option<eve::Mutaplasmid<'_>>;
}

/// What the esf/1 format looks up on top of [`InfoExport`].
pub trait InfoEsf: InfoExport {
    /// The id of the type with this English name, ignoring case.
    fn type_name_to_id(&self, name: &str) -> Option<i32>;
    /// The id of the attribute with this name, ignoring case.
    fn attribute_name_to_id_ignoring_case(&self, name: &str) -> Option<i32>;
    /// The ids of the modes of a ship, lowest first.
    fn mode_type_ids(&self, hull: i32) -> impl Iterator<Item = i32>;
    /// The type ids of the mutaplasmids that apply to `base`, lowest first.
    fn mutaplasmids_of(&self, base: i32) -> &[i32];
    /// A mutaplasmid by its type id.
    fn get_mutaplasmid(&self, type_id: i32) -> Option<eve::Mutaplasmid<'_>>;
}
