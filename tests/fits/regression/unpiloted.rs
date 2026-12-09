//! A container or deployable has no pilot, so the pilot's skills do not
//! reach it. (A structure has skills of its own; see `structure_bonus`.)

use esf_dogma_engine::Options;

use crate::harness::{all, info, load};

const EMPTY: &str = r#"%esf/1
Rifter
"#;

#[test]
fn skills_do_not_reach_a_hull_without_a_pilot() {
    /* A Giant Secure Container and a Small Mobile Siphon Unit. */
    for hull in [11489, 33477] {
        let mut fit = load(EMPTY).unwrap();
        fit.ship.type_id = hull;

        fit.character.skills = all(0).levels;
        let untrained = esf_dogma_engine::calculate(info(), &fit, &Options::default());
        fit.character.skills = all(5).levels;
        let trained = esf_dogma_engine::calculate(info(), &fit, &Options::default());

        /* Its own attributes, not those the engine derives from the character. */
        let own = |calculation: &esf_dogma_engine::Calculation| {
            let attributes = &calculation.ship.attributes;
            format!("{:?}", attributes.range(0..).collect::<Vec<_>>())
        };
        assert_eq!(own(&untrained), own(&trained), "{hull}");
    }
}
