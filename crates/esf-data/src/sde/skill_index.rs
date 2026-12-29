use super::{Sde, eve};
use crate::sde_decimal;

const CATEGORY_SKILL: i32 = 16;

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

        let mut skill_ids = Vec::new();
        let mut prereq_spans = Vec::new();
        let mut prereq_entries = Vec::new();

        for r#type in sde.types() {
            if r#type.category_id() != CATEGORY_SKILL {
                continue;
            }
            let skill_id = r#type.id();

            /* Record direct skill prerequisites. */
            let mut req_ids = [None; REQUIRED_SKILL_ATTRS.len()];
            let mut req_levels = [0u8; REQUIRED_SKILL_ATTRS.len()];
            if let Some(attributes) = r#type.dogma_attributes() {
                for attribute in attributes {
                    let attr_id = attribute.attribute_id();
                    for (slot, &(skill_attr, level_attr)) in required.iter().enumerate() {
                        if attr_id == skill_attr {
                            req_ids[slot] = Some(sde_decimal(attribute.value()) as i32);
                        } else if attr_id == level_attr {
                            req_levels[slot] = sde_decimal(attribute.value()) as u8;
                        }
                    }
                }
            }
            if let Some(attributes) = r#type.dogma_attributes_precise() {
                for attribute in attributes {
                    let attr_id = attribute.attribute_id();
                    for (slot, &(skill_attr, level_attr)) in required.iter().enumerate() {
                        if attr_id == skill_attr {
                            req_ids[slot] = Some(attribute.value() as i32);
                        } else if attr_id == level_attr {
                            req_levels[slot] = attribute.value() as u8;
                        }
                    }
                }
            }
            let span_start = prereq_entries.len() as u16;
            for slot in 0..required.len() {
                if let Some(prereq_id) = req_ids[slot] {
                    prereq_entries.push((prereq_id, req_levels[slot]));
                }
            }
            let span_len = (prereq_entries.len() - usize::from(span_start)) as u8;
            skill_ids.push(skill_id);
            prereq_spans.push((span_start, span_len));

            /* Index modifier targets. */
            for dogma_effect in r#type.dogma_effects().into_iter().flatten() {
                let Some(effect) = sde.get_dogma_effect(dogma_effect.effect_id()) else {
                    continue;
                };
                for modifier in effect.modifiers().into_iter().flatten() {
                    if modifier.operation() == eve::ModifierOperation(9) {
                        continue;
                    }
                    let domain = modifier.domain();
                    let req_skill = match modifier.skill_type_id() {
                        -1 => skill_id,
                        id => id,
                    };

                    match modifier.func() {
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

        for &(attr_id, skill_id) in &self.by_ship_attr {
            if ship_has_attribute(attr_id) {
                out.push(skill_id);
            }
        }
        if piloted {
            for &(attr_id, skill_id) in &self.by_ship_attr_piloted {
                if ship_has_attribute(attr_id) {
                    out.push(skill_id);
                }
            }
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

    /// Whether `type_id` is a skill in the SDE.
    pub fn is_skill(&self, type_id: i32) -> bool {
        self.skill_ids.binary_search(&type_id).is_ok()
    }

    /// Direct `(skill_type_id, required_level)` prerequisites of a skill.
    pub fn direct_prereqs(&self, skill_id: i32) -> Option<&[(i32, u8)]> {
        let index = self.skill_ids.binary_search(&skill_id).ok()?;
        let (start, len) = self.prereq_spans[index];
        let start = usize::from(start);
        Some(&self.prereq_entries[start..start + usize::from(len)])
    }
}
