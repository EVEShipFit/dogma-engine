use super::{Sde, eve};
use crate::sde_decimal;

const CATEGORY_SKILL: i32 = 16;

const ATTRIBUTE_MASS_ID: i32 = 4;
const ATTRIBUTE_CAPACITY_ID: i32 = 38;
const ATTRIBUTE_VOLUME_ID: i32 = 161;
const ATTRIBUTE_RADIUS_ID: i32 = 162;

/// One pre-decoded modifier belonging to a skill's dogma effect, with
/// `skill_type_id == -1` already resolved to the owning skill's type id.
#[derive(Debug, Clone, Copy)]
pub struct SkillModifier {
    /// The dogma effect carrying this modifier.
    pub effect_id: i32,
    /// The effect's category.
    pub effect_category: eve::EffectCategory,
    /// Domain the modifier targets.
    pub domain: eve::ModifierDomain,
    /// How the modifier selects targets.
    pub func: eve::ModifierFunc,
    /// Arithmetic operation applied by the modifier.
    pub operation: eve::ModifierOperation,
    /// Required skill type id (already resolved when the SDE stores `-1`).
    pub skill_type_id: i32,
    /// Target group id for `LocationGroupModifier`.
    pub group_id: i32,
    /// Attribute on the skill providing the modifier strength.
    pub modifying_attribute_id: i32,
    /// Attribute on the target being modified.
    pub modified_attribute_id: i32,
}

/// Pre-decoded attributes, effect ids, and modifiers for one skill type.
#[derive(Debug, Clone, Copy)]
pub struct SkillData<'a> {
    /// The skill's group id.
    pub group_id: i32,
    /// The skill's category id (`16`).
    pub category_id: i32,
    /// Starting `(attribute_id, value)` pairs sorted by ascending attribute id,
    /// already merged with precise overrides and type properties.
    pub attributes: &'a [(i32, f64)],
    /// Effect ids carried by this skill.
    pub effect_ids: &'a [i32],
    /// Pre-decoded modifiers across all applicable effects of this skill.
    pub modifiers: &'a [SkillModifier],
}

#[derive(Clone, Copy)]
struct SkillMeta {
    group_id: i32,
    attrs_start: u32,
    attrs_len: u16,
    effects_start: u16,
    effects_len: u8,
    modifiers_start: u32,
    modifiers_len: u16,
}

const REQUIRED_SKILL_ATTRS: [(&str, &str); 6] = [
    ("requiredSkill1", "requiredSkill1Level"),
    ("requiredSkill2", "requiredSkill2Level"),
    ("requiredSkill3", "requiredSkill3Level"),
    ("requiredSkill4", "requiredSkill4Level"),
    ("requiredSkill5", "requiredSkill5Level"),
    ("requiredSkill6", "requiredSkill6Level"),
];

/// Pre-indexed skill modifier targets and prerequisite tables built lazily
/// from [`Sde`].
///
/// Lets the dogma engine find which skills can affect a fit without walking
/// every skill in `Character::skills` through the flatbuffer on every
/// calculation.
pub struct SkillIndex {
    always: Vec<i32>,
    always_when_piloted: Vec<i32>,
    by_ship_attr: Vec<(i32, i32)>,
    by_ship_attr_piloted: Vec<(i32, i32)>,
    by_ship_group: Vec<(i32, i32)>,
    by_ship_group_piloted: Vec<(i32, i32)>,
    by_ship_req_skill: Vec<(i32, i32)>,
    by_ship_req_skill_piloted: Vec<(i32, i32)>,
    by_char_req_skill: Vec<(i32, i32)>,
    by_owner_req_skill: Vec<(i32, i32)>,
    by_owner_req_skill_piloted: Vec<(i32, i32)>,
    /// Sorted skill type ids for O(log N) membership and prerequisite lookup.
    skill_ids: Vec<i32>,
    /// `(start, len)` into `prereq_entries` parallel to `skill_ids`.
    prereq_spans: Vec<(u16, u8)>,
    prereq_entries: Vec<(i32, u8)>,
    /// Pre-decoded skill metadata parallel to `skill_ids`.
    skill_meta: Vec<SkillMeta>,
    /// Flat sorted `(attribute_id, value)` table for all skills.
    skill_attrs: Vec<(i32, f64)>,
    /// Flat effect id table for all skills.
    skill_effect_ids: Vec<i32>,
    /// Flat pre-decoded modifier table for all skills.
    skill_modifiers: Vec<SkillModifier>,
}

