//! Turning esf/1 fits into fits the dogma engine calculates, and back.

use std::collections::BTreeSet;

use esf_data::InfoEsf;
use esf_dogma_engine::{
    Character, Charge, Environment, Fit, FitItem, Mutation, Projection, Ship, Slot,
    State as EngineState,
};

use esf::{Entry, EsfFit, Kind, Location, State};

use super::Error;
use super::catalog::SdeCatalog;
use super::lookup::Lookup;

const ATTRIBUTE_IMPLANTNESS: i32 = 331;
const ATTRIBUTE_BOOSTERNESS: i32 = 1087;

fn rack_of(kind: Kind) -> Option<Location> {
    match kind {
        Kind::Sub => Some(Location::Sub),
        Kind::High => Some(Location::High),
        Kind::Mid => Some(Location::Mid),
        Kind::Low => Some(Location::Low),
        Kind::Rig => Some(Location::Rig),
        Kind::Svc => Some(Location::Svc),
        Kind::Fighter => Some(Location::Tube),
        _ => None,
    }
}

fn engine_id(id: u32) -> Result<i32, Error> {
    i32::try_from(id).map_err(|_| Error::Fit(format!("ID {id} is out of range")))
}

fn esf_id(id: i32) -> Result<u32, Error> {
    u32::try_from(id).map_err(|_| Error::Fit(format!("ID {id} is out of range")))
}

fn rack_slot(rack: Location, index: u8) -> Slot {
    match rack {
        Location::High => Slot::High(index),
        Location::Mid => Slot::Medium(index),
        Location::Low => Slot::Low(index),
        Location::Rig => Slot::Rig(index),
        Location::Sub => Slot::Subsystem(index),
        Location::Tube => Slot::FighterTube(index),
        _ => Slot::Service(index),
    }
}

fn slot_rack(slot: Slot) -> Option<(Location, u8)> {
    match slot {
        Slot::High(index) => Some((Location::High, index)),
        Slot::Medium(index) => Some((Location::Mid, index)),
        Slot::Low(index) => Some((Location::Low, index)),
        Slot::Rig(index) => Some((Location::Rig, index)),
        Slot::Subsystem(index) => Some((Location::Sub, index)),
        Slot::Service(index) => Some((Location::Svc, index)),
        Slot::FighterTube(index) => Some((Location::Tube, index)),
        _ => None,
    }
}

fn too_many(rack: Location) -> Error {
    Error::Fit(format!("too many {rack} slots"))
}

fn next_index(counters: &mut [u32; 7], rack: Location, count: u32) -> Result<u8, Error> {
    let at = match rack {
        Location::Tube => 6,
        _ => rack as usize - 1,
    };
    let counter = &mut counters[at];
    let index = u8::try_from(*counter).map_err(|_| too_many(rack))?;
    *counter += count;
    Ok(index)
}

fn first_index(
    counters: &mut [u32; 7],
    rack: Location,
    entry: &Entry,
    count: u32,
) -> Result<u8, Error> {
    match entry.slot {
        Some(slot) => slot
            .checked_sub(1)
            .and_then(|index| u8::try_from(index).ok())
            .ok_or_else(|| too_many(rack)),
        None => next_index(counters, rack, count),
    }
}

/// The fit a document is about: the first one no other fit carries.
pub fn main_fit(fits: &[EsfFit]) -> Option<&EsfFit> {
    let carried = |fit: &EsfFit| {
        fits.iter().flat_map(|other| &other.entries).any(|entry| {
            entry.type_id == fit.hull
                && entry
                    .fit_name
                    .as_deref()
                    .zip(fit.name.as_deref())
                    .is_some_and(|(left, right)| esf::fold(left) == esf::fold(right))
        })
    };
    fits.iter().find(|fit| !carried(fit))
}

