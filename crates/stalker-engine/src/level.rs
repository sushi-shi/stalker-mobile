//! Shared level-world construction for play and inspection.
//!
//! There is exactly one executing path that turns imported content into a
//! runnable level world: [`LevelWorld::build`]. `GameSession` builds and owns
//! this world for play; `InspectionSession` consumes the *same* construction
//! as a read-only mode with AI, combat, campaign mutation, and gameplay
//! transitions disabled. Neither session may grow a private loader.

use crate::{DialogueContext, EngineError, InspectionCamera, InspectionSection};
use stalker_content::{ContentDatabase, LevelId};
use stalker_scene::{LevelInstance, LevelInstanceKind, LevelMap, LevelRuntimeProfile};
use std::sync::Arc;

/// The conditional camp Whistler: his recovered l4s8 body (object 64, the seated
/// `pstalker.png` character every camp sitter shares) placed west of the
/// l1s0 flame, facing it, carrying his recovered speaker trigger (16). The
/// spot is measured clear of every recovered aim window from the arrival
/// viewpoint — the nearest, the promoted trader's, sits ~14 degrees away
/// against the ±5-degree windows — and the instance is *appended*, so every
/// recovered interactive keeps its index.
fn whistler_camp_instance() -> LevelInstance {
    LevelInstance {
        kind: LevelInstanceKind::Interactive,
        position: [2.0, 0.0, 2.0],
        rotation_degrees: [0.0, 65.0, 0.0],
        scale: 1.0,
        object_index: Some(64),
        raw_controls: vec![0.0, 0.0],
        state: Some(16),
    }
}

/// One converted speaker: the section and enemy slot a `start_combat`
/// conversation (or a rebuilt level restaging its recorded choice) turned a
/// placed character into, plus the definitions speaker that owns the drop
/// pool. Never serialized — the level build rederives it from campaign
/// flags, and a live conversion records it directly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostileSlot {
    pub section: usize,
    pub slot: usize,
    /// The section-local index of the converted character among the
    /// section's interactive instances; the presenter hides that character
    /// so only the enemy body draws.
    pub interactive_index: usize,
    pub speaker: String,
}

/// One constructed level: the typed room graph plus the derived section and
/// viewpoint camera seeds every runtime mode shares.
#[derive(Debug, Clone)]
pub struct LevelWorld {
    level_id: LevelId,
    map: Arc<LevelMap>,
    initial_section_index: usize,
    sections: Vec<InspectionSection>,
    hostile_slots: Vec<HostileSlot>,
}

// The trigger codes and archetypes the modern game adds to l0 and l2 live in
// the repository level sources under `stalker-content`; the compiled rooms
// carry those bodies and that mercenary in their own records, so nothing here
// re-derives them. What remains below is the one conditional addition no static
// record can hold, because it depends on how the campaign has gone rather than
// on which room the player is in.

impl LevelWorld {
    /// The same one-section level restocked for an ambush.
    ///
    /// The placements are the room's own — an ambush uses the enemies the
    /// level already puts there, and only decides what they are.
    pub fn with_encounter(mut self, archetypes: &[crate::items::EnemyArchetype]) -> Self {
        let mut map = (*self.map).clone();
        if let Some(section) = map.sections.first_mut() {
            for (enemy, archetype) in section.enemies.iter_mut().zip(archetypes) {
                // The scene record keeps the recovered raw byte.
                enemy.archetype = i8::from(*archetype);
            }
            self.map = Arc::new(map);
        }
        self
    }

    /// Builds the level world every session mode consumes.
    pub fn build(content: &ContentDatabase, level_id: &LevelId) -> Result<Self, EngineError> {
        let imported = content
            .level(level_id)
            .ok_or_else(|| EngineError::MissingLevel(level_id.clone()))?;
        let map = Arc::clone(&imported.map);
        let initial_section_index = map.initial_section_index.unwrap_or(0);
        let sections = map
            .sections
            .iter()
            .enumerate()
            .map(|(index, section)| {
                let viewpoints = (0..section.viewpoints.len())
                    .filter_map(|viewpoint_index| {
                        section
                            .viewpoint_camera_pose(LevelRuntimeProfile::M3g, viewpoint_index)
                            .map(|pose| {
                                (
                                    viewpoint_index,
                                    InspectionCamera {
                                        position: pose.position,
                                        yaw_degrees: pose.yaw_degrees,
                                        pitch_degrees: 0.0,
                                        free_flight: true,
                                    },
                                )
                            })
                    })
                    .collect();
                InspectionSection {
                    index,
                    default_camera: InspectionCamera {
                        position: section.anchor,
                        yaw_degrees: section.heading_degrees,
                        pitch_degrees: 0.0,
                        free_flight: true,
                    },
                    viewpoints,
                    entry_viewpoint: None,
                }
                .with_recovered_entry(
                    (index == initial_section_index)
                        .then_some(map.initial_viewpoint_index)
                        .flatten(),
                )
            })
            .collect();
        Ok(Self {
            level_id: level_id.clone(),
            map,
            initial_section_index,
            sections,
            hostile_slots: Vec::new(),
        })
    }

