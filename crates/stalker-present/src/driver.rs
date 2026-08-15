//! The shared per-frame link between a live game and a resident level scene.
//!
//! [`GamePresenter`] owns the composition-derived identity maps (which
//! primitives are enemies or type-4 characters, their assembly-time phase
//! offsets, their owning partition slots) and turns one extracted
//! [`GameFrame`] into per-primitive pose updates. Both hosts consume the same
//! result: the browser applies it to its resident `LivePrimitive`s, the
//! native host through `LevelSceneRenderer`'s live-pose API — the logic
//! cannot fork per frontend.
//!
//! Consumed interactives keep drawing, deliberately: the N70 bytecode never
//! hides a spent type-4 interactive. `setDialogueTriggerCode` only rewrites
//! the record table; `CharacterModelFactory.loadInteractiveCharacterModel`
//! always enables rendering; neither `instantiateSublevelRuntime`, the
//! interactive positioning pass, nor `parseLevel` gates on the trigger code;
//! and no `setRenderingEnable(false)` exists for the interactive arrays
//! anywhere in `World`. A per-interactive hiding map here would invent
//! behavior the original does not have.

use stalker_scene::compose::LevelPartitions;

use crate::GameFrame;

/// One primitive's dynamic state this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LivePose {
    pub primitive_index: usize,
    /// A live enemy's interpolated position; `None` keeps the placement.
    pub translation: Option<[f32; 3]>,
    /// The pinned source-time phase: the recovered runtime poses characters
    /// at their fixed record frame and enemies through the stance/death pose
    /// clock, so `source_time = world_time + phase` holds the exact frame.
    pub phase_offset_ms: f32,
    /// Whether the resident primitive is hidden this frame: an enemy the
    /// spawn-connection gating does not draw. Defeated enemies remain as
    /// corpses, exactly as the original keeps them.
    pub hidden: bool,
}

/// Composition-derived identity of the resident primitives.
pub struct GamePresenter {
    enemy_primitives: Vec<Option<usize>>,
    character_primitives: Vec<bool>,
    base_phase_offsets_ms: Vec<f32>,
    primitive_slots: Vec<Option<usize>>,
    /// `LevelPartitions::sections[slot].index`.
    section_indices: Vec<usize>,
}

impl GamePresenter {
    /// Builds the presenter from one assembled level's identity maps.
    /// `live_phase_offsets` are the assembly-time `phase_offset_ms` values
    /// (0.0 for non-live primitives).
    pub fn new(
        enemy_primitives: Vec<Option<usize>>,
        character_primitives: Vec<bool>,
        base_phase_offsets_ms: Vec<f32>,
        partitions: &LevelPartitions,
        primitive_count: usize,
    ) -> Self {
        Self {
            enemy_primitives,
            character_primitives,
            base_phase_offsets_ms,
            primitive_slots: partitions.primitive_slots(primitive_count),
            section_indices: partitions
                .sections
                .iter()
                .map(|section| section.index)
                .collect(),
        }
    }

    /// The partition slot of a section index.
    pub fn slot_of_section(&self, section_index: usize) -> Option<usize> {
        self.section_indices
            .iter()
            .position(|&index| index == section_index)
    }

    /// The per-primitive dynamic state of one extracted frame, covering
    /// exactly the enemy and type-4 character primitives.
    pub fn frame_poses(&self, frame: &GameFrame) -> Vec<LivePose> {
        let active_slot = self.slot_of_section(frame.section_index);
        let world_time_ms = frame.animation_time_milliseconds;
        let mut poses = Vec::new();
        let count = self
            .enemy_primitives
            .len()
            .max(self.character_primitives.len());
        for index in 0..count {
            let enemy = self.enemy_primitives.get(index).copied().flatten();
            let character = self
                .character_primitives
                .get(index)
                .copied()
                .unwrap_or(false);
            if enemy.is_none() && !character {
                continue;
            }
            // The composed loop is museum presentation; the recovered
            // runtime pins each primitive's source clock. Source time is
            // world time plus phase, so the phase pins it.
            let base = self
                .base_phase_offsets_ms
                .get(index)
                .copied()
                .unwrap_or(0.0);
            let mut pose = LivePose {
                primitive_index: index,
                translation: None,
                phase_offset_ms: base - world_time_ms,
                hidden: false,
            };
            if let Some(enemy_index) = enemy {
                let in_active_slot =
                    self.primitive_slots.get(index).copied().flatten() == active_slot;
                if in_active_slot {
                    match frame.enemies.get(enemy_index) {
                        Some(enemy) => {
                            pose.translation = Some(enemy.position);
                            pose.phase_offset_ms = enemy.pose_time_ms - world_time_ms;
                            pose.hidden = !enemy.visible;
                        }
                        // The frame carries no live state for this enemy:
                        // it is not drawn.
                        None => pose.hidden = true,
                    }
                }
                // Another section's spawn: section scope already excludes it
                // by range, and its live combat state does not exist this
                // frame — never hidden here.
            }
            poses.push(pose);
        }
        poses
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CameraSnapshot, EnemyFrame};
    use stalker_engine::PlayMode;
    use stalker_scene::compose::LevelSectionPartition;
    use stalker_scene::Bounds;

