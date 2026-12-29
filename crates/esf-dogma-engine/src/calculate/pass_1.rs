use esf_data::{eve, sde_decimal};

use super::attribute_ids::{
    ATTRIBUTE_CAPACITY_ID, ATTRIBUTE_MASS_ID, ATTRIBUTE_PILOT_SECURITY_STATUS_ID,
    ATTRIBUTE_RADIUS_ID, ATTRIBUTE_SKILL_LEVEL_ID, ATTRIBUTE_SKILL_LEVELS, ATTRIBUTE_SKILLS,
    ATTRIBUTE_VOLUME_ID,
};
use super::item::{Attribute, Item};
use super::outgoing::effect_buff_value;
use super::{CATEGORY_SHIP, CATEGORY_SKILL, GROUP_SHIP_MODIFIERS, Info, Objects, Projected};
use crate::fit::{DamageProfile, Fit, Mutation, ReactiveHardener, Security, Slot, Spool};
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

        /* Collect the type-level properties in ascending attribute id order
         * (4, 38, 161, 162) so they can be merged during the dogma_attributes
         * pass without mid-vector shifts. Type properties win over dogma
         * attributes with the same id. */
        let mut props = [(0i32, 0.0f64); 4];
        let mut prop_len = 0usize;
        if let Some(mass) = r#type.mass_f64() {
            props[prop_len] = (ATTRIBUTE_MASS_ID, mass);
            prop_len += 1;
        }
        if let Some(capacity) = r#type.capacity_f64() {
            props[prop_len] = (ATTRIBUTE_CAPACITY_ID, capacity);
            prop_len += 1;
        }
        if let Some(volume) = r#type.volume_f64() {
            props[prop_len] = (ATTRIBUTE_VOLUME_ID, volume);
            prop_len += 1;
        }
        if let Some(radius) = r#type.radius_f64() {
            props[prop_len] = (ATTRIBUTE_RADIUS_ID, radius);
            prop_len += 1;
        }
        let props = &props[..prop_len];

        let mut prop_idx = 0usize;
        if let Some(dogma_attributes) = r#type.dogma_attributes() {
            self.attributes
                .reserve(dogma_attributes.len() + props.len());
            for dogma_attribute in dogma_attributes {
                let id = dogma_attribute.attribute_id();
                while prop_idx < props.len() && props[prop_idx].0 < id {
                    self.set_attribute(props[prop_idx].0, props[prop_idx].1);
                    prop_idx += 1;
                }
                if prop_idx < props.len() && props[prop_idx].0 == id {
                    self.set_attribute(props[prop_idx].0, props[prop_idx].1);
                    prop_idx += 1;
                } else {
                    self.set_attribute(id, sde_decimal(dogma_attribute.value()));
                }
            }
        } else {
            self.attributes.reserve(props.len());
        }
        for &(id, value) in &props[prop_idx..] {
            self.set_attribute(id, value);
        }

        if let Some(dogma_attributes) = r#type.dogma_attributes_precise() {
            for dogma_attribute in dogma_attributes {
                let id = dogma_attribute.attribute_id();
                if !props.iter().any(|&(prop_id, _)| prop_id == id) {
                    self.set_attribute(id, dogma_attribute.value());
                }
            }
        }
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

        let attr_spool_multiplier_bonus_id = info.attribute_name_to_id("spoolMultiplierBonus");
        let attr_security_modifier_id = info.attribute_name_to_id("securityModifier");
        let attr_system_modifier_id = info.attribute_name_to_id(match fit.environment.security {
            Security::HighSec => "hiSecModifier",
            Security::LowSec => "lowSecModifier",
            Security::NullSec | Security::Wormhole => "nullSecModifier",
        });

        objects.items.reserve(fit.items.len());
        let mut reusable_items: Vec<(i32, usize)> = Vec::new();
        let mut reusable_charges: Vec<(i32, usize)> = Vec::new();
        for (fit_index, fit_item) in fit.items.iter().enumerate() {
            if fit_item.slot == Slot::Cargo {
                objects.items.push(Item::new_fit_ids(fit_item, 0, 0));
                continue;
            }

            /* Reuse already-decoded base attributes from an earlier identical
             * unmutated, unspooled item in the same fit (e.g. grouped guns,
             * damage mods, rigs) to skip redundant flatbuffer reads and
             * sde_decimal conversions. */
            let reusable_idx = fit_item.mutation.is_none().then(|| {
                reusable_items
                    .iter()
                    .find(|&&(type_id, _)| type_id == fit_item.type_id)
                    .map(|&(_, idx)| idx)
            });

            let mut item = if let Some(Some(prev_idx)) = reusable_idx {
                let prev = &objects.items[prev_idx];
                let mut item = Item::new_fit_ids(fit_item, prev.group_id, prev.category_id);
                if item.is_calculated() {
                    item.attributes = prev.attributes.clone_base();
                }
                item
            } else {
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
                    let system_modifier = attr_system_modifier_id
                        .and_then(|attribute_id| item.attributes.get(attribute_id))
                        .map(|attribute| attribute.base_value);
                    if let (Some(modifier), Some(attribute_id)) =
                        (system_modifier, attr_security_modifier_id)
                    {
                        item.set_attribute(attribute_id, modifier);
                    }
                    if fit_item.mutation.is_none() && fit_item.spool.is_none() {
                        reusable_items.push((fit_item.type_id, fit_index));
                    }
                }
                item
            };

            if item.is_calculated() {
                if let Some(charge) = item.charge.as_mut() {
                    let charge_type_id = charge.type_id;
                    if let Some(&(_, prev_idx)) = reusable_charges
                        .iter()
                        .find(|&&(type_id, _)| type_id == charge_type_id)
                    {
                        let prev_charge = objects.items[prev_idx].charge.as_deref().unwrap();
                        charge.group_id = prev_charge.group_id;
                        charge.category_id = prev_charge.category_id;
                        charge.attributes = prev_charge.attributes.clone_base();
                    } else {
                        charge.set_attributes(info);
                        reusable_charges.push((charge_type_id, fit_index));
                    }
                }

                /* Set as the final value, so it replaces the maximum dogma
                 * would otherwise calculate. */
                if let (Some(Spool::MultiplierBonus(bonus)), Some(attribute_id)) =
                    (fit_item.spool, attr_spool_multiplier_bonus_id)
                {
                    item.add_attribute(attribute_id, bonus, bonus);
                }
            }

            objects.items.push(item);
        }

        /* Only materialize skills whose modifiers can reach the hull, character,
         * or a fitted item/charge. Skills are not part of the calculation result,
         * and on a full-skill character ~80%+ of skills never touch the fit. */
        if !fit.character.skills.is_empty() {
            let targets = FitTargets::new(&objects);
            if let Some(skill_index) = info.skill_index() {
                let mut candidates = Vec::with_capacity(64);
                skill_index.collect_affecting_skills(
                    targets.piloted,
                    &targets.ship_groups,
                    &targets.ship_required_skills,
                    &targets.char_required_skills,
                    &targets.owner_required_skills,
                    |attribute_id| objects.ship.attributes.contains_key(attribute_id),
                    &mut candidates,
                );
                objects.skills.reserve(candidates.len());
                let mut skill_cursor = 0usize;
                for skill_id in candidates {
                    let Some(&skill_level) = fit.character.skills.get(&skill_id) else {
                        continue;
                    };
                    let Some(data) = skill_index.skill_data_from(skill_id, &mut skill_cursor)
                    else {
                        continue;
                    };
                    let mut skill = Item::new_fake(skill_id);
                    skill.group_id = data.group_id;
                    skill.category_id = data.category_id;
                    skill.attributes.reserve(data.attributes.len() + 1);
                    let level_value = skill_level as f64;
                    let mut inserted_level = false;
                    for &(attr_id, value) in data.attributes {
                        if !inserted_level && attr_id >= ATTRIBUTE_SKILL_LEVEL_ID {
                            inserted_level = true;
                            if attr_id == ATTRIBUTE_SKILL_LEVEL_ID {
                                skill.set_attribute(ATTRIBUTE_SKILL_LEVEL_ID, level_value);
                                continue;
                            }
                            skill.set_attribute(ATTRIBUTE_SKILL_LEVEL_ID, level_value);
                        }
                        skill.set_attribute(attr_id, value);
                    }
                    if !inserted_level {
                        skill.set_attribute(ATTRIBUTE_SKILL_LEVEL_ID, level_value);
                    }
                    objects.skills.push(skill);
                }
            } else {
                for (skill_id, skill_level) in &fit.character.skills {
                    let Some(r#type) = info.get_type(*skill_id) else {
                        continue;
                    };
                    if r#type.category_id() != CATEGORY_SKILL {
                        continue;
                    }
                    if !targets.skill_can_affect(info, *skill_id, r#type, &objects.ship) {
                        continue;
                    }
                    let mut skill = Item::new_fake(*skill_id);

                    skill.set_attributes_from_type(r#type);
                    skill.set_attribute(ATTRIBUTE_SKILL_LEVEL_ID, *skill_level as f64);

                    objects.skills.push(skill);
                }
            }
        }

        objects
    }
}

