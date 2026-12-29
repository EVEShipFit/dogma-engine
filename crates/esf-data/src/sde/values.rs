//! Exact `f64` value helpers over SDE flatbuffer tables.
//!
//! Fields where `sde_decimal(f32)` cannot losslessly reconstruct the raw EVE
//! SDE `f64` carry an optional `*_precise` override; these helpers prefer the
//! override when present and fall back to [`sde_decimal`] otherwise.

use flatbuffers::Vector;

use super::eve;
use crate::decimal::sde_decimal;

impl eve::DogmaAttribute<'_> {
    /// The attribute's default value as an `f64`, preferring
    /// `default_value_precise` over `default_value`.
    pub fn default_value_f64(&self) -> f64 {
        self.default_value_precise()
            .unwrap_or_else(|| sde_decimal(self.default_value()))
    }
}

impl eve::Type<'_> {
    /// The type's capacity as an `f64`, preferring `capacity_precise` over
    /// `capacity`.
    pub fn capacity_f64(&self) -> Option<f64> {
        self.capacity_precise()
            .or_else(|| self.capacity().map(sde_decimal))
    }

    /// The type's mass as an `f64`, preferring `mass_precise` over `mass`.
    pub fn mass_f64(&self) -> Option<f64> {
        self.mass_precise().or_else(|| self.mass().map(sde_decimal))
    }

    /// The type's radius as an `f64`, preferring `radius_precise` over
    /// `radius`.
    pub fn radius_f64(&self) -> Option<f64> {
        self.radius_precise()
            .or_else(|| self.radius().map(sde_decimal))
    }

    /// The type's volume as an `f64`, preferring `volume_precise` over
    /// `volume`.
    pub fn volume_f64(&self) -> Option<f64> {
        self.volume_precise()
            .or_else(|| self.volume().map(sde_decimal))
    }

    /// The starting `f64` value of `attribute_id` on this type, preferring
    /// `dogma_attributes_precise` over `dogma_attributes`.
    pub fn dogma_attribute_value(&self, attribute_id: i32) -> Option<f64> {
        dogma_attribute_value(
            self.dogma_attributes(),
            self.dogma_attributes_precise(),
            attribute_id,
        )
    }

    /// Every starting attribute of this type as `(attribute_id, value)`, with
    /// `dogma_attributes_precise` overriding `dogma_attributes`.
    pub fn dogma_attribute_values(&self) -> impl Iterator<Item = (i32, f64)> {
        dogma_attribute_values(self.dogma_attributes(), self.dogma_attributes_precise())
    }
}

/// Look up a single starting attribute value as `f64`, preferring `precise`.
pub(crate) fn dogma_attribute_value(
    attributes: Option<Vector<'_, eve::TypeDogmaAttribute>>,
    precise: Option<Vector<'_, eve::TypeDogmaAttributePrecise>>,
    attribute_id: i32,
) -> Option<f64> {
    if let Some(value) = precise.and_then(|precise| {
        precise
            .iter()
            .find(|attribute| attribute.attribute_id() == attribute_id)
            .map(|attribute| attribute.value())
    }) {
        return Some(value);
    }

    attributes?
        .iter()
        .find(|attribute| attribute.attribute_id() == attribute_id)
        .map(|attribute| sde_decimal(attribute.value()))
}

/// Iterate every starting attribute as `(attribute_id, value)` without
/// duplicating ids when `precise` overrides an entry in `attributes`.
pub(crate) fn dogma_attribute_values<'a>(
    attributes: Option<Vector<'a, eve::TypeDogmaAttribute>>,
    precise: Option<Vector<'a, eve::TypeDogmaAttributePrecise>>,
) -> impl Iterator<Item = (i32, f64)> + 'a {
    let base = attributes.into_iter().flatten().map(move |attribute| {
        let id = attribute.attribute_id();
        let value = precise
            .and_then(|precise| {
                precise
                    .iter()
                    .find(|entry| entry.attribute_id() == id)
                    .map(|entry| entry.value())
            })
            .unwrap_or_else(|| sde_decimal(attribute.value()));
        (id, value)
    });

    let extra = precise.into_iter().flatten().filter_map(move |entry| {
        let id = entry.attribute_id();
        let in_base = attributes
            .is_some_and(|attributes| attributes.iter().any(|attr| attr.attribute_id() == id));
        (!in_base).then_some((id, entry.value()))
    });

    base.chain(extra)
}