    fn partitions() -> LevelPartitions {
        let bounds = Bounds {
            minimum: [0.0; 3],
            maximum: [1.0; 3],
            center: [0.5; 3],
            radius: 1.0,
        };
        LevelPartitions {
            sections: vec![
                LevelSectionPartition {
                    index: 0,
                    primitive_range: 0..2,
                    light_range: 0..0,
                    bounds,
                    background_color: 0,
                },
                LevelSectionPartition {
                    index: 1,
                    primitive_range: 2..4,
                    light_range: 0..0,
                    bounds,
                    background_color: 0,
                },
            ],
        }
    }

    fn frame(section: usize, enemies: Vec<EnemyFrame>) -> GameFrame {
        GameFrame {
            section_index: section,
            camera: CameraSnapshot {
                position: [0.0; 3],
                yaw_degrees: 0.0,
                pitch_degrees: 0.0,
                vertical_fov_degrees: 50.0,
                free_flight: false,
            },
            enemies,
            animation_time_milliseconds: 1_000.0,
            mode: PlayMode::Playing,
            paused: false,
        }
    }

    /// Live enemies in the active section take the frame's position, pose
    /// clock, and spawn gating; characters and other-section enemies only
    /// pin their assembly pose against the running world clock.
    #[test]
    fn frame_poses_mirror_the_recovered_runtime() {
        // Primitives: 0 = character (section 0), 1 = enemy 0 (section 0),
        // 2 = enemy 0 of section 1, 3 = plain scenery.
        let presenter = GamePresenter::new(
            vec![None, Some(0), Some(0), None],
            vec![true, false, false, false],
            vec![250.0, 300.0, 500.0, 0.0],
            &partitions(),
            4,
        );
        let poses = presenter.frame_poses(&frame(
            0,
            vec![EnemyFrame {
                position: [7.0, 0.0, 9.0],
                visible: true,
                pose_time_ms: 1_400.0,
            }],
        ));
        assert_eq!(poses.len(), 3);
        // Character: fixed record frame, pinned against the world clock.
        assert_eq!(poses[0].primitive_index, 0);
        assert_eq!(poses[0].phase_offset_ms, 250.0 - 1_000.0);
        assert_eq!(poses[0].translation, None);
        assert!(!poses[0].hidden);
        // Active-section enemy: live position and pose clock.
        assert_eq!(poses[1].primitive_index, 1);
        assert_eq!(poses[1].translation, Some([7.0, 0.0, 9.0]));
        assert_eq!(poses[1].phase_offset_ms, 1_400.0 - 1_000.0);
        assert!(!poses[1].hidden);
        // Other-section enemy: assembly pose pinned, never hidden here.
        assert_eq!(poses[2].primitive_index, 2);
        assert_eq!(poses[2].phase_offset_ms, 500.0 - 1_000.0);
        assert!(!poses[2].hidden);

        // Spawn-gated: the same enemy invisible hides only the active-slot
        // primitive.
        let gated = presenter.frame_poses(&frame(
            0,
            vec![EnemyFrame {
                position: [7.0, 0.0, 9.0],
                visible: false,
                pose_time_ms: 2_000.0,
            }],
        ));
        assert!(gated[1].hidden);
        assert!(!gated[2].hidden);
    }
}
