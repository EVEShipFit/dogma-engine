use esf_data::{eve, sde_decimal};

use super::attribute_ids::{
    ATTRIBUTE_CAPACITY_ID, ATTRIBUTE_MASS_ID, ATTRIBUTE_PILOT_SECURITY_STATUS_ID,
    ATTRIBUTE_RADIUS_ID, ATTRIBUTE_SKILL_LEVEL_ID, ATTRIBUTE_SKILL_LEVELS, ATTRIBUTE_SKILLS,
    ATTRIBUTE_VOLUME_ID,
};
use super::item::{Attribute, Item};
use super::outgoing::effect_buff_value;
use super::{CATEGORY_SKILL, GROUP_SHIP_MODIFIERS, Info, Objects, Projected};
use crate::fit::{DamageProfile, Fit, Mutation, ReactiveHardener, Security, Spool};
use crate::projection::ProjectedBuff;

pub struct PassOne {}

impl Item {
    pub fn set_attribute(&mut self, attribute_id: i32, value: f64) {
        self.attributes.insert(attribute_id, Attribute::new(value));
    }

    /* What pass 3 worked out, or the base value until it has run. */
    pub(super) fn value_of(&self, attribute_id: i32) -> f64 {
        self.attributes.get(attribute_id).map_or(0.0, |attribute| {
            attribute.value().unwrap_or(attribute.base_value)
        })
    }

    pub(super) fn set_type_ids(&mut self, info: &impl Info) {
        if let Some(r#type) = info.get_type(self.type_id) {
            self.group_id = r#type.group_id();
            self.category_id = r#type.category_id();
        }
    }

    pub(super) fn set_attributes(&mut self, info: &impl Info) {
        if let Some(r#type) = info.get_type(self.type_id) {
            self.set_attributes_from_type(r#type);
        }
    }

    fn set_attributes_from_type(&mut self, r#type: eve::Type<'_>) {
        self.group_id = r#type.group_id();
        self.category_id = r#type.category_id();
        self.set_dogma_attributes_from_type(r#type);
        self.set_type_properties_from_type(r#type);
    }

    /* The mutated type holds only what sets it apart from its bases, like its
     * skill requirements; the rest of the dogma attributes come from the base,
     * while type-level properties belong to the mutated type itself. Strip the
     * base's skill requirements before overlaying the mutated type so extra
     * requiredSkill slots on the base do not leak through. */
    fn set_mutated_attributes(
        &mut self,
        info: &impl Info,
        mutation: &Mutation,
        r#type: Option<eve::Type<'_>>,
    ) {
        if let Some(base) = info.get_type(mutation.base) {
            self.set_dogma_attributes_from_type(base);
        }
        for attribute_id in ATTRIBUTE_SKILLS.into_iter().chain(ATTRIBUTE_SKILL_LEVELS) {
            self.attributes.remove(attribute_id);
        }
        if let Some(r#type) = r#type {
            self.set_attributes_from_type(r#type);
        }

        for (attribute_id, value) in &mutation.attributes {
            self.set_attribute(*attribute_id, *value);
        }
    }

    fn set_dogma_attributes_from_type(&mut self, r#type: eve::Type<'_>) {
        if let Some(dogma_attributes) = r#type.dogma_attributes() {
            self.attributes.reserve(dogma_attributes.len() + 4);
            for dogma_attribute in dogma_attributes {
                self.set_attribute(
                    dogma_attribute.attribute_id(),
                    sde_decimal(dogma_attribute.value()),
                );
            }
        }
        if let Some(dogma_attributes) = r#type.dogma_attributes_precise() {
            for dogma_attribute in dogma_attributes {
                self.set_attribute(dogma_attribute.attribute_id(), dogma_attribute.value());
            }
        }
    }

    /* Some attributes of items come from the Type information. */
    fn set_type_properties_from_type(&mut self, r#type: eve::Type<'_>) {
        if let Some(mass) = r#type.mass_f64() {
            self.set_attribute(ATTRIBUTE_MASS_ID, mass);
        }
        if let Some(capacity) = r#type.capacity_f64() {
            self.set_attribute(ATTRIBUTE_CAPACITY_ID, capacity);
        }
        if let Some(volume) = r#type.volume_f64() {
            self.set_attribute(ATTRIBUTE_VOLUME_ID, volume);
        }
        if let Some(radius) = r#type.radius_f64() {
            self.set_attribute(ATTRIBUTE_RADIUS_ID, radius);
        }
    }

    fn set_damage_profile(&mut self, info: &impl Info, profile: DamageProfile) {
        let names = [
            "damageProfileEm",
            "damageProfileExplosive",
            "damageProfileKinetic",
            "damageProfileThermal",
        ];

        for (name, value) in names.iter().zip(normalized(profile)) {
            if let Some(attribute_id) = info.attribute_name_to_id(name) {
                self.set_attribute(attribute_id, value);
            }
        }
    }
}

/* Only the ratio between the four matters, and whoever reads them wants them
 * to add up to one. */
fn normalized(profile: DamageProfile) -> [f64; 4] {
    let total = profile.em + profile.explosive + profile.kinetic + profile.thermal;
    let (profile, total) = if total > 0.0 {
        (profile, total)
    } else {
        (DamageProfile::default(), 1.0)
    };

    [
        profile.em,
        profile.explosive,
        profile.kinetic,
        profile.thermal,
    ]
    .map(|value| value / total)
}

