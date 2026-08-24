//! The one typed view of the authored data set a session runs on.
//!
//! Content owns the data (`stalker_content::DefinitionSet`, parsed from the
//! tree's `definitions.toml` member or the embedded recovered source); this
//! module converts it once into dense engine tables keyed by the closed
//! [`WeaponSlot`] and [`EnemyArchetype`] enums. The session installs the
//! result into [`crate::gameplay::GameplayState`] exactly like the character
//! rig: a serde-skip field, re-installed at every construction and restore,
//! never part of the save wire.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

use crate::items::{EnemyArchetype, ItemId, MerchantTier, WeaponSlot};
use crate::EngineError;

/// One campaign question a merchant promotion may require. The closed
/// vocabulary mirrors `stalker_content::PROMOTION_REQUIREMENT_NAMES`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromotionRequirement {
    CoffeeQuestComplete,
}

/// The authored ambush tables, present only in a data set that declares
/// them — the recovered game has no encounters at all.
#[derive(Debug, Clone, PartialEq)]
pub struct EncounterData {
    pub chance_percent: i32,
    pub promotion_percent: i32,
    pub reward_percent: i32,
    pub rewards: Vec<ItemId>,
    pub maps: Vec<crate::encounter::EncounterMap>,
    rosters: Vec<(i32, crate::encounter::EncounterRoster)>,
}

