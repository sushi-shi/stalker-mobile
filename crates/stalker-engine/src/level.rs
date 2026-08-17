//! Shared level-world construction for play and inspection.
//!
//! There is exactly one executing path that turns imported content into a
//! runnable level world: [`LevelWorld::build`]. `GameSession` builds and owns
//! this world for play; `InspectionSession` consumes the *same* construction
//! as a read-only mode with AI, combat, campaign mutation, and gameplay
//! transitions disabled. Neither session may grow a private loader.

use crate::{EngineError, InspectionCamera, InspectionSection};
use stalker_content::{ContentDatabase, LevelId};
use stalker_scene::{LevelMap, LevelRuntimeProfile};
use std::sync::Arc;

/// One constructed level: the typed room graph plus the derived section and
/// viewpoint camera seeds every runtime mode shares.
#[derive(Debug, Clone)]
pub struct LevelWorld {
    level_id: LevelId,
    map: Arc<LevelMap>,
    initial_section_index: usize,
    sections: Vec<InspectionSection>,
}

impl LevelWorld {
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
