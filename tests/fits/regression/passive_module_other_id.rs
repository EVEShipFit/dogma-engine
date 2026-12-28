//! Passive effects on a module do not apply to its loaded charge, while passive
//! effects on the charge still apply to the module.

use crate::harness::all;

/* A Warp Disruption Field Generator II carries a passive `OtherID` effect
 * targeting `maxRangeHidden` on its loaded script. Whether online or active,
 * `maxRangeHidden` stays at its base 24000.0 while the script's own effects
 * still modify the module's `warpScrambleRange` and `capacitorNeed`. */
const ONLINE: &str = r#"%esf/1
Devoter "WDFG passive OtherID online"

Warp Disruption Field Generator II :Focused Warp Disruption Script !on
"#;

const ACTIVE: &str = r#"%esf/1
Devoter "WDFG passive OtherID active"

Warp Disruption Field Generator II :Focused Warp Disruption Script
"#;

regression! {
    wdfg_online = ONLINE, skills: all(5);
    wdfg_active = ACTIVE, skills: all(5);
}
