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

use stalker_content::LevelId;
use stalker_engine::GameSnapshot;
use stalker_scene::{
    compose::{AssembledLevelScene, LevelPartitions},
    LevelRuntimeProfile,
};

use crate::{GameFrame, LevelRenderBundle};

/// The level a host's *uploaded* geometry came from.
///
/// A live campaign changes level without the host being asked: the recovered
/// `LOAD_LOCATION` arm runs inside `GameSession::advance` and replaces the
/// session's `LevelWorld` (`perform_location_load`). What it cannot replace is
/// the host's resident scene — the models, textures, partitions and live
/// primitives uploaded once from one [`LevelRenderBundle`]. Those are two
/// independent facts, and while they disagree the host draws the previous
/// level's rooms under the new level's section index: arriving in l1s0 draws
/// l0s0, because every level numbers its sections from zero and the stale
/// partition table still answers for section 0.
///
/// So the comparison lives here, once, instead of in each host. A host holds
/// one of these beside its GPU state, asks [`Self::stale_against`] on every
/// advanced frame, and re-assembles when it answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResidentLevel {
    level: LevelId,
    scene_variant: Option<String>,
}

impl ResidentLevel {
    /// The identity of the bundle a host just assembled and uploaded.
    pub fn of_bundle(bundle: &LevelRenderBundle) -> Self {
        Self {
            level: bundle.level.clone(),
            scene_variant: bundle.scene_variant.clone(),
        }
    }

    /// The level the resident geometry is.
    pub fn level(&self) -> &LevelId {
        &self.level
    }

    /// Optional semantic identity of the uploaded scene within the level.
    pub fn scene_variant(&self) -> Option<&str> {
        self.scene_variant.as_deref()
    }

    /// The level the session moved to while this geometry stayed resident,
    /// or `None` while the two agree.
    ///
    /// A snapshot with no level at all (the world is unloaded, as the
    /// continue map leaves it) is not a mismatch: there is nothing else to
    /// draw yet, and the resident scene is still the one the campaign will
    /// come back to.
    pub fn stale_against(&self, snapshot: &GameSnapshot) -> Option<LevelId> {
        let live = snapshot.level.as_ref()?;
        if live != &self.level {
            return Some(live.clone());
        }
        // Same-level scene facts — Whistler's death, Manikovskiy's — are
        // carried by the live frame ([`crate::GameFrame::dead_speakers`])
        // and posed by the presenter, so they never make a resident scene
        // stale.
        None
    }
}

/// One primitive's dynamic state this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LivePose {
    pub primitive_index: usize,
    /// A live enemy's interpolated position; `None` keeps the placement.
    pub translation: Option<[f32; 3]>,
    /// A live scripted actor's world orientation; `None` keeps placement.
    pub orientation: Option<[f32; 4]>,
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrimitiveRoles {
    pub enemies: Vec<Option<usize>>,
    pub characters: Vec<bool>,
    /// The owning interactive-record index of each character primitive.
    pub interactive_characters: Vec<Option<usize>>,
    pub players: Vec<bool>,
    pub player_weapon_slots: Vec<Option<i8>>,
    pub player_armor_selectors: Vec<Vec<i16>>,
    pub target_markers: Vec<bool>,
    pub muzzle_flashes: Vec<bool>,
}

impl<T> From<&AssembledLevelScene<T>> for PrimitiveRoles {
    fn from(assembled: &AssembledLevelScene<T>) -> Self {
        Self {
            enemies: assembled.enemy_primitives.clone(),
            characters: assembled.character_primitives.clone(),
            interactive_characters: assembled.interactive_character_primitives.clone(),
            players: assembled.player_primitives.clone(),
            player_weapon_slots: assembled.player_weapon_slots.clone(),
            player_armor_selectors: assembled.player_armor_selectors.clone(),
            target_markers: assembled.target_marker_primitives.clone(),
            muzzle_flashes: assembled.muzzle_flash_primitives.clone(),
        }
    }
}

