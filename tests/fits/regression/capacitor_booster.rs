//! A capacitor booster injects what its charge holds, so it takes load off the
//! capacitor instead of putting it on, and the depletion simulation credits it
//! while accounting for its reload pause between clips.
//!
//! An ancillary shield booster takes the same charge as fuel, and must not
//! hand the ship any capacitor for it.

use crate::harness::{all, none, outgoing};

const LOADED: &str = r#"%esf/1
Vexor "Capacitor booster loaded"

Medium Capacitor Booster II :Cap Booster 400
"#;

const EMPTY: &str = r#"%esf/1
Vexor "Capacitor booster empty"

Medium Capacitor Booster II
"#;

/* Runs dry in 40s without the booster; with reload time between two-charge
 * clips, it lasts longer but still depletes. */
const DRAINED: &str = r#"%esf/1
Vexor "Capacitor booster extends life"

5MN Microwarpdrive II
Medium Capacitor Booster II :Cap Booster 400

2x Medium Armor Repairer II
"#;

/* With a single-charge 800 GJ clip, average injection still outpaces the drain
 * even after the 10s reload pause. */
const STABLE: &str = r#"%esf/1
Vexor "Capacitor booster keeps up"

5MN Microwarpdrive II
Medium Capacitor Booster II :Navy Cap Booster 800

2x Medium Armor Repairer II
"#;

/* Forty small charges per clip: reload time only slightly trims the average
 * injection rate. */
const LARGE_CLIP: &str = r#"%esf/1
Vexor "Capacitor booster large clip"

Cryonic Medium Capacitor Booster :Cap Booster 25
"#;

const FUEL_ONLY: &str = r#"%esf/1
Caracal "Cap booster charge as fuel"

Medium Ancillary Shield Booster :Cap Booster 100
"#;

const NEUTRALIZER: &str = r#"%esf/1
Curse "Neutralizer"

Heavy Energy Neutralizer II
"#;

regression! {
    loaded_skills_5 = LOADED, skills: all(5);
    empty_skills_5 = EMPTY, skills: all(5);
    drained_skills_5 = DRAINED, skills: all(5);
    stable_skills_5 = STABLE, skills: all(5);
    large_clip_skills_0 = LARGE_CLIP, skills: none();
    fuel_only_skills_5 = FUEL_ONLY, skills: all(5);
    /* Projected drain against a cap booster verifies discrete reload cycles
     * do not leak phantom projected load. */
    projected_drain_skills_5 = LOADED, skills: all(5), edit: |fit| {
        fit.incoming.extend(outgoing(NEUTRALIZER, all(5)));
    };
}
