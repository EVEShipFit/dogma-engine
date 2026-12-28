//! What the ship itself refuses to carry.

use crate::harness::{all, beacon, outgoing};

const RIG_SIZE: &str = r#"%esf/1
Rifter "Rig size"

Medium Ancillary Current Router I
"#;

const CAPITAL: &str = r#"%esf/1
Rifter "Capital"

Capital Shield Booster II
"#;

const RESTRICTED: &str = r#"%esf/1
Rifter "Restricted"

Bomb Launcher II
"#;

const TWO_CONTROLS: &str = r#"%esf/1
Rifter "Two controls"

2x Damage Control II
"#;

/* An afterburner and a microwarpdrive share a group, so the limit on how many
 * of a group run at once is what keeps one of the two off. */
const PROP_MODS: &str = r#"%esf/1
Rifter "Prop mods"

5MN Microwarpdrive II
1MN Afterburner II
"#;

/* A structure takes modules as large as a capital's, and is not a ship. */
const STRUCTURE: &str = r#"%esf/1
Astrahus "Structure"

Standup Heavy Energy Neutralizer I

Standup Cap Battery I

Standup Layered Armor Plating I

Standup M-Set Missile Precision I

Standup Cloning Center I
"#;

const SHIP_MODULE_ON_STRUCTURE: &str = r#"%esf/1
Astrahus "Ship module"

Damage Control II
"#;

const STRUCTURE_MODULE_ON_SHIP: &str = r#"%esf/1
Rifter "Structure module"

Standup Cap Battery I
"#;

/* While a cloaking device is active, no other fitted module can be active;
 * passive and online modules, rigs and drones are fine. */
const ACTIVE_WHILE_CLOAKED: &str = r#"%esf/1
Buzzard "Active while cloaked"

Covert Ops Cloaking Device II
Interdiction Nullifier II

5MN Y-T8 Compact Microwarpdrive !heat
Sensor Booster II !on

Inertial Stabilizers II

Small Ancillary Current Router I
"#;

/* A cloaked ship with only passive or online modules, rigs and drones is valid. */
const CLOAKED_VALID: &str = r#"%esf/1
Vexor "Cloaked valid"

Prototype Cloaking Device I

10MN Afterburner II !on

Damage Control II

Medium Auxiliary Thrusters I

5x Hobgoblin II
"#;

/* Two cloaking devices cannot be active at once. */
const TWO_CLOAKS_ACTIVE: &str = r#"%esf/1
Rifter "Two cloaks"

2x Prototype Cloaking Device I
"#;

/* A metaliminal electrical storm disallows cloaking. */
const CLOAK_IN_STORM: &str = r#"%esf/1
Rifter "Cloak in storm"

Prototype Cloaking Device I
"#;

/* A fitted disruptive lance sets disallowCloaking even when not active. */
const CLOAK_WITH_LANCE: &str = r#"%esf/1
Valravn "Cloak with lance"

Improved Cloaking Device II
'Atgeir' Explosive Disruptive Lance !on
"#;

/* An active cynosural field generator sets canCloak to zero on the ship. */
const CLOAK_WITH_CYNO: &str = r#"%esf/1
Arazu "Cloak with cyno"

Covert Ops Cloaking Device II
Cynosural Field Generator I
"#;

const RORQUAL_PANIC: &str = r#"%esf/1
Rorqual "PANIC"

Pulse Activated Nexus Invulnerability Core
"#;

/* Under PANIC, active weapons and entosis links are blocked, while inactive
 * weapons and active non-weapon modules stay valid. */
const PANIC_FLEETMATE: &str = r#"%esf/1
Typhoon "PANIC fleetmate"

Small Focused Pulse Laser II
Heavy Missile Launcher II !on
Entosis Link I

100MN Afterburner II

Damage Control II
"#;

const WARP_SCRAMBLER: &str = r#"%esf/1
Rifter "Warp scrambler"

Warp Scrambler II
"#;

/* A warp scrambler blocks microwarpdrive activation while leaving weapons
 * unaffected. */
const SCRAMBLED_SHIP: &str = r#"%esf/1
Rupture "Scrambled"

425mm AutoCannon II

50MN Microwarpdrive II
"#;

validation! {
    rig_size = RIG_SIZE, skills: all(5);
    capital_item = CAPITAL, skills: all(5);
    ship_restricted = RESTRICTED, skills: all(5);
    two_of_one_group_fitted = TWO_CONTROLS, skills: all(5);
    two_prop_mods_active = PROP_MODS, skills: all(5);
    structure = STRUCTURE, skills: all(5);
    ship_module_on_structure = SHIP_MODULE_ON_STRUCTURE, skills: all(5);
    structure_module_on_ship = STRUCTURE_MODULE_ON_SHIP, skills: all(5);
    active_while_cloaked = ACTIVE_WHILE_CLOAKED, skills: all(5);
    cloaked_valid = CLOAKED_VALID, skills: all(5);
    two_cloaks_active = TWO_CLOAKS_ACTIVE, skills: all(5);
    cloak_in_storm = CLOAK_IN_STORM, skills: all(5), edit: |fit| {
        fit.incoming.extend(beacon("Strong Metaliminal Electrical Storm"));
    };
    cloak_with_lance = CLOAK_WITH_LANCE, skills: all(5);
    cloak_with_cyno = CLOAK_WITH_CYNO, skills: all(5);
    activation_blocked_panic = PANIC_FLEETMATE, skills: all(5), edit: |fit| {
        fit.incoming.extend(outgoing(RORQUAL_PANIC, all(5)));
    };
    activation_blocked_warp_scrambler = SCRAMBLED_SHIP, skills: all(5), edit: |fit| {
        fit.incoming.extend(outgoing(WARP_SCRAMBLER, all(5)));
    };
}
