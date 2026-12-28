//! Unpenalized `PreMul` and `PostMul` modifiers multiply directly rather than
//! round-tripping through `(val - 1.0)` and `1.0 + delta`, which loses precision
//! for multipliers below `0.5` and shifts values across `.xx5` rounding boundaries.

use crate::harness::all;

/* Base cpu = 35, hull PreMul (0.1), Weapon Upgrades V (-25%):
 * 35 * 0.1 * 75 / 100 = 2.625 exact -> 2.63 tf, instead of
 * 35 * (1.0 + (0.1 - 1.0)) * 75 / 100 = 2.6249999999999996 -> 2.62 tf. */
const SQUALL_LAUNCHER_CPU: &str = r#"%esf/1
Squall "PreMul launcher CPU"

Rapid Light Missile Launcher I !on
"#;

/* Base cpu = 55, hull PreMul (0.1), Weapon Upgrades V (-25%):
 * 55 * 0.1 * 75 / 100 = 4.125 exact -> 4.13 tf, instead of
 * 55 * (1.0 + (0.1 - 1.0)) * 75 / 100 = 4.124999999999999 -> 4.12 tf. */
const TORRENT_LAUNCHER_CPU: &str = r#"%esf/1
Torrent "PreMul heavy launcher CPU"

Caldari Navy Heavy Missile Launcher !on
"#;

regression! {
    squall_launcher_cpu = SQUALL_LAUNCHER_CPU, skills: all(5);
    torrent_launcher_cpu = TORRENT_LAUNCHER_CPU, skills: all(5);
}
