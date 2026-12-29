//! When a weapon's moduleReactivationDelay exceeds its reloadTime, the module
//! must wait out the reactivation delay after every shot instead of amortizing
//! reloadTime across its clip. Sustained reload DPS therefore uses
//! `speed + moduleReactivationDelay`, while burst DPS without reload stays on
//! `speed` alone.

use crate::harness::{all, none};

/* Bifrost role bonus halves Defender Launcher I moduleReactivationDelay from
 * 120s to 60s (> 10s reloadTime): speedWithReload = 5s + 60s = 65s,
 * damagePerSecondWithReload = 800 / 65 = 12.307692. */
const DEFENDER_BIFROST: &str = r#"%esf/1
Bifrost "Defender launcher reactivation delay"

3x - @high
Defender Launcher I :Defender Missile I
"#;

/* Bomb Launcher I has 160s moduleReactivationDelay (> 10s reloadTime):
 * speedWithReload = 10s + 160s = 170s,
 * damagePerSecondWithReload = 5800 / 170 = 34.117647. */
const BOMB_LAUNCHER_I: &str = r#"%esf/1
Hound "Bomb launcher reactivation delay"

Bomb Launcher I :Concussion Bomb

C3-A 'Hivaa Saitsuo' Ballistic Control System
"#;

/* Bomb Deployment V halves Bomb Launcher II moduleReactivationDelay from 135s
 * to 67.5s (> 10s reloadTime): speedWithReload = 10s + 67.5s = 77.5s,
 * damagePerSecondWithReload = 5800 / 77.5 = 74.838710. */
const BOMB_LAUNCHER_II: &str = r#"%esf/1
Hound "Bonused bomb launcher reactivation delay"

Bomb Launcher II :Concussion Bomb
"#;

/* An online (inactive) loaded bomb launcher keeps its active-only reload
 * speed and reload DPS at 0. */
const INACTIVE_BOMB_LAUNCHER: &str = r#"%esf/1
Hound "Inactive bomb launcher"

Bomb Launcher I :Concussion Bomb !on
"#;

regression! {
    defender_launcher_bifrost = DEFENDER_BIFROST, skills: none();
    bomb_launcher_i_skills_0 = BOMB_LAUNCHER_I, skills: none();
    bomb_launcher_ii_skills_5 = BOMB_LAUNCHER_II, skills: all(5);
    inactive_bomb_launcher = INACTIVE_BOMB_LAUNCHER, skills: none();
}