fn sort_dedup<T: Ord>(list: &mut Vec<T>) {
    list.sort_unstable();
    list.dedup();
    list.shrink_to_fit();
}

fn extend_matches(table: &[(i32, i32)], key: i32, out: &mut Vec<i32>) {
    let start = table.partition_point(|&(k, _)| k < key);
    for &(k, skill_id) in &table[start..] {
        if k != key {
            break;
        }
        out.push(skill_id);
    }
}

impl SkillIndex {
    pub(crate) fn new(sde: &Sde) -> SkillIndex {
        let mut always = Vec::new();
        let mut always_when_piloted = Vec::new();
        let mut by_ship_attr = Vec::new();
        let mut by_ship_attr_piloted = Vec::new();
        let mut by_ship_group = Vec::new();
        let mut by_ship_group_piloted = Vec::new();
        let mut by_ship_req_skill = Vec::new();
        let mut by_ship_req_skill_piloted = Vec::new();
        let mut by_char_req_skill = Vec::new();
        let mut by_owner_req_skill = Vec::new();
        let mut by_owner_req_skill_piloted = Vec::new();

        let mut required_attrs = [(0i32, 0i32); REQUIRED_SKILL_ATTRS.len()];
        let mut required_len = 0usize;
        for (skill_name, level_name) in REQUIRED_SKILL_ATTRS {
            if let (Some(skill_attr), Some(level_attr)) = (
                sde.attribute_name_to_id(skill_name),
                sde.attribute_name_to_id(level_name),
            ) {
                required_attrs[required_len] = (skill_attr, level_attr);
                required_len += 1;
            }
        }
        let required = &required_attrs[..required_len];

        /* Collect attribute ids that any CharID LocationModifier or
         * LocationGroupModifier across the SDE can touch on skills, so we only
         * materialize attributes a skill's own effects or character-domain
         * modifiers can ever read. */
        let mut char_targeted_attrs: Vec<i32> = Vec::new();
        for effect in sde.root().dogma_effects().into_iter().flatten() {
            for modifier in effect.modifiers().into_iter().flatten() {
                if modifier.domain() == eve::ModifierDomain::CharID
                    && matches!(
                        modifier.func(),
                        eve::ModifierFunc::LocationModifier
                            | eve::ModifierFunc::LocationGroupModifier
                    )
                    && modifier.modified_attribute_id() != 0
                {
                    char_targeted_attrs.push(modifier.modified_attribute_id());
                }
            }
        }
        char_targeted_attrs.sort_unstable();
        char_targeted_attrs.dedup();

        let mut skill_ids = Vec::new();
        let mut prereq_spans = Vec::new();
        let mut prereq_entries = Vec::new();
        let mut skill_meta = Vec::new();
        let mut skill_attrs = Vec::new();
        let mut skill_effect_ids = Vec::new();
        let mut skill_modifiers = Vec::new();
        let mut scratch_attrs: Vec<(i32, f64)> = Vec::new();
        let mut referenced_attrs: Vec<i32> = Vec::new();

        for r#type in sde.types() {
            if r#type.category_id() != CATEGORY_SKILL {
                continue;
            }
            let skill_id = r#type.id();

