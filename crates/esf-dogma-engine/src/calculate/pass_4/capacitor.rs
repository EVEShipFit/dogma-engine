use esf_data::Info;

use super::super::Objects;
use super::super::attribute_ids::ATTRIBUTE_CAPACITOR_NEED_ID;
use super::super::item::{EffectOperator, Item, Origin};

const EFFECT_POWER_BOOSTER: i32 = 48;
/* Margin below peak recharge where discrete module ticks can still drain the capacitor dry. */
const SIMULATE_PEAK_DELTA_PERCENTAGE: f64 = 5.0;
/* A near-peak fit that survives a full hour of discrete ticks is treated as stable. */
const CAP_STABLE_TIME_MS: f64 = 3_600_000.0;

struct Reload {
    max_charges: u64,
    reload_time: f64,
    cycles_since_reload: u64,
}

struct Module {
    capacitor_need: f64,
    duration: f64,
    time_next: f64,
    reload: Option<Reload>,
}

fn value_of(item: &Item, attribute_id: Option<i32>) -> Option<f64> {
    attribute_id.and_then(|id| item.attributes.get(&id)?.value.get())
}

fn has_effect(info: &impl Info, type_id: i32, effect_id: i32) -> bool {
    info.get_dogma_effects(type_id)
        .into_iter()
        .flatten()
        .any(|effect| effect.effect_id() == effect_id)
}

/* Read per-cycle capacitor drain directly from the underlying attributes
 * instead of multiplying `capacitorPeakLoad` back by `cycleTime / 1000.0`,
 * which loses precision on non-power-of-two cycle times. Only subtract
 * `powerTransferAmount` when it actually reduces the module's own
 * `capacitorPeakLoad` (energy nosferatus), not when it transfers capacitor
 * to a remote target (remote capacitor transmitters). */
fn per_cycle_capacitor_need(
    item: &Item,
    attr_capacitor_peak_load_id: i32,
    attr_power_transfer_amount_id: Option<i32>,
    capacitor_peak_load: f64,
    duration: f64,
) -> f64 {
    let cap_need = value_of(item, Some(ATTRIBUTE_CAPACITOR_NEED_ID));
    let subtracts_transfer = attr_power_transfer_amount_id.is_some_and(|transfer_id| {
        item.attributes
            .get(&attr_capacitor_peak_load_id)
            .is_some_and(|attribute| {
                attribute.effects.iter().any(|effect| {
                    effect.operator == EffectOperator::ModSub
                        && matches!(
                            effect.origin,
                            Origin::Effect {
                                source_category,
                                attribute_id,
                                ..
                            } if attribute_id == transfer_id && source_category.runs_at(item.state)
                        )
                })
            })
    });
    let cap_income = subtracts_transfer
        .then(|| value_of(item, attr_power_transfer_amount_id))
        .flatten();

    match (cap_need, cap_income) {
        (Some(need), Some(income)) => need - income,
        (Some(need), None) => need,
        (None, Some(income)) => -income,
        (None, None) => capacitor_peak_load * duration / 1000.0,
    }
}