impl EncounterData {
    /// The ambush waiting on the road to one destination, if any.
    pub fn roster_for(&self, destination: i32) -> Option<crate::encounter::EncounterRoster> {
        self.rosters
            .iter()
            .find(|(location, _)| *location == destination)
            .map(|(_, roster)| *roster)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ConnectionUnlock {
    location: i32,
    section: usize,
    destination_section: usize,
    quest_item: u8,
    flag: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct InteractionLock {
    location: i32,
    section: usize,
    trigger: i16,
    until_cleared_section: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct MerchantPromotion {
    location: i32,
    section: usize,
    from: MerchantTier,
    to: MerchantTier,
    requires: PromotionRequirement,
}

fn merchant_tier(name: &str) -> Option<MerchantTier> {
    Some(match name {
        "basic" => MerchantTier::Basic,
        "standard" => MerchantTier::Standard,
        "full" => MerchantTier::Full,
        "secret" => MerchantTier::Secret,
        "letov" => MerchantTier::Letov,
        _ => return None,
    })
}

/// One speaker a conversation's `start_combat` action turns into a live
/// enemy, with the corpse pool his death draws one item from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostileSpeaker {
    pub archetype: EnemyArchetype,
    /// The campaign flag the conversation records the choice under.
    pub flag: String,
    pub drops: Vec<ItemId>,
}

/// Dense authored data, converted and validated from one
/// [`stalker_content::DefinitionSet`].
#[derive(Debug, Clone, PartialEq)]
pub struct GameData {
    encounters: Option<EncounterData>,
    hostile_speakers: BTreeMap<String, HostileSpeaker>,
    trigger_transfers: BTreeMap<i16, Vec<ItemId>>,
    connection_unlocks: Vec<ConnectionUnlock>,
    interaction_locks: Vec<InteractionLock>,
    dialogue_variants: BTreeMap<String, String>,
    item_prices: BTreeMap<i16, i32>,
    non_carryable: BTreeSet<i16>,
    merchant_stock: BTreeMap<MerchantTier, Vec<ItemId>>,
    merchant_promotions: Vec<MerchantPromotion>,
    weapon_accuracy: [i32; 4],
    weapon_damage: [i32; 4],
    weapon_recoil: [Vec<(f32, f32)>; 4],
    enemy_hit_points: [i32; 13],
    kill_experience: [i32; 13],
}

impl GameData {
    /// Converts a validated definition set into the engine's dense tables.
    ///
    /// Content-side validation already guarantees each closed vocabulary is
    /// covered exactly once, so a missing row here is a programming error in
    /// that contract and reported as a diagnostic, never a panic.
    pub fn from_definitions(set: &stalker_content::DefinitionSet) -> Result<Self, EngineError> {
        let mut weapon_accuracy = [0i32; 4];
        let mut weapon_damage = [0i32; 4];
        let mut weapon_recoil: [Vec<(f32, f32)>; 4] = Default::default();
        for row in &set.combat.weapons {
            let index = stalker_content::WEAPON_SLOT_NAMES
                .iter()
                .position(|name| *name == row.slot)
                .ok_or_else(|| {
                    EngineError::Content(format!("{:?} is not a weapon slot", row.slot))
                })?;
            weapon_accuracy[index] = row.accuracy_percent;
            weapon_damage[index] = row.damage;
            weapon_recoil[index] = row.recoil.iter().map(|kick| (kick[0], kick[1])).collect();
        }
        let mut enemy_hit_points = [0i32; 13];
        let mut kill_experience = [0i32; 13];
        for row in &set.combat.enemies {
            let index = stalker_content::ENEMY_ARCHETYPE_NAMES
                .iter()
                .position(|name| *name == row.archetype)
                .ok_or_else(|| {
                    EngineError::Content(format!("{:?} is not an enemy archetype", row.archetype))
                })?;
            enemy_hit_points[index] = row.hit_points;
            kill_experience[index] = row.kill_experience;
        }
        if set.combat.weapons.len() != 4 || set.combat.enemies.len() != 13 {
            return Err(EngineError::Content(format!(
                "combat tables are incomplete: {} weapons, {} enemies",
                set.combat.weapons.len(),
                set.combat.enemies.len()
            )));
        }
        let mut item_prices = BTreeMap::new();
        let mut non_carryable = BTreeSet::new();
        for row in &set.items {
            item_prices.insert(row.id, row.price);
            if !row.carryable {
                non_carryable.insert(row.id);
            }
        }
        let mut merchant_stock = BTreeMap::new();
        for row in &set.merchants {
            let tier = merchant_tier(&row.tier).ok_or_else(|| {
                EngineError::Content(format!("{:?} is not a merchant tier", row.tier))
            })?;
            merchant_stock.insert(tier, row.stock.iter().map(|&raw| ItemId(raw)).collect());
        }
        let mut merchant_promotions = Vec::new();
        for row in &set.merchant_promotions {
            let requires = match row.requires.as_str() {
                "coffee-quest-complete" => PromotionRequirement::CoffeeQuestComplete,
                other => {
                    return Err(EngineError::Content(format!(
                        "{other:?} is not a promotion requirement"
                    )))
                }
            };
            merchant_promotions.push(MerchantPromotion {
                location: row.location,
                section: row.section,
                from: merchant_tier(&row.from).ok_or_else(|| {
                    EngineError::Content(format!("{:?} is not a merchant tier", row.from))
                })?,
                to: merchant_tier(&row.to).ok_or_else(|| {
                    EngineError::Content(format!("{:?} is not a merchant tier", row.to))
                })?,
                requires,
            });
        }
        let dialogue_variants: BTreeMap<String, String> = set
            .dialogue
            .variants
            .iter()
            .map(|row| (row.speaker.clone(), row.graph.clone()))
            .collect();
        let trigger_transfers: BTreeMap<i16, Vec<ItemId>> = set
            .triggers
            .iter()
            .map(|row| {
                (
                    row.code,
                    row.transfer.iter().map(|&raw| ItemId(raw)).collect(),
                )
            })
            .collect();
        let connection_unlocks = set
            .world
            .connection_unlocks
            .iter()
            .map(|row| ConnectionUnlock {
                location: row.location,
                section: row.section,
                destination_section: row.destination_section,
                quest_item: row.quest_item,
                flag: row.flag.clone(),
            })
            .collect();
        let interaction_locks = set
            .world
            .interaction_locks
            .iter()
            .map(|row| InteractionLock {
                location: row.location,
                section: row.section,
                trigger: row.trigger,
                until_cleared_section: row.until_cleared_section,
            })
            .collect();
        let encounters = match &set.encounters {
            Some(table) => {
                let archetype = |name: &str| -> Result<EnemyArchetype, EngineError> {
                    stalker_content::ENEMY_ARCHETYPE_NAMES
                        .iter()
                        .position(|candidate| *candidate == name)
                        .and_then(|index| EnemyArchetype::from_raw(index as i8))
                        .ok_or_else(|| {
                            EngineError::Content(format!("{name:?} is not an enemy archetype"))
                        })
                };
                let mut rosters = Vec::new();
                for row in &table.rosters {
                    rosters.push((
                        row.destination,
                        crate::encounter::EncounterRoster {
                            base: archetype(&row.base)?,
                            promoted: row.promoted.as_deref().map(&archetype).transpose()?,
                            rewards: row.rewards,
                        },
                    ));
                }
                Some(EncounterData {
                    chance_percent: table.chance_percent,
                    promotion_percent: table.promotion_percent,
                    reward_percent: table.reward_percent,
                    rewards: table.rewards.iter().map(|&raw| ItemId(raw)).collect(),
                    maps: table
                        .maps
                        .iter()
                        .map(|row| crate::encounter::EncounterMap {
                            level: row.level,
                            map_location: row.map_location,
                        })
                        .collect(),
                    rosters,
                })
            }
            None => None,
        };
        let mut hostile_speakers = BTreeMap::new();
        for row in &set.hostiles {
            let archetype = stalker_content::ENEMY_ARCHETYPE_NAMES
                .iter()
                .position(|candidate| *candidate == row.archetype)
                .and_then(|index| EnemyArchetype::from_raw(index as i8))
                .ok_or_else(|| {
                    EngineError::Content(format!("{:?} is not an enemy archetype", row.archetype))
                })?;
            hostile_speakers.insert(
                row.speaker.clone(),
                HostileSpeaker {
                    archetype,
                    flag: row.flag.clone(),
                    drops: row.drops.iter().map(|&raw| ItemId(raw)).collect(),
                },
            );
        }
        Ok(Self {
            encounters,
            hostile_speakers,
            trigger_transfers,
            connection_unlocks,
            interaction_locks,
            dialogue_variants,
            item_prices,
            non_carryable,
            merchant_stock,
            merchant_promotions,
            weapon_accuracy,
            weapon_damage,
            weapon_recoil,
            enemy_hit_points,
            kill_experience,
        })
    }

    /// The shipped set, parsed once from the authored source. This is also
    /// the serde-skip default a directly constructed `GameplayState` carries
    /// before a session installs the content's own set — matching the policy
    /// flags, whose defaults are likewise the shipped game.
    pub fn shipped() -> Arc<Self> {
        static SHIPPED: OnceLock<Arc<GameData>> = OnceLock::new();
        Arc::clone(SHIPPED.get_or_init(|| {
            Arc::new(
                stalker_content::DefinitionSet::from_toml(
                    stalker_content::SHIPPED_DEFINITIONS_SOURCE,
                )
                .ok()
                .and_then(|set| GameData::from_definitions(&set).ok())
                .expect("the embedded shipped definitions parse; pinned by content tests"),
            )
        }))
    }

    /// The recovered set, parsed once from the authored source.
    pub fn recovered() -> Arc<Self> {
        static RECOVERED: OnceLock<Arc<GameData>> = OnceLock::new();
        Arc::clone(RECOVERED.get_or_init(|| {
            Arc::new(
                stalker_content::DefinitionSet::from_toml(
                    stalker_content::RECOVERED_DEFINITIONS_SOURCE,
                )
                .ok()
                .and_then(|set| GameData::from_definitions(&set).ok())
                .expect("the embedded recovered definitions parse; pinned by content tests"),
            )
        }))
    }

    /// The authored ambush tables, or `None` for a data set — the recovered
    /// one — that has no encounters at all.
    pub fn encounters(&self) -> Option<&EncounterData> {
        self.encounters.as_ref()
    }

    /// The enemy a speaker's `start_combat` conversation turns him into, if
    /// the data declares one. The recovered set declares none, so JAR
    /// content never converts a speaker.
    pub fn hostile_speaker(&self, speaker: &str) -> Option<&HostileSpeaker> {
        self.hostile_speakers.get(speaker)
    }

    /// Every declared hostile-speaker conversion, for the level build that
    /// re-stages already-chosen conversions from campaign flags.
    pub fn hostile_speakers(&self) -> impl Iterator<Item = (&str, &HostileSpeaker)> {
        self.hostile_speakers
            .iter()
            .map(|(speaker, hostile)| (speaker.as_str(), hostile))
    }

    /// The items an authored body trigger offers through the transfer
    /// screen, if the data declares the code.
    pub fn trigger_transfer(&self, trigger: crate::items::TriggerCode) -> Option<&[ItemId]> {
        self.trigger_transfers.get(&trigger.0).map(Vec::as_slice)
    }

    /// The campaign flag that satisfies this connection's quest-item
    /// requirement instead, if the data declares a repair for it.
    pub fn connection_unlock_flag(
        &self,
        location: i32,
        section: usize,
        destination_section: Option<usize>,
        quest_item: Option<u8>,
    ) -> Option<&str> {
        self.connection_unlocks
            .iter()
            .find(|unlock| {
                unlock.location == location
                    && unlock.section == section
                    && Some(unlock.destination_section) == destination_section
                    && Some(unlock.quest_item) == quest_item
            })
            .map(|unlock| unlock.flag.as_str())
    }

    /// The section that must be cleared before this interactive answers, if
    /// the data locks it.
    pub fn interaction_lock(
        &self,
        location: i32,
        section: usize,
        trigger: crate::items::TriggerCode,
    ) -> Option<usize> {
        self.interaction_locks
            .iter()
            .find(|lock| {
                lock.location == location && lock.section == section && lock.trigger == trigger.0
            })
            .map(|lock| lock.until_cleared_section)
    }

    /// The authored graph that replaces this recovered speaker's, if the
    /// data declares one. Phases and entity triggers stay owned by the
    /// recovered speaker.
    pub fn dialogue_variant(&self, speaker: &str) -> Option<&str> {
        self.dialogue_variants.get(speaker).map(String::as_str)
    }

    /// The recovered speaker a variant graph belongs to: the owner its
    /// actions address and its completion spends.
    pub fn dialogue_variant_owner(&self, graph: &str) -> Option<&str> {
        self.dialogue_variants
            .iter()
            .find(|(_, variant)| variant.as_str() == graph)
            .map(|(speaker, _)| speaker.as_str())
    }

    /// The buy price; an item without a row prices at zero, exactly as the
    /// recovered lookup misses do.
    pub fn item_price(&self, raw: ItemId) -> i32 {
        self.item_prices.get(&raw.0).copied().unwrap_or(0)
    }

    /// Whether the inventory admits the item at all.
    pub fn carryable(&self, raw: ItemId) -> bool {
        !self.non_carryable.contains(&raw.0)
    }

    /// One tier's authored stock, or nothing when the data set carries no
    /// such merchant (the recovered set has no secret or Letov tier).
    pub fn merchant_stock(&self, tier: MerchantTier) -> &[ItemId] {
        self.merchant_stock
            .get(&tier)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// The promotion this location's merchant undergoes, if the data
    /// declares one for its current tier.
    pub fn merchant_promotion(
        &self,
        location: i32,
        section: usize,
        tier: MerchantTier,
    ) -> Option<(MerchantTier, PromotionRequirement)> {
        self.merchant_promotions
            .iter()
            .find(|promotion| {
                promotion.location == location
                    && promotion.section == section
                    && promotion.from == tier
            })
            .map(|promotion| (promotion.to, promotion.requires))
    }

    pub fn weapon_accuracy(&self, slot: WeaponSlot) -> i32 {
        self.weapon_accuracy[slot.index()]
    }

    pub fn weapon_damage(&self, slot: WeaponSlot) -> i32 {
        self.weapon_damage[slot.index()]
    }

    pub fn weapon_recoil(&self, slot: WeaponSlot) -> &[(f32, f32)] {
        &self.weapon_recoil[slot.index()]
    }

    pub fn enemy_hit_points(&self, archetype: EnemyArchetype) -> i32 {
        self.enemy_hit_points[archetype.index()]
    }

    pub fn kill_experience(&self, archetype: EnemyArchetype) -> i32 {
        self.kill_experience[archetype.index()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::{weapon_slot, EnemyArchetype};

    /// The authored sources carry exactly the tables the engine ran on
    /// before the migration, pinned literally so a stray edit to either
    /// TOML is a red test, not a silent balance change.
    #[test]
    fn the_authored_sets_carry_the_known_tables() {
        let shipped = GameData::shipped();
        assert_eq!(shipped.weapon_accuracy, [45, 35, 60, 85]);
        assert_eq!(shipped.weapon_damage, [1, 3, 2, 2]);
        assert_eq!(
            shipped.enemy_hit_points,
            [1, 2, 2, 3, 3, 4, 4, 2, 3, 3, 4, 5, 6]
        );
        assert_eq!(
            shipped.kill_experience,
            [1, 3, 1, 2, 5, 7, 10, 8, 10, 12, 12, 14, 16]
        );
        assert_eq!(shipped.weapon_recoil(weapon_slot::AK_47).len(), 8);
        assert_eq!(shipped.weapon_recoil(weapon_slot::AK_47)[0], (4.0, -0.5));

        let recovered = GameData::recovered();
        assert_eq!(recovered.weapon_accuracy, [60, 40, 50, 60]);
        assert_eq!(recovered.weapon_damage, [1, 1, 1, 1]);
        assert_eq!(recovered.enemy_hit_points, [1; 13]);
        assert_eq!(
            recovered.kill_experience,
            [1, 3, 0, 0, 5, 7, 10, 8, 10, 12, 0, 14, 16]
        );
        for slot in crate::items::WeaponSlot::ALL {
            assert!(recovered.weapon_recoil(slot).is_empty());
        }
        assert_eq!(
            recovered.kill_experience(EnemyArchetype::BanditGroza),
            0,
            "the recovered zero rows survive as data"
        );
    }
}
