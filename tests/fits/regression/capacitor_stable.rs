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

regression! {
    stable = STABLE, skills: all(0).with("Capacitor Systems Operation", 3).with("Capacitor Management", 3);
    near_peak_depletes = NEAR_PEAK_DEPLETES, skills: none();
}
