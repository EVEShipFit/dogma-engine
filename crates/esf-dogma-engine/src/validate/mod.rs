//! Checks a calculated fit against EVE's fitting rules.

use serde::Serialize;

#[cfg(feature = "typescript")]
use tsify::Tsify;

use esf_data::{Info, eve};

use crate::calculate::{
    CATEGORY_DRONE, CATEGORY_FIGHTER, CATEGORY_IMPLANT, CATEGORY_SHIP, CATEGORY_STRUCTURE,
    CATEGORY_STRUCTURE_MODULE, Calculation, ItemResult, is_hull, is_mode, is_module_category,
    is_skill,
};
use crate::fit::{Fit, FitItem, Slot};

mod charge;
mod item;
mod resource;
mod skill;
mod slot;

/// One rule the fit breaks, and what breaks it.
#[cfg_attr(feature = "typescript", derive(Tsify))]
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Violation {
    /// What the rule is about.
    pub target: Target,
    /// The rule, and the values that failed it.
    pub rule: Rule,
}

/// What a [`Violation`] is about. `Item` and `Charge` index into `Fit::items`.
#[cfg_attr(feature = "typescript", derive(Tsify))]
#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Target {
    /// The ship, for what it carries as a whole.
    Ship,
    /// An item of the fit.
    Item {
        /// The position in `Fit::items`.
        index: usize,
    },
    /// The charge in an item of the fit.
    Charge {
        /// The position in `Fit::items` of the item holding the charge.
        index: usize,
    },
}

/// A rule of EVE's, and the values that failed it.
///
/// What an item would accept instead is not repeated here; it is on the item
/// itself, as `chargeGroup1`, `canFitShipType1` and the like.
#[non_exhaustive]
#[cfg_attr(feature = "typescript", derive(Tsify))]
#[derive(Serialize, Debug, Clone, Copy, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Rule {
    /// More of a fitting resource used than the ship has.
    Resource {
        /// Which resource ran out.
        resource: Resource,
        /// How much is used.
        used: f64,
        /// How much there is.
        available: f64,
    },
    /// More items in a rack than the ship has slots.
    Slots {
        /// Which rack is full.
        slot: SlotKind,
        /// How many items are in it.
        used: u32,
        /// How many fit.
        available: u32,
    },
    /// The item belongs in another kind of slot.
    WrongSlot {
        /// The rack the item asks for.
        expected: SlotKind,
    },
    /// Something other than a module in a slot of the ship.
    NotAModule,
    /// Something other than a drone in the drone bay.
    NotADrone,
    /// Something other than a fighter in a fighter tube or the fighter bay.
    NotAFighter,
    /// Something other than an implant or booster in an implant or booster slot.
    NotAnImplant,
    /// Another item of the fit is in this slot too.
    SlotTaken,
    /// An implant or booster in a slot other than the one it occupies. The
    /// number is `implantness` or `boosterness`.
    WrongSlotIndex {
        /// The slot the item belongs in.
        expected: u16,
    },
    /// Another subsystem covers the same part of the ship.
    SubsystemTaken,
    /// An implant or booster on a hull no pilot flies: a structure, container
    /// or deployable. It does nothing there.
    NoPilot,
    /// A skill the character is missing, or has not trained far enough.
    Skill {
        /// The type id of the skill.
        type_id: i32,
        /// The level the item asks for.
        required: u8,
        /// The level the character has; 0 when untrained.
        level: u8,
    },
    /// A rig of another size than the ship takes.
    RigSize {
        /// The size the ship takes.
        ship: u8,
        /// The size of the rig.
        item: u8,
    },
    /// The item cannot go on this ship at all.
    ShipRestricted,
    /// A capital item on a ship that is not a capital.
    CapitalItem,
    /// A structure module on something that is not a structure.
    StructureItem,
    /// A module of a ship on a structure.
    ShipItem,
    /// More of a group than the ship may hold in that state.
    MaxGroup {
        /// The group the limit is on.
        group_id: i32,
        /// The state the limit counts.
        limit: GroupLimit,
        /// How many are in that state.
        used: u32,
        /// How many may be.
        allowed: u32,
    },
    /// More of one type fitted than allowed.
    MaxType {
        /// The type the limit is on.
        type_id: i32,
        /// How many are fitted.
        used: u32,
        /// How many may be.
        allowed: u32,
    },
    /// A module is active while a cloaking device is active.
    ActiveWhileCloaked,
    /// A cloaking device is active on a ship that cannot cloak.
    CannotCloak,
    /// A module is active while its activation is blocked.
    ActivationBlocked,
    /// The hull is not a ship, structure, container or deployable.
    NotAHull,
    /// The mode is not a tactical mode.
    NotAMode,
    /// A type among the character's skills that is not a skill.
    NotASkill {
        /// The type id given as skill.
        type_id: i32,
    },
    /// A charge of a group the module does not take.
    ChargeGroup,
    /// A charge of another size than the module takes.
    ChargeSize {
        /// The size the module takes.
        module: u8,
        /// The size of the charge.
        charge: u8,
    },
}

