//! A hull that is not a ship, structure, container or deployable.

use crate::harness::all;

const CHARGE: &str = r#"%esf/1
Tornado "Charge"

800mm Repeating Cannon II
"#;

const MODULE: &str = r#"%esf/1
Tornado "Module"

5x Hammerhead II
"#;

const CONTAINER: &str = r#"%esf/1
Tornado "Container"

10x Hammerhead II @cargo
"#;

const DEPLOYABLE: &str = r#"%esf/1
Small Mobile Siphon Unit "Deployable"

104x Hydrocarbons
"#;

const SHIP: &str = r#"%esf/1
Tornado "Ship"
"#;

validation! {
    charge = CHARGE, skills: all(5), edit: |fit| fit.ship.type_id = 194;
    module = MODULE, skills: all(5), edit: |fit| fit.ship.type_id = 563;
    unknown = SHIP, skills: all(5), edit: |fit| fit.ship.type_id = -1;
    container = CONTAINER, skills: all(5), edit: |fit| fit.ship.type_id = 11489;
    deployable = DEPLOYABLE, skills: all(5);
}
