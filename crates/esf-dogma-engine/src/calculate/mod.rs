mod attribute_ids;
mod item;
mod outgoing;
mod output;
mod pass_1;
mod pass_2;
mod pass_3;
mod pass_4;

use std::cell::RefCell;

use serde::Deserialize;

#[cfg(feature = "typescript")]
use tsify::Tsify;

use crate::fit::Fit;
use crate::projection::{ProjectedBuff, Projection};
use crate::validate::validate;
use esf_data::Info;
use item::{Effect, Item, NO_SOURCES, Object};

pub use item::EffectOperator;
pub use outgoing::beacon;
pub use output::{AttributeMap, AttributeValue, Calculation, ItemResult, Source, SourceRef};

/// What [`calculate()`] reports on top of the values.
#[cfg_attr(feature = "typescript", derive(Tsify))]
#[derive(Deserialize, Debug, Default, Clone)]
#[serde(default)]
pub struct Options {
    /// Report per attribute the modifiers its value was calculated from.
    pub sources: bool,
    /// Report the fitting rules the fit breaks.
    pub validate: bool,
}

#[derive(Debug)]
pub(crate) struct Objects {
    pub ship: Item,
    pub mode: Option<Item>,
    pub items: Vec<Item>,
    pub skills: Vec<Item>,
    pub char: Item,
    pub projected: Vec<Projected>,
    pub buffs: Vec<ProjectedBuff>,
    /// Flat arena holding every modifier attached to attributes in Pass 2.
    pub effects: Vec<Effect>,
    /// Number of non-buff effects in `effects`; everything at or after this
    /// index is a buff effect that `reset_for_buffs` discards.
    pub base_effects_len: u32,
    /// Pool of per-attribute source lists populated only when `sources` is true.
    pub sources_pool: RefCell<Vec<Vec<Source>>>,
    pub sources: bool,
    pub has_reactive_armor: bool,
    pub has_reactive_shield: bool,
    pub reactive_hardener: Option<[f64; 4]>,
}

impl Objects {
    #[inline]
    fn get(&self, object: Object) -> Option<&Item> {
        match object {
            Object::Ship => Some(&self.ship),
            Object::Mode => self.mode.as_ref(),
            Object::Char => Some(&self.char),
            Object::Projected(index) => Some(&self.projected[index as usize].item),
            Object::Item(index) => Some(&self.items[index as usize]),
            Object::Charge(index) => self.items[index as usize].charge.as_deref(),
            Object::Skill(index) => Some(&self.skills[index as usize]),
        }
    }

    #[inline]
    fn get_mut_with_effects(&mut self, object: Object) -> (&mut Item, &mut Vec<Effect>) {
        let arena = &mut self.effects;
        let item = match object {
            Object::Ship => &mut self.ship,
            Object::Mode => self.mode.as_mut().unwrap(),
            Object::Char => &mut self.char,
            Object::Projected(index) => &mut self.projected[index as usize].item,
            Object::Item(index) => &mut self.items[index as usize],
            Object::Charge(index) => self.items[index as usize].charge.as_deref_mut().unwrap(),
            Object::Skill(index) => &mut self.skills[index as usize],
        };
        (item, arena)
    }

    pub fn new(ship_type_id: i32, mode_type_id: Option<i32>) -> Objects {
        Objects {
            ship: Item::new_fake(ship_type_id),
            mode: mode_type_id.map(Item::new_fake),
            items: Vec::new(),
            skills: Vec::new(),
            char: Item::new_fake(1373),
            projected: Vec::new(),
            buffs: Vec::new(),
            effects: Vec::new(),
            base_effects_len: 0,
            sources_pool: RefCell::new(Vec::new()),
            sources: false,
            has_reactive_armor: false,
            has_reactive_shield: false,
            reactive_hardener: None,
        }
    }

    pub(super) fn store_sources(&self, existing_index: u32, sources: Vec<Source>) -> u32 {
        let mut pool = self.sources_pool.borrow_mut();
        if existing_index != NO_SOURCES {
            pool[existing_index as usize] = sources;
            return existing_index;
        }
        let index = pool.len() as u32;
        assert!(index < NO_SOURCES, "sources pool overflow");
        pool.push(sources);
        index
    }

    fn reset_for_buffs(&mut self) {
        let base_len = self.base_effects_len;
        let effects = &mut self.effects;
        self.ship.reset_for_buffs(effects, base_len);
        if let Some(mode) = &mut self.mode {
            mode.reset_for_buffs(effects, base_len);
        }
        self.char.reset_for_buffs(effects, base_len);
        for item in &mut self.items {
            item.reset_for_buffs(effects, base_len);
        }
        for skill in &mut self.skills {
            skill.reset_for_buffs(effects, base_len);
        }
        for projected in &mut self.projected {
            projected.item.reset_for_buffs(effects, base_len);
        }
        self.effects.truncate(base_len as usize);
        self.sources_pool.get_mut().clear();
    }
}

