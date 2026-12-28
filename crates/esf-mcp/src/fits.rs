//! Reading fits in any format, and what a calculation of one runs under.

use std::collections::BTreeMap;

use esf_dogma_engine::{
    Calculation, Character, DamageProfile, Fit, Options, Rule, Security, Slot, Target, Violation,
    beacon, calculate,
};
use esf_format::{esf, import, import_fit};
use schemars::JsonSchema;
use serde::Deserialize;

use crate::game::Game;

const CATEGORY_CELESTIAL: i32 = 2;

#[derive(Deserialize, JsonSchema, Default, Clone)]
pub struct Settings {
    /// Level of every skill, 0 to 5. Default 5.
    pub skill_level: Option<u8>,
    /// Skill levels by skill name, on top of `skill_level`, like {"Gunnery": 4}.
    #[serde(default)]
    pub skills: BTreeMap<String, u8>,
    /// Incoming damage for effective hitpoints; only the ratio matters. Default: equal parts.
    pub damage_profile: Option<DamageProfileInput>,
    /// Security of the solar system. Default high_sec.
    pub security: Option<SecurityInput>,
    /// A beacon in space by name, like "Class 6 Black Hole Effects".
    pub beacon: Option<String>,
}

#[derive(Deserialize, JsonSchema, Clone, Copy)]
pub struct DamageProfileInput {
    #[serde(default)]
    pub em: f64,
    #[serde(default)]
    pub explosive: f64,
    #[serde(default)]
    pub kinetic: f64,
    #[serde(default)]
    pub thermal: f64,
}

#[derive(Deserialize, JsonSchema, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum SecurityInput {
    HighSec,
    LowSec,
    NullSec,
    Wormhole,
}

impl Game {
    /// Close names for the type an "unknown type" error names.
    fn unknown_type_hint(&self, error: &str) -> String {
        match error.split_once("unknown type ") {
            Some((_, name)) => self.did_you_mean(
                name.lines().next().unwrap_or_default().trim_matches('"'),
                None,
            ),
            None => String::new(),
        }
    }

    /// A fit ready to calculate: skills and environment applied.
    pub(crate) fn load_fit(&self, text: &str, settings: &Settings) -> Result<Fit, String> {
        let character = self.character(settings)?;
        let imported = match import_fit(&self.sde, &self.info_name(), text, character.clone()) {
            /* esf/1 is often written without its header; add it, but count
             * lines as written. Importing skips the blank lines in front. */
            Err(import::Error::UnknownFormat) => {
                let blank = text.len() - text.trim_start().len();
                let blank = text[..blank].matches('\n').count();
                let text = format!("%esf/1\n{}", text.trim());
                import_fit(&self.sde, &self.info_name(), &text, character)
                    .map_err(|error| renumber(&error.to_string(), blank as i64 - 1))
            }
            imported => imported.map_err(|error| error.to_string()),
        }
        .map_err(|error| format!("{error}{}", self.unknown_type_hint(&error)))?;

        let mut fit = imported.fit;
        self.apply(&mut fit, settings)?;
        Ok(fit)
    }

    /// The character the settings describe.
    fn character(&self, settings: &Settings) -> Result<Character, String> {
        let level = settings.skill_level.unwrap_or(5);
        if level > 5 {
            return Err(format!("skill_level should be 0 to 5, not {level}"));
        }
        let mut character = Character::default();
        let skills = &mut character.skills;
        for skill_id in &self.skills {
            skills.insert(*skill_id, level);
        }
        for (name, level) in &settings.skills {
            if *level > 5 {
                return Err(format!("{name} should be 0 to 5, not {level}"));
            }
            let skill_id = self
                .find_type_id(name)
                .filter(|type_id| self.skills.contains(type_id))
                .ok_or_else(|| format!("no skill is named \"{name}\""))?;
            skills.insert(skill_id, *level);
        }
        Ok(character)
    }

