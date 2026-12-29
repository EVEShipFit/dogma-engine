use std::collections::HashMap;

use esf_data::{Info, sde_decimal};

use super::{CATEGORY_SHIP, Context, ItemResult, Rule, Target, Violation};
use crate::fit::Slot;

/// A skill an item asks for, as the pair of attributes naming it and the
/// level it wants.
const REQUIRED: [(&str, &str); 6] = [
    ("requiredSkill1", "requiredSkill1Level"),
    ("requiredSkill2", "requiredSkill2Level"),
    ("requiredSkill3", "requiredSkill3Level"),
    ("requiredSkill4", "requiredSkill4Level"),
    ("requiredSkill5", "requiredSkill5Level"),
    ("requiredSkill6", "requiredSkill6Level"),
];

/// Up to six direct `(skill_type_id, required_level)` prerequisites of a skill.
#[derive(Clone, Copy, Default)]
struct DirectPrereqs {
    entries: [(i32, u8); REQUIRED.len()],
    len: u8,
}

impl DirectPrereqs {
    fn as_slice(&self) -> &[(i32, u8)] {
        &self.entries[..usize::from(self.len)]
    }
}

/// Reusable state across every item validated in one `validate()` call so
/// skill prerequisite trees are read from the SDE once per skill type.
struct SkillWalker {
    required: [(i32, i32); REQUIRED.len()],
    required_len: usize,
    prereq_cache: HashMap<i32, DirectPrereqs>,
    /// Transitive `(skill_type_id, max_required_level)` in first-seen order.
    /// Small per item (~2-15 skills), so a flat Vec avoids HashMap hashing.
    requirements: Vec<(i32, u8)>,
}

impl SkillWalker {
    fn new<I: Info>(context: &Context<'_, I>) -> SkillWalker {
        let mut required = [(0, 0); REQUIRED.len()];
        let mut required_len = 0;
        for (skill, level) in REQUIRED {
            if let (Some(skill_id), Some(level_id)) =
                (context.attribute_id(skill), context.attribute_id(level))
            {
                required[required_len] = (skill_id, level_id);
                required_len += 1;
            }
        }
        SkillWalker {
            required,
            required_len,
            prereq_cache: HashMap::new(),
            requirements: Vec::with_capacity(16),
        }
    }

    fn required(&self) -> &[(i32, i32)] {
        &self.required[..self.required_len]
    }

    fn direct_prereqs<I: Info>(&mut self, info: &I, type_id: i32) -> DirectPrereqs {
        if let Some(&cached) = self.prereq_cache.get(&type_id) {
            return cached;
        }

        let mut skill_ids = [None; REQUIRED.len()];
        let mut skill_levels = [0u8; REQUIRED.len()];
        let required = self.required();

        if let Some(r#type) = info.get_type(type_id) {
            if let Some(attributes) = r#type.dogma_attributes() {
                for attribute in attributes {
                    let attr_id = attribute.attribute_id();
                    for (slot, &(skill_attr, level_attr)) in required.iter().enumerate() {
                        if attr_id == skill_attr {
                            skill_ids[slot] = Some(sde_decimal(attribute.value()) as i32);
                        } else if attr_id == level_attr {
                            skill_levels[slot] = sde_decimal(attribute.value()) as u8;
                        }
                    }
                }
            }
            if let Some(attributes) = r#type.dogma_attributes_precise() {
                for attribute in attributes {
                    let attr_id = attribute.attribute_id();
                    for (slot, &(skill_attr, level_attr)) in required.iter().enumerate() {
                        if attr_id == skill_attr {
                            skill_ids[slot] = Some(attribute.value() as i32);
                        } else if attr_id == level_attr {
                            skill_levels[slot] = attribute.value() as u8;
                        }
                    }
                }
            }
        }

        let mut prereqs = DirectPrereqs::default();
        for slot in 0..required.len() {
            if let Some(prereq_id) = skill_ids[slot] {
                prereqs.entries[usize::from(prereqs.len)] = (prereq_id, skill_levels[slot]);
                prereqs.len += 1;
            }
        }

        self.prereq_cache.insert(type_id, prereqs);
        prereqs
    }

    fn report<I: Info>(
        &mut self,
        context: &Context<'_, I>,
        result: &ItemResult,
        target: Target,
        found: &mut Vec<Violation>,
    ) {
        self.requirements.clear();

        for &(skill, level) in &self.required[..self.required_len] {
            if let Some(type_id) = context.value(result, skill) {
                let level = context.value(result, level).unwrap_or(0.0) as u8;
                note(&mut self.requirements, type_id as i32, level);
            }
        }

        /* `requirements` grows while it is walked; a skill is added once, so
         * this ends even where skills point at one another. */
        let skill_index = context.info.skill_index();
        let mut next = 0;
        while next < self.requirements.len() {
            let type_id = self.requirements[next].0;
            next += 1;

            if let Some(prereqs) = skill_index.and_then(|index| index.direct_prereqs(type_id)) {
                for &(prerequisite, level) in prereqs {
                    note(&mut self.requirements, prerequisite, level);
                }
            } else {
                let prereqs = self.direct_prereqs(context.info, type_id);
                for &(prerequisite, level) in prereqs.as_slice() {
                    note(&mut self.requirements, prerequisite, level);
                }
            }
        }

        for &(type_id, wanted) in &self.requirements {
            let trained = context
                .fit
                .character
                .skills
                .get(&type_id)
                .copied()
                .unwrap_or(0);

            if trained < wanted {
                found.push(Violation {
                    target,
                    rule: Rule::Skill {
                        type_id,
                        required: wanted,
                        level: trained,
                    },
                });
            }
        }
    }
}

pub(super) fn validate<I: Info>(context: &Context<'_, I>, found: &mut Vec<Violation>) {
    let mut walker = SkillWalker::new(context);

    walker.report(context, context.ship(), Target::Ship, found);

    /* An implant or booster without a pilot does nothing; it is `no_pilot` instead. */
    let piloted = context.ship_category_id() == CATEGORY_SHIP;

    for item in &context.items {
        if !item.is_used() {
            continue;
        }
        if !piloted && matches!(item.fit.slot, Slot::Implant(_) | Slot::Booster(_)) {
            continue;
        }

        let target = Target::Item { index: item.index };
        walker.report(context, item.result, target, found);

        if let Some(charge) = &item.result.charge {
            let target = Target::Charge { index: item.index };
            walker.report(context, charge, target, found);
        }
    }
}

/// Keep the highest level asked of a skill, in the order it was first met.
fn note(requirements: &mut Vec<(i32, u8)>, type_id: i32, level: u8) {
    if let Some((_, known)) = requirements.iter_mut().find(|(id, _)| *id == type_id) {
        *known = (*known).max(level);
    } else {
        requirements.push((type_id, level));
    }
}