/// Composition-derived identity of the resident primitives.
pub struct GamePresenter {
    enemy_primitives: Vec<Option<usize>>,
    character_primitives: Vec<bool>,
    interactive_character_primitives: Vec<Option<usize>>,
    /// The mortal speakers of the resident level, resolved once at
    /// assembly ([`crate::level::speaker_bodies`]). A frame naming one of
    /// their entities dead poses that body at the corpse frame and pulls
    /// it toward the entry viewpoint — no scene rebuild.
    speaker_bodies: Vec<crate::level::SpeakerBody>,
    player_primitives: Vec<bool>,
    player_weapon_slots: Vec<Option<i8>>,
    player_armor_selectors: Vec<Vec<i16>>,
    target_marker_primitives: Vec<bool>,
    muzzle_flash_primitives: Vec<bool>,
    base_phase_offsets_ms: Vec<f32>,
    primitive_slots: Vec<Option<usize>>,
    primitive_profiles: Vec<Option<LevelRuntimeProfile>>,
    /// `LevelPartitions::sections[slot].index`.
    section_indices: Vec<usize>,
}

impl GamePresenter {
    /// Builds the presenter from one assembled level's identity maps.
    /// `live_phase_offsets` are the assembly-time `phase_offset_ms` values
    /// (0.0 for non-live primitives).
    pub fn new(
        roles: PrimitiveRoles,
        base_phase_offsets_ms: Vec<f32>,
        partitions: &LevelPartitions,
        primitive_count: usize,
        speaker_bodies: Vec<crate::level::SpeakerBody>,
    ) -> Self {
        let mut primitive_profiles = vec![None; primitive_count];
        for build in &partitions.builds {
            for profile in primitive_profiles
                .get_mut(build.primitive_range.clone())
                .into_iter()
                .flatten()
            {
                *profile = Some(build.runtime_profile);
            }
        }
        Self {
            enemy_primitives: roles.enemies,
            character_primitives: roles.characters,
            interactive_character_primitives: roles.interactive_characters,
            speaker_bodies,
            player_primitives: roles.players,
            player_weapon_slots: roles.player_weapon_slots,
            player_armor_selectors: roles.player_armor_selectors,
            target_marker_primitives: roles.target_markers,
            muzzle_flash_primitives: roles.muzzle_flashes,
            base_phase_offsets_ms,
            primitive_slots: partitions.primitive_slots(primitive_count),
            primitive_profiles,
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

    /// Whether a primitive exists only for a live gameplay effect and must
    /// stay absent from an archival level view. The live presenter can reveal
    /// these from an actual frame; a museum inspection has no such state.
    pub fn archival_primitive_hidden(&self, primitive_index: usize) -> bool {
        self.player_primitives
            .get(primitive_index)
            .copied()
            .unwrap_or(false)
            || self
                .target_marker_primitives
                .get(primitive_index)
                .copied()
                .unwrap_or(false)
            || self
                .muzzle_flash_primitives
                .get(primitive_index)
                .copied()
                .unwrap_or(false)
    }

    /// The per-primitive dynamic state of an *archival* level exhibit at
    /// `world_time_ms`: no combat is simulated, so every enemy sits in the
    /// state `initializeEnemyRuntime` leaves it in and every type-4 character
    /// holds its record frame.
    ///
    /// This exists because a museum room otherwise plays each source clip
    /// straight through on one clock, which is nothing the game ever does:
    /// `pers.m3g` is a 2,800 ms authored file whose enemies only ever traverse
    /// one 200 ms stance window, ramped across
    /// [`stalker_engine::ENEMY_MOVEMENT_CYCLE_MILLIS`], and whose interactive
    /// characters never advance at all.
    ///
    /// The stance and cycle clocks are the same owners the live game and the
    /// standalone character exhibit read
    /// ([`crate::stance_cycle_pose_time_ms`]); nothing is re-derived here.
    /// `translation` is always `None` -- archival placements are the recovered
    /// spawn positions, and no primitive is hidden, because the spawn-connection
    /// gating that hides one is live combat state.
    pub fn archival_poses(&self, world_time_ms: f32, cycle_millis: i32) -> Vec<LivePose> {
        let elapsed = if cycle_millis > 0 {
            (world_time_ms as i32).rem_euclid(cycle_millis)
        } else {
            0
        };
        let pose_time_ms = crate::stance_cycle_pose_time_ms(
            stalker_engine::ENEMY_SPAWN_STANCE,
            elapsed,
            cycle_millis,
        );
        let count = self
            .enemy_primitives
            .len()
            .max(self.character_primitives.len())
            .max(self.player_primitives.len());
        let count = count.max(self.player_weapon_slots.len());
        let count = count.max(self.target_marker_primitives.len());
        let count = count.max(self.muzzle_flash_primitives.len());
        (0..count)
            .filter_map(|index| {
                let enemy = self.enemy_primitives.get(index).copied().flatten();
                let character = self
                    .character_primitives
                    .get(index)
                    .copied()
                    .unwrap_or(false);
                let player = self.player_primitives.get(index).copied().unwrap_or(false);
                let target_marker = self
                    .target_marker_primitives
                    .get(index)
                    .copied()
                    .unwrap_or(false);
                let muzzle_flash = self
                    .muzzle_flash_primitives
                    .get(index)
                    .copied()
                    .unwrap_or(false);
                if enemy.is_none() && !character && !player && !target_marker && !muzzle_flash {
                    return None;
                }
                // Source time is world time plus phase, so the phase pins the
                // clip to the recovered frame while the exhibit clock runs.
                let target_ms = if enemy.is_some() {
                    match self.primitive_profiles.get(index).copied().flatten() {
                        Some(LevelRuntimeProfile::Mascot) => {
                            // The two engines address the same authored pose
                            // with different units. JSR-184 `Group.animate`
                            // uses 100 ms per stance-table step; Mascot calls
                            // Figure.setPosture with ten abstract MTRA frames
                            // for that same step. At the explicit 30 fps
                            // SceneV1 preview rate, one M3G millisecond is
                            // therefore 10/3 Mascot preview milliseconds.
                            pose_time_ms * (10.0 / 3.0)
                        }
                        None | Some(LevelRuntimeProfile::M3g) => pose_time_ms,
                    }
                } else {
                    self.base_phase_offsets_ms
                        .get(index)
                        .copied()
                        .unwrap_or(0.0)
                };
                Some(LivePose {
                    primitive_index: index,
                    translation: None,
                    orientation: None,
                    phase_offset_ms: target_ms - world_time_ms,
                    hidden: player || target_marker || muzzle_flash,
                })
            })
            .collect()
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
            .max(self.character_primitives.len())
            .max(self.player_primitives.len());
        let count = count.max(self.player_weapon_slots.len());
        let count = count.max(self.target_marker_primitives.len());
        let count = count.max(self.muzzle_flash_primitives.len());
        for index in 0..count {
            let enemy = self.enemy_primitives.get(index).copied().flatten();
            let character = self
                .character_primitives
                .get(index)
                .copied()
                .unwrap_or(false);
            let player = self.player_primitives.get(index).copied().unwrap_or(false);
            let target_marker = self
                .target_marker_primitives
                .get(index)
                .copied()
                .unwrap_or(false);
            let muzzle_flash = self
                .muzzle_flash_primitives
                .get(index)
                .copied()
                .unwrap_or(false);
            if enemy.is_none() && !character && !player && !target_marker && !muzzle_flash {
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
                orientation: None,
                phase_offset_ms: base - world_time_ms,
                hidden: false,
            };
            if player {
                let in_active_slot =
                    self.primitive_slots.get(index).copied().flatten() == active_slot;
                if let Some(player) = in_active_slot.then_some(frame.player).flatten() {
                    pose.translation = Some(player.position);
                    pose.orientation = Some(
                        glam::Quat::from_rotation_y(player.yaw_degrees.to_radians()).to_array(),
                    );
                    pose.phase_offset_ms = player.pose_time_ms - world_time_ms;
                    if self
                        .player_weapon_slots
                        .get(index)
                        .copied()
                        .flatten()
                        .is_some_and(|weapon_slot| weapon_slot != i8::from(player.weapon_slot))
                    {
                        pose.hidden = true;
                    }
                    // An armor-tagged body variant shows only for the suits
                    // it wears; untagged player primitives (weapons, the
                    // attachment, single-variant bodies) show for them all.
                    if self
                        .player_armor_selectors
                        .get(index)
                        .is_some_and(|selectors| {
                            !selectors.is_empty() && !selectors.contains(&player.armor_item.0)
                        })
                    {
                        pose.hidden = true;
                    }
                } else {
                    pose.hidden = true;
                }
            }
            if target_marker {
                let in_active_slot =
                    self.primitive_slots.get(index).copied().flatten() == active_slot;
                pose.hidden = !in_active_slot || !frame.target_marker.visible;
                if in_active_slot {
                    pose.translation = Some(frame.target_marker.position);
                }
            }
            if muzzle_flash {
                // The additive `wm.png` billboard is parked at the firing
                // enemy's muzzle-flash node world position and shown only during
                // the firing-window strobe — the same treatment the recovered
                // `World.muzzleFlashSprite` gets, mirroring the target marker.
                let in_active_slot =
                    self.primitive_slots.get(index).copied().flatten() == active_slot;
                pose.hidden = !in_active_slot || !frame.muzzle_flash.visible;
                if in_active_slot {
                    pose.translation = Some(frame.muzzle_flash.position);
                }
            }
            if character {
                // A mortal speaker's translation is driven explicitly in
                // both states — the corpse spot when the frame names him
                // dead, the authored seat while he lives — because a scene
                // node keeps its last translation: an override that simply
                // stopped would leave a restored, breathing speaker lying
                // at the pulled spot. The corpse also holds the shared
                // corpse frame; no scene rebuild in either direction.
                let in_active_slot =
                    self.primitive_slots.get(index).copied().flatten() == active_slot;
                if in_active_slot {
                    if let Some(body) = self
                        .interactive_character_primitives
                        .get(index)
                        .copied()
                        .flatten()
                        .and_then(|interactive_index| {
                            self.speaker_bodies.iter().find(|body| {
                                body.section == frame.section_index
                                    && body.interactive_index == interactive_index
                            })
                        })
                    {
                        let dead = frame
                            .dead_speakers
                            .iter()
                            .any(|entity| entity == &body.entity);
                        if dead {
                            pose.translation = Some(body.corpse_translation);
                            pose.phase_offset_ms =
                                stalker_engine::enemy_pose::ENEMY_CORPSE_POSE_MS - world_time_ms;
                        } else {
                            pose.translation = Some(body.seated_translation);
                        }
                    }
                }
            }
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

    /// One section spanning `count` primitives: the armor-variant bodies all
    /// live in the active room.
    fn partitions_single_slot(count: usize) -> LevelPartitions {
        let bounds = Bounds {
            minimum: [0.0; 3],
            maximum: [1.0; 3],
            center: [0.5; 3],
            radius: 1.0,
        };
        LevelPartitions::single_build(
            "set-0",
            vec![LevelSectionPartition {
                index: 0,
                primitive_range: 0..count,
                light_range: 0..0,
                bounds,
                background_color: 0,
            }],
        )
    }

    fn partitions() -> LevelPartitions {
        let bounds = Bounds {
            minimum: [0.0; 3],
            maximum: [1.0; 3],
            center: [0.5; 3],
            radius: 1.0,
        };
        LevelPartitions::single_build(
            "set-0",
            vec![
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
        )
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
            player: None,
            animation_time_milliseconds: 1_000.0,
            mode: PlayMode::Playing,
            muzzle_flash: stalker_engine::MuzzleFlash::default(),
            target_marker: stalker_engine::TargetMarker::default(),
            paused: false,
            dead_speakers: Vec::new(),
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
            PrimitiveRoles {
                enemies: vec![None, Some(0), Some(0), None],
                characters: vec![true, false, false, false],
                interactive_characters: vec![None; 4],
                players: vec![false; 4],
                player_weapon_slots: vec![None; 4],
                player_armor_selectors: Vec::new(),
                target_markers: vec![false; 4],
                muzzle_flashes: Vec::new(),
            },
            vec![250.0, 300.0, 500.0, 0.0],
            &partitions(),
            4,
            Vec::new(),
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

    #[test]
    fn a_third_person_player_is_visible_only_in_the_active_walk() {
        let presenter = GamePresenter::new(
            PrimitiveRoles {
                enemies: vec![None; 4],
                characters: vec![false; 4],
                interactive_characters: vec![None; 4],
                players: vec![true; 4],
                player_weapon_slots: vec![None, Some(2), None, Some(2)],
                player_armor_selectors: Vec::new(),
                target_markers: vec![false; 4],
                muzzle_flashes: Vec::new(),
            },
            vec![0.0; 4],
            &partitions(),
            4,
            Vec::new(),
        );
        let mut walking = frame(0, Vec::new());
        walking.player = Some(crate::PlayerFrame {
            position: [2.5, 0.0, 6.5],
            yaw_degrees: 145.0,
            pose_time_ms: 2_400.0,
            weapon_slot: stalker_engine::items::weapon_slot::PISTOL,
            armor_item: stalker_engine::items::ItemId(-1),
        });
        let poses = presenter.frame_poses(&walking);
        assert_eq!(poses.len(), 4);
        assert!(!poses[0].hidden);
        assert_eq!(poses[0].translation, Some([2.5, 0.0, 6.5]));
        assert!(poses[0].orientation.is_some());
        assert_eq!(poses[0].phase_offset_ms, 1_400.0);
        assert!(poses[1].hidden, "the pistol has no third-person mesh");
        assert!(
            poses[2].hidden && poses[3].hidden,
            "the next room stays hidden"
        );

        walking.player.as_mut().unwrap().weapon_slot =
            stalker_engine::items::weapon_slot::GROZA_OC_14;
        let armed = presenter.frame_poses(&walking);
        assert!(!armed[0].hidden, "the player body remains visible");
        assert!(!armed[1].hidden, "Groza selects the resident Groza mesh");
        assert!(
            armed[2].hidden && armed[3].hidden,
            "other rooms stay hidden"
        );

        walking.player = None;
        assert!(presenter
            .frame_poses(&walking)
            .iter()
            .all(|pose| pose.hidden));
    }

    /// The equipped suit selects the body variant: chain armour walks as the
    /// bandit body, mercenary overalls as the killer body, and everything
    /// else — including the unarmored start — as the stalker suit. There is
    /// no untagged default body: the stalker variant simply carries every
    /// remaining armor id.
    #[test]
    fn the_equipped_armor_selects_the_walk_body() {
        let presenter = GamePresenter::new(
            PrimitiveRoles {
                enemies: vec![None; 3],
                characters: vec![false; 3],
                interactive_characters: vec![None; 3],
                players: vec![true; 3],
                player_weapon_slots: vec![None; 3],
                player_armor_selectors: vec![vec![-1, 110, 113, 114, 115], vec![111], vec![112]],
                target_markers: vec![false; 3],
                muzzle_flashes: Vec::new(),
            },
            vec![0.0; 3],
            &partitions_single_slot(3),
            3,
            Vec::new(),
        );
        let mut walking = frame(0, Vec::new());
        walking.player = Some(crate::PlayerFrame {
            position: [2.5, 0.0, 6.5],
            yaw_degrees: 145.0,
            pose_time_ms: 2_400.0,
            weapon_slot: stalker_engine::items::weapon_slot::PISTOL,
            armor_item: stalker_engine::items::ItemId(-1),
        });
        let unarmored = presenter.frame_poses(&walking);
        assert!(!unarmored[0].hidden, "the stalker suit is the bare walk");
        assert!(unarmored[1].hidden && unarmored[2].hidden);

        walking.player.as_mut().unwrap().armor_item = stalker_engine::items::ItemId(111);
        let chained = presenter.frame_poses(&walking);
        assert!(chained[0].hidden);
        assert!(!chained[1].hidden, "chain armour walks as the bandit body");
        assert!(chained[2].hidden);

        walking.player.as_mut().unwrap().armor_item = stalker_engine::items::ItemId(112);
        let merc = presenter.frame_poses(&walking);
        assert!(merc[0].hidden && merc[1].hidden);
        assert!(!merc[2].hidden, "the overalls walk as the killer body");

        walking.player.as_mut().unwrap().armor_item = stalker_engine::items::ItemId(113);
        let seva = presenter.frame_poses(&walking);
        assert!(!seva[0].hidden, "SEVA keeps the stalker suit");
        assert!(seva[1].hidden && seva[2].hidden);
    }

    #[test]
    fn the_blood_marker_uses_only_the_active_sections_resident_sprite() {
        let presenter = GamePresenter::new(
            PrimitiveRoles {
                enemies: vec![None; 4],
                characters: vec![false; 4],
                interactive_characters: vec![None; 4],
                players: vec![false; 4],
                player_weapon_slots: vec![None; 4],
                player_armor_selectors: Vec::new(),
                target_markers: vec![false, true, false, true],
                muzzle_flashes: Vec::new(),
            },
            vec![0.0; 4],
            &partitions(),
            4,
            Vec::new(),
        );
        let mut hit = frame(0, Vec::new());
        assert!(presenter.archival_primitive_hidden(1));
        assert!(presenter.archival_primitive_hidden(3));
        assert!(!presenter.archival_primitive_hidden(0));
        hit.target_marker = stalker_engine::TargetMarker {
            visible: true,
            position: [2.0, 1.4, 6.0],
            hide_after_millis: 1_200,
        };
        let poses = presenter.frame_poses(&hit);
        assert_eq!(poses.len(), 2);
        assert_eq!(poses[0].primitive_index, 1);
        assert_eq!(poses[0].translation, Some([2.0, 1.4, 6.0]));
        assert!(!poses[0].hidden);
        assert!(poses[1].hidden);

        hit.target_marker.visible = false;
        assert!(presenter.frame_poses(&hit).iter().all(|pose| pose.hidden));
    }

    /// The muzzle-flash sprite is the target marker's sibling: it shows only in
    /// the active section and only while the frame reports the enemy firing,
    /// parked at the frame's muzzle-flash world position.
    #[test]
    fn the_muzzle_flash_uses_only_the_active_sections_resident_sprite() {
        let presenter = GamePresenter::new(
            PrimitiveRoles {
                enemies: vec![None; 4],
                characters: vec![false; 4],
                interactive_characters: vec![None; 4],
                players: vec![false; 4],
                player_weapon_slots: vec![None; 4],
                player_armor_selectors: Vec::new(),
                target_markers: Vec::new(),
                muzzle_flashes: vec![false, true, false, true],
            },
            vec![0.0; 4],
            &partitions(),
            4,
            Vec::new(),
        );
        let mut firing = frame(0, Vec::new());
        // The resident flash sprites never show in an archival/museum view.
        assert!(presenter.archival_primitive_hidden(1));
        assert!(presenter.archival_primitive_hidden(3));
        assert!(!presenter.archival_primitive_hidden(0));
        firing.muzzle_flash = stalker_engine::MuzzleFlash {
            visible: true,
            position: [4.8, 1.4, 0.7],
        };
        let poses = presenter.frame_poses(&firing);
        assert_eq!(poses.len(), 2);
        assert_eq!(poses[0].primitive_index, 1);
        assert_eq!(poses[0].translation, Some([4.8, 1.4, 0.7]));
        assert!(!poses[0].hidden);
        assert!(
            poses[1].hidden,
            "a resident flash outside the active section stays dark"
        );

        firing.muzzle_flash.visible = false;
        assert!(presenter
            .frame_poses(&firing)
            .iter()
            .all(|pose| pose.hidden));
    }

    /// An archival room plays its recovered clocks, not the authored clip.
    ///
    /// The failure this pins is the museum advancing `pers.m3g` straight
    /// through its 2,800 ms file: enemies must stay inside the spawn stance's
    /// 200 ms window and interactive characters must not move at all.
    #[test]
    fn archival_poses_hold_the_recovered_clocks_rather_than_the_clip() {
        let presenter = GamePresenter::new(
            PrimitiveRoles {
                enemies: vec![None, Some(0), Some(0), None],
                characters: vec![true, false, false, false],
                interactive_characters: vec![None; 4],
                players: vec![false; 4],
                player_weapon_slots: vec![None; 4],
                player_armor_selectors: Vec::new(),
                target_markers: vec![false; 4],
                muzzle_flashes: Vec::new(),
            },
            vec![250.0, 0.0, 0.0, 0.0],
            &partitions(),
            4,
            Vec::new(),
        );
        let cycle = stalker_engine::ENEMY_MOVEMENT_CYCLE_MILLIS;
        let (window_start, window_end) =
            crate::stance_animation_window(stalker_engine::ENEMY_SPAWN_STANCE);

        let mut seen = Vec::new();
        for step in 0..40 {
            let world_time_ms = step as f32 * 137.0;
            let poses = presenter.archival_poses(world_time_ms, cycle);
            // Only the enemy and character primitives are posed; plain
            // scenery keeps whatever assembly gave it.
            assert_eq!(poses.len(), 3);
            assert!(poses.iter().all(|pose| !pose.hidden));
            assert!(poses.iter().all(|pose| pose.translation.is_none()));

            // The type-4 character never advances: source time is pinned to
            // its record frame however far the world clock has run.
            assert_eq!(poses[0].primitive_index, 0);
            assert!((poses[0].phase_offset_ms + world_time_ms - 250.0).abs() < 1e-3);

            for pose in &poses[1..] {
                let source_ms = pose.phase_offset_ms + world_time_ms;
                assert!(
                    (window_start as f32..=window_end as f32).contains(&source_ms),
                    "{world_time_ms} ms put an enemy at clip {source_ms}, \
                     outside the recovered {window_start}..{window_end} window"
                );
                seen.push(source_ms);
            }
        }
        // Non-vacuity: the enemy pose really moves inside its window rather
        // than sitting at one frame, so a stuck clock would fail too.
        let lowest = seen.iter().copied().fold(f32::INFINITY, f32::min);
        let highest = seen.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        assert!(highest > lowest, "the archival enemy pose never moves");

        // And the window is a slice, not the file: the 2,800 ms clip is 14x
        // the span these poses ever visit.
        assert!(highest - lowest <= (window_end - window_start) as f32);
    }

    /// The archival enemy clock is the same owner the live game reads, so the
    /// two cannot drift.
    #[test]
    fn archival_enemy_poses_agree_with_the_stance_cycle_owner() {
        let presenter = GamePresenter::new(
            PrimitiveRoles {
                enemies: vec![Some(0)],
                characters: vec![false],
                interactive_characters: vec![None; 1],
                players: vec![false],
                player_weapon_slots: vec![None],
                player_armor_selectors: Vec::new(),
                target_markers: vec![false],
                muzzle_flashes: Vec::new(),
            },
            vec![0.0],
            &partitions(),
            1,
            Vec::new(),
        );
        let cycle = stalker_engine::ENEMY_MOVEMENT_CYCLE_MILLIS;
        for world_time_ms in [0.0_f32, 125.0, 999.0, 1_999.0, 2_500.0, 5_100.0] {
            let expected = crate::stance_cycle_pose_time_ms(
                stalker_engine::ENEMY_SPAWN_STANCE,
                (world_time_ms as i32).rem_euclid(cycle),
                cycle,
            );
            let pose = presenter.archival_poses(world_time_ms, cycle)[0];
            assert!((pose.phase_offset_ms + world_time_ms - expected).abs() < 1e-3);
        }
    }

    #[test]
    fn archival_mascot_enemy_uses_the_equivalent_mtra_frames() {
        let bounds = Bounds {
            minimum: [0.0; 3],
            maximum: [1.0; 3],
            center: [0.5; 3],
            radius: 1.0,
        };
        let partitions = LevelPartitions::single_build_with_profile(
            "mascot:set-0",
            LevelRuntimeProfile::Mascot,
            vec![LevelSectionPartition {
                index: 0,
                primitive_range: 0..1,
                light_range: 0..0,
                bounds,
                background_color: 0,
            }],
        );
        let presenter = GamePresenter::new(
            PrimitiveRoles {
                enemies: vec![Some(0)],
                characters: vec![false],
                interactive_characters: vec![None; 1],
                players: vec![false],
                player_weapon_slots: vec![None],
                player_armor_selectors: Vec::new(),
                target_markers: vec![false],
                muzzle_flashes: Vec::new(),
            },
            vec![0.0],
            &partitions,
            1,
            Vec::new(),
        );
        let cycle = stalker_engine::ENEMY_MOVEMENT_CYCLE_MILLIS;
        let (_, m3g_window_end) =
            crate::stance_animation_window(stalker_engine::ENEMY_SPAWN_STANCE);

        // The recovered cycle holds its end pose at 1,000 ms. Spawn stance 2
        // ends at M3G clip time 200 ms, equivalent to MTRA frame 20: 20/30 s.
        let world_time_ms = 1_000.0;
        let pose = presenter.archival_poses(world_time_ms, cycle)[0];
        let source_time_ms = world_time_ms + pose.phase_offset_ms;
        assert!((source_time_ms - 20.0 / 30.0 * 1_000.0).abs() < 1e-3);
        assert!((source_time_ms - m3g_window_end as f32 * (10.0 / 3.0)).abs() < 1e-3);
    }
}
