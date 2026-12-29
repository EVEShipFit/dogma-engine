//! Penalized `PostPercent` modifiers convert via `(100.0 + pct) / 100.0` rather
//! than `1.0 + pct / 100.0`, and penalized modifiers accumulate penalties
//! (`< 1.0`) before bonuses (`>= 1.0`) into a single factor applied once to the
//! attribute value. Both shift exact midpoint values across visible display
//! rounding boundaries.

use esf_dogma_engine::Options;

use crate::harness::{all, calculate, info};

/* Base maxVelocity = 230, Navigation V (+25%) = 287.5, rig (+6.6% penalized
 * PostPercent):
 *   (100 + 6.6) / 100: 287.5 * 1.0659999999999998 = 306.47499999999997 -> 306.47 m/s;
 *   1 + 6.6 / 100:     287.5 * 1.066              = 306.475            -> 306.48 m/s. */
const CARACAL_VELOCITY: &str = r#"%esf/1
Caracal "Penalized PostPercent velocity"

Medium Polycarbon Engine Housing II
"#;

/* Base maxTargetRange = 60,000 m, Long Range Targeting V (+25%) = 75,000 m,
 * Warp Core Stabilizer II (-40% penalized) + active unscripted Alumel-Wired
 * Enduring Sensor Booster (+27.5% penalized):
 *   75000 * (0.6 * 1.275) = 57374.99999999999 m -> 57.37 km;
 *   (75000 * 1.275) * 0.6 = 57375.0 m           -> 57.38 km. */
const AUGOROR_TARGET_RANGE: &str = r#"%esf/1
Augoror "Penalized penalty-before-bonus target range"

Alumel-Wired Enduring Sensor Booster

Warp Core Stabilizer II
"#;

regression! {
    caracal_velocity = CARACAL_VELOCITY, skills: all(5);
    augoror_target_range = AUGOROR_TARGET_RANGE, skills: all(5);
}

#[test]
fn penalized_rounding_boundaries() {
    let sde = info();
    let max_velocity = sde.attribute_name_to_id("maxVelocity").unwrap();
    let max_target_range = sde.attribute_name_to_id("maxTargetRange").unwrap();

    let (_, caracal) = calculate(CARACAL_VELOCITY, all(5), |_| {}, &Options::default());
    assert_eq!(
        caracal.ship.attributes[&max_velocity].value,
        306.474_999_999_999_97
    );

    let (_, augoror) = calculate(AUGOROR_TARGET_RANGE, all(5), |_| {}, &Options::default());
    assert_eq!(
        augoror.ship.attributes[&max_target_range].value,
        57_374.999_999_999_99
    );
}
