//! Where the capacitor settles once recharge and drain cancel out.
//!
//! Checked against EVE itself: at these skills the fitting window reports 63.0%
//! excess capacitor recharge rate, so `capacitorPeakDeltaPercentage` has to
//! land there for the level it feeds to mean anything.

use crate::harness::{all, none};

const STABLE: &str = r#"%esf/1
Dominix "Capacitor stable"

Heavy Energy Neutralizer I

5x Cap Recharger II
"#;

/* Average load matches peak recharge (5.0 GJ/s vs 5.0 GJ/s), yet discrete
 * module ticks oscillate away from peak recharge and drain the capacitor dry
 * at 2800s. */
const NEAR_PEAK_DEPLETES: &str = r#"%esf/1
Kestrel "Near-peak capacitor depletion"

2x Auto Targeting System II

PL-0 Scoped Cargo Scanner
"#;

/* Initial tick draws 30 + 33.75 + 54 + 20 + 80 + 26 = 243.75 GJ against
 * 243.75 GJ capacity (325 GJ base reduced 25% by the microwarpdrive).
 * Round-tripping the assault damage control's 26 GJ through capacitorPeakLoad
 * at 158,775 ms cycle time drops 1 ULP and misses depletion at t = 0. */
const EXACT_INITIAL_DEPLETION: &str = r#"%esf/1
Jaguar "Exact initial capacitor depletion"

Small EMP Smartbomb I

5MN Microwarpdrive I
Medium Shield Booster I
Thermal Shield Hardener I

2x Small Armor Repairer I
FFR Enduring Assault Damage Control
"#;

/* A remote capacitor transmitter carries powerTransferAmount for its target
 * while draining its own capacitorNeed; only nosferatus credit themselves. */
const REMOTE_CAPACITOR_TRANSMITTER: &str = r#"%esf/1
Rifter "Remote capacitor transmitter drain"

2x Small Remote Capacitor Transmitter II
"#;

/* The overheated heavy nosferatu cycles at exactly twice the overheated remote
 * capacitor transmitter's duration (7,823.72 ms vs 3,911.86 ms). Repeated
 * floating-point addition drifts across 152 cycles, splitting the simultaneous
 * drain and injection at 594.60 s and depleting one cycle early instead of at
 * 598.51 s. */
const HARMONIC_TICKS: &str = r#"%esf/1
Dominix "Harmonic capacitor ticks"

Civilian Small Remote Shield Booster !heat
Tairei's Modified Heavy Energy Nosferatu !heat
Medium 'Ditch' Energy Neutralizer !heat
Medium Radiative Scoped Remote Capacitor Transmitter !heat

Low-grade Talisman Beta
Low-grade Talisman Epsilon
Low-grade Talisman Omega
"#;

regression! {
    stable = STABLE, skills: all(0).with("Capacitor Systems Operation", 3).with("Capacitor Management", 3);
    near_peak_depletes = NEAR_PEAK_DEPLETES, skills: none();
    exact_initial_depletion = EXACT_INITIAL_DEPLETION, skills: all(5).with("Capacitor Management", 0);
    remote_capacitor_transmitter = REMOTE_CAPACITOR_TRANSMITTER, skills: all(5);
    harmonic_ticks = HARMONIC_TICKS, skills: all(5);
}