pub fn attribute_capacitor_depletes_in(info: &impl Info, objects: &mut Objects) {
    /* Amount of seconds it takes for the capacitor to deplete; or negative if it is stable. */

    let (
        Some(attr_capacitor_peak_delta_id),
        Some(attr_capacitor_capacity_id),
        Some(attr_recharge_rate_id),
        Some(attr_capacitor_peak_load_id),
        Some(attr_cycle_time_id),
        Some(attr_capacitor_depletes_in_id),
    ) = (
        info.attribute_name_to_id("capacitorPeakDelta"),
        info.attribute_name_to_id("capacitorCapacity"),
        info.attribute_name_to_id("rechargeRate"),
        info.attribute_name_to_id("capacitorPeakLoad"),
        info.attribute_name_to_id("cycleTime"),
        info.attribute_name_to_id("capacitorDepletesIn"),
    )
    else {
        return;
    };

    if !objects
        .ship
        .attributes
        .contains_key(&attr_capacitor_peak_delta_id)
    {
        return;
    }

    let mut depletes_in = -1000.0;

    let peak_delta = objects
        .ship
        .attributes
        .get(&attr_capacitor_peak_delta_id)
        .unwrap()
        .value
        .get()
        .unwrap();
    let peak_delta_percentage = value_of(
        &objects.ship,
        info.attribute_name_to_id("capacitorPeakDeltaPercentage"),
    );
    let near_peak = peak_delta >= 0.0
        && peak_delta_percentage.is_some_and(|pct| pct < SIMULATE_PEAK_DELTA_PERCENTAGE);

    if peak_delta < 0.0 || near_peak {
        let attr_capacitor_capacity = objects
            .ship
            .attributes
            .get(&attr_capacitor_capacity_id)
            .unwrap();
        let attr_recharge_rate = objects.ship.attributes.get(&attr_recharge_rate_id).unwrap();

        let attr_cap_injection_id = info.attribute_name_to_id("capacitorInjectionAmount");
        let attr_charge_amount_id = info.attribute_name_to_id("chargeAmount");
        let attr_charge_rate_id = info.attribute_name_to_id("chargeRate");
        let attr_reload_time_id = info.attribute_name_to_id("reloadTime");
        let attr_power_transfer_amount_id = info.attribute_name_to_id("powerTransferAmount");

        /* Find all modules consuming or bringing in capacitor. */
        let mut modules = Vec::new();
        let mut module_load = 0.0;
        let mut instant = false;
        for item in &objects.items {
            if !item.is_module() || !item.state.is_active() {
                continue;
            }

            if !item.attributes.contains_key(&attr_capacitor_peak_load_id)
                || !item.attributes.contains_key(&attr_cycle_time_id)
            {
                continue;
            }

            let duration = item
                .attributes
                .get(&attr_cycle_time_id)
                .unwrap()
                .value
                .get()
                .unwrap();

            /* Unlike capacitorNeed, peak load is net of capacitor a nosferatu brings in. */
            let capacitor_peak_load = item
                .attributes
                .get(&attr_capacitor_peak_load_id)
                .unwrap()
                .value
                .get()
                .unwrap();

            if duration <= 0.0 {
                instant |= capacitor_peak_load > 0.0;
                continue;
            }

            module_load += capacitor_peak_load * item.quantity as f64;

            /* A capacitor booster injects its full charge bonus every cycle, then
             * pauses for reloadTime once its clip empties. */
            if has_effect(info, item.type_id, EFFECT_POWER_BOOSTER) {
                let injection = item
                    .charge
                    .is_some()
                    .then(|| value_of(item, attr_cap_injection_id))
                    .flatten()
                    .unwrap_or(0.0);
                let charges = value_of(item, attr_charge_amount_id).unwrap_or(0.0);
                let max_charges = match value_of(item, attr_charge_rate_id) {
                    Some(rate) if rate.is_finite() && rate > 0.0 => (charges / rate).floor(),
                    _ => charges,
                };

                if injection.is_finite()
                    && injection > 0.0
                    && max_charges.is_finite()
                    && max_charges >= 1.0
                {
                    let reload_time = value_of(item, attr_reload_time_id).unwrap_or(0.0);
                    let reload = (reload_time.is_finite() && reload_time > 0.0).then_some(Reload {
                        max_charges: max_charges as u64,
                        reload_time,
                        cycles_since_reload: 0,
                    });

                    modules.push(Module {
                        capacitor_need: -injection * item.quantity as f64,
                        duration,
                        time_next: 0.0,
                        reload,
                    });
                }
                continue;
            }

            let per_cycle_need = per_cycle_capacitor_need(
                item,
                attr_capacitor_peak_load_id,
                attr_power_transfer_amount_id,
                capacitor_peak_load,
                duration,
            );

            modules.push(Module {
                capacitor_need: per_cycle_need * item.quantity as f64,
                duration,
                time_next: 0.0,
                reload: None,
            });
        }

        /* What is aimed at the fit drains it without a cycle of its own, so
         * it is whatever the fit's own modules do not account for. */
        let projected_load = objects
            .ship
            .attributes
            .get(&attr_capacitor_peak_load_id)
            .and_then(|attribute| attribute.value.get())
            .unwrap_or(0.0)
            - module_load;

        if instant {
            depletes_in = 0.0;
        } else if !modules.is_empty() || projected_load > 0.0 {
            let capacitor_capacity = attr_capacitor_capacity.value.get().unwrap();
            let recharge_rate = attr_recharge_rate.value.get().unwrap();

            let mut capacitor = capacitor_capacity;
            let mut time_last = 0.0;
            let mut time_next = 0.0;

            let horizon = match near_peak {
                true => CAP_STABLE_TIME_MS,
                false => f64::INFINITY,
            };

            /* Simulate the capacitor to find out when it depletes. */
            while capacitor > 0.0 && time_next < horizon {
                capacitor = (1.0
                    + (f64::sqrt(capacitor / capacitor_capacity) - 1.0)
                        * f64::exp(5.0 * (time_last - time_next) / recharge_rate))
                .powi(2)
                    * capacitor_capacity;
                capacitor -= projected_load * (time_next - time_last) / 1000.0;

                time_last = time_next;
                time_next = f64::INFINITY;

                for module in &mut modules {
                    if module.time_next <= time_last {
                        capacitor -= module.capacitor_need;
                        module.time_next += module.duration;
                        if let Some(reload) = &mut module.reload {
                            reload.cycles_since_reload += 1;
                            if reload.cycles_since_reload >= reload.max_charges {
                                module.time_next += reload.reload_time;
                                reload.cycles_since_reload = 0;
                            }
                        }
                    }

                    /* Find the next module that would use capacitor. */
                    time_next = f64::min(time_next, module.time_next);
                }

                /* Without a module to tick the clock, step a second at a
                 * time so a drain from outside still gets simulated. */
                if !time_next.is_finite() {
                    time_next = time_last + 1000.0;
                }

                /* Clamped after the whole step, so module order does not matter. */
                if capacitor > capacitor_capacity {
                    capacitor = capacitor_capacity;
                }
            }

            if capacitor <= 0.0 {
                depletes_in = time_last;
            }
        }
    }

    objects
        .ship
        .add_attribute(attr_capacitor_depletes_in_id, 0.0, depletes_in / 1000.0);
}

