//! What the ship only has so much of.

use crate::harness::all;

const FITTING: &str = r#"%esf/1
Rifter "Fitting"

3x Warp Disruptor II

1600mm Steel Plates II
"#;

const CALIBRATION: &str = r#"%esf/1
Rifter "Calibration"

3x Small Projectile Collision Accelerator I
"#;

const MANY_DRONES: &str = r#"%esf/1
Vexor "Many drones"

13x Hammerhead II
"#;

const FEW_DRONES: &str = r#"%esf/1
Vexor "Few drones"

5x Hobgoblin II
"#;

const CARGO: &str = r#"%esf/1
Rifter "Cargo"

100000x EMP S
"#;

/* Core Scanner Probe I has volume 0.1 m3; widening f32 directly gives
 * 0.10000000149 * 1400 = 140.00000209, past the 1e-9 slack on Rifter's
 * 140 m3 cargo bay. With sde_decimal it is 140.0 exact and fits. */
const FULL_CARGO: &str = r#"%esf/1
Rifter "Full cargo"

1400x Core Scanner Probe I
"#;

/* Each 1400mm artillery has base cpu 47, hull pre_mul 0.5, and Weapon Upgrades
 * V (-25%) = 17.625 exact. Half-away-from-zero rounding gives 17.63 each, so
 * cpuLoad is 427.54 against cpuOutput 427.50 (without rounding it would be
 * 427.50 and fit). */
const TIGHT_CPU: &str = r#"%esf/1
Tornado "Tight CPU"

8x 1400mm Howitzer Artillery II

10MN Afterburner II
Large Shield Extender II
Large Azeotropic Restrained Shield Extender
2x Tracking Computer II

3x Gyrostabilizer II
Reactor Control Unit II

Medium Ancillary Current Router I
Medium Ionic Field Projector II
Medium EM Shield Reinforcer II
"#;

validation! {
    cpu_and_powergrid = FITTING, skills: all(5);
    calibration = CALIBRATION, skills: all(5);
    drone_bay = MANY_DRONES, skills: all(5);
    launched_drones = FEW_DRONES, skills: all(5).with("Drones", 0);
    cargo_bay = CARGO, skills: all(5);
    full_cargo_bay = FULL_CARGO, skills: all(5);
    tight_cpu = TIGHT_CPU, skills: all(5);
}
