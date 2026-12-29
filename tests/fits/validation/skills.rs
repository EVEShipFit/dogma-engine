//! What the character has to have trained, for the hull, the modules and the
//! charges alike.

use crate::harness::{all, none};

const FIT: &str = r#"%esf/1
Rifter "Skills"

200mm AutoCannon II :Barrage S
"#;

/* The specialization is trained, but nothing it rests on is. */
const PREREQUISITES: &str = r#"%esf/1
Rifter "Prerequisites"

200mm AutoCannon II
"#;

/* A mutated item uses the mutated type's skill requirements rather than extra
 * required skills from its base type. */
const MUTATED: &str = r#"%esf/1
Dominix "Mutated skills"

Federation Navy 'Khryseos' Magnetic Field Stabilizer +Glorified Unstable {cpu 28, damageMultiplier 1.1, speedMultiplier 0.9}
"#;

validation! {
    untrained = FIT, skills: none();
    trained = FIT, skills: all(5);
    prerequisites = PREREQUISITES, skills: none().with("Small Autocannon Specialization", 5);
    mutated = MUTATED, skills: none();
}
