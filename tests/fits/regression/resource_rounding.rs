//! Power and CPU attributes round half away from zero to 2 decimal places per
//! attribute, before module loads are summed into the ship totals.

use crate::harness::all;

/* Each launcher has cpu = 21 * 0.75 * 1.05 = 16.5375 -> 16.54, so 7 launchers
 * sum to cpuLoad = 115.78 rather than 7 * 16.5375 = 115.7625 (115.76). */
const CPU_PER_MODULE: &str = r#"%esf/1
Corax "Rounded CPU per module"

7x Light Missile Launcher I

Small Warhead Calefaction Catalyst I
"#;

/* Each blaster has power = 7 * 0.9 * 1.05 * 1.05 = 6.94575 -> 6.95, so 8
 * blasters sum to powerLoad = 55.60 rather than 8 * 6.94575 = 55.566 (55.57). */
const POWER_PER_MODULE: &str = r#"%esf/1
Catalyst "Rounded power per module"

8x Light Ion Blaster II

2x Small Hybrid Burst Aerator I
"#;

/* 150 * 1.25 * 1.03 = 193.125 exact -> 193.13 (half away from zero, not
 * half to even 193.12). */
const CPU_OUTPUT_HALF_AWAY_TIE: &str = r#"%esf/1
Cruor "CPU output half-away tie"

Zainou 'Gypsy' CPU Management EE-603
"#;

/* Base powerOutput = 630, Reactor Control Unit II (PostMul 1.15), Power Grid
 * Management V (+25%): 630 * 1.15 * 1.25 = 905.625 exact -> 905.63 MW.
 * Widening 1.15_f32 directly gives 1.149999976... and 905.624981 -> 905.62. */
const POWER_OUTPUT_DECIMAL_MULTIPLIER: &str = r#"%esf/1
Caracal "Power output decimal multiplier"

Reactor Control Unit II
"#;

regression! {
    cpu_per_module = CPU_PER_MODULE, skills: all(5);
    power_per_module = POWER_PER_MODULE, skills: all(5);
    cpu_output_half_away_tie = CPU_OUTPUT_HALF_AWAY_TIE, skills: all(5);
    power_output_decimal_multiplier = POWER_OUTPUT_DECIMAL_MULTIPLIER, skills: all(5);
}