/// Summary of the groups and required skills present in a fit, used in Pass 1
/// to skip materializing skills that cannot match any target in Pass 2.
struct FitTargets {
    piloted: bool,
    ship_groups: Vec<i32>,
    ship_required_skills: Vec<i32>,
    char_required_skills: Vec<i32>,
    owner_required_skills: Vec<i32>,
}

fn push_unique(list: &mut Vec<i32>, value: i32) {
    if !list.contains(&value) {
        list.push(value);
    }
}

fn push_required_skills(list: &mut Vec<i32>, item: &Item) {
    for &attribute_skill_id in &ATTRIBUTE_SKILLS {
        if let Some(attribute) = item.attributes.get(attribute_skill_id) {
            push_unique(list, attribute.base_value as i32);
        }
    }
}

impl FitTargets {
    fn new(objects: &Objects) -> FitTargets {
        let piloted = objects.ship.category_id == CATEGORY_SHIP;
        let mut ship_groups = vec![objects.ship.group_id];
        let mut ship_required_skills = Vec::new();
        let mut char_required_skills = Vec::new();
        let mut owner_required_skills = Vec::new();

        for item in &objects.items {
            if item.is_in_ship() {
                push_unique(&mut ship_groups, item.group_id);
                push_required_skills(&mut ship_required_skills, item);
                if let Some(charge) = item.charge.as_deref() {
                    push_unique(&mut ship_groups, charge.group_id);
                    push_required_skills(&mut ship_required_skills, charge);
                }
            }
            if item.is_on_char() {
                push_required_skills(&mut char_required_skills, item);
                if let Some(charge) = item.charge.as_deref() {
                    push_required_skills(&mut char_required_skills, charge);
                }
            }
            if item.is_owner_modifiable() {
                push_required_skills(&mut owner_required_skills, item);
            }
            if let Some(charge) = item.charge.as_deref() {
                push_required_skills(&mut owner_required_skills, charge);
            }
        }

        FitTargets {
            piloted,
            ship_groups,
            ship_required_skills,
            char_required_skills,
            owner_required_skills,
        }
    }