/// A resource the ship only has so much of.
#[cfg_attr(feature = "typescript", derive(Tsify))]
#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Resource {
    /// CPU.
    Cpu,
    /// Powergrid.
    Powergrid,
    /// Calibration, which the rigs take up.
    Calibration,
    /// Room in the drone bay.
    DroneBay,
    /// Bandwidth for the drones in space.
    DroneBandwidth,
    /// Drones in space at once.
    LaunchedDrones,
    /// Room in the fighter bay.
    FighterBay,
    /// Fighter tubes.
    FighterTubes,
    /// Tubes that take a light squadron.
    LightFighterTubes,
    /// Tubes that take a support squadron.
    SupportFighterTubes,
    /// Tubes that take a heavy squadron.
    HeavyFighterTubes,
    /// Room in the cargo hold.
    CargoBay,
    /// Room in the module for the charge it holds.
    ChargeCapacity,
}

/// A rack of slots, or a hardpoint a weapon needs.
#[cfg_attr(feature = "typescript", derive(Tsify))]
#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SlotKind {
    /// A high slot.
    High,
    /// A medium slot.
    Medium,
    /// A low slot.
    Low,
    /// A rig slot.
    Rig,
    /// A subsystem slot.
    Subsystem,
    /// A service slot, on a structure.
    Service,
    /// A turret hardpoint.
    Turret,
    /// A launcher hardpoint.
    Launcher,
}

/// Which state a group limit counts.
#[cfg_attr(feature = "typescript", derive(Tsify))]
#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GroupLimit {
    /// Fitted at all.
    Fitted,
    /// Online or higher.
    Online,
    /// Active or higher.
    Active,
}

/// Report every rule the fit breaks.
///
/// The calculation has to be the one [`calculate()`](crate::calculate) made
/// for this fit: a rule reads the values after skills and modules changed
/// them, so a gun's powergrid is the one its owner really pays.
///
/// Violations come out grouped by the kind of rule, and within a kind in the
/// order of `Fit::items`. An empty result means the fit breaks nothing.
pub(crate) fn validate(info: &impl Info, fit: &Fit, calculation: &Calculation) -> Vec<Violation> {
    if !is_hull(info, fit.ship.type_id) {
        return vec![Violation {
            target: Target::Ship,
            rule: Rule::NotAHull,
        }];
    }

    let context = Context::new(info, fit, calculation);

    let mut found = Vec::new();
    kind(info, fit, &mut found);
    resource::validate(&context, &mut found);
    slot::validate(&context, &mut found);
    item::validate(&context, &mut found);
    charge::validate(&context, &mut found);
    skill::validate(&context, &mut found);
    found
}

fn kind(info: &impl Info, fit: &Fit, found: &mut Vec<Violation>) {
    if fit.ship.mode.is_some_and(|mode| !is_mode(info, mode)) {
        found.push(Violation {
            target: Target::Ship,
            rule: Rule::NotAMode,
        });
    }

    if let Some(skill_index) = info.skill_index() {
        let valid_skills = skill_index.skill_ids();
        let mut cursor = 0usize;
        for &type_id in fit.character.skills.keys() {
            while cursor < valid_skills.len() && valid_skills[cursor] < type_id {
                cursor += 1;
            }
            if cursor < valid_skills.len() && valid_skills[cursor] == type_id {
                cursor += 1;
            } else {
                found.push(Violation {
                    target: Target::Ship,
                    rule: Rule::NotASkill { type_id },
                });
            }
        }
    } else {
        for &type_id in fit.character.skills.keys() {
            if !is_skill(info, type_id) {
                found.push(Violation {
                    target: Target::Ship,
                    rule: Rule::NotASkill { type_id },
                });
            }
        }
    }
}