/// Turn a fit into one the dogma engine calculates, without skills.
///
/// # Errors
///
/// [`Error::Fit`] if the fit is not of a ship, structure, container or
/// deployable, an id does not fit an `i32`, a rack has more than 256 slots, or
/// a mutaplasmid does not apply to its item.
pub fn to_fit(info: &impl InfoEsf, fit: &EsfFit) -> Result<Fit, Error> {
    let lookup = Lookup { info };
    let hull = fit.hull.map(engine_id).transpose()?;
    let Some(hull) =
        hull.filter(|hull| matches!(lookup.classify(*hull), Kind::Hull | Kind::Container))
    else {
        return Err(Error::Fit(
            "only a fit of a ship, structure, container or deployable can be calculated"
                .to_string(),
        ));
    };

    /* What a container lists is what it holds, like a fit without a ship. */
    let container = lookup.classify(hull) == Kind::Container;

    let mut items = Vec::new();
    let mut counters = [0; 7];

    for entry in &fit.entries {
        let count = entry.count.unwrap_or(1);
        let Some(type_id) = entry.type_id.map(engine_id).transpose()? else {
            if let Some(rack) = entry.location {
                next_index(&mut counters, rack, count)?;
            }
            continue;
        };
        let kind = lookup.classify(type_id);

        let state = match entry.state {
            Some(State::Off) => EngineState::Offline,
            Some(State::On) => EngineState::Online,
            Some(State::Heat) => EngineState::Overload,
            None if matches!(kind, Kind::Implant | Kind::Booster) => EngineState::Online,
            None if lookup.is_active(type_id) => EngineState::Active,
            None => EngineState::Online,
        };

        let mut item = FitItem {
            type_id,
            slot: Slot::Cargo,
            quantity: count,
            state: EngineState::Offline,
            charge: entry
                .charge
                .map(|type_id| engine_id(type_id).map(|type_id| Charge { type_id }))
                .transpose()?,
            mutation: None,
            fighter_abilities: None,
            booster_side_effects: BTreeSet::new(),
            spool: None,
        };
        let mutaplasmid = entry.mutaplasmid.map(engine_id).transpose()?;
        if let Some(mutaplasmid) = mutaplasmid {
            item.type_id = lookup.mutated(mutaplasmid, type_id).ok_or_else(|| {
                Error::Fit(format!(
                    "mutaplasmid {mutaplasmid} does not apply to {type_id}"
                ))
            })?;
        }
        if mutaplasmid.is_some() || !entry.overrides.is_empty() {
            let attributes = entry.overrides.iter().map(|&(attribute_id, value)| {
                engine_id(attribute_id).map(|attribute_id| (attribute_id, value))
            });
            item.mutation = Some(Mutation {
                base: type_id,
                attributes: attributes.collect::<Result<_, _>>()?,
            });
        }

        if container {
            items.push(item);
            continue;
        }

        let character_slot = |attribute_id| {
            lookup
                .attribute(type_id, attribute_id)
                .map(|index| index as i64)
        };

        let rack = rack_of(kind).filter(|rack| entry.location.is_none_or(|at| at == *rack));
        match (kind, entry.location) {
            _ if entry.fit_name.is_some() => {}
            (Kind::Fighter, _) if rack.is_some() => {
                item.slot =
                    Slot::FighterTube(first_index(&mut counters, Location::Tube, entry, 1)?);
                item.state = state;
                item.quantity = entry
                    .count
                    .or_else(|| lookup.squadron_size(type_id))
                    .unwrap_or(1);
            }
            _ if rack.is_some() => {
                let rack = rack.unwrap();
                let first = first_index(&mut counters, rack, entry, count)?;
                for index in 0..count {
                    let index =
                        u8::try_from(u32::from(first) + index).map_err(|_| too_many(rack))?;
                    items.push(FitItem {
                        slot: rack_slot(rack, index),
                        quantity: 1,
                        state,
                        ..item.clone()
                    });
                }
                continue;
            }
            (Kind::Drone, None) => {
                item.slot = Slot::DroneBay;
                item.state = state;
            }
            (Kind::Drone, Some(Location::Bay)) => item.slot = Slot::DroneBay,
            (Kind::Fighter, Some(Location::Bay)) => item.slot = Slot::FighterBay,
            (Kind::Implant, None) => {
                if let Some(index) =
                    character_slot(ATTRIBUTE_IMPLANTNESS).and_then(|index| u8::try_from(index).ok())
                {
                    item.slot = Slot::Implant(index);
                    item.state = state;
                }
            }
            (Kind::Booster, None) => {
                if let Some(index) = character_slot(ATTRIBUTE_BOOSTERNESS)
                    .and_then(|index| u16::try_from(index).ok())
                {
                    item.slot = Slot::Booster(index);
                    item.state = state;
                }
            }
            _ => {}
        }
        items.push(item);
    }

    Ok(Fit {
        name: fit.name.clone(),
        ship: Ship {
            type_id: hull,
            mode: fit.mode.map(engine_id).transpose()?,
        },
        items,
        character: Character::default(),
        environment: Environment::default(),
        incoming: Projection::default(),
    })
}

