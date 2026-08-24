//! Authored game-data definitions: the one owner of the data the engine
//! consumes.
//!
//! Two sources exist, both repository-authored TOML under `definitions/`:
//! `recovered.toml` transcribes the recovered N70 data (frozen evidence,
//! commented with its Java provenance) and `shipped.toml` is the game we
//! ship — editing it is how balance changes, with no engine edit and no
//! policy flag. A content tree carries its set as the `definitions.toml`
//! member; a tree without one — the raw JAR, which is museum and oracle
//! input — is the recovered game.
//!
//! Unknown fields are errors so a typo can never silently fall back to
//! hardcoded behavior, and the closed vocabularies (weapon slots, enemy
//! archetypes) must each be covered exactly once so a missing row cannot
//! hide behind a default.

use crate::Diagnostic;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fmt;

/// The authored source both sets are parsed from.
pub const RECOVERED_DEFINITIONS_SOURCE: &str = include_str!("../definitions/recovered.toml");
/// The shipped game's data. The bake writes this as the tree's
/// `definitions.toml` member.
pub const SHIPPED_DEFINITIONS_SOURCE: &str = include_str!("../definitions/shipped.toml");

/// The member name a content tree carries its definitions under.
pub const DEFINITIONS_MEMBER: &str = "definitions.toml";

/// The recovered player-weapon slots, in slot order. Definition rows name
/// slots with these strings.
pub const WEAPON_SLOT_NAMES: [&str; 4] = ["pistol", "ak-47", "groza-oc-14", "enfield-l85s"];

