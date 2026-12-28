//! Pass 2 collects character skills before items, so skills consistently
//! precede implants, boosters, rigs, and modules.

use crate::harness::all;

/* Base powerOutput = 62, Power Grid Management V (+25%), implant (+5%):
 * skill first:   62 * 125 / 100 * 105 / 100 = 81.375 (exact) -> 81.38 MW;
 * implant first: 62 * 105 / 100 * 125 / 100 = 81.37499999999999 -> 81.37 MW. */
const SKILLS_BEFORE_IMPLANTS: &str = r#"%esf/1
Retribution "Skills before implants"

Inherent Implants 'Squire' Power Grid Management EG-605
"#;

regression! {
    skills_before_implants = SKILLS_BEFORE_IMPLANTS, skills: all(5);
}
