use std::num::NonZeroI32;

use esf_data::{DogmaEffectMeta, DogmaModifier, eve};

use super::attribute_ids::{
    ATTRIBUTE_CAPACITOR_NEED_ID, ATTRIBUTE_REMOTE_RESISTANCE_ID, ATTRIBUTE_SKILLS,
    ATTRIBUTE_UPGRADE_LOAD_ID,
};
use super::item::{
    Attribute, Effect, EffectCategory, EffectOperator, Item, ItemState, Modifier, NO_EFFECT,
    Object, Origin, PackedObject,
};
use super::pass_3::{EFFECT_ADAPTIVE_ARMOR_HARDENER, EFFECT_ADAPTIVE_SHIELD_HARDENER};
use super::{CATEGORY_SHIP, Info, Objects, Pass};
use crate::fit::Slot;
use crate::projection::ProjectedBuff;

/** Categories of the effect source which are exempt of stacking penalty.
 * Ship (6), Charge (8), Skill (16), Implant (20) and Subsystem (32).
 * Structure (65) is not exempt. */
const EXEMPT_PENALTY_CATEGORY_IDS: [i32; 5] = [6, 8, 16, 20, 32];

pub struct PassTwo {}

#[derive(Debug)]
struct Pass2Effect {
    origin: Origin,
    modifier: Modifier,
    operator: EffectOperator,
    source_quantity: u32,
    target: Object,
    target_attribute_id: i32,
    resistance: Option<NonZeroI32>,
}

fn get_modifier_func(
    func: eve::ModifierFunc,
    skill_type_id: i32,
    group_id: i32,
) -> Option<Modifier> {
    match func {
        eve::ModifierFunc::LocationRequiredSkillModifier => {
            Some(Modifier::LocationRequiredSkillModifier(skill_type_id))
        }
        eve::ModifierFunc::LocationGroupModifier => Some(Modifier::LocationGroupModifier(group_id)),
        eve::ModifierFunc::LocationModifier => Some(Modifier::LocationModifier),
        eve::ModifierFunc::ItemModifier => Some(Modifier::ItemModifier),
        eve::ModifierFunc::OwnerRequiredSkillModifier => {
            Some(Modifier::OwnerRequiredSkillModifier(skill_type_id))
        }
        /* EffectStopper has no effect on the attributes; just on what you can bring online. */
        eve::ModifierFunc::EffectStopper => None,
        func => panic!("Unknown modifier func: {:?}", func),
    }
}

fn get_target_object(domain: eve::ModifierDomain, origin: Object) -> Option<Object> {
    match domain {
        eve::ModifierDomain::ShipID => Some(Object::Ship),
        eve::ModifierDomain::CharID => Some(Object::Char),
        eve::ModifierDomain::OtherID => match origin {
            Object::Item(index) => Some(Object::Charge(index)),
            Object::Charge(index) => Some(Object::Item(index)),
            _ => panic!("Invalid origin for OtherID domain"),
        },
        /* On a structure fit the hull is the structure. */
        eve::ModifierDomain::StructureID => Some(Object::Ship),
        eve::ModifierDomain::ItemID => Some(origin),
        eve::ModifierDomain::TargetID | eve::ModifierDomain::Target => None,
        domain => panic!("Unknown modifier domain: {:?}", domain),
    }
}

fn get_projected_object(domain: eve::ModifierDomain) -> Option<Object> {
    match domain {
        eve::ModifierDomain::ShipID
        | eve::ModifierDomain::StructureID
        | eve::ModifierDomain::TargetID
        | eve::ModifierDomain::Target => Some(Object::Ship),
        eve::ModifierDomain::CharID => Some(Object::Char),
        eve::ModifierDomain::ItemID | eve::ModifierDomain::OtherID => None,
        domain => panic!("Unknown modifier domain: {:?}", domain),
    }
}

fn collect_projected_effects(
    info: &impl Info,
    item: &Item,
    origin: Object,
    effect_id: i32,
    effects: &mut Vec<Pass2Effect>,
) {
    if let Some((meta, modifiers)) = info.get_dogma_effect_meta(effect_id) {
        let category = get_effect_category(meta.effect_category);
        let resistance = get_resistance_id(item, meta.resistance_attribute_id);
        for modifier in modifiers {
            push_projected_modifier(
                origin,
                effect_id,
                category,
                resistance,
                item.quantity,
                *modifier,
                effects,
            );
        }
        return;
    }

    let Some(effect) = info.get_dogma_effect(effect_id) else {
        return;
    };
    let category = get_effect_category(effect.effect_category());
    let resistance = get_resistance_id(item, effect.resistance_attribute_id());

    for modifier in effect.modifiers().into_iter().flatten() {
        push_projected_modifier(
            origin,
            effect_id,
            category,
            resistance,
            item.quantity,
            DogmaModifier {
                domain: modifier.domain(),
                func: modifier.func(),
                operation: modifier.operation(),
                skill_type_id: modifier.skill_type_id(),
                group_id: modifier.group_id(),
                modifying_attribute_id: modifier.modifying_attribute_id(),
                modified_attribute_id: modifier.modified_attribute_id(),
            },
            effects,
        );
    }
}