/// One effect aimed at the fit, and the source it reads its strength off.
#[derive(Debug)]
pub(crate) struct Projected {
    pub effect_id: i32,
    pub item: Item,
}

trait Pass {
    fn pass(info: &impl Info, objects: &mut Objects);
}

pub(crate) const CATEGORY_SHIP: i32 = 6;
const CATEGORY_MODULE: i32 = 7;
pub(super) const CATEGORY_SKILL: i32 = 16;
pub(crate) const CATEGORY_DRONE: i32 = 18;
pub(crate) const CATEGORY_IMPLANT: i32 = 20;
const CATEGORY_DEPLOYABLE: i32 = 22;
const CATEGORY_SUBSYSTEM: i32 = 32;
pub(crate) const CATEGORY_FIGHTER: i32 = 87;
pub(crate) const CATEGORY_STRUCTURE: i32 = 65;
pub(crate) const CATEGORY_STRUCTURE_MODULE: i32 = 66;
const GROUP_CONTAINERS: [i32; 4] = [12, 340, 448, 649];
pub(super) const GROUP_SHIP_MODIFIERS: i32 = 1306;

/// Whether the type can be the hull of a fit: a ship, structure or container.
/// A container is a type in the Cargo Container, Secure Cargo Container, Audit
/// Log Secure Container or Freight Container group, or in the Deployable
/// category; it has a cargo hold and no fitting slots.
pub(crate) fn is_hull(info: &impl Info, type_id: i32) -> bool {
    info.get_type(type_id).is_some_and(|r#type| {
        matches!(
            r#type.category_id(),
            CATEGORY_SHIP | CATEGORY_STRUCTURE | CATEGORY_DEPLOYABLE
        ) || GROUP_CONTAINERS.contains(&r#type.group_id())
    })
}

/// Whether the category is one of modules, subsystems or structure modules.
pub(crate) fn is_module_category(category_id: i32) -> bool {
    matches!(
        category_id,
        CATEGORY_MODULE | CATEGORY_SUBSYSTEM | CATEGORY_STRUCTURE_MODULE
    )
}

/// Whether the type is a tactical mode.
pub(crate) fn is_mode(info: &impl Info, type_id: i32) -> bool {
    info.get_type(type_id)
        .is_some_and(|r#type| r#type.group_id() == GROUP_SHIP_MODIFIERS)
}

/// Whether the type is a skill.
pub(crate) fn is_skill(info: &impl Info, type_id: i32) -> bool {
    if let Some(skill_index) = info.skill_index() {
        return skill_index.is_skill(type_id);
    }
    info.get_type(type_id)
        .is_some_and(|r#type| r#type.category_id() == CATEGORY_SKILL)
}

/// Calculate every attribute of the ship, its items and the character.
pub fn calculate(info: &impl Info, fit: &Fit, options: &Options) -> Calculation {
    let mut calculation = if is_hull(info, fit.ship.type_id) {
        calculate_with_bursts(info, fit, options)
    } else {
        let objects = pass_1::PassOne::pass(info, fit);
        Calculation::new(objects, Projection::default())
    };

    if options.validate {
        calculation.violations = Some(validate(info, fit, &calculation));
    }

    calculation
}

fn calculate_with_bursts(info: &impl Info, fit: &Fit, options: &Options) -> Calculation {
    let mut objects = pass_1::PassOne::pass(info, fit);
    objects.sources = options.sources;

    pass_2::PassTwo::pass(info, &mut objects);
    pass_3::PassThree::pass(info, &mut objects);

    let (mut outgoing, self_buffs) = outgoing::outgoing(info, &objects);

    /* A burst reaches the whole fleet, and the ship running it is part of that
     * fleet; a ship-domain effect buff applies to the fit itself. How strong
     * either is only shows once calculated, so when self-buffs change the
     * resolved buff set we reapply buff modifiers and recalculate Pass 3. */
    if !self_buffs.is_empty() {
        let mut combined = objects.buffs.clone();
        combined.extend(self_buffs);
        let resolved = pass_1::resolve(info, &combined);

        let changed = resolved.len() != objects.buffs.len()
            || resolved.iter().zip(&objects.buffs).any(|(left, right)| {
                left.id != right.id || left.value.to_bits() != right.value.to_bits()
            });

        if changed {
            objects.buffs = resolved;
            objects.reset_for_buffs();
            pass_2::apply_buffs(info, &mut objects);
            pass_3::PassThree::pass(info, &mut objects);
            outgoing = outgoing::outgoing(info, &objects).0;
        }
    }

    pass_4::PassFour::pass(info, &mut objects);
    Calculation::new(objects, outgoing)
}
