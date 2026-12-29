//! Duplicate modifiers from the same source attribute and operator on the same
//! target attribute apply only once for ships, modules, rigs, and projected
//! effects. Character skill and implant modifiers fold per target selector and
//! collapse across selectors when the folded groups have the same contributing
//! sources and combined value.

use esf_dogma_engine::Security;

use crate::harness::{all, beacon};

/* Zeugma Integrated Analyzer requires both Archaeology and Hacking. The
 * Chremoas virus strength bonus lists one LocationRequiredSkillModifier per
 * skill reading the same ship attribute, so it should add +10 once (40, not 50),
 * while Archaeology and Hacking still each add their own coherence bonus. */
const DUAL_SKILL_ANALYZER: &str = r#"%esf/1
Chremoas "Dual-skill analyzer"

Zeugma Integrated Analyzer !on
"#;

/* Weak Metaliminal Electrical Storm lists two LocationRequiredSkillModifiers
 * (Archaeology and Hacking) reading the same beacon attribute; on a dual-skill
 * Ligature Integrated Analyzer, virusCoherence should gain +10 once (30, not 40). */
const ELECTRICAL_STORM_ANALYZER: &str = r#"%esf/1
Maller "Electrical storm analyzer"

Ligature Integrated Analyzer !on
"#;

/* Upwell M2RO Outpost Rig lists identical modifiers twice in the same effect
 * for ship scanResolution (130, not 384.22) and for Standup Point Defense
 * Battery II capacitorNeed (855, not 406.125) and empFieldRange (30000, not 300000). */
const OUTPOST_RIG: &str = r#"%esf/1
'Moreau' Fortizar "Outpost rig duplicate modifiers"

Standup Point Defense Battery II !on

Upwell M2RO Outpost Rig
"#;

/* Poteque 'Prospector' Environmental Analysis EY-1005 has two separate
 * LocationRequiredSkillModifier effects (Archaeology and Hacking) reading the
 * same virusCoherenceBonus (+5) and accessDifficultyBonusModifier (+5%).
 * On a dual-skill Zeugma Integrated Analyzer at Hacking V and Archaeology V:
 * - virusCoherence (ModAdd) folds each skill with the implant into distinct
 *   groups, so both apply: 30 + 55 + 55 = 140 (not 135).
 * - accessDifficultyBonus (PostPercent) has only the implant in both groups
 *   (the skills use PreMul), so the identical groups collapse into one +5%:
 *   7 * 5 * 5 * 1.05 = 183.75 (not 192.9375). */
const IMPLANT_DUAL_SKILL_ANALYZER: &str = r#"%esf/1
Heron "Implant dual-skill analyzer"

Zeugma Integrated Analyzer !on

Poteque 'Prospector' Environmental Analysis EY-1005
"#;

regression! {
    dual_skill_analyzer_skills_0 = DUAL_SKILL_ANALYZER, skills: all(0);
    dual_skill_analyzer_skills_5 = DUAL_SKILL_ANALYZER, skills: all(5);
    electrical_storm_analyzer = ELECTRICAL_STORM_ANALYZER, skills: all(0), edit: |fit| {
        fit.incoming.extend(beacon("Weak Metaliminal Electrical Storm"));
    };
    outpost_rig = OUTPOST_RIG, skills: all(0), edit: |fit| {
        fit.environment.security = Security::NullSec;
    };
    implant_dual_skill_analyzer_skills_5 = IMPLANT_DUAL_SKILL_ANALYZER, skills: all(5);
}