fn push_projected_modifier(
    origin: Object,
    effect_id: i32,
    category: EffectCategory,
    resistance: Option<NonZeroI32>,
    source_quantity: u32,
    modifier: DogmaModifier,
    effects: &mut Vec<Pass2Effect>,
) {
    let Some(target) = get_projected_object(modifier.domain) else {
        return;
    };
    let Some(effect_modifier) =
        get_modifier_func(modifier.func, modifier.skill_type_id, modifier.group_id)
    else {
        return;
    };
    let Some(operator) = get_effect_operator(modifier.operation) else {
        return;
    };

    effects.push(Pass2Effect {
        origin: Origin::Effect {
            effect_id,
            source: PackedObject::from_object(origin),
            source_category: category,
            attribute_id: modifier.modifying_attribute_id,
        },
        modifier: effect_modifier,
        operator,
        source_quantity,
        target,
        target_attribute_id: modifier.modified_attribute_id,
        resistance,
    });
}

fn get_resistance_id(item: &Item, effect_resistance_id: i32) -> Option<NonZeroI32> {
    let named = item
        .attributes
        .get(ATTRIBUTE_REMOTE_RESISTANCE_ID)
        .map_or(0, |attribute| attribute.base_value as i32);

    NonZeroI32::new(if named != 0 {
        named
    } else {
        effect_resistance_id
    })
}

fn for_each_in_location(
    objects: &mut Objects,
    location: Object,
    ship_items: &[u32],
    char_items: &[u32],
    mut apply: impl FnMut(Object, &mut Item, &mut Vec<Effect>),
) {
    let arena = &mut objects.effects;
    match location {
        Object::Ship => {
            apply(Object::Ship, &mut objects.ship, arena);

            for &index in ship_items {
                let item = &mut objects.items[index as usize];
                apply(Object::Item(index), item, arena);

                if let Some(charge) = &mut item.charge {
                    apply(Object::Charge(index), charge, arena);
                }
            }
        }
        Object::Char => {
            apply(Object::Char, &mut objects.char, arena);
            for (index, skill) in objects.skills.iter_mut().enumerate() {
                apply(Object::Skill(index as u32), skill, arena);
            }
            for &index in char_items {
                let item = &mut objects.items[index as usize];
                apply(Object::Item(index), item, arena);
            }
        }
        Object::Mode => {
            if let Some(mode) = objects.mode.as_mut() {
                apply(location, mode, arena);
            }
        }
        Object::Item(index) => apply(location, &mut objects.items[index as usize], arena),
        Object::Charge(index) => {
            if let Some(charge) = objects.items[index as usize].charge.as_deref_mut() {
                apply(location, charge, arena);
            }
        }
        Object::Skill(index) => apply(location, &mut objects.skills[index as usize], arena),
        Object::Projected(index) => {
            apply(location, &mut objects.projected[index as usize].item, arena)
        }
    }
}

pub(super) fn get_effect_category(category: eve::EffectCategory) -> EffectCategory {
    match category {
        eve::EffectCategory::Passive => EffectCategory::Passive,
        eve::EffectCategory::Active => EffectCategory::Active,
        eve::EffectCategory::Target => EffectCategory::Target,
        eve::EffectCategory::Area => EffectCategory::Area,
        eve::EffectCategory::Online => EffectCategory::Online,
        eve::EffectCategory::Overload => EffectCategory::Overload,
        eve::EffectCategory::Dungeon => EffectCategory::Dungeon,
        eve::EffectCategory::System => EffectCategory::System,
        category => panic!("Unknown effect category: {:?}", category),
    }
}