/// The fit and its calculation side by side, with what the SDE says about
/// each item gathered once rather than per rule.
struct Context<'a, I> {
    info: &'a I,
    fit: &'a Fit,
    calculation: &'a Calculation,
    ship_group_id: i32,
    ship_category_id: i32,
    items: Vec<Item<'a>>,
    /// Indices into `items` of fitted rack items, avoiding repeated full-fit
    /// scans over bays and cargo.
    fitted: Vec<usize>,
}

/// One item of the fit: what was asked for, what it calculated to, and what
/// only the SDE knows about it.
struct Item<'a> {
    index: usize,
    fit: &'a FitItem,
    result: &'a ItemResult,
    group_id: i32,
    category_id: i32,
    rack: Option<SlotKind>,
    hardpoint: Option<SlotKind>,
}

impl<'a, I: Info> Context<'a, I> {
    fn new(info: &'a I, fit: &'a Fit, calculation: &'a Calculation) -> Context<'a, I> {
        let ship_type = info.get_type(fit.ship.type_id);
        let ship_group_id = ship_type.map_or(0, |r#type| r#type.group_id());
        let ship_category_id = ship_type.map_or(0, |r#type| r#type.category_id());

        let mut fitted = Vec::with_capacity(fit.items.len().min(32));
        /* Reuse type metadata for duplicate non-cargo items (e.g. grouped guns
         * or damage mods) instead of repeating flatbuffer lookups. */
        struct SeenType {
            type_id: i32,
            group_id: i32,
            category_id: i32,
            rack: Option<SlotKind>,
            hardpoint: Option<SlotKind>,
            slots_known: bool,
        }
        let mut seen_types: Vec<SeenType> = Vec::with_capacity(fit.items.len().min(32));
        let items = fit
            .items
            .iter()
            .zip(&calculation.items)
            .enumerate()
            .map(|(index, (fit_item, result))| {
                let is_fitted = matches!(
                    fit_item.slot,
                    Slot::High(_)
                        | Slot::Medium(_)
                        | Slot::Low(_)
                        | Slot::Rig(_)
                        | Slot::Subsystem(_)
                        | Slot::Service(_)
                );
                if is_fitted {
                    fitted.push(index);
                }
                /* Cargo items are never checked for rack, hardpoint, group or
                 * category; avoid flatbuffer lookups for them here. */
                let (group_id, category_id, rack, hardpoint) = if fit_item.slot == Slot::Cargo {
                    (0, 0, None, None)
                } else if let Some(seen) = seen_types.iter().find(|seen| {
                    seen.type_id == fit_item.type_id && (!is_fitted || seen.slots_known)
                }) {
                    if is_fitted {
                        (seen.group_id, seen.category_id, seen.rack, seen.hardpoint)
                    } else {
                        (seen.group_id, seen.category_id, None, None)
                    }
                } else {
                    let r#type = info.get_type(fit_item.type_id);
                    let (rack, hardpoint) = if is_fitted {
                        slots_of(r#type)
                    } else {
                        (None, None)
                    };
                    let group_id = r#type.map_or(0, |r#type| r#type.group_id());
                    let category_id = r#type.map_or(0, |r#type| r#type.category_id());
                    seen_types.push(SeenType {
                        type_id: fit_item.type_id,
                        group_id,
                        category_id,
                        rack,
                        hardpoint,
                        slots_known: is_fitted,
                    });
                    (group_id, category_id, rack, hardpoint)
                };
                Item {
                    index,
                    fit: fit_item,
                    result,
                    group_id,
                    category_id,
                    rack,
                    hardpoint,
                }
            })
            .collect();

        Context {
            info,
            fit,
            calculation,
            ship_group_id,
            ship_category_id,
            items,
            fitted,
        }
    }

    fn fitted_items(&self) -> impl Iterator<Item = &Item<'a>> {
        self.fitted.iter().map(|&index| &self.items[index])
    }

    fn attribute_id(&self, name: &str) -> Option<i32> {
        self.info.attribute_name_to_id(name)
    }

    /// What the attribute reached, or `None` when the item does not carry it.
    fn value(&self, result: &ItemResult, attribute_id: i32) -> Option<f64> {
        result
            .attributes
            .get(&attribute_id)
            .map(|attribute| attribute.value)
    }

    /// What the attribute reached, reading one the item does not carry as
    /// zero. That is what a resource nothing uses adds up to.
    fn amount(&self, result: &ItemResult, attribute_id: i32) -> f64 {
        self.value(result, attribute_id).unwrap_or(0.0)
    }

    fn ship(&self) -> &ItemResult {
        &self.calculation.ship
    }

    fn ship_group_id(&self) -> i32 {
        self.ship_group_id
    }

    fn ship_category_id(&self) -> i32 {
        self.ship_category_id
    }
}

/* The effect ids EVE marks an item's rack and hardpoint with. */
const EFFECT_LO_POWER: i32 = 11;
const EFFECT_HI_POWER: i32 = 12;
const EFFECT_MED_POWER: i32 = 13;
const EFFECT_LAUNCHER_FITTED: i32 = 40;
const EFFECT_TURRET_FITTED: i32 = 42;
const EFFECT_RIG_SLOT: i32 = 2663;
const EFFECT_SUBSYSTEM: i32 = 3772;
const EFFECT_SERVICE_SLOT: i32 = 6306;

/// The slot effects EVE marks an item with. An item carries at most one of
/// each kind.
fn slots_of(r#type: Option<eve::Type<'_>>) -> (Option<SlotKind>, Option<SlotKind>) {
    let mut rack = None;
    let mut hardpoint = None;

    for type_effect in r#type
        .and_then(|r#type| r#type.dogma_effects())
        .into_iter()
        .flatten()
    {
        match type_effect.effect_id() {
            EFFECT_HI_POWER => rack = Some(SlotKind::High),
            EFFECT_MED_POWER => rack = Some(SlotKind::Medium),
            EFFECT_LO_POWER => rack = Some(SlotKind::Low),
            EFFECT_RIG_SLOT => rack = Some(SlotKind::Rig),
            EFFECT_SUBSYSTEM => rack = Some(SlotKind::Subsystem),
            EFFECT_SERVICE_SLOT => rack = Some(SlotKind::Service),
            EFFECT_TURRET_FITTED => hardpoint = Some(SlotKind::Turret),
            EFFECT_LAUNCHER_FITTED => hardpoint = Some(SlotKind::Launcher),
            _ => {}
        }
    }

    (rack, hardpoint)
}

impl Item<'_> {
    /// Which rack the fit put it in.
    fn rack(&self) -> Option<SlotKind> {
        match self.fit.slot {
            Slot::High(_) => Some(SlotKind::High),
            Slot::Medium(_) => Some(SlotKind::Medium),
            Slot::Low(_) => Some(SlotKind::Low),
            Slot::Rig(_) => Some(SlotKind::Rig),
            Slot::Subsystem(_) => Some(SlotKind::Subsystem),
            Slot::Service(_) => Some(SlotKind::Service),
            _ => None,
        }
    }

    /// Whether it is fitted to the ship, rather than carried by it or by the
    /// character.
    fn is_fitted(&self) -> bool {
        self.rack().is_some()
    }

    /// Whether the hull has to accept it: what is fitted to it, and the
    /// fighters it launches.
    fn is_on_hull(&self) -> bool {
        self.is_fitted() || matches!(self.fit.slot, Slot::FighterTube(_) | Slot::FighterBay)
    }

    /// Whether the character has to be able to use it. Cargo is only hauled.
    fn is_used(&self) -> bool {
        self.fit.slot != Slot::Cargo
    }

    fn violation(&self, rule: Rule) -> Violation {
        Violation {
            target: Target::Item { index: self.index },
            rule,
        }
    }
}
