use esf_data::Info;

use super::super::Objects;
use super::super::attribute_ids::{ATTRIBUTE_CAPACITY_ID, ATTRIBUTE_VOLUME_ID};
use super::super::item::Item;
use super::Scratch;

const EFFECT_POWER_BOOSTER: i32 = 48;

/* Dogma has no floor operator, so its chargeAmount and speedOfReload modifiers
 * divide capacity by charge volume as a float and divide by raw capacity when
 * unloaded. EVE loads whole charges (floor(capacity / volume)), fires whole
 * cycles per clip, produces zero reload DPS or capacitor injection when a
 * loaded charge does not fit, and waits moduleReactivationDelay after every
 * shot in place of amortized reloadTime whenever reactivation delay exceeds
 * reloadTime. */
pub fn calculate(info: &impl Info, objects: &Objects, scratch: &Scratch) {
    let attr_charge_amount = info.attribute_name_to_id("chargeAmount");
    let attr_speed_of_reload = info.attribute_name_to_id("speedOfReload");
    let attr_reload_time = info.attribute_name_to_id("reloadTime");
    let attr_reactivation_delay = info.attribute_name_to_id("moduleReactivationDelay");
    let attr_charge_rate = info.attribute_name_to_id("chargeRate");
    let attr_dps_with_reload = info.attribute_name_to_id("damagePerSecondWithReload");
    let attr_cap_injection = info.attribute_name_to_id("capacitorInjectionAmount");

    for item in &objects.items {
        if !item.is_in_ship() {
            continue;
        }

        let Some(charge) = item.charge.as_deref() else {
            /* Without a charge loaded, do not divide reloadTime by raw capacity. */
            pin(item, attr_speed_of_reload, 0.0);
            continue;
        };

        if !item
            .attributes
            .get(ATTRIBUTE_CAPACITY_ID)
            .is_some_and(|attribute| attribute.is_owned())
        {
            continue;
        }

        let capacity = item.calculated_value(info, objects, scratch, ATTRIBUTE_CAPACITY_ID);
        let volume = charge.calculated_value(info, objects, scratch, ATTRIBUTE_VOLUME_ID);
        let charges =
            if capacity.is_finite() && volume.is_finite() && capacity > 0.0 && volume > 0.0 {
                (capacity / volume).floor()
            } else {
                0.0
            };
        pin(item, attr_charge_amount, charges);

        let charge_rate = attr_charge_rate
            .filter(|&id| item.attributes.contains_key(id))
            .map(|id| item.calculated_value(info, objects, scratch, id));
        let cycles = match charge_rate {
            Some(rate) if rate.is_finite() && rate > 0.0 => (charges / rate).floor(),
            _ => charges,
        };

        if cycles == 0.0 {
            pin(item, attr_speed_of_reload, 0.0);
            pin(item, attr_dps_with_reload, 0.0);
            if has_effect(info, item.type_id, EFFECT_POWER_BOOSTER) {
                pin(item, attr_cap_injection, 0.0);
            }
        } else if item.state.is_active()
            && let Some(reload_time_id) = attr_reload_time
            && item.attributes.contains_key(reload_time_id)
            && attr_speed_of_reload.is_some_and(|id| item.attributes.contains_key(id))
        {
            let reload_time = item.calculated_value(info, objects, scratch, reload_time_id);
            if reload_time.is_finite() && reload_time >= 0.0 {
                let reactivation_delay = attr_reactivation_delay
                    .filter(|&id| item.attributes.contains_key(id))
                    .map(|id| item.calculated_value(info, objects, scratch, id))
                    .filter(|delay| delay.is_finite());
                let delay = match reactivation_delay {
                    Some(delay) if delay > reload_time => delay,
                    _ => reload_time / cycles,
                };
                pin(item, attr_speed_of_reload, delay);
            }
        }
    }
}

fn pin(item: &Item, attribute_id: Option<i32>, value: f64) {
    if let Some(attribute) = attribute_id.and_then(|id| item.attributes.get(id)) {
        attribute.set_value(value);
    }
}

fn has_effect(info: &impl Info, type_id: i32, effect_id: i32) -> bool {
    info.get_dogma_effects(type_id)
        .into_iter()
        .flatten()
        .any(|effect| effect.effect_id() == effect_id)
}