            /* Record pre-decoded attributes and direct prerequisites in one pass. */
            scratch_attrs.clear();
            let mut req_ids = [None; REQUIRED_SKILL_ATTRS.len()];
            let mut req_levels = [0u8; REQUIRED_SKILL_ATTRS.len()];
            if let Some(attributes) = r#type.dogma_attributes() {
                for attribute in attributes {
                    let attr_id = attribute.attribute_id();
                    let val = sde_decimal(attribute.value());
                    upsert_sorted(&mut scratch_attrs, attr_id, val);
                    for (slot, &(skill_attr, level_attr)) in required.iter().enumerate() {
                        if attr_id == skill_attr {
                            req_ids[slot] = Some(val as i32);
                        } else if attr_id == level_attr {
                            req_levels[slot] = val as u8;
                        }
                    }
                }
            }
            if let Some(attributes) = r#type.dogma_attributes_precise() {
                for attribute in attributes {
                    let attr_id = attribute.attribute_id();
                    let val = attribute.value();
                    upsert_sorted(&mut scratch_attrs, attr_id, val);
                    for (slot, &(skill_attr, level_attr)) in required.iter().enumerate() {
                        if attr_id == skill_attr {
                            req_ids[slot] = Some(val as i32);
                        } else if attr_id == level_attr {
                            req_levels[slot] = val as u8;
                        }
                    }
                }
            }
            if let Some(mass) = r#type.mass_f64() {
                upsert_sorted(&mut scratch_attrs, ATTRIBUTE_MASS_ID, mass);
            }
            if let Some(capacity) = r#type.capacity_f64() {
                upsert_sorted(&mut scratch_attrs, ATTRIBUTE_CAPACITY_ID, capacity);
            }
            if let Some(volume) = r#type.volume_f64() {
                upsert_sorted(&mut scratch_attrs, ATTRIBUTE_VOLUME_ID, volume);
            }
            if let Some(radius) = r#type.radius_f64() {
                upsert_sorted(&mut scratch_attrs, ATTRIBUTE_RADIUS_ID, radius);
            }

            let effects_start = skill_effect_ids.len() as u16;
            let modifiers_start = skill_modifiers.len() as u32;
            referenced_attrs.clear();
            /* Index modifier targets and collect referenced skill attributes. */
            for dogma_effect in r#type.dogma_effects().into_iter().flatten() {
                let effect_id = dogma_effect.effect_id();
                skill_effect_ids.push(effect_id);
                let Some(effect) = sde.get_dogma_effect(effect_id) else {
                    continue;
                };
                let effect_category = effect.effect_category();
                let record_modifiers = effect.fitting_usage_chance_attribute_id() == 0;
                for modifier in effect.modifiers().into_iter().flatten() {
                    if modifier.operation() == eve::ModifierOperation(9) {
                        continue;
                    }
                    let modifying = modifier.modifying_attribute_id();
                    if modifying != 0 {
                        referenced_attrs.push(modifying);
                    }
                    let domain = modifier.domain();
                    if domain == eve::ModifierDomain::ItemID {
                        let modified = modifier.modified_attribute_id();
                        if modified != 0 {
                            referenced_attrs.push(modified);
                        }
                    }
                    let req_skill = match modifier.skill_type_id() {
                        -1 => skill_id,
                        id => id,
                    };
                    let func = modifier.func();
                    if record_modifiers
                        && func != eve::ModifierFunc::EffectStopper
                        && !matches!(
                            domain,
                            eve::ModifierDomain::Target | eve::ModifierDomain::TargetID
                        )
                    {
                        skill_modifiers.push(SkillModifier {
                            effect_id,
                            effect_category,
                            domain,
                            func,
                            operation: modifier.operation(),
                            skill_type_id: req_skill,
                            group_id: modifier.group_id(),
                            modifying_attribute_id: modifying,
                            modified_attribute_id: modifier.modified_attribute_id(),
                        });
                    }

                    match func {
                        eve::ModifierFunc::EffectStopper => {}
                        eve::ModifierFunc::ItemModifier => match domain {
                            eve::ModifierDomain::CharID => always.push(skill_id),
                            eve::ModifierDomain::ShipID => {
                                by_ship_attr_piloted
                                    .push((modifier.modified_attribute_id(), skill_id));
                            }
                            eve::ModifierDomain::StructureID => {
                                by_ship_attr.push((modifier.modified_attribute_id(), skill_id));
                            }
                            eve::ModifierDomain::ItemID
                            | eve::ModifierDomain::Target
                            | eve::ModifierDomain::TargetID
                            | eve::ModifierDomain::OtherID => {}
                            _ => always.push(skill_id),
                        },
                        eve::ModifierFunc::LocationModifier => match domain {
                            eve::ModifierDomain::ShipID => always_when_piloted.push(skill_id),
                            eve::ModifierDomain::StructureID | eve::ModifierDomain::CharID => {
                                always.push(skill_id);
                            }
                            _ => {}
                        },
                        eve::ModifierFunc::LocationGroupModifier => match domain {
                            eve::ModifierDomain::ShipID => {
                                by_ship_group_piloted.push((modifier.group_id(), skill_id));
                            }
                            eve::ModifierDomain::StructureID => {
                                by_ship_group.push((modifier.group_id(), skill_id));
                            }
                            eve::ModifierDomain::CharID => always.push(skill_id),
                            eve::ModifierDomain::ItemID
                            | eve::ModifierDomain::Target
                            | eve::ModifierDomain::TargetID
                            | eve::ModifierDomain::OtherID => {}
                            _ => always.push(skill_id),
                        },
                        eve::ModifierFunc::LocationRequiredSkillModifier => match domain {
                            eve::ModifierDomain::ShipID => {
                                by_ship_req_skill_piloted.push((req_skill, skill_id));
                            }
                            eve::ModifierDomain::StructureID | eve::ModifierDomain::ItemID => {
                                by_ship_req_skill.push((req_skill, skill_id));
                            }
                            eve::ModifierDomain::CharID => {
                                by_char_req_skill.push((req_skill, skill_id));
                            }
                            eve::ModifierDomain::Target
                            | eve::ModifierDomain::TargetID
                            | eve::ModifierDomain::OtherID => {}
                            _ => always.push(skill_id),
                        },
                        eve::ModifierFunc::OwnerRequiredSkillModifier => match domain {
                            eve::ModifierDomain::ShipID => {
                                by_owner_req_skill_piloted.push((req_skill, skill_id));
                            }
                            eve::ModifierDomain::StructureID
                            | eve::ModifierDomain::CharID
                            | eve::ModifierDomain::ItemID => {
                                by_owner_req_skill.push((req_skill, skill_id));
                            }
                            eve::ModifierDomain::Target
                            | eve::ModifierDomain::TargetID
                            | eve::ModifierDomain::OtherID => {}
                            _ => always.push(skill_id),
                        },
                        _ => {
                            if domain == eve::ModifierDomain::ShipID {
                                always_when_piloted.push(skill_id);
                            } else {
                                always.push(skill_id);
                            }
                        }
                    }
                }
            }
            /* Include any cap/floor attributes referenced by retained skill attributes. */
            let mut idx = 0;
            while idx < referenced_attrs.len() {
                let attr_id = referenced_attrs[idx];
                idx += 1;
                if let Some(meta) = sde.get_dogma_attribute_meta(attr_id) {
                    if meta.min_attribute_id != 0
                        && !referenced_attrs.contains(&meta.min_attribute_id)
                    {
                        referenced_attrs.push(meta.min_attribute_id);
                    }
                    if meta.max_attribute_id != 0
                        && !referenced_attrs.contains(&meta.max_attribute_id)
                    {
                        referenced_attrs.push(meta.max_attribute_id);
                    }
                }
            }

            let attrs_start = skill_attrs.len() as u32;
            for &(attr_id, val) in &scratch_attrs {
                if referenced_attrs.contains(&attr_id)
                    || char_targeted_attrs.binary_search(&attr_id).is_ok()
                {
                    skill_attrs.push((attr_id, val));
                }
            }
            let attrs_len = (skill_attrs.len() as u32 - attrs_start) as u16;

            let span_start = prereq_entries.len() as u16;
            for slot in 0..required.len() {
                if let Some(prereq_id) = req_ids[slot] {
                    prereq_entries.push((prereq_id, req_levels[slot]));
                }
            }
            let span_len = (prereq_entries.len() - usize::from(span_start)) as u8;
            skill_ids.push(skill_id);
            prereq_spans.push((span_start, span_len));

            let effects_len = (skill_effect_ids.len() - usize::from(effects_start)) as u8;
            let modifiers_len = (skill_modifiers.len() as u32 - modifiers_start) as u16;
            skill_meta.push(SkillMeta {
                group_id: r#type.group_id(),
                attrs_start,
                attrs_len,
                effects_start,
                effects_len,
                modifiers_start,
                modifiers_len,
            });
        }

        sort_dedup(&mut always);
        sort_dedup(&mut always_when_piloted);
        sort_dedup(&mut by_ship_attr);
        sort_dedup(&mut by_ship_attr_piloted);
        sort_dedup(&mut by_ship_group);
        sort_dedup(&mut by_ship_group_piloted);
        sort_dedup(&mut by_ship_req_skill);
        sort_dedup(&mut by_ship_req_skill_piloted);
        sort_dedup(&mut by_char_req_skill);
        sort_dedup(&mut by_owner_req_skill);
        sort_dedup(&mut by_owner_req_skill_piloted);
        skill_ids.shrink_to_fit();
        prereq_spans.shrink_to_fit();
        prereq_entries.shrink_to_fit();
        skill_meta.shrink_to_fit();
        skill_attrs.shrink_to_fit();
        skill_effect_ids.shrink_to_fit();
        skill_modifiers.shrink_to_fit();

        SkillIndex {
            always,
            always_when_piloted,
            by_ship_attr,
            by_ship_attr_piloted,
            by_ship_group,
            by_ship_group_piloted,
            by_ship_req_skill,
            by_ship_req_skill_piloted,
            by_char_req_skill,
            by_owner_req_skill,
            by_owner_req_skill_piloted,
            skill_ids,
            prereq_spans,
            prereq_entries,
            skill_meta,
            skill_attrs,
            skill_effect_ids,
            skill_modifiers,
        }
    }

    /// Collect candidate skill type ids whose modifiers can reach the given fit
    /// targets. The result is sorted and deduplicated in ascending type id order.
    #[allow(clippy::too_many_arguments)]
    pub fn collect_affecting_skills(
        &self,
        piloted: bool,
        ship_groups: &[i32],
        ship_required_skills: &[i32],
        char_required_skills: &[i32],
        owner_required_skills: &[i32],
        ship_has_attribute: impl Fn(i32) -> bool,
        out: &mut Vec<i32>,
    ) {
        out.clear();
        out.extend_from_slice(&self.always);
        if piloted {
            out.extend_from_slice(&self.always_when_piloted);
        }

        let mut push_ship_attr_matches = |table: &[(i32, i32)]| {
            let mut last_attr = i32::MIN;
            let mut last_has = false;
            for &(attr_id, skill_id) in table {
                if attr_id != last_attr {
                    last_attr = attr_id;
                    last_has = ship_has_attribute(attr_id);
                }
                if last_has {
                    out.push(skill_id);
                }
            }
        };
        push_ship_attr_matches(&self.by_ship_attr);
        if piloted {
            push_ship_attr_matches(&self.by_ship_attr_piloted);
        }

        for &group_id in ship_groups {
            extend_matches(&self.by_ship_group, group_id, out);
            if piloted {
                extend_matches(&self.by_ship_group_piloted, group_id, out);
            }
        }

        for &req_skill in ship_required_skills {
            extend_matches(&self.by_ship_req_skill, req_skill, out);
            if piloted {
                extend_matches(&self.by_ship_req_skill_piloted, req_skill, out);
            }
        }

        for &req_skill in char_required_skills {
            extend_matches(&self.by_char_req_skill, req_skill, out);
        }

        for &req_skill in owner_required_skills {
            extend_matches(&self.by_owner_req_skill, req_skill, out);
            if piloted {
                extend_matches(&self.by_owner_req_skill_piloted, req_skill, out);
            }
        }

        out.sort_unstable();
        out.dedup();
    }

    /// All skill type ids in the SDE in ascending order.
    #[inline]
    pub fn skill_ids(&self) -> &[i32] {
        &self.skill_ids
    }

    /// Whether `type_id` is a skill in the SDE.
    #[inline]
    pub fn is_skill(&self, type_id: i32) -> bool {
        self.skill_ids.binary_search(&type_id).is_ok()
    }

    /// Direct `(skill_type_id, required_level)` prerequisites of a skill.
    #[inline]
    pub fn direct_prereqs(&self, skill_id: i32) -> Option<&[(i32, u8)]> {
        let index = self.skill_ids.binary_search(&skill_id).ok()?;
        let (start, len) = self.prereq_spans[index];
        let start = usize::from(start);
        Some(&self.prereq_entries[start..start + usize::from(len)])
    }

    #[inline]
    fn skill_data_at(&self, index: usize) -> SkillData<'_> {
        let meta = self.skill_meta[index];
        let attrs_start = meta.attrs_start as usize;
        let effects_start = usize::from(meta.effects_start);
        let modifiers_start = meta.modifiers_start as usize;
        SkillData {
            group_id: meta.group_id,
            category_id: CATEGORY_SKILL,
            attributes: &self.skill_attrs[attrs_start..attrs_start + usize::from(meta.attrs_len)],
            effect_ids: &self.skill_effect_ids
                [effects_start..effects_start + usize::from(meta.effects_len)],
            modifiers: &self.skill_modifiers
                [modifiers_start..modifiers_start + usize::from(meta.modifiers_len)],
        }
    }

    /// Pre-decoded attributes, effect ids, and modifiers for `skill_id`.
    #[inline]
    pub fn skill_data(&self, skill_id: i32) -> Option<SkillData<'_>> {
        let index = self.skill_ids.binary_search(&skill_id).ok()?;
        Some(self.skill_data_at(index))
    }

    /// Pre-decoded data for `skill_id`, advancing `cursor` linearly when
    /// queried in ascending `skill_id` order and falling back to binary search
    /// otherwise.
    #[inline]
    pub fn skill_data_from(&self, skill_id: i32, cursor: &mut usize) -> Option<SkillData<'_>> {
        let mut index = *cursor;
        let ids = &self.skill_ids;
        if index < ids.len() && ids[index] <= skill_id {
            while index < ids.len() && ids[index] < skill_id {
                index += 1;
            }
            *cursor = index;
            if index < ids.len() && ids[index] == skill_id {
                *cursor = index + 1;
                return Some(self.skill_data_at(index));
            }
            return None;
        }
        let index = ids.binary_search(&skill_id).ok()?;
        *cursor = index + 1;
        Some(self.skill_data_at(index))
    }
}

fn upsert_sorted(list: &mut Vec<(i32, f64)>, id: i32, value: f64) {
    if list.last().is_none_or(|&(last_id, _)| last_id < id) {
        list.push((id, value));
        return;
    }
    match list.binary_search_by_key(&id, |&(entry_id, _)| entry_id) {
        Ok(index) => list[index].1 = value,
        Err(index) => list.insert(index, (id, value)),
    }
}
