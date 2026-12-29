mod attribute_ids;
mod item;
mod outgoing;
mod output;
mod pass_1;
mod pass_2;
mod pass_3;
mod pass_4;

use serde::Deserialize;

#[cfg(feature = "typescript")]
use tsify::Tsify;

use crate::fit::Fit;
use crate::projection::{ProjectedBuff, Projection};
use crate::validate::validate;
use esf_data::Info;
use item::{Item, Object};

pub use item::EffectOperator;
pub use outgoing::beacon;
pub use output::{AttributeValue, Calculation, ItemResult, Source, SourceRef};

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
    pub sources: bool,
    pub reactive_hardener: Option<[f64; 4]>,
}

impl Objects {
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

    fn get_mut(&mut self, object: Object) -> Option<&mut Item> {
        match object {
            Object::Ship => Some(&mut self.ship),
            Object::Mode => self.mode.as_mut(),
            Object::Char => Some(&mut self.char),
            Object::Projected(index) => Some(&mut self.projected[index as usize].item),
            Object::Item(index) => Some(&mut self.items[index as usize]),
            Object::Charge(index) => self.items[index as usize].charge.as_deref_mut(),
            Object::Skill(index) => Some(&mut self.skills[index as usize]),
        }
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
            sources: false,
            reactive_hardener: None,
        }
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
    let (calculation, self_buffs) = calculate_once(info, fit, options);

    /* A burst reaches the whole fleet, and the ship running it is part of that
     * fleet; a ship-domain effect buff applies to the fit itself. How strong
     * either is only shows once calculated, so the fit is done over with its
     * own buffs handed back to it. */
    if self_buffs.is_empty() {
        return calculation;
    }

    let mut fit = fit.clone();
    fit.incoming.buffs.extend(self_buffs);

    calculate_once(info, &fit, options).0
}

fn calculate_once(
    info: &impl Info,
    fit: &Fit,
    options: &Options,
) -> (Calculation, Vec<ProjectedBuff>) {
    let mut objects = pass_1::PassOne::pass(info, fit);
    objects.sources = options.sources;

    pass_2::PassTwo::pass(info, &mut objects);
    pass_3::PassThree::pass(info, &mut objects);
    pass_4::PassFour::pass(info, &mut objects);

    let (outgoing, self_buffs) = outgoing::outgoing(info, &objects);
    (Calculation::new(objects, outgoing), self_buffs)
}
