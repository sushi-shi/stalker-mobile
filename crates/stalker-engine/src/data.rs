//! The one typed view of the authored data set a session runs on.
//!
//! Content owns the data (`stalker_content::DefinitionSet`, parsed from the
//! tree's `definitions.toml` member or the embedded recovered source); this
//! module converts it once into dense engine tables keyed by the closed
//! [`WeaponSlot`] and [`EnemyArchetype`] enums. The session installs the
//! result into [`crate::gameplay::GameplayState`] exactly like the character
//! rig: a serde-skip field, re-installed at every construction and restore,
//! never part of the save wire.

use std::sync::{Arc, OnceLock};

use crate::items::{EnemyArchetype, WeaponSlot};
use crate::EngineError;

/// Dense authored data, converted and validated from one
/// [`stalker_content::DefinitionSet`].
#[derive(Debug, Clone, PartialEq)]
pub struct GameData {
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
        Ok(Self {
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
