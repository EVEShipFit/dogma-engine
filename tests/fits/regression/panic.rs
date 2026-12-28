//! The Pulse Activated Nexus Invulnerability Core (PANIC) hands out its
//! invulnerability and restriction dbuffs via `DogmaEffect.buffs` only while
//! active, affecting both the Rorqual running it and fleetmates that receive
//! its outgoing buffs.

use esf_dogma_engine::ProjectedBuff;

use crate::harness::{all, outgoing};

const RORQUAL_ACTIVE: &str = r#"%esf/1
Rorqual "PANIC active"

Pulse Activated Nexus Invulnerability Core
"#;

const RORQUAL_ONLINE: &str = r#"%esf/1
Rorqual "PANIC online"

Pulse Activated Nexus Invulnerability Core !on
"#;

const RORQUAL_OFFLINE: &str = r#"%esf/1
Rorqual "PANIC offline"

Pulse Activated Nexus Invulnerability Core !off
"#;

const HULK: &str = r#"%esf/1
Hulk "Fleetmate"

Modulated Strip Miner II
"#;

regression! {
    rorqual_active = RORQUAL_ACTIVE, skills: all(5);
    rorqual_online = RORQUAL_ONLINE, skills: all(5);
    rorqual_offline = RORQUAL_OFFLINE, skills: all(5);
    fleetmate_alone = HULK, skills: all(5);
    fleetmate_with_panic = HULK, skills: all(5), edit: |fit| {
        fit.incoming.extend(outgoing(RORQUAL_ACTIVE, all(5)));
    };
    /* Overlapping incoming buffs deduplicate by dbuff aggregate mode:
     * - buff 8 (Shield Resistance, Minimum): -99.99 beats incoming -50.0
     * - buff 9 (Shield recharge time, Minimum): incoming -95.0 beats -90.0
     * - buff 56 (Mass increase, Maximum): 100.0 beats incoming 50.0
     * - buff 4 (Warp penalty, Maximum): incoming 150.0 beats 100.0 */
    rorqual_with_overlapping_incoming = RORQUAL_ACTIVE, skills: all(5), edit: |fit| {
        fit.incoming.buffs.extend([
            ProjectedBuff { id: 8, value: -50.0 },
            ProjectedBuff { id: 9, value: -95.0 },
            ProjectedBuff { id: 56, value: 50.0 },
            ProjectedBuff { id: 4, value: 150.0 },
        ]);
    };
}