    fn skill_can_affect(
        &self,
        info: &impl Info,
        skill_id: i32,
        r#type: eve::Type<'_>,
        ship: &Item,
    ) -> bool {
        for dogma_effect in r#type.dogma_effects().into_iter().flatten() {
            let Some(effect) = info.get_dogma_effect(dogma_effect.effect_id()) else {
                continue;
            };
            for modifier in effect.modifiers().into_iter().flatten() {
                if modifier.operation() == eve::ModifierOperation(9) {
                    continue;
                }
                let domain = modifier.domain();
                if !self.piloted && domain == eve::ModifierDomain::ShipID {
                    continue;
                }
                let required_skill = || match modifier.skill_type_id() {
                    -1 => skill_id,
                    id => id,
                };
                let matches = match modifier.func() {
                    eve::ModifierFunc::EffectStopper => false,
                    eve::ModifierFunc::ItemModifier => match domain {
                        eve::ModifierDomain::CharID => true,
                        eve::ModifierDomain::ShipID | eve::ModifierDomain::StructureID => ship
                            .attributes
                            .contains_key(modifier.modified_attribute_id()),
                        eve::ModifierDomain::ItemID
                        | eve::ModifierDomain::Target
                        | eve::ModifierDomain::TargetID
                        | eve::ModifierDomain::OtherID => false,
                        _ => true,
                    },
                    eve::ModifierFunc::LocationModifier => matches!(
                        domain,
                        eve::ModifierDomain::ShipID
                            | eve::ModifierDomain::StructureID
                            | eve::ModifierDomain::CharID
                    ),
                    eve::ModifierFunc::LocationGroupModifier => match domain {
                        eve::ModifierDomain::ShipID | eve::ModifierDomain::StructureID => {
                            self.ship_groups.contains(&modifier.group_id())
                        }
                        /* CharID visits character, skills, and on-char items. */
                        eve::ModifierDomain::CharID => true,
                        eve::ModifierDomain::ItemID
                        | eve::ModifierDomain::Target
                        | eve::ModifierDomain::TargetID
                        | eve::ModifierDomain::OtherID => false,
                        _ => true,
                    },
                    eve::ModifierFunc::LocationRequiredSkillModifier => match domain {
                        eve::ModifierDomain::ShipID
                        | eve::ModifierDomain::StructureID
                        | eve::ModifierDomain::ItemID => {
                            self.ship_required_skills.contains(&required_skill())
                        }
                        eve::ModifierDomain::CharID => {
                            self.char_required_skills.contains(&required_skill())
                        }
                        eve::ModifierDomain::Target
                        | eve::ModifierDomain::TargetID
                        | eve::ModifierDomain::OtherID => false,
                        _ => true,
                    },
                    eve::ModifierFunc::OwnerRequiredSkillModifier => match domain {
                        eve::ModifierDomain::ShipID
                        | eve::ModifierDomain::StructureID
                        | eve::ModifierDomain::CharID
                        | eve::ModifierDomain::ItemID => {
                            self.owner_required_skills.contains(&required_skill())
                        }
                        eve::ModifierDomain::Target
                        | eve::ModifierDomain::TargetID
                        | eve::ModifierDomain::OtherID => false,
                        _ => true,
                    },
                    _ => true,
                };
                if matches {
                    return true;
                }
            }
        }
        false
    }
}

/* Two sources of the same buff do not add up; the buff says whether the
 * highest or the lowest of them wins. Only the winner is kept: what lost is
 * still in `Fit::incoming` for whoever wants to know. */
pub(super) fn resolve(info: &impl Info, buffs: &[ProjectedBuff]) -> Vec<ProjectedBuff> {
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
