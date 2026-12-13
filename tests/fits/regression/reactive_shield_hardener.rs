//! The Reactive Shield Hardener is the shield counterpart of the Reactive
//! Armor Hardener: it shifts resistance towards the damage coming in, every
//! cycle, until it settles. The same setting drives both, and each settles on
//! its own layer.

use esf_dogma_engine::{DamageProfile, ReactiveHardener};

use crate::harness::all;

const CARACAL: &str = r#"%esf/1
Caracal "Reactive Shield Hardener"

True Sansha Reactive Shield Hardener
"#;

const CARACAL_OFFLINE: &str = r#"%esf/1
Caracal "Reactive Shield Hardener"

True Sansha Reactive Shield Hardener !off
"#;

const CARACAL_ONLINE: &str = r#"%esf/1
Caracal "Reactive Shield Hardener"

True Sansha Reactive Shield Hardener !on
"#;

const CARACAL_BOTH: &str = r#"%esf/1
Caracal "Reactive Shield and Armor Hardener"

True Sansha Reactive Shield Hardener
Reactive Armor Hardener
"#;

const THERMAL: DamageProfile = DamageProfile {
    em: 0.0,
    explosive: 0.0,
    kinetic: 0.0,
    thermal: 1.0,
};

regression! {
    /* The default, and what EVE shows: a plain 15/15/15/15 hardener. */
    do_not_adapt = CARACAL, skills: all(5);
    /* Even damage never settles on one state; it loops over a few. */
    uniform = CARACAL, skills: all(5), edit: |fit| fit.environment.reactive_hardener = ReactiveHardener::DamageProfile;
    /* One type only: the other three give everything they have. */
    thermal = CARACAL, skills: all(5), edit: |fit| {
        fit.environment.damage_profile = THERMAL;
        fit.environment.reactive_hardener = ReactiveHardener::DamageProfile;
    };
    /* Two types: both end up at the most one type can hold. */
    kinetic_thermal = CARACAL, skills: all(5), edit: |fit| {
        fit.environment.damage_profile = DamageProfile { em: 0.0, explosive: 0.0, kinetic: 79.0, thermal: 21.0 };
        fit.environment.reactive_hardener = ReactiveHardener::DamageProfile;
    };
    /* A profile of its own: the module shifts to thermal, while effective
     * hitpoints still answer to the even damage of the fit. */
    own_profile = CARACAL, skills: all(5), edit: |fit| fit.environment.reactive_hardener = ReactiveHardener::Profile(THERMAL);
    /* Nothing shifts, nor hardens, while it is offline. */
    offline = CARACAL_OFFLINE, skills: all(5), edit: |fit| fit.environment.reactive_hardener = ReactiveHardener::DamageProfile;
    /* Online but not running: no resistances, and nothing shifts. */
    online = CARACAL_ONLINE, skills: all(5), edit: |fit| fit.environment.reactive_hardener = ReactiveHardener::DamageProfile;
    /* A pilot without skills still shifts the same; only the cycle differs. */
    no_skills = CARACAL, skills: all(0), edit: |fit| fit.environment.reactive_hardener = ReactiveHardener::DamageProfile;
    /* Both hardeners at once: each shifts its own layer towards the same
     * damage, without touching the other. */
    with_armor = CARACAL_BOTH, skills: all(5), edit: |fit| {
        fit.environment.damage_profile = THERMAL;
        fit.environment.reactive_hardener = ReactiveHardener::DamageProfile;
    };
}