pub fn attribute_capacitor_stable_percentage(info: &impl Info, objects: &mut Objects) {
    /* The capacitor level a stable fit settles at; zero when it is not stable. */

    let (Some(attr_capacitor_peak_delta_percentage_id), Some(attr_capacitor_stable_percentage_id)) = (
        info.attribute_name_to_id("capacitorPeakDeltaPercentage"),
        info.attribute_name_to_id("capacitorStablePercentage"),
    ) else {
        return;
    };

    let Some(peak_delta_percentage) = objects
        .ship
        .attributes
        .get(&attr_capacitor_peak_delta_percentage_id)
        .and_then(|attribute| attribute.value.get())
    else {
        return;
    };

    let depletes = value_of(
        &objects.ship,
        info.attribute_name_to_id("capacitorDepletesIn"),
    )
    .is_some_and(|seconds| seconds >= 0.0);

    /* Recharge is fastest at a quarter full, so a fit with no headroom left
     * settles exactly there; solving recharge against drain gives the rest.
     * More capacitor comes in than goes out above 100%, so it stays full.
     * Near peak recharge, discrete module ticks can still drain the capacitor
     * dry even when average recharge matches or exceeds average load. */
    let stable_percentage = if peak_delta_percentage < 0.0 || depletes {
        0.0
    } else {
        let level = (1.0 + f64::sqrt(peak_delta_percentage / 100.0)) / 2.0;
        f64::min(100.0, level * level * 100.0)
    };

    objects.ship.add_attribute(
        attr_capacitor_stable_percentage_id,
        100.0,
        stable_percentage,
    );
}