fn get_effect_operator(operation: eve::ModifierOperation) -> Option<EffectOperator> {
    match operation {
        eve::ModifierOperation::PreAssign => Some(EffectOperator::PreAssign),
        eve::ModifierOperation::PreMul => Some(EffectOperator::PreMul),
        eve::ModifierOperation::PreDiv => Some(EffectOperator::PreDiv),
        eve::ModifierOperation::ModAdd => Some(EffectOperator::ModAdd),
        eve::ModifierOperation::ModSub => Some(EffectOperator::ModSub),
        eve::ModifierOperation::PostMul => Some(EffectOperator::PostMul),
        eve::ModifierOperation::PostDiv => Some(EffectOperator::PostDiv),
        eve::ModifierOperation::PostPercent => Some(EffectOperator::PostPercent),
        eve::ModifierOperation::PostAssign => Some(EffectOperator::PostAssign),
        /* Operator 9 calculates Skill Level based on Skill Points; irrelevant
         * for fits. It has no name in the schema, so match on the raw value. */
        eve::ModifierOperation(9) => None,
        eve::ModifierOperation::Unset => panic!("Effect operation is not set"),
        operation => panic!("Unknown effect operation: {:?}", operation),
    }
}

/* A buff carries no effects: its collection names the attributes it changes,
 * on whom and with what operation, and the buff itself holds the strength. It
 * lands on the ship, the same as a modifier with the ship domain. */
fn collect_buff_effects(info: &impl Info, buffs: &[ProjectedBuff], effects: &mut Vec<Pass2Effect>) {
    for (buff_index, buff) in buffs.iter().enumerate() {
        let Some(collection) = info.get_dbuff_collection(buff.id) else {
            continue;
        };
        let Some(operator) = get_effect_operator(collection.operation()) else {
            continue;
        };

        for modifier in collection.modifiers().into_iter().flatten() {
            let effect_modifier = get_modifier_func(
                modifier.func(),
                modifier.skill_type_id(),
                modifier.group_id(),
            );
            let Some(effect_modifier) = effect_modifier else {
                continue;
            };

            effects.push(Pass2Effect {
                origin: Origin::Buff {
                    index: buff_index as u32,
                },
                modifier: effect_modifier,
                operator,
                source_quantity: 1,
                target: Object::Ship,
                target_attribute_id: modifier.modified_attribute_id(),
                resistance: None,
            });
        }
    }
}

fn same_modifier_source(left: Origin, right: Origin) -> bool {
    match (left, right) {
        (
            Origin::Effect {
                source: left_source,
                attribute_id: left_attribute,
                ..
            },
            Origin::Effect {
                source: right_source,
                attribute_id: right_attribute,
                ..
            },
        ) => left_source == right_source && left_attribute == right_attribute,
        (Origin::Buff { index: left_index }, Origin::Buff { index: right_index }) => {
            left_index == right_index
        }
        _ => false,
    }
}

#[derive(Default)]
struct RequiredSkills {
    ids: [i32; ATTRIBUTE_SKILLS.len()],
    len: u8,
}

impl RequiredSkills {
    fn as_slice(&self) -> &[i32] {
        &self.ids[..usize::from(self.len)]
    }
}

impl Item {
    fn required_skills(&self) -> RequiredSkills {
        let mut required = RequiredSkills::default();
        for &attribute_skill_id in &ATTRIBUTE_SKILLS {
            if let Some(attribute) = self.attributes.get(attribute_skill_id) {
                required.ids[usize::from(required.len)] = attribute.base_value as i32;
                required.len += 1;
            }
        }
        required
    }

    fn owns_attribute(&self, attribute_id: i32) -> bool {
        self.attributes
            .get(attribute_id)
            .is_some_and(Attribute::is_owned)
    }

