//! An attribute can name two others as its cap and its floor. Both clamp the
//! base value before modifiers run and clamp the result again afterwards.
//! Polarized weapons assign a resonance of 100, and only the post-modifier cap
//! brings it back to 1, leaving every resistance at 0%. A speed limit caps
//! base velocity before skills and webs scale it.

use esf_dogma_engine::ProjectedBuff;

use crate::harness::all;

const POLARIZED: &str = r#"%esf/1
Armageddon "Polarized"

5x Polarized Mega Pulse Laser
"#;

/* One gun zeroes the resistances the same as a full rack. */
const POLARIZED_ONE: &str = r#"%esf/1
Armageddon "Polarized single"

Polarized Mega Pulse Laser
"#;

/* Resistance modules win none of it back: the assign runs last, and the cap
 * it lands on is the same either way. */
const POLARIZED_TANKED: &str = r#"%esf/1
Armageddon "Polarized tanked"

Polarized Mega Pulse Laser

Multispectrum Shield Hardener II

Damage Control II
Multispectrum Energized Membrane II
"#;

/* A Moa starts at 190 m/s. A 100 m/s speed limit (buff 2427) caps the base
 * velocity to 100 m/s before Navigation V (+25%) and a -60% web burst (buff 27)
 * apply, yielding 100 * 1.25 * 0.4 = 50 m/s instead of 190 * 1.25 * 0.4 = 95. */
const SPEED_LIMIT: &str = r#"%esf/1
Moa "Speed limit"
"#;

regression! {
    polarized_rack = POLARIZED, skills: all(5);
    polarized_single = POLARIZED_ONE, skills: all(5);
    polarized_tanked = POLARIZED_TANKED, skills: all(5);
    speed_limit = SPEED_LIMIT, skills: all(5), edit: |fit| {
        fit.incoming.buffs.push(ProjectedBuff {
            id: 2427,
            value: 100.0,
        });
    };
    speed_limit_with_web = SPEED_LIMIT, skills: all(5), edit: |fit| {
        fit.incoming.buffs.push(ProjectedBuff {
            id: 2427,
            value: 100.0,
        });
        fit.incoming.buffs.push(ProjectedBuff {
            id: 27,
            value: -60.0,
        });
    };
}
