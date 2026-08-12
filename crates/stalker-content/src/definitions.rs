use crate::{Diagnostic, DialogueId, EntityId, ItemId, LevelId, LocalizationRegistry, TextKey};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemDefinition {
    pub id: ItemId,
    pub name: TextKey,
    pub description: TextKey,
    pub weight_grams: u32,
    pub stack_limit: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeaponDefinition {
    pub id: ItemId,
    pub ammunition: ItemId,
    pub damage: u32,
    pub cooldown_milliseconds: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnemyDefinition {
    pub id: EntityId,
    pub name: TextKey,
    pub maximum_health: u32,
    pub weapon: ItemId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocationDefinition {
    pub id: String,
    pub name: TextKey,
    pub level: LevelId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NpcDefinition {
    pub id: EntityId,
    pub name: TextKey,
    pub dialogue: DialogueId,
}

/// Strict project-owned data tables. Unknown fields are errors so a typo can
/// never silently fall back to hardcoded behavior.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DefinitionSet {
    #[serde(default)]
    pub items: Vec<ItemDefinition>,
    #[serde(default)]
    pub weapons: Vec<WeaponDefinition>,
    #[serde(default)]
    pub enemies: Vec<EnemyDefinition>,
    #[serde(default)]
    pub locations: Vec<LocationDefinition>,
    #[serde(default)]
    pub npcs: Vec<NpcDefinition>,
}

impl DefinitionSet {
    pub fn from_toml(source: &str) -> Result<Self, DefinitionError> {
        toml::from_str(source).map_err(|error| DefinitionError {
            diagnostics: vec![Diagnostic::new("definitions.toml", error.to_string())],
        })
    }

    pub fn validate(
        &self,
        localization: &LocalizationRegistry,
        available_levels: impl IntoIterator<Item = LevelId>,
        available_dialogues: impl IntoIterator<Item = DialogueId>,
    ) -> Result<(), DefinitionError> {
        let levels = available_levels.into_iter().collect::<BTreeSet<_>>();
        let dialogues = available_dialogues.into_iter().collect::<BTreeSet<_>>();
        let items = self
            .items
            .iter()
            .map(|value| value.id.clone())
            .collect::<BTreeSet<_>>();
        let mut diagnostics = Vec::new();
        duplicate_ids(
            self.items.iter().map(|value| value.id.as_str()),
            "item",
            &mut diagnostics,
        );
        duplicate_ids(
            self.weapons.iter().map(|value| value.id.as_str()),
            "weapon",
            &mut diagnostics,
        );
        duplicate_ids(
            self.enemies.iter().map(|value| value.id.as_str()),
            "enemy",
            &mut diagnostics,
        );
        duplicate_ids(
            self.locations.iter().map(|value| value.id.as_str()),
            "location",
            &mut diagnostics,
        );
        duplicate_ids(
            self.npcs.iter().map(|value| value.id.as_str()),
            "NPC",
            &mut diagnostics,
        );

        for item in &self.items {
            check_text(localization, &item.name, &mut diagnostics);
            check_text(localization, &item.description, &mut diagnostics);
            if item.stack_limit == 0 {
                diagnostics.push(Diagnostic::new(
                    "definitions.stack-limit",
                    format!("item {} has a zero stack limit", item.id),
                ));
            }
        }
        let mut weapon_ids = BTreeSet::new();
        for weapon in &self.weapons {
            weapon_ids.insert(weapon.id.clone());
            if !items.contains(&weapon.id) || !items.contains(&weapon.ammunition) {
                diagnostics.push(Diagnostic::new(
                    "definitions.weapon-item",
                    format!(
                        "weapon {} or ammunition {} is not an item",
                        weapon.id, weapon.ammunition
                    ),
                ));
            }
            if weapon.cooldown_milliseconds == 0 {
                diagnostics.push(Diagnostic::new(
                    "definitions.cooldown",
                    format!("weapon {} has a zero cooldown", weapon.id),
                ));
            }
        }
        for enemy in &self.enemies {
            check_text(localization, &enemy.name, &mut diagnostics);
            if !weapon_ids.contains(&enemy.weapon) {
                diagnostics.push(Diagnostic::new(
                    "definitions.enemy-weapon",
                    format!(
                        "enemy {} references absent weapon {}",
                        enemy.id, enemy.weapon
                    ),
                ));
            }
        }
        for location in &self.locations {
            check_text(localization, &location.name, &mut diagnostics);
            if !portable_id(&location.id) {
                diagnostics.push(Diagnostic::new(
                    "definitions.location-id",
                    format!("location ID {:?} is not portable", location.id),
                ));
            }
            if !levels.contains(&location.level) {
                diagnostics.push(Diagnostic::new(
                    "definitions.location-level",
                    format!(
                        "location {} references absent level {}",
                        location.id, location.level
                    ),
                ));
            }
        }
        for npc in &self.npcs {
            check_text(localization, &npc.name, &mut diagnostics);
            if !dialogues.contains(&npc.dialogue) {
                diagnostics.push(Diagnostic::new(
                    "definitions.npc-dialogue",
                    format!("NPC {} references absent dialogue {}", npc.id, npc.dialogue),
                ));
            }
        }
        if diagnostics.is_empty() {
            Ok(())
        } else {
            Err(DefinitionError { diagnostics })
        }
    }

    pub fn item_map(&self) -> BTreeMap<&ItemId, &ItemDefinition> {
        self.items.iter().map(|item| (&item.id, item)).collect()
    }
}

fn check_text(
    localization: &LocalizationRegistry,
    key: &TextKey,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if !localization.contains(key) {
        diagnostics.push(Diagnostic::new(
            "definitions.text-key",
            format!("definition references unregistered text key {key}"),
        ));
    }
}

fn duplicate_ids<'a>(
    values: impl IntoIterator<Item = &'a str>,
    kind: &str,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut seen = BTreeSet::new();
    for value in values {
        if !seen.insert(value) {
            diagnostics.push(Diagnostic::new(
                "definitions.duplicate-id",
                format!("{kind} ID {value} is declared twice"),
            ));
        }
    }
}

fn portable_id(value: &str) -> bool {
    let mut bytes = value.bytes();
    matches!(bytes.next(), Some(b'a'..=b'z'))
        && bytes.all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_'))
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
    use crate::MessageSpec;

    #[test]
    fn strict_toml_tables_validate_cross_references() {
        let source = r#"
            [[items]]
            id = "pistol"
            name = "item-pistol"
            description = "item-pistol-description"
            weight_grams = 900
            stack_limit = 1

            [[items]]
            id = "pistol-ammo"
            name = "item-ammo"
            description = "item-ammo-description"
            weight_grams = 10
            stack_limit = 100

            [[weapons]]
            id = "pistol"
            ammunition = "pistol-ammo"
            damage = 10
            cooldown_milliseconds = 400
        "#;
        let definitions = DefinitionSet::from_toml(source).unwrap();
        let mut registry = LocalizationRegistry::default();
        for key in [
            "item-pistol",
            "item-pistol-description",
            "item-ammo",
            "item-ammo-description",
        ] {
            registry
                .register(MessageSpec {
                    key: TextKey::new(key).unwrap(),
                    subsystem: "items".into(),
                    variables: BTreeSet::new(),
                })
                .unwrap();
        }
        definitions.validate(&registry, [], []).unwrap();
        assert_eq!(definitions.item_map().len(), 2);
    }

    #[test]
    fn unknown_toml_fields_are_rejected() {
        let source = r#"
            [[items]]
            id = "pistol"
            name = "item-pistol"
            description = "item-pistol-description"
            weight_grams = 900
            stack_limit = 1
            damge = 10
        "#;
        assert!(DefinitionSet::from_toml(source).is_err());
    }
}
