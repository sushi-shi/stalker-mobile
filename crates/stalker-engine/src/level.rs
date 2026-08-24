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

/// One constructed level: the typed room graph plus the derived section and
/// viewpoint camera seeds every runtime mode shares.
#[derive(Debug, Clone)]
pub struct LevelWorld {
    level_id: LevelId,
    map: Arc<LevelMap>,
    initial_section_index: usize,
    sections: Vec<InspectionSection>,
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
        })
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