impl PassOne {
    pub fn pass(info: &impl Info, fit: &Fit) -> Objects {
        let mode_type = fit.ship.mode.and_then(|mode| {
            info.get_type(mode)
                .filter(|r#type| r#type.group_id() == GROUP_SHIP_MODIFIERS)
        });
        let mut objects = Objects::new(fit.ship.type_id, mode_type.map(|r#type| r#type.id()));

        objects.ship.set_attributes(info);
        /* Only ships with a bonus that scales with it carry the attribute. */
        if objects
            .ship
            .attributes
            .contains_key(ATTRIBUTE_PILOT_SECURITY_STATUS_ID)
        {
            objects.ship.set_attribute(
                ATTRIBUTE_PILOT_SECURITY_STATUS_ID,
                fit.character.security_status,
            );
        }
        objects
            .ship
            .set_damage_profile(info, fit.environment.damage_profile);
        objects.reactive_hardener = match fit.environment.reactive_hardener {
            ReactiveHardener::DoNotAdapt => None,
            ReactiveHardener::DamageProfile => Some(normalized(fit.environment.damage_profile)),
            ReactiveHardener::Profile(profile) => Some(normalized(profile)),
        };
        if let (Some(mode), Some(mode_type)) = (objects.mode.as_mut(), mode_type) {
            mode.set_attributes_from_type(mode_type);
        }

        objects.char.set_attributes(info);

        /* What is aimed at the fit brings its own values; the type behind it
         * is only read for the category the stacking penalty needs. */
        for projected in &fit.incoming.effects {
            let mut item = Item::new_projected(projected.type_id);
            item.quantity = projected.quantity;

            item.set_type_ids(info);
            for (attribute_id, value) in &projected.attributes {
                item.set_attribute(*attribute_id, *value);
            }

            objects.projected.push(Projected {
                effect_id: projected.effect_id,
                item,
            });
        }

        let mut buffs = fit.incoming.buffs.clone();
        for projected in &objects.projected {
            if projected.item.quantity == 0 {
                continue;
            }
            let Some(effect) = info.get_dogma_effect(projected.effect_id) else {
                continue;
            };
            for buff in effect.buffs().into_iter().flatten() {
                if buff.domain() == eve::BuffDomain::Target {
                    buffs.push(ProjectedBuff {
                        id: buff.buff_id(),
                        value: effect_buff_value(&projected.item, buff),
                    });
                }
            }
        }
        objects.buffs = resolve(info, &buffs);

        objects.skills.reserve(fit.character.skills.len());
        for (skill_id, skill_level) in &fit.character.skills {
            let Some(r#type) = info.get_type(*skill_id) else {
                continue;
            };
            if r#type.category_id() != CATEGORY_SKILL {
                continue;
            }
            let mut skill = Item::new_fake(*skill_id);

            skill.set_attributes_from_type(r#type);
            skill.set_attribute(ATTRIBUTE_SKILL_LEVEL_ID, *skill_level as f64);

            objects.skills.push(skill);
        }

        let attr_spool_multiplier_bonus_id = info.attribute_name_to_id("spoolMultiplierBonus");
        let attr_security_modifier_id = info.attribute_name_to_id("securityModifier");
        let attr_system_modifier_id = info.attribute_name_to_id(match fit.environment.security {
            Security::HighSec => "hiSecModifier",
            Security::LowSec => "lowSecModifier",
            Security::NullSec | Security::Wormhole => "nullSecModifier",
        });

        for fit_item in &fit.items {
            let r#type = info.get_type(fit_item.type_id);
            let mut item = Item::new_fit(fit_item, r#type);

            if item.is_calculated() {
                match &fit_item.mutation {
                    Some(mutation) => item.set_mutated_attributes(info, mutation, r#type),
                    None => {
                        if let Some(r#type) = r#type {
                            item.set_attributes_from_type(r#type);
                        }
                    }
                }
                if let Some(charge) = item.charge.as_mut() {
                    charge.set_attributes(info)
                }

                /* Set as the final value, so it replaces the maximum dogma
                 * would otherwise calculate. */
                if let (Some(Spool::MultiplierBonus(bonus)), Some(attribute_id)) =
                    (fit_item.spool, attr_spool_multiplier_bonus_id)
                {
                    item.add_attribute(attribute_id, bonus, bonus);
                }

                let system_modifier = attr_system_modifier_id
                    .and_then(|attribute_id| item.attributes.get(attribute_id))
                    .map(|attribute| attribute.base_value);
                if let (Some(modifier), Some(attribute_id)) =
                    (system_modifier, attr_security_modifier_id)
                {
                    item.set_attribute(attribute_id, modifier);
                }
            }

            objects.items.push(item);
        }

        objects
    }
}

/* Two sources of the same buff do not add up; the buff says whether the
 * highest or the lowest of them wins. Only the winner is kept: what lost is
 * still in `Fit::incoming` for whoever wants to know. */
fn resolve(info: &impl Info, buffs: &[ProjectedBuff]) -> Vec<ProjectedBuff> {
    let strongest = |buff: &ProjectedBuff| match info
        .get_dbuff_collection(buff.id)
        .map(|collection| collection.aggregate_mode())
    {
        Some(eve::DbuffAggregateMode::Minimum) => buff.value,
        _ => -buff.value,
    };

    let mut buffs: Vec<ProjectedBuff> = buffs
        .iter()
        .filter(|buff| info.get_dbuff_collection(buff.id).is_some())
        .copied()
        .collect();
    buffs.sort_by(|left, right| {
        left.id
            .cmp(&right.id)
            .then(strongest(left).total_cmp(&strongest(right)))
    });

    /* Sorted, so the first of an id is the one that wins. */
    buffs.dedup_by_key(|buff| buff.id);
    buffs
}
