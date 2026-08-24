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

/// The merchant tiers definition rows may stock. The first three are the
/// recovered trigger tiers; `secret` and `letov` exist only in shipped data.
pub const MERCHANT_TIER_NAMES: [&str; 5] = ["basic", "standard", "full", "secret", "letov"];

/// The closed set of predicates a merchant promotion may require. Each name
/// maps to one engine-side campaign question.
pub const PROMOTION_REQUIREMENT_NAMES: [&str; 1] = ["coffee-quest-complete"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemRow {
    /// The recovered raw item type.
    pub id: i16,
    /// The buy price; selling credits half. An item without a row prices at
    /// zero, exactly as the recovered lookup misses do.
    #[serde(default)]
    pub price: i32,
    /// Whether the inventory admits the item at all. The recovered game
    /// refuses item 106 outright; the shipped game carries it as the PDA.
    #[serde(default = "default_true")]
    pub carryable: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MerchantRow {
    /// One of [`MERCHANT_TIER_NAMES`].
    pub tier: String,
    /// The stock list, in presentation order, as raw item types.
    pub stock: Vec<i16>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MerchantPromotionRow {
    /// The campaign location and section whose merchant promotes.
    pub location: i32,
    pub section: usize,
    /// Tier names from [`MERCHANT_TIER_NAMES`].
    pub from: String,
    pub to: String,
    /// One of [`PROMOTION_REQUIREMENT_NAMES`].
    pub requires: String,
}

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TriggerRow {
    /// The interactive trigger code the row dispatches.
    pub code: i16,
    /// The item types the body offers through the transfer screen.
    pub transfer: Vec<i16>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectionUnlockRow {
    /// The campaign location and section whose connection this repairs.
    pub location: i32,
    pub section: usize,
    /// The viewpoint's destination section.
    pub destination_section: usize,
    /// The quest item the recovered requirement demands.
    pub quest_item: u8,
    /// The campaign flag that satisfies the requirement instead.
    pub flag: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InteractionLockRow {
    /// The campaign location and section whose interactive is locked.
    pub location: i32,
    pub section: usize,
    /// The trigger code the lock covers.
    pub trigger: i16,
    /// The lock holds until this section of the same location is cleared.
    pub until_cleared_section: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldDefinitions {
    #[serde(default)]
    pub connection_unlocks: Vec<ConnectionUnlockRow>,
    #[serde(default)]
    pub interaction_locks: Vec<InteractionLockRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EasterEggSpeakerRow {
    /// The recovered speaker code the alias and lines attach to.
    pub code: i16,
    /// The name shown instead of the recovered speaker label.
    pub alias: String,
    /// The monologue, one line per entry.
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EasterEggDefinitions {
    /// The campaign location the egg replaces speakers in.
    pub location: i32,
    #[serde(default)]
    pub speakers: Vec<EasterEggSpeakerRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EncounterMapRow {
    /// Repository-owned standalone level number.
    pub level: i32,
    /// Campaign map marker of the room the level copies, used to filter the
    /// pool against a journey's origin.
    pub map_location: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EncounterRosterRow {
    /// The ambushed destination location.
    pub destination: i32,
    /// The archetype every ambush enemy starts as, from
    /// [`ENEMY_ARCHETYPE_NAMES`].
    pub base: String,
    /// What some of them turn out to be instead, if the band promotes.
    #[serde(default)]
    pub promoted: Option<String>,
    /// Whether clearing the ambush can leave a rolled reward.
    #[serde(default)]
    pub rewards: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EncounterDefinitions {
    /// How often a journey is ambushed, as a percentage.
    pub chance_percent: i32,
    /// How often an ambush enemy is the promoted archetype.
    pub promotion_percent: i32,
    /// How often a cleared ambush leaves a rolled reward.
    pub reward_percent: i32,
    /// What a cleared ambush can leave, as raw item types.
    pub rewards: Vec<i16>,
    #[serde(default)]
    pub maps: Vec<EncounterMapRow>,
    #[serde(default)]
    pub rosters: Vec<EncounterRosterRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DialogueVariantRow {
    /// The recovered speaker whose graph this variant replaces. Campaign
    /// phases and entity triggers stay owned by this recovered ID.
    pub speaker: String,
    /// The authored graph the session opens instead.
    pub graph: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DialogueDefinitions {
    #[serde(default)]
    pub variants: Vec<DialogueVariantRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostileSpeakerRow {
    /// The recovered speaker a conversation's `start_combat` action turns
    /// into a live enemy. Campaign phases and entity triggers stay owned by
    /// this recovered ID.
    pub speaker: String,
    /// What he fights as, from [`ENEMY_ARCHETYPE_NAMES`].
    pub archetype: String,
    /// The campaign flag the conversation records the choice under; a
    /// rebuilt level re-stages the enemy while it is set.
    pub flag: String,
    /// The corpse pool: exactly one of these item types, chosen with the
    /// seeded session randomness at his death, waits on his body.
    pub drops: Vec<i16>,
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
    pub items: Vec<ItemRow>,
    #[serde(default)]
    pub merchants: Vec<MerchantRow>,
    #[serde(default)]
    pub merchant_promotions: Vec<MerchantPromotionRow>,
    #[serde(default)]
    pub easter_egg: Option<EasterEggDefinitions>,
    #[serde(default)]
    pub encounters: Option<EncounterDefinitions>,
    #[serde(default)]
    pub triggers: Vec<TriggerRow>,
    #[serde(default)]
    pub world: WorldDefinitions,
    #[serde(default)]
    pub dialogue: DialogueDefinitions,
    #[serde(default)]
    pub hostiles: Vec<HostileSpeakerRow>,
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
        let mut item_ids = BTreeSet::new();
        for item in &self.items {
            if !item_ids.insert(item.id) {
                diagnostics.push(Diagnostic::new(
                    "definitions.duplicate",
                    format!("item {} is declared twice", item.id),
                ));
            }
            if item.price < 0 {
                diagnostics.push(Diagnostic::new(
                    "definitions.price",
                    format!("item {} price {} is negative", item.id, item.price),
                ));
            }
        }
        let mut tiers = BTreeSet::new();
        for merchant in &self.merchants {
            if !MERCHANT_TIER_NAMES.contains(&merchant.tier.as_str()) {
                diagnostics.push(Diagnostic::new(
                    "definitions.vocabulary",
                    format!("{:?} is not a merchant tier", merchant.tier),
                ));
            } else if !tiers.insert(merchant.tier.as_str()) {
                diagnostics.push(Diagnostic::new(
                    "definitions.duplicate",
                    format!("merchant tier {} is declared twice", merchant.tier),
                ));
            }
            if merchant.stock.is_empty() {
                diagnostics.push(Diagnostic::new(
                    "definitions.merchant-stock",
                    format!("merchant tier {} has an empty stock list", merchant.tier),
                ));
            }
        }
        for promotion in &self.merchant_promotions {
            for tier in [&promotion.from, &promotion.to] {
                if !tiers.contains(tier.as_str()) {
                    diagnostics.push(Diagnostic::new(
                        "definitions.promotion",
                        format!("promotion references unstocked tier {tier}"),
                    ));
                }
            }
            if !PROMOTION_REQUIREMENT_NAMES.contains(&promotion.requires.as_str()) {
                diagnostics.push(Diagnostic::new(
                    "definitions.vocabulary",
                    format!("{:?} is not a promotion requirement", promotion.requires),
                ));
            }
        }
        if let Some(egg) = &self.easter_egg {
            let mut codes = BTreeSet::new();
            for speaker in &egg.speakers {
                if !codes.insert(speaker.code) {
                    diagnostics.push(Diagnostic::new(
                        "definitions.duplicate",
                        format!("easter-egg speaker {} is declared twice", speaker.code),
                    ));
                }
                if speaker.alias.is_empty() || speaker.lines.is_empty() {
                    diagnostics.push(Diagnostic::new(
                        "definitions.easter-egg",
                        format!("speaker {} needs an alias and lines", speaker.code),
                    ));
                }
            }
        }
        let mut trigger_codes = BTreeSet::new();
        for row in &self.triggers {
            if !trigger_codes.insert(row.code) {
                diagnostics.push(Diagnostic::new(
                    "definitions.duplicate",
                    format!("trigger {} is declared twice", row.code),
                ));
            }
            if row.transfer.is_empty() {
                diagnostics.push(Diagnostic::new(
                    "definitions.trigger-transfer",
                    format!("trigger {} offers nothing", row.code),
                ));
            }
        }
        for unlock in &self.world.connection_unlocks {
            if unlock.flag.is_empty() {
                diagnostics.push(Diagnostic::new(
                    "definitions.connection-unlock",
                    format!("the l{} unlock names an empty flag", unlock.location),
                ));
            }
        }
        if let Some(encounters) = &self.encounters {
            for (name, value) in [
                ("chance", encounters.chance_percent),
                ("promotion", encounters.promotion_percent),
                ("reward", encounters.reward_percent),
            ] {
                if !(0..=100).contains(&value) {
                    diagnostics.push(Diagnostic::new(
                        "definitions.encounters",
                        format!("{name} percent {value} is outside 0..=100"),
                    ));
                }
            }
            if encounters.maps.is_empty() || encounters.rosters.is_empty() {
                diagnostics.push(Diagnostic::new(
                    "definitions.encounters",
                    "an encounter table needs maps and rosters".to_owned(),
                ));
            }
            let mut destinations = BTreeSet::new();
            for roster in &encounters.rosters {
                if !destinations.insert(roster.destination) {
                    diagnostics.push(Diagnostic::new(
                        "definitions.duplicate",
                        format!("destination {} has two rosters", roster.destination),
                    ));
                }
                for archetype in std::iter::once(&roster.base).chain(roster.promoted.iter()) {
                    if !ENEMY_ARCHETYPE_NAMES.contains(&archetype.as_str()) {
                        diagnostics.push(Diagnostic::new(
                            "definitions.vocabulary",
                            format!("{archetype:?} is not a recovered enemy archetype"),
                        ));
                    }
                }
                if roster.rewards && encounters.rewards.is_empty() {
                    diagnostics.push(Diagnostic::new(
                        "definitions.encounters",
                        "a rewarding roster needs a rewards list".to_owned(),
                    ));
                }
            }
        }
        let mut hostile_speakers = BTreeSet::new();
        for hostile in &self.hostiles {
            if hostile.speaker.is_empty() {
                diagnostics.push(Diagnostic::new(
                    "definitions.hostile",
                    "a hostile row names an empty speaker".to_owned(),
                ));
            }
            if !hostile_speakers.insert(hostile.speaker.as_str()) {
                diagnostics.push(Diagnostic::new(
                    "definitions.duplicate",
                    format!("hostile speaker {} is declared twice", hostile.speaker),
                ));
            }
            if !ENEMY_ARCHETYPE_NAMES.contains(&hostile.archetype.as_str()) {
                diagnostics.push(Diagnostic::new(
                    "definitions.vocabulary",
                    format!("{:?} is not a recovered enemy archetype", hostile.archetype),
                ));
            }
            if hostile.drops.is_empty() {
                diagnostics.push(Diagnostic::new(
                    "definitions.hostile",
                    format!("hostile speaker {} has an empty drop pool", hostile.speaker),
                ));
            }
            if hostile.flag.is_empty() {
                diagnostics.push(Diagnostic::new(
                    "definitions.hostile",
                    format!("hostile speaker {} names an empty flag", hostile.speaker),
                ));
            }
        }
        let mut speakers = BTreeSet::new();
        for variant in &self.dialogue.variants {
            if variant.speaker.is_empty() || variant.graph.is_empty() {
                diagnostics.push(Diagnostic::new(
                    "definitions.dialogue-variant",
                    "a dialogue variant names an empty speaker or graph".to_owned(),
                ));
            }
            if !speakers.insert(variant.speaker.as_str()) {
                diagnostics.push(Diagnostic::new(
                    "definitions.duplicate",
                    format!("speaker {} has two variants", variant.speaker),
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