    /// Turns one placed interactive character into a live enemy: the map
    /// clone gains an enemy record at the character's spot (patterned on the
    /// section's own recovered enemies) and the character's trigger byte is
    /// zeroed so the corpse-to-be answers no press. Returns the enemy slot
    /// the record landed in, or `None` when the section or instance is
    /// absent.
    pub fn stage_hostile_speaker(
        &mut self,
        section_index: usize,
        interactive_index: usize,
        archetype: i8,
        speaker: &str,
    ) -> Option<usize> {
        if self
            .hostile_slots
            .iter()
            .any(|slot| slot.section == section_index && slot.speaker == speaker)
        {
            return None;
        }
        let mut map = (*self.map).clone();
        let section = map.sections.get_mut(section_index)?;
        let (position, yaw) = {
            let instance = section
                .instances
                .iter_mut()
                .filter(|instance| instance.kind == LevelInstanceKind::Interactive)
                .nth(interactive_index)?;
            instance.state = Some(0);
            (instance.position, instance.rotation_degrees[1])
        };
        let template = section.enemies.first();
        section.enemies.push(stalker_scene::LevelEnemy {
            position,
            alternate_positions: [position, position],
            yaw_degrees: yaw,
            viewpoint_index: template.and_then(|enemy| enemy.viewpoint_index),
            direction_flags: template
                .map(|enemy| enemy.direction_flags)
                .unwrap_or([0, 0, 0, 1, 1]),
            archetype,
        });
        let slot = section.enemies.len() - 1;
        self.map = Arc::new(map);
        self.hostile_slots.push(HostileSlot {
            section: section_index,
            slot,
            interactive_index,
            speaker: speaker.to_owned(),
        });
        Some(slot)
    }

    /// Every staged hostile-speaker conversion this world carries.
    pub fn hostile_slots(&self) -> &[HostileSlot] {
        &self.hostile_slots
    }

    /// The definitions speaker whose converted enemy occupies this section
    /// slot, if any.
    pub fn hostile_slot_speaker(&self, section: usize, slot: usize) -> Option<&str> {
        self.hostile_slots
            .iter()
            .find(|hostile| hostile.section == section && hostile.slot == slot)
            .map(|hostile| hostile.speaker.as_str())
    }

    /// The campaign variant of [`Self::build`]: the shared construction plus
    /// the one conditional addition static content cannot carry — the rescued
    /// Whistler seated at the l1s0 fire, which exists only once the coffee
    /// quest is complete. Everything else the shipped campaign stages is in
    /// the shipped level records themselves.
    ///
    /// The museum's `InspectionSession` deliberately keeps the plain
    /// [`Self::build`]: its scenes are archival reconstruction of the
    /// authored level, never of one campaign's state.
    pub fn build_for_campaign(
        content: &ContentDatabase,
        level_id: &LevelId,
        context: &DialogueContext,
        data: &crate::data::GameData,
    ) -> Result<Self, EngineError> {
        let mut world = Self::build(content, level_id)?;
        let (location, section_index) = crate::gameplay::WHISTLER_CAMP_SITE;
        if crate::locations::level_of_location(location).ok().as_ref() == Some(level_id)
            && crate::gameplay::whistler_retired_to_camp(context)
        {
            let mut map = (*world.map).clone();
            if let Some(section) = map.sections.get_mut(section_index) {
                section.instances.push(whistler_camp_instance());
                world.map = Arc::new(map);
            }
        }
        // A hostile-speaker choice outlives its conversation: while the
        // recorded flag stands, every rebuild of the speaker's level turns
        // his placed character back into the enemy the data declares, and
        // the ordinary defeat machinery decides whether he is alive.
        for (speaker, hostile) in data.hostile_speakers() {
            if !context.flags.contains(&hostile.flag) {
                continue;
            }
            let Some(state) = stalker_content::n70_dialogue_bindings()
                .iter()
                .find(|binding| binding.id == speaker)
                .and_then(|binding| u8::try_from(binding.speaker_id).ok())
            else {
                continue;
            };
            let Some((section_index, interactive_index)) = world
                .map
                .sections
                .iter()
                .enumerate()
                .find_map(|(section_index, section)| {
                    section
                        .instances
                        .iter()
                        .filter(|instance| instance.kind == LevelInstanceKind::Interactive)
                        .position(|instance| instance.state == Some(state))
                        .map(|interactive_index| (section_index, interactive_index))
                })
            else {
                continue;
            };
            let archetype = i8::from(hostile.archetype);
            world.stage_hostile_speaker(section_index, interactive_index, archetype, speaker);
        }
        Ok(world)
    }

    pub fn level_id(&self) -> &LevelId {
        &self.level_id
    }

    pub fn map(&self) -> &Arc<LevelMap> {
        &self.map
    }

    pub fn initial_section_index(&self) -> usize {
        self.initial_section_index
    }

    pub fn initial_viewpoint_index(&self) -> Option<usize> {
        self.map.initial_viewpoint_index
    }

    /// Section and viewpoint camera seeds in section order.
    pub fn inspection_sections(&self) -> &[InspectionSection] {
        &self.sections
    }
}