/// The recovered enemy archetypes, in variant order 0..=12.
pub const ENEMY_ARCHETYPE_NAMES: [&str; 13] = [
    "pistol-bandit",
    "bandit-ak47",
    "bandit-groza",
    "bandit-enfield",
    "mercenary-ak47",
    "mercenary-groza",
    "mercenary-enfield",
    "stalker-ak47",
    "stalker-groza",
    "stalker-enfield",
    "military-ak47",
    "military-groza",
    "military-enfield",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeaponRow {
    /// One of [`WEAPON_SLOT_NAMES`].
    pub slot: String,
    /// The base accuracy the roll and the character panel derive from.
    pub accuracy_percent: i32,
    /// Damage per landed shot, against [`EnemyRow::hit_points`].
    pub damage: i32,
    /// Camera kick per burst step as `[pitch, yaw]` degree pairs. An empty
    /// pattern kicks nothing.
    #[serde(default)]
    pub recoil: Vec<[f32; 2]>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnemyRow {
    /// One of [`ENEMY_ARCHETYPE_NAMES`].
    pub archetype: String,
    /// Damage absorbed before the enemy goes down.
    pub hit_points: i32,
    /// Experience a kill awards.
    pub kill_experience: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CombatDefinitions {
    #[serde(default)]
    pub weapons: Vec<WeaponRow>,
    #[serde(default)]
    pub enemies: Vec<EnemyRow>,
}

/// One authored data set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DefinitionSet {
    /// Schema version; this build reads exactly version 1.
    pub format: u32,
    #[serde(default)]
    pub combat: CombatDefinitions,
}

impl DefinitionSet {
    /// Parses and validates one authored source. Every problem is reported
    /// as a diagnostic; nothing panics on malformed input.
    pub fn from_toml(source: &str) -> Result<Self, DefinitionError> {
        let parsed: Self = toml::from_str(source).map_err(|error| DefinitionError {
            diagnostics: vec![Diagnostic::new("definitions.toml", error.to_string())],
        })?;
        parsed.validate()?;
        Ok(parsed)
    }

    fn validate(&self) -> Result<(), DefinitionError> {
        let mut diagnostics = Vec::new();
        if self.format != 1 {
            diagnostics.push(Diagnostic::new(
                "definitions.format",
                format!("format {} is not the supported version 1", self.format),
            ));
        }
        closed_vocabulary(
            "weapon slot",
            &WEAPON_SLOT_NAMES,
            self.combat.weapons.iter().map(|row| row.slot.as_str()),
            &mut diagnostics,
        );
        closed_vocabulary(
            "enemy archetype",
            &ENEMY_ARCHETYPE_NAMES,
            self.combat.enemies.iter().map(|row| row.archetype.as_str()),
            &mut diagnostics,
        );
        for weapon in &self.combat.weapons {
            if !(0..=100).contains(&weapon.accuracy_percent) {
                diagnostics.push(Diagnostic::new(
                    "definitions.accuracy",
                    format!(
                        "weapon {} accuracy {} is outside 0..=100",
                        weapon.slot, weapon.accuracy_percent
                    ),
                ));
            }
            if weapon.damage < 1 {
                diagnostics.push(Diagnostic::new(
                    "definitions.damage",
                    format!("weapon {} damage {} is below 1", weapon.slot, weapon.damage),
                ));
            }
        }
        for enemy in &self.combat.enemies {
            if enemy.hit_points < 1 {
                diagnostics.push(Diagnostic::new(
                    "definitions.hit-points",
                    format!(
                        "enemy {} hit points {} are below 1",
                        enemy.archetype, enemy.hit_points
                    ),
                ));
            }
            if enemy.kill_experience < 0 {
                diagnostics.push(Diagnostic::new(
                    "definitions.kill-experience",
                    format!(
                        "enemy {} kill experience {} is negative",
                        enemy.archetype, enemy.kill_experience
                    ),
                ));
            }
        }
        if diagnostics.is_empty() {
            Ok(())
        } else {
            Err(DefinitionError { diagnostics })
        }
    }
}

/// A closed vocabulary must be covered exactly once per name: a duplicate is
/// two owners of one fact and a missing row would hide behind a default.
fn closed_vocabulary<'a>(
    kind: &str,
    names: &[&str],
    rows: impl IntoIterator<Item = &'a str>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut seen = BTreeSet::new();
    for row in rows {
        if !names.contains(&row) {
            diagnostics.push(Diagnostic::new(
                "definitions.vocabulary",
                format!("{row:?} is not a recovered {kind}"),
            ));
        } else if !seen.insert(row) {
            diagnostics.push(Diagnostic::new(
                "definitions.duplicate",
                format!("{kind} {row} is declared twice"),
            ));
        }
    }
    for name in names {
        if !seen.contains(name) {
            diagnostics.push(Diagnostic::new(
                "definitions.missing",
                format!("{kind} {name} has no row"),
            ));
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefinitionError {
    pub diagnostics: Vec<Diagnostic>,
}

impl fmt::Display for DefinitionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, diagnostic) in self.diagnostics.iter().enumerate() {
            if index > 0 {
                formatter.write_str("; ")?;
            }
            diagnostic.fmt(formatter)?;
        }
        Ok(())
    }
}

impl std::error::Error for DefinitionError {}

#[cfg(test)]
mod tests {
    use super::*;

    /// The two embedded sources must always parse and validate: they are the
    /// data every session runs on, and a panic here is the panic-free-parse
    /// rule's proof for the authored files.
    #[test]
    fn both_embedded_sources_parse_and_validate() {
        let recovered = DefinitionSet::from_toml(RECOVERED_DEFINITIONS_SOURCE).unwrap();
        let shipped = DefinitionSet::from_toml(SHIPPED_DEFINITIONS_SOURCE).unwrap();
        assert_eq!(recovered.combat.weapons.len(), 4);
        assert_eq!(recovered.combat.enemies.len(), 13);
        assert_eq!(shipped.combat.weapons.len(), 4);
        assert_eq!(shipped.combat.enemies.len(), 13);
        assert_ne!(recovered, shipped, "the two sets differ on purpose");
    }

    #[test]
    fn unknown_fields_and_bad_vocabulary_are_rejected() {
        assert!(DefinitionSet::from_toml("format = 2").is_err());
        let unknown = r#"
            format = 1
            [[combat.weapons]]
            slot = "pistol"
            accuracy_percent = 60
            damage = 1
            damge = 10
        "#;
        assert!(DefinitionSet::from_toml(unknown).is_err());
        let stray = r#"
            format = 1
            [[combat.enemies]]
            archetype = "bandit-mosin"
            hit_points = 1
            kill_experience = 1
        "#;
        let error = DefinitionSet::from_toml(stray).unwrap_err();
        assert!(error.to_string().contains("bandit-mosin"));
    }
}