    /// Apply the environment of the settings.
    fn apply(&self, fit: &mut Fit, settings: &Settings) -> Result<(), String> {
        if let Some(profile) = settings.damage_profile {
            let parts = [
                profile.em,
                profile.explosive,
                profile.kinetic,
                profile.thermal,
            ];
            if parts.iter().any(|part| part.is_nan() || *part < 0.0)
                || parts.iter().sum::<f64>() <= 0.0
            {
                return Err("damage_profile takes parts of 0 or more, not all 0".to_string());
            }
            fit.environment.damage_profile = DamageProfile {
                em: profile.em,
                explosive: profile.explosive,
                kinetic: profile.kinetic,
                thermal: profile.thermal,
            };
        }
        if let Some(security) = settings.security {
            fit.environment.security = match security {
                SecurityInput::HighSec => Security::HighSec,
                SecurityInput::LowSec => Security::LowSec,
                SecurityInput::NullSec => Security::NullSec,
                SecurityInput::Wormhole => Security::Wormhole,
            };
        }
        if let Some(name) = &settings.beacon {
            let type_id = self
                .find_type_id(name)
                .filter(|type_id| {
                    self.sde
                        .get_type(*type_id)
                        .is_some_and(|r#type| r#type.category_id() == CATEGORY_CELESTIAL)
                })
                .ok_or_else(|| {
                    format!(
                        "no beacon is named \"{name}\"{}",
                        self.did_you_mean(name, Some("Celestial"))
                    )
                })?;
            fit.incoming.extend(beacon(&self.sde, type_id));
        }
        Ok(())
    }

    pub(crate) fn calculate(&self, fit: &Fit, sources: bool) -> Calculation {
        let options = Options {
            sources,
            validate: true,
        };
        calculate(&self.sde, fit, &options)
    }

    /// The fit as canonical esf/1 text.
    pub(crate) fn to_esf(&self, fit: &Fit) -> Result<String, String> {
        let esf_fit = esf::from_fit(&self.sde, fit).map_err(|error| error.to_string())?;
        esf::save_esf(&self.sde, &[esf_fit]).map_err(|error| error.to_string())
    }

    pub(crate) fn item_label(&self, fit: &Fit, index: usize) -> String {
        let item = &fit.items[index];
        format!(
            "{}: {}",
            slot_label(item.slot),
            self.type_name(item.type_id)
        )
    }

    /// What a violation is about, without its numbers.
    pub(crate) fn violation_kind(&self, violation: &Violation) -> String {
        let rule = serde_json::to_value(violation.rule).unwrap_or_default();
        format!(
            "{:?} {} {} {}",
            violation.target, rule["type"], rule["resource"], rule["slot"]
        )
    }

    pub(crate) fn violation(&self, fit: &Fit, violation: &Violation) -> String {
        let target = match violation.target {
            Target::Ship => format!("ship {}", self.type_name(fit.ship.type_id)),
            Target::Item { index } => self.item_label(fit, index),
            Target::Charge { index } => format!("charge of {}", self.item_label(fit, index)),
        };
        format!("{target}: {}", self.rule(violation.rule))
    }

    fn rule(&self, rule: Rule) -> String {
        match rule {
            Rule::Resource {
                resource,
                used,
                available,
            } => format!(
                "not enough {}: {used:.2} used of {available:.2}",
                label(resource)
            ),
            Rule::Slots {
                slot,
                used,
                available,
            } => format!("too many in {} slots: {used} of {available}", label(slot)),
            Rule::WrongSlot { expected } => format!("belongs in a {} slot", label(expected)),
            Rule::NotAModule => "only a module goes in this slot".to_string(),
            Rule::NotADrone => "only a drone goes in the drone bay".to_string(),
            Rule::NotAFighter => "only a fighter goes here".to_string(),
            Rule::NotAnImplant => "only an implant or booster goes here".to_string(),
            Rule::SlotTaken => "another item is in this slot".to_string(),
            Rule::WrongSlotIndex { expected } => format!("belongs in slot {expected}"),
            Rule::SubsystemTaken => "another subsystem covers the same part".to_string(),
            Rule::NoPilot => "only works on a ship".to_string(),
            Rule::Skill {
                type_id,
                required,
                level,
            } => format!(
                "needs {} at {required}, trained to {level}",
                self.type_name(type_id)
            ),
            Rule::RigSize { ship, item } => format!("rig size {item}, the ship takes {ship}"),
            Rule::ShipRestricted => "cannot go on this ship".to_string(),
            Rule::CapitalItem => "a capital item on a ship that is not a capital".to_string(),
            Rule::MaxGroup {
                group_id,
                limit,
                used,
                allowed,
            } => format!(
                "{used} of group {} {}, {allowed} allowed",
                self.group_name(group_id),
                label(limit)
            ),
            Rule::MaxType {
                type_id,
                used,
                allowed,
            } => format!(
                "{used} of {} fitted, {allowed} allowed",
                self.type_name(type_id)
            ),
            Rule::ActiveWhileCloaked => "cannot be active while cloaked".to_string(),
            Rule::CannotCloak => "the ship cannot cloak".to_string(),
            Rule::ActivationBlocked => "activation is blocked".to_string(),
            Rule::NotAHull => "not a ship, structure, container or deployable".to_string(),
            Rule::NotAMode => "the mode is not a tactical mode".to_string(),
            Rule::NotASkill { type_id } => format!("{} is not a skill", self.type_name(type_id)),
            Rule::ChargeGroup => "a charge the module does not take".to_string(),
            Rule::ChargeSize { module, charge } => {
                format!("charge size {charge}, the module takes {module}")
            }
            rule => format!("{rule:?}"),
        }
    }
}

/// An error about a line, with `shift` added to the line it names, as long as
/// that stays a line.
fn renumber(error: &str, shift: i64) -> String {
    let Some((before, after)) = error.split_once("line ") else {
        return error.to_string();
    };
    let digits = after.bytes().take_while(u8::is_ascii_digit).count();
    match after[..digits].parse::<i64>().map(|line| line + shift) {
        Ok(line) if line >= 1 => format!("{before}line {line}{}", &after[digits..]),
        _ => error.to_string(),
    }
}

pub fn slot_label(slot: Slot) -> String {
    match slot {
        Slot::High(index) => format!("high {index}"),
        Slot::Medium(index) => format!("medium {index}"),
        Slot::Low(index) => format!("low {index}"),
        Slot::Rig(index) => format!("rig {index}"),
        Slot::Subsystem(index) => format!("subsystem {index}"),
        Slot::Service(index) => format!("service {index}"),
        Slot::FighterTube(index) => format!("fighter tube {index}"),
        Slot::FighterBay => "fighter bay".to_string(),
        Slot::Implant(index) => format!("implant {index}"),
        Slot::Booster(index) => format!("booster {index}"),
        Slot::DroneBay => "drone bay".to_string(),
        Slot::Cargo => "cargo".to_string(),
    }
}

/// The name serde gives a value.
pub fn label(value: impl serde::Serialize) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|value| value.as_str().map(str::to_string))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renumbers_lines() {
        assert_eq!(
            renumber("esf/1: line 2: unknown type \"Riftr\"", -1),
            "esf/1: line 1: unknown type \"Riftr\""
        );
        assert_eq!(renumber("line 2: no ship", 1), "line 3: no ship");
        assert_eq!(renumber("line 1: no ship", -1), "line 1: no ship");
        assert_eq!(renumber("no fit", -1), "no fit");
    }
}
