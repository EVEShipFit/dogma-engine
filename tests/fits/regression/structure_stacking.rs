//! Structure hull modifiers (category 65) are not exempt from stacking
//! penalties: when a structure role bonus modifies a non-stackable attribute
//! alongside another same-operator penalized modifier, both enter the
//! stacking penalty chain.

use esf_dogma_engine::ProjectedBuff;

use crate::harness::all;

/* Fortizar grants a -20% PostPercent role bonus to Standup Guided Bomb
 * Launcher I `speed` (base 60000 ms). Combined with incoming dbuff 2150
 * (SpacetimeNexusModuleCycle, -35% PostPercent), the -20% role bonus is
 * stacking-penalized:
 * 60000 * (1 - 0.35) * (1 - 0.20 / 1.1505891270375252) = 32220.864150 ms
 * rather than 31200.0 ms. */
const FORTIZAR: &str = r#"%esf/1
Fortizar "Fortizar guided bomb stacking"

Standup Guided Bomb Launcher I !on
"#;

/* Keepstar grants a -30% PostPercent role bonus to Standup Guided Bomb
 * Launcher I `speed` (base 60000 ms). Combined with incoming dbuff 2150
 * (-35% PostPercent), the -30% role bonus is stacking-penalized:
 * 60000 * (1 - 0.35) * (1 - 0.30 / 1.1505891270375252) = 28831.296225 ms
 * rather than 27300.0 ms. */
const KEEPSTAR: &str = r#"%esf/1
Keepstar "Keepstar guided bomb stacking"

Standup Guided Bomb Launcher I !on
"#;

regression! {
    fortizar_guided_bomb_buff = FORTIZAR, skills: all(5), edit: |fit| {
        fit.incoming.buffs.push(ProjectedBuff {
            id: 2150,
            value: -35.0,
        });
    };
    keepstar_guided_bomb_buff = KEEPSTAR, skills: all(5), edit: |fit| {
        fit.incoming.buffs.push(ProjectedBuff {
            id: 2150,
            value: -35.0,
        });
    };
}
