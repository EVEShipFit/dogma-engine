//! Skills and implants are cached together on the character and applied to the
//! ship as a single `PostPercent` modifier (`factor * 100.0 - 100.0`), while
//! boosters apply later and are not folded into the character modifier.

use crate::harness::all;

/* Base powerOutput = 575, Power Grid Management V (+25%), implant (+2%):
 * combined:   factor = 1.0 * 125 / 100 * 102 / 100 = 1.2749999999999999,
 *             combined = factor * 100 - 100 = 27.499999999999986,
 *             575 * (100 + combined) / 100 = 733.1249999999999 -> 733.12 MW;
 * sequential: 575 * 125 / 100 * 102 / 100 = 733.125 -> 733.13 MW. */
const COMBINED_PG_2: &str = r#"%esf/1
Celestis "Combined PG 2%"

Inherent Implants 'Squire' Power Grid Management EG-602
"#;

/* Base cpuOutput = 375, CPU Management V (+25%), implant (+2%):
 * combined:   375 * (100 + combined) / 100 = 478.12499999999994 -> 478.12 tf;
 * sequential: 375 * 125 / 100 * 102 / 100 = 478.125 -> 478.13 tf. */
const COMBINED_CPU_2: &str = r#"%esf/1
Celestis "Combined CPU 2%"

Zainou 'Gypsy' CPU Management EE-602
"#;

regression! {
    combined_pg_2 = COMBINED_PG_2, skills: all(5);
    combined_cpu_2 = COMBINED_CPU_2, skills: all(5);
}
