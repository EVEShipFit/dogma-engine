//! Unpenalized single `PostPercent` modifiers compute
//! `val * (100.0 + pct) / 100.0` rather than `val * (1.0 + pct / 100.0)`,
//! which shifts values across `.xx5` rounding boundaries in both directions.

use crate::harness::all;

/* Base power = 5, AWU V (-10%), rig (+5%): 5 * 90 / 100 * 105 / 100 = 4.725_f64
 * (< 4.725 exact) -> 4.72 MW, instead of 4.7250000000000005 -> 4.73 MW. */
const TURRET_DOWN: &str = r#"%esf/1
Punisher "PostPercent turret down"

Gatling Pulse Laser I

Small Energy Burst Aerator II
"#;

/* Base powerOutput = 62, Power Grid Management V (+25%), implant (+1%):
 * 62 * 101 / 100 * 125 / 100 = 78.275_f64 (> 78.275 exact) -> 78.28 MW,
 * instead of 78.27499999999999 -> 78.27 MW. */
const OUTPUT_UP: &str = r#"%esf/1
Retribution "PostPercent output up"

Inherent Implants 'Squire' Power Grid Management EG-601
"#;

/* Base powerOutput = 37, Power Grid Management V (+25%), implant (+2%):
 * 37 * 102 / 100 * 125 / 100 = 47.175_f64 (< 47.175 exact) -> 47.17 MW,
 * instead of 47.175000000000004 -> 47.18 MW. */
const OUTPUT_DOWN: &str = r#"%esf/1
Breacher "PostPercent output down"

Inherent Implants 'Squire' Power Grid Management EG-602
"#;

/* Each artillery has base power = 11, AWU V (-10%), rig (+5%) -> 10.39 MW
 * (instead of 10.40), so powerLoad = 87.48 <= powerOutput = 87.50 with zero
 * validation violations. */
const TIGHT_POWERGRID: &str = r#"%esf/1
Thrasher "Tight powergrid"

7x 280mm Howitzer Artillery II

1MN Y-S8 Compact Afterburner
Small Shield Booster II
Kinetic Shield Amplifier I

2x Gyrostabilizer II

Small Core Defense Capacitor Safeguard I
Small Projectile Burst Aerator II
Small Thermal Shield Reinforcer I
"#;

regression! {
    turret_down = TURRET_DOWN, skills: all(5);
    output_up = OUTPUT_UP, skills: all(5);
    output_down = OUTPUT_DOWN, skills: all(5);
    tight_powergrid = TIGHT_POWERGRID, skills: all(5);
}