    #[allow(clippy::too_many_arguments)]
    fn add_effect(
        &mut self,
        info: &impl Info,
        arena: &mut Vec<Effect>,
        target: Object,
        attribute_id: i32,
        source_category_id: i32,
        from_char: bool,
        effect: &Pass2Effect,
    ) {
        /* Skill and implant modifiers targeting the ship or its items (modules,
         * charges, drones, fighters) are grouped per target selector in Pass 3,
         * so Pass 2 keeps distinct selectors separate rather than collapsing
         * them early. Character-domain targets (the character, skills,
         * implants, boosters) apply directly without selector grouping. */
        let selector =
            (from_char && !self.is_on_char() && !matches!(target, Object::Char | Object::Skill(_)))
                .then_some(effect.modifier);

        let mut meta = None;
        let attribute = self.attributes.or_insert_with(attribute_id, || {
            let dogma_attr = info.get_dogma_attribute_meta(attribute_id);
            meta = dogma_attr;
            Attribute::unowned(dogma_attr.map_or(0.0, |attr| attr.default_value))
        });

        /* Deduplicate incoming modifiers per operator by source attribute (and
         * target selector for skills and implants), so the same entry applies
         * at most once. When two effects on the same source share a key, keep
         * the one that runs at the lowest item state. Walking to the end also
         * yields the tail index for O(1) append in insertion order. */
        let mut prev = NO_EFFECT;
        let mut cur = attribute.effects_head();
        while cur != NO_EFFECT {
            let existing = &mut arena[cur as usize];
            if existing.operator == effect.operator
                && existing.selector == selector
                && same_modifier_source(existing.origin, effect.origin)
            {
                if let (
                    Origin::Effect {
                        source_category: existing_category,
                        ..
                    },
                    Origin::Effect {
                        source_category: new_category,
                        ..
                    },
                ) = (existing.origin, effect.origin)
                    && new_category.min_state() < existing_category.min_state()
                {
                    existing.origin = effect.origin;
                }
                return;
            }
            prev = cur;
            cur = existing.next;
        }

        /* Penalties only count when an attribute is not stackable and when the item is not in an exempt category. */
        let penalty = !EXEMPT_PENALTY_CATEGORY_IDS.contains(&source_category_id)
            && !meta
                .or_else(|| info.get_dogma_attribute_meta(attribute_id))
                .is_some_and(|attr| attr.stackable);

        let target_packed = PackedObject::from_object(target);
        let new_index = arena.len() as u32;
        assert!(new_index < NO_EFFECT, "effect arena overflow");
        arena.push(Effect {
            origin: effect.origin,
            operator: effect.operator,
            selector,
            penalty,
            /* A stack bonuses others once per item, but itself only once. */
            quantity: match effect.origin {
                Origin::Effect { source, .. } if source == target_packed => 1,
                _ => effect.source_quantity,
            },
            resistance: effect.resistance,
            next: NO_EFFECT,
        });
        if prev == NO_EFFECT {
            attribute.set_effects_head(new_index);
        } else {
            arena[prev as usize].next = new_index;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_effect_meta(
        &mut self,
        origin: Object,
        effect_id: i32,
        is_default: bool,
        is_rig: bool,
        skip_ship_domain: bool,
        meta: DogmaEffectMeta,
        modifiers: &[DogmaModifier],
        effects: &mut Vec<Pass2Effect>,
    ) {
        let category = match get_effect_category(meta.effect_category) {
            /* A rig can be taken offline; then it does nothing. */
            EffectCategory::Passive if is_rig => EffectCategory::Online,
            category => category,
        };

        /* Find the highest state an item can be in. */
        if let Some(state) = category.required_state() {
            self.max_state = self.max_state.max(state);
        }

        /* Every non-passive effect of a fighter is an ability, and the fit picks which run. */
        if self.is_fighter() && category != EffectCategory::Passive {
            let used = match &self.fighter_abilities {
                Some(abilities) => abilities.contains(&effect_id),
                None => is_default,
            };
            if !used {
                return;
            }
        }

        if meta.fitting_usage_chance_attribute_id != 0
            && !self.booster_side_effects.contains(&effect_id)
        {
            return;
        }

        if meta.has_buffs || meta.aims_at_target {
            self.has_outgoing_effects = true;
        }

        for modifier in modifiers {
            self.push_modifier(
                origin,
                effect_id,
                category,
                is_rig,
                skip_ship_domain,
                *modifier,
                effects,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn push_modifier(
        &self,
        origin: Object,
        effect_id: i32,
        category: EffectCategory,
        is_rig: bool,
        skip_ship_domain: bool,
        modifier: DogmaModifier,
        effects: &mut Vec<Pass2Effect>,
    ) {
        let Some(effect_modifier) =
            get_modifier_func(modifier.func, modifier.skill_type_id, modifier.group_id)
        else {
            return;
        };

        let Some(operator) = get_effect_operator(modifier.operation) else {
            return;
        };

        /* Passive effects on a module do not apply to its charge, and OtherID needs a charge. */
        if matches!(origin, Object::Item(_))
            && modifier.domain == eve::ModifierDomain::OtherID
            && (self.charge.is_none() || category == EffectCategory::Passive)
        {
            return;
        }

        if skip_ship_domain && modifier.domain == eve::ModifierDomain::ShipID {
            return;
        }

        let Some(target) = get_target_object(modifier.domain, origin) else {
            return;
        };

        /* An offline rig still takes up calibration. */
        let source_category =
            if is_rig && modifier.modified_attribute_id == ATTRIBUTE_UPGRADE_LOAD_ID {
                EffectCategory::Passive
            } else {
                category
            };

        effects.push(Pass2Effect {
            origin: Origin::Effect {
                effect_id,
                source: PackedObject::from_object(origin),
                source_category,
                attribute_id: modifier.modifying_attribute_id,
            },
            modifier: effect_modifier,
            operator,
            source_quantity: self.quantity,
            target,
            target_attribute_id: modifier.modified_attribute_id,
            resistance: None,
        });
    }

    fn finalize_states(&mut self) {
        /* Any module that has a capacitorNeed, can be activated. */
        if self.attributes.contains_key(ATTRIBUTE_CAPACITOR_NEED_ID)
            && self.max_state < ItemState::Active
        {
            self.max_state = ItemState::Active;
        }

        /* A subsystem is always online. */
        if matches!(self.slot, Some(Slot::Subsystem(_))) {
            self.max_state = ItemState::Online;
            self.state = ItemState::Online;
        }

        if self.state > self.max_state {
            self.state = self.max_state;
        }
    }

    fn collect_skill_effects(
        &mut self,
        info: &impl Info,
        origin: Object,
        skip_ship_domain: bool,
        effects: &mut Vec<Pass2Effect>,
    ) {
        if let Some(skill_data) = info
            .skill_index()
            .and_then(|index| index.skill_data(self.type_id))
        {
            for &effect_id in skill_data.effect_ids {
                if let Some((meta, modifiers)) = info.get_dogma_effect_meta(effect_id) {
                    self.collect_effect_meta(
                        origin,
                        effect_id,
                        false,
                        false,
                        skip_ship_domain,
                        meta,
                        modifiers,
                        effects,
                    );
                } else if let Some(type_dogma_effect) = info.get_dogma_effect(effect_id) {
                    self.collect_effect_table(
                        origin,
                        effect_id,
                        false,
                        false,
                        skip_ship_domain,
                        type_dogma_effect,
                        effects,
                    );
                }
            }
            self.finalize_states();
            return;
        }
        self.collect_effects(info, origin, skip_ship_domain, effects, None);
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_effect_table(
        &mut self,
        origin: Object,
        effect_id: i32,
        is_default: bool,
        is_rig: bool,
        skip_ship_domain: bool,
        type_dogma_effect: eve::DogmaEffect<'_>,
        effects: &mut Vec<Pass2Effect>,
    ) {
        let category = match get_effect_category(type_dogma_effect.effect_category()) {
            /* A rig can be taken offline; then it does nothing. */
            EffectCategory::Passive if is_rig => EffectCategory::Online,
            category => category,
        };

        /* Find the highest state an item can be in. */
        if let Some(state) = category.required_state() {
            self.max_state = self.max_state.max(state);
        }

        /* Every non-passive effect of a fighter is an ability, and the fit picks which run. */
        if self.is_fighter() && category != EffectCategory::Passive {
            let used = match &self.fighter_abilities {
                Some(abilities) => abilities.contains(&effect_id),
                None => is_default,
            };
            if !used {
                return;
            }
        }

        if type_dogma_effect.fitting_usage_chance_attribute_id() != 0
            && !self.booster_side_effects.contains(&effect_id)
        {
            return;
        }

        let mut has_outgoing = type_dogma_effect
            .buffs()
            .is_some_and(|buffs| !buffs.is_empty());

        let modifiers = type_dogma_effect
            .modifiers()
            .filter(|modifiers| !modifiers.is_empty());

        if let Some(modifiers) = modifiers {
            for modifier in modifiers {
                if matches!(
                    modifier.domain(),
                    eve::ModifierDomain::Target | eve::ModifierDomain::TargetID
                ) {
                    has_outgoing = true;
                }
                self.push_modifier(
                    origin,
                    effect_id,
                    category,
                    is_rig,
                    skip_ship_domain,
                    DogmaModifier {
                        domain: modifier.domain(),
                        func: modifier.func(),
                        operation: modifier.operation(),
                        skill_type_id: modifier.skill_type_id(),
                        group_id: modifier.group_id(),
                        modifying_attribute_id: modifier.modifying_attribute_id(),
                        modified_attribute_id: modifier.modified_attribute_id(),
                    },
                    effects,
                );
            }
        }

        if has_outgoing {
            self.has_outgoing_effects = true;
        }
    }

    fn collect_effects(
        &mut self,
        info: &impl Info,
        origin: Object,
        skip_ship_domain: bool,
        effects: &mut Vec<Pass2Effect>,
        reactive_flags: Option<&mut (bool, bool)>,
    ) {
        let is_rig = matches!(self.slot, Some(Slot::Rig(_)));
        let mut reactive_flags = reactive_flags;

        for dogma_effect in info.get_dogma_effects(self.type_id).into_iter().flatten() {
            let effect_id = dogma_effect.effect_id();
            if let Some(flags) = reactive_flags.as_deref_mut() {
                if effect_id == EFFECT_ADAPTIVE_ARMOR_HARDENER {
                    flags.0 = true;
                } else if effect_id == EFFECT_ADAPTIVE_SHIELD_HARDENER {
                    flags.1 = true;
                }
            }
            if let Some((meta, modifiers)) = info.get_dogma_effect_meta(effect_id) {
                self.collect_effect_meta(
                    origin,
                    effect_id,
                    dogma_effect.is_default(),
                    is_rig,
                    skip_ship_domain,
                    meta,
                    modifiers,
                    effects,
                );
            } else if let Some(type_dogma_effect) = info.get_dogma_effect(effect_id) {
                self.collect_effect_table(
                    origin,
                    effect_id,
                    dogma_effect.is_default(),
                    is_rig,
                    skip_ship_domain,
                    type_dogma_effect,
                    effects,
                );
            }
        }

        self.finalize_states();
    }
}

impl Pass for PassTwo {
    fn pass(info: &impl Info, objects: &mut Objects) {
        let mut effects = Vec::with_capacity(256);

        /* Collect all the effects in a single list. */
        objects
            .ship
            .collect_effects(info, Object::Ship, false, &mut effects, None);
        if let Some(mode) = &mut objects.mode {
            mode.collect_effects(info, Object::Mode, false, &mut effects, None);
        }
        objects
            .char
            .collect_effects(info, Object::Char, false, &mut effects, None);

        /* Only a ship is the pilot's: implants and boosters plug into the
         * pilot, and skills reach the hull via the ship domain. A structure
         * has its own skills, via the structure domain; a container or
         * deployable none. */
        let piloted = objects.ship.category_id == CATEGORY_SHIP;

        /* Collect skills before items so character skills consistently precede
         * implants, boosters, rigs, and modules. */
        for (index, skill) in objects.skills.iter_mut().enumerate() {
            skill.collect_skill_effects(info, Object::Skill(index as u32), !piloted, &mut effects);
        }
        let mut reactive_flags = (false, false);
        for (index, item) in objects.items.iter_mut().enumerate() {
            if !piloted && item.is_on_char() {
                item.state = ItemState::Passive;
                continue;
            }
            if !item.is_calculated() {
                continue;
            }

            let index = index as u32;
            item.collect_effects(
                info,
                Object::Item(index),
                false,
                &mut effects,
                Some(&mut reactive_flags),
            );
            if let Some(charge) = &mut item.charge {
                charge.collect_effects(info, Object::Charge(index), false, &mut effects, None);
            }
        }
        objects.has_reactive_armor = reactive_flags.0;
        objects.has_reactive_shield = reactive_flags.1;

        /* Projected effects and buffs arrive after skills and fitted items, so
         * they cannot create unowned attributes on the hull or items before
         * skills and fitted items check attribute ownership. */
        for (index, projected) in objects.projected.iter().enumerate() {
            collect_projected_effects(
                info,
                &projected.item,
                Object::Projected(index as u32),
                projected.effect_id,
                &mut effects,
            );
        }
        objects.effects.reserve(effects.len());
        apply_effects(info, objects, effects);
        objects.base_effects_len = objects.effects.len() as u32;
        if !objects.buffs.is_empty() {
            apply_buffs(info, objects);
        }
    }
}

pub(super) fn apply_buffs(info: &impl Info, objects: &mut Objects) {
    let mut effects = Vec::new();
    collect_buff_effects(info, &objects.buffs, &mut effects);
    apply_effects(info, objects, effects);
}

fn matching_targets(table: &[(i32, PackedObject)], key: i32) -> &[(i32, PackedObject)] {
    let start = table.partition_point(|&(entry_key, _)| entry_key < key);
    let rest = &table[start..];
    let count = rest
        .iter()
        .take_while(|&&(entry_key, _)| entry_key == key)
        .count();
    &rest[..count]
}

fn apply_effects(info: &impl Info, objects: &mut Objects, effects: Vec<Pass2Effect>) {
    let mut need_ship_loc = false;
    let mut need_char_loc = false;
    let mut need_ship_group = false;
    let mut need_char_group = false;
    let mut need_ship_skill = false;
    let mut need_char_skill = false;
    let mut need_owner_skill = false;

    for effect in &effects {
        match effect.modifier {
            Modifier::ItemModifier => {}
            Modifier::LocationModifier => match effect.target {
                Object::Ship => need_ship_loc = true,
                Object::Char => need_char_loc = true,
                _ => {}
            },
            Modifier::LocationGroupModifier(_) => match effect.target {
                Object::Ship => need_ship_group = true,
                Object::Char => need_char_group = true,
                _ => {}
            },
            Modifier::LocationRequiredSkillModifier(_) => {
                if effect.target == Object::Char {
                    need_char_skill = true;
                } else {
                    need_ship_skill = true;
                }
            }
            Modifier::OwnerRequiredSkillModifier(_) => {
                need_owner_skill = true;
            }
        }
    }

    let item_hint = objects.items.len().min(32);
    let mut ship_items: Vec<u32> = if need_ship_loc {
        Vec::with_capacity(item_hint)
    } else {
        Vec::new()
    };
    let mut char_items: Vec<u32> = Vec::new();
    let mut ship_by_group: Vec<(i32, PackedObject)> = if need_ship_group {
        Vec::with_capacity(item_hint + 1)
    } else {
        Vec::new()
    };
    let mut char_by_group: Vec<(i32, PackedObject)> = Vec::new();
    let mut ship_by_skill: Vec<(i32, PackedObject)> = if need_ship_skill {
        Vec::with_capacity(item_hint * 2)
    } else {
        Vec::new()
    };
    let mut char_by_skill: Vec<(i32, PackedObject)> = Vec::new();
    let mut owner_by_skill: Vec<(i32, PackedObject)> = if need_owner_skill {
        Vec::with_capacity(16)
    } else {
        Vec::new()
    };

    if need_ship_group {
        ship_by_group.push((
            objects.ship.group_id,
            PackedObject::from_object(Object::Ship),
        ));
    }
    if need_char_group {
        char_by_group.reserve(1 + objects.skills.len());
        char_by_group.push((
            objects.char.group_id,
            PackedObject::from_object(Object::Char),
        ));
        for (index, skill) in objects.skills.iter().enumerate() {
            char_by_group.push((
                skill.group_id,
                PackedObject::from_object(Object::Skill(index as u32)),
            ));
        }
    }

    for (index, item) in objects.items.iter().enumerate() {
        let index = index as u32;
        let in_ship = item.is_in_ship();
        let on_char = item.is_on_char();
        let owner_mod = item.is_owner_modifiable();

        if in_ship {
            if need_ship_loc {
                ship_items.push(index);
            }
            if need_ship_group {
                ship_by_group.push((
                    item.group_id,
                    PackedObject::from_object(Object::Item(index)),
                ));
                if let Some(charge) = item.charge.as_deref() {
                    ship_by_group.push((
                        charge.group_id,
                        PackedObject::from_object(Object::Charge(index)),
                    ));
                }
            }
            if need_ship_skill {
                let target = PackedObject::from_object(Object::Item(index));
                for &skill_id in item.required_skills().as_slice() {
                    ship_by_skill.push((skill_id, target));
                }
            }
        }

        if on_char {
            if need_char_loc {
                char_items.push(index);
            }
            if need_char_group {
                char_by_group.push((
                    item.group_id,
                    PackedObject::from_object(Object::Item(index)),
                ));
            }
            if need_char_skill {
                let target = PackedObject::from_object(Object::Item(index));
                for &skill_id in item.required_skills().as_slice() {
                    char_by_skill.push((skill_id, target));
                }
            }
        }

        if owner_mod && need_owner_skill {
            let target = PackedObject::from_object(Object::Item(index));
            for &skill_id in item.required_skills().as_slice() {
                owner_by_skill.push((skill_id, target));
            }
        }

        if let Some(charge) = item.charge.as_deref() {
            let add_ship = in_ship && need_ship_skill;
            let add_char = on_char && need_char_skill;
            if add_ship || add_char || need_owner_skill {
                let target = PackedObject::from_object(Object::Charge(index));
                let charge_skills = charge.required_skills();
                for &skill_id in charge_skills.as_slice() {
                    if add_ship {
                        ship_by_skill.push((skill_id, target));
                    }
                    if add_char {
                        char_by_skill.push((skill_id, target));
                    }
                    if need_owner_skill {
                        owner_by_skill.push((skill_id, target));
                    }
                }
            }
        }
    }

    if need_ship_group {
        ship_by_group.sort_unstable();
    }
    if need_char_group {
        char_by_group.sort_unstable();
    }
    if need_ship_skill {
        ship_by_skill.sort_unstable();
        ship_by_skill.dedup();
    }
    if need_char_skill {
        char_by_skill.sort_unstable();
        char_by_skill.dedup();
    }
    if need_owner_skill {
        owner_by_skill.sort_unstable();
        owner_by_skill.dedup();
    }

    /* Depending on the modifier, move the effects to the correct attribute. */
    for mut effect in effects {
        let (source_type_id, category_id, from_char) = match effect.origin {
            Origin::Effect { source, .. } => {
                let source = source.to_object();
                let source_item = objects.get(source).unwrap();
                let from_char = matches!(source, Object::Skill(_)) || source_item.is_implant();
                (source_item.type_id, source_item.category_id, from_char)
            }
            /* A buff has no object behind it: it is never a skill or
             * implant, and never exempt from the stacking penalty. */
            Origin::Buff { .. } => (0, 0, false),
        };

        /* Some skills apply on -1, indicating they should apply on anything that uses that skill. */
        if let Modifier::OwnerRequiredSkillModifier(skill_type_id)
        | Modifier::LocationRequiredSkillModifier(skill_type_id) = &mut effect.modifier
            && *skill_type_id == -1
        {
            *skill_type_id = source_type_id;
        }

        match effect.modifier {
            Modifier::ItemModifier => {
                let is_skill_to_ship = matches!(
                    effect.origin,
                    Origin::Effect { source, .. } if matches!(source.to_object(), Object::Skill(_))
                ) && effect.target == Object::Ship;

                let (target, arena) = objects.get_mut_with_effects(effect.target);

                /* Skills broadcast their ship bonuses to the hull even when
                 * the ship does not carry that attribute; only apply them
                 * when the hull actually has it. */
                if is_skill_to_ship && !target.owns_attribute(effect.target_attribute_id) {
                    continue;
                }

                target.add_effect(
                    info,
                    arena,
                    effect.target,
                    effect.target_attribute_id,
                    category_id,
                    from_char,
                    &effect,
                );
            }
            Modifier::LocationModifier => {
                for_each_in_location(
                    objects,
                    effect.target,
                    &ship_items,
                    &char_items,
                    |target, item, arena| {
                        if item.owns_attribute(effect.target_attribute_id) {
                            item.add_effect(
                                info,
                                arena,
                                target,
                                effect.target_attribute_id,
                                category_id,
                                from_char,
                                &effect,
                            );
                        }
                    },
                );
            }
            Modifier::LocationGroupModifier(group_id) => match effect.target {
                Object::Ship => {
                    for &(_, packed) in matching_targets(&ship_by_group, group_id) {
                        let target = packed.to_object();
                        let (item, arena) = objects.get_mut_with_effects(target);
                        item.add_effect(
                            info,
                            arena,
                            target,
                            effect.target_attribute_id,
                            category_id,
                            from_char,
                            &effect,
                        );
                    }
                }
                Object::Char => {
                    for &(_, packed) in matching_targets(&char_by_group, group_id) {
                        let target = packed.to_object();
                        let (item, arena) = objects.get_mut_with_effects(target);
                        item.add_effect(
                            info,
                            arena,
                            target,
                            effect.target_attribute_id,
                            category_id,
                            from_char,
                            &effect,
                        );
                    }
                }
                other => {
                    for_each_in_location(
                        objects,
                        other,
                        &ship_items,
                        &char_items,
                        |target, item, arena| {
                            if item.group_id == group_id {
                                item.add_effect(
                                    info,
                                    arena,
                                    target,
                                    effect.target_attribute_id,
                                    category_id,
                                    from_char,
                                    &effect,
                                );
                            }
                        },
                    );
                }
            },
            Modifier::OwnerRequiredSkillModifier(skill_type_id)
            | Modifier::LocationRequiredSkillModifier(skill_type_id) => {
                let table: &[(i32, PackedObject)] =
                    if matches!(effect.modifier, Modifier::OwnerRequiredSkillModifier(_)) {
                        &owner_by_skill
                    } else if effect.target == Object::Char {
                        &char_by_skill
                    } else {
                        &ship_by_skill
                    };

                for &(_, packed) in matching_targets(table, skill_type_id) {
                    let target = packed.to_object();
                    let (item, arena) = objects.get_mut_with_effects(target);
                    if item.owns_attribute(effect.target_attribute_id) {
                        item.add_effect(
                            info,
                            arena,
                            target,
                            effect.target_attribute_id,
                            category_id,
                            from_char,
                            &effect,
                        );
                    }
                }
            }
        }
    }
}