fn entry(info: &impl InfoEsf, item: &FitItem) -> Result<Entry, Error> {
    let charge = item.charge.as_ref().map(|charge| charge.type_id);
    let mut entry = Entry {
        type_id: Some(esf_id(item.type_id)?),
        count: Some(item.quantity),
        charge: charge.map(esf_id).transpose()?,
        ..Entry::default()
    };

    if let Some(mutation) = &item.mutation {
        entry.overrides = mutation
            .attributes
            .iter()
            .map(|(id, value)| esf_id(*id).map(|id| (id, *value)))
            .collect::<Result<_, _>>()?;
        if mutation.base != item.type_id
            && let Some(mutaplasmid) =
                info.find_mutaplasmid(mutation.base, item.type_id, &mutation.attributes)
        {
            entry.type_id = Some(esf_id(mutation.base)?);
            entry.mutaplasmid = Some(esf_id(mutaplasmid)?);
        }
    }

    let state = match item.state {
        EngineState::Offline => Some(State::Off),
        EngineState::Online => Some(State::On),
        EngineState::Active => None,
        EngineState::Overload => Some(State::Heat),
    };
    match item.slot {
        Slot::DroneBay | Slot::FighterBay if item.state == EngineState::Offline => {
            entry.location = Some(Location::Bay);
        }
        Slot::Implant(_) | Slot::Booster(_) => {
            entry.count = None;
            entry.state = state.filter(|state| *state == State::Off);
        }
        Slot::Cargo => entry.location = Some(Location::Cargo),
        _ => entry.state = state,
    }
    Ok(entry)
}

/// Turn a fit the dogma engine calculates into an esf/1 fit.
///
/// # Errors
///
/// [`Error::Fit`] if an id is negative, and [`Error::Esf`] if the fit names a
/// type `info` does not know.
pub fn from_fit(info: &impl InfoEsf, fit: &Fit) -> Result<EsfFit, Error> {
    let mut racks: Vec<(Location, [Option<&FitItem>; 256])> = Vec::new();
    let mut entries = Vec::new();

    for item in fit.items.iter().filter(|item| item.quantity > 0) {
        let Some((rack, index)) = slot_rack(item.slot) else {
            entries.push(entry(info, item)?);
            continue;
        };
        let at = match racks.iter().position(|(location, _)| *location == rack) {
            Some(at) => at,
            None => {
                racks.push((rack, [None; 256]));
                racks.len() - 1
            }
        };
        racks[at].1[usize::from(index)] = Some(item);
    }

    for (rack, slots) in racks {
        let mut position = 0;
        let slots = (0..=u8::MAX).zip(slots);
        for (index, item) in slots.filter_map(|(index, item)| Some((index, item?))) {
            if index > position {
                entries.push(Entry {
                    count: Some(u32::from(index - position)),
                    location: Some(rack),
                    ..Entry::default()
                });
            }
            let entry = entry(info, item)?;
            entries.push(Entry {
                count: entry.count.filter(|_| rack == Location::Tube),
                ..entry
            });
            position = index.saturating_add(1);
        }
    }

    let esf_fit = EsfFit {
        hull: Some(esf_id(fit.ship.type_id)?),
        name: fit.name.clone().filter(|name| !name.is_empty()),
        mode: fit.ship.mode.map(esf_id).transpose()?,
        entries,
    };
    let catalog = SdeCatalog::new(info);
    let text = esf::save(&[esf_fit], &catalog)?;
    let mut fits = esf::load(text, &catalog)?;
    Ok(fits.remove(0))
}
