//! Jump portal generators have non-default active effects that immobilize and
//! warp-scramble the ship while bridging, and leave speed and warp stability
//! untouched when merely online.

use crate::harness::all;

const TITAN_ACTIVE: &str = r#"%esf/1
Komodo "Jump portal active"

Jump Portal Generator I
"#;

const TITAN_ONLINE: &str = r#"%esf/1
Komodo "Jump portal online"

Jump Portal Generator I !on
"#;

const COVERT_ACTIVE: &str = r#"%esf/1
Marshal "Covert jump portal active"

Covert Jump Portal Generator I
"#;

const COVERT_ONLINE: &str = r#"%esf/1
Marshal "Covert jump portal online"

Covert Jump Portal Generator I !on
"#;

const INDUSTRIAL_ACTIVE: &str = r#"%esf/1
Rorqual "Industrial jump portal active"

Industrial Jump Portal Generator I
"#;

const INDUSTRIAL_ONLINE: &str = r#"%esf/1
Rorqual "Industrial jump portal online"

Industrial Jump Portal Generator I !on
"#;

regression! {
    titan_active = TITAN_ACTIVE, skills: all(5);
    titan_online = TITAN_ONLINE, skills: all(5);
    covert_active = COVERT_ACTIVE, skills: all(5);
    covert_online = COVERT_ONLINE, skills: all(5);
    industrial_active = INDUSTRIAL_ACTIVE, skills: all(5);
    industrial_online = INDUSTRIAL_ONLINE, skills: all(5);
}
