//! Implants are in the character, not the ship. A set bonus reaches the other
//! implants of the set via the character; on a structure, container or
//! deployable, which no pilot flies, nothing applies.

use esf_dogma_engine::{Options, State};

use crate::harness::{all, info, load};

const PUNISHER: &str = r#"%esf/1
Punisher "Implants"

High-grade Amulet Alpha
High-grade Amulet Beta
High-grade Amulet Delta
High-grade Amulet Epsilon
High-grade Amulet Gamma
High-grade Amulet Omega
"#;

const PUNISHER_WITHOUT_OMEGA: &str = r#"%esf/1
Punisher "Implants"

High-grade Amulet Alpha
High-grade Amulet Beta
High-grade Amulet Delta
High-grade Amulet Epsilon
High-grade Amulet Gamma
"#;

regression! {
    set_skills_0 = PUNISHER, skills: all(0);
    set_skills_5 = PUNISHER, skills: all(5);
    without_omega_skills_5 = PUNISHER_WITHOUT_OMEGA, skills: all(5);
}

const AUGMENTED: &str = r#"%esf/1
Punisher "Augmented"

High-grade Amulet Alpha
High-grade Amulet Omega
Standard Blue Pill Booster
"#;

/* Such a fit breaks `no_pilot`, so it cannot be a regression case. Instead,
 * the hull and the character come out as they do without the implants. */
#[test]
fn nothing_applies_without_a_pilot() {
    /* An Astrahus, a Giant Secure Container and a Small Mobile Siphon Unit. */
    for hull in [35832, 11489, 33477] {
        let mut fit = load(AUGMENTED).unwrap();
        fit.character.skills = all(5).levels;
        fit.ship.type_id = hull;
        let implanted = esf_dogma_engine::calculate(info(), &fit, &Options::default());

        fit.items.clear();
        let bare = esf_dogma_engine::calculate(info(), &fit, &Options::default());

        assert_eq!(
            format!("{:?}", implanted.ship),
            format!("{:?}", bare.ship),
            "{hull}"
        );
        assert_eq!(
            format!("{:?}", implanted.character),
            format!("{:?}", bare.character),
            "{hull}"
        );
        assert!(
            implanted
                .items
                .iter()
                .all(|item| matches!(item.state, State::Offline)),
            "{hull}"
        );
    }
}
