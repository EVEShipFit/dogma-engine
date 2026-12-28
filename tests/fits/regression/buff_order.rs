//! Pass 2 collects projected effects and buffs after skills and fitted items,
//! so incoming buffs cannot create unowned attributes on the hull before
//! skills check whether the ship carries them.

use esf_dogma_engine::ProjectedBuff;

use crate::harness::all;

/* A Dominix does not carry Amarr Frigate or Amarr Battleship ship bonus
 * attributes (`shipBonus1AF`, `shipBonus2AF`, `shipBonusAB`, `shipBonusAB3`).
 * Applying the Amarr Tactical Relay buff (id 2540, value 25) should multiply
 * their default base of 5.0 by 25.0 to 125.0 without also pulling in Amarr
 * Frigate V or Amarr Battleship V (which would yield 625.0). */
const DOMINIX: &str = r#"%esf/1
Dominix "Amarr Tactical Relay"
"#;

regression! {
    amarr_tactical_relay_on_dominix = DOMINIX, skills: all(5), edit: |fit| {
        fit.incoming.buffs.push(ProjectedBuff {
            id: 2540,
            value: 25.0,
        });
    };
}
