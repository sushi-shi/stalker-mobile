//! Shared presentation state for the modern game, museum, and exhibit editor.
//!
//! This crate contains no window, DOM, or GPU-surface types. Frontends turn a
//! [`RenderSnapshot`] into platform events and `stalker-gpu` draw calls.

pub mod camera;
pub mod driver;
pub mod hud;
pub mod inventory;
pub mod level;
pub mod pack;
pub mod screens;
pub mod sprites;
pub mod surface;
pub mod text;

pub use camera::{
    fly_pointer_direction, fly_speed_scale, profile_up_axis, up_axis_vector, Camera, CameraMode,
    FLY_KEYBOARD_RADII_PER_SECOND, FLY_POINTER_CLICK_RADII, FLY_POINTER_RADII_PER_SECOND,
    LEVEL_FLY_SPEED_SCALE,
};
pub use level::{
    enemy_body_texture_name, enemy_mascot_models, enemy_weapon_slot, enemy_weapon_user_id,
    level_inspection_runtime, level_inspection_sections, level_render_bundle, stage_autumn_camp,
    weapon_slot_name, world_render_bundle, EnemySkinTier, LevelBundleError, LevelRenderAsset,
    LevelRenderBundle, AUTUMN_CAMP_LOCATION_ID, AUTUMN_CAMP_SCENE_ID, CHARACTER_BODY_USER_IDS,
    ENEMY_ARCHETYPE_COUNT, FACTION_BODY_TEXTURES,
};

use serde::{Deserialize, Serialize};
use stalker_content::{EntityId, LevelId, TextKey};
use stalker_engine::{GameSnapshot, InspectionCamera, InspectionSnapshot, PlayMode};

pub const FAITHFUL_LOGICAL_WIDTH: u32 = 176;
pub const FAITHFUL_LOGICAL_HEIGHT: u32 = 208;

/// Makes the recovered shared character model legible as a standalone museum
/// exhibit without changing its archival node inventory.
///
/// `pers.m3g`'s user-ID 50 light is not used as a light by the game. The
/// runtime duplicates it with rendering disabled and reads only its animated
/// transform as a muzzle-flash locator. Leaving it active in a standalone
/// exhibit makes it the only illumination and leaves the body and weapon
/// meshes almost black. This recognizes the full character container, removes
/// only that locator from the presentation scene's active lights, and replaces
/// it with a neutral ambient fill. Intensity 1.5 compensates the shared M3G
/// weapon material's 149/255 ambient reflectance without rewriting recovered
/// material or texture values.
pub fn prepare_character_inspection_scene(scene: &mut stalker_scene::Scene) -> bool {
    let is_character_model = CHARACTER_BODY_USER_IDS.iter().all(|user_id| {
        scene
            .primitives
            .iter()
            .any(|primitive| primitive.source_user_id == Some(*user_id))
    }) && scene
        .lights
        .iter()
        .any(|light| light.user_id == stalker_engine::MUZZLE_FLASH_LIGHT_USER_ID);
    if is_character_model {
        scene
            .lights
            .retain(|light| light.user_id != stalker_engine::MUZZLE_FLASH_LIGHT_USER_ID);
        let mut fill = stalker_scene::outside_level_inspection_light();
        fill.intensity = 1.5;
        scene.lights.push(fill);
    }
    is_character_model
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogicalCanvas {
    pub width: u32,
    pub height: u32,
}

impl LogicalCanvas {
    pub const FAITHFUL_N70: Self = Self {
        width: FAITHFUL_LOGICAL_WIDTH,
        height: FAITHFUL_LOGICAL_HEIGHT,
    };

    /// Largest integer-scaled canvas centered inside a physical surface.
    pub fn fit_integer(self, physical_width: u32, physical_height: u32) -> CanvasPlacement {
        let scale = (physical_width / self.width)
            .min(physical_height / self.height)
            .max(1);
        let width = self.width.saturating_mul(scale);
        let height = self.height.saturating_mul(scale);
        CanvasPlacement {
            x: physical_width.saturating_sub(width) / 2,
            y: physical_height.saturating_sub(height) / 2,
            width,
            height,
            integer_scale: scale,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanvasPlacement {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub integer_scale: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CameraSnapshot {
    pub position: [f32; 3],
    pub yaw_degrees: f32,
    pub pitch_degrees: f32,
    pub vertical_fov_degrees: f32,
    pub free_flight: bool,
}

impl From<InspectionCamera> for CameraSnapshot {
    fn from(camera: InspectionCamera) -> Self {
        Self {
            position: camera.position,
            yaw_degrees: camera.yaw_degrees,
            pitch_degrees: camera.pitch_degrees,
            vertical_fov_degrees: 50.0,
            free_flight: camera.free_flight,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderEntity {
    pub id: EntityId,
    pub position: [f32; 3],
    pub yaw_degrees: f32,
    pub visible: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextRun {
    pub key: TextKey,
    pub arguments: Vec<(String, String)>,
    pub position: [f32; 2],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderSnapshot {
    pub logical_canvas: LogicalCanvas,
    pub camera: CameraSnapshot,
    pub clear_color: u32,
    pub level: Option<LevelId>,
    pub section_index: Option<usize>,
    pub animation_time_milliseconds: f32,
    pub entities: Vec<RenderEntity>,
    pub text: Vec<TextRun>,
}

/// One enemy of the active section as the resident level renderer must draw
/// it this frame: the live interpolated position, whether the recovered
/// runtime draws it at all, and the frame of `pers.m3g` to pose it at.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EnemyFrame {
    pub position: [f32; 3],
    /// `updateEnemyRuntime`'s rendering decision, which is *not* the
    /// spawn-connection gate: it switches off every undefeated enemy that is
    /// not the active one, so a room shows one live enemy at a time plus
    /// every corpse.
    pub visible: bool,
    /// The recovered `Group.animate` frame for this enemy's composed
    /// character group (`animateEnemyMovement` / `animateEnemyDeath`):
    /// the stance window ramped across the movement cycle and held at its end
    /// while the enemy fires, the death fall during the 500 ms window, and
    /// the frame-2000 corpse hold after it.
    pub pose_time_ms: f32,
}

/// The recovered third-person player group during a scripted room walk.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PlayerFrame {
    pub position: [f32; 3],
    pub yaw_degrees: f32,
    pub pose_time_ms: f32,
}

/// The recovered stance clocks live in `stalker-engine`, which calls them
/// exactly where the original calls `Group.animate` so the frames a live
/// enemy holds are recorded rather than re-derived. They are re-exported here
/// because the museum's standalone character exhibit and the site export pose
/// archival previews with no game running.
pub use stalker_engine::{
    stance_animation_window, stance_cycle_pose_time_ms, stance_death_pose_time_ms,
    stance_death_window, DEATH_STANCE_SELECTOR, ENEMY_CORPSE_POSE_MS, ENEMY_DEATH_FALL_MILLIS,
};

/// `applyCameraBob()`'s pitch offset: the phase is `simulationTimeMillis &
/// 1000` — a bitwise AND, not a modulo, exactly as the original computes it.
fn camera_bob_degrees(now_millis: i32) -> f32 {
    let phase = now_millis & 1000;
    if phase > 1000 {
        // Unreachable (`x & 1000 <= 1000`); Java reapplies the bare pitch.
        0.0
    } else if phase <= 500 {
        (2.0 * phase as f32) / 1000.0
    } else {
        (2.0 * (1000 - phase) as f32) / 1000.0
    }
}

/// The player camera in renderer convention. During a first-person
/// `SUBLEVEL_CONNECTION` walk this is `animateSublevelConnection`'s exact
/// camera path — the 500 ms aim-to-path yaw blend (pitch dropped, as the
/// original's bare `setOrientation` drops it), then the two translation legs
/// from the camera snapshot through the path control point to the walk-target
/// viewpoint, with the frozen aim pitch plus `applyCameraBob`'s offset.
/// Third-person transitions leave the camera at its held pose, exactly as the
/// original animates the player group instead of the camera. Everywhere else:
/// the recovered viewpoint plus free aim.
fn game_camera(gameplay: &stalker_engine::GameplayState) -> CameraSnapshot {
    let base = gameplay.base_camera_yaw_degrees as f32;
    let held = CameraSnapshot {
        position: gameplay.camera_position,
        yaw_degrees: base + gameplay.aim.yaw_degrees,
        // The recovered aim pitch is up-positive; the shared inspection
        // camera's pitch is down-positive.
        pitch_degrees: -gameplay.aim.pitch_degrees,
        vertical_fov_degrees: 50.0,
        free_flight: false,
    };
    let transition = &gameplay.transition;
    if gameplay.mode != PlayMode::SublevelConnection
        || gameplay.third_person_transition_active
        || transition.source_viewpoint == transition.start_viewpoint
    {
        return held;
    }
    let now = gameplay.simulation_time_millis as i32;
    let elapsed = now - transition.started_at_millis;
    if elapsed <= 500 {
        // The initial blend: live (frozen) aim yaw toward the path yaw, with
        // the bare `setOrientation` dropping the pitch.
        let blended = gameplay.aim.yaw_degrees
            + ((transition.start_yaw_degrees - gameplay.aim.yaw_degrees) * elapsed as f32) / 500.0;
        return CameraSnapshot {
            position: gameplay.camera_position,
            yaw_degrees: base + blended,
            pitch_degrees: 0.0,
            vertical_fov_degrees: 50.0,
            free_flight: false,
        };
    }
    let leg_elapsed = elapsed - 500;
    let first = transition.first_leg_duration_millis;
    let saved = transition.saved_camera_position;
    let control = transition.control_point;
    let (x, z, yaw) = if leg_elapsed <= first {
        // Leg 1: snapshot -> control point, yaw start -> end.
        let leg = leg_elapsed as f32;
        (
            saved[0] + ((control[0] - saved[0]) * leg) / first as f32,
            saved[2] + ((control[1] - saved[2]) * leg) / first as f32,
            transition.start_yaw_degrees
                + ((transition.end_yaw_degrees - transition.start_yaw_degrees) * leg)
                    / first as f32,
        )
    } else {
        // Leg 2 restarts its own clock: control point -> walk target at the
        // settled end yaw.
        let leg = (leg_elapsed - first) as f32;
        let target = transition.walk_target;
        let second = transition.second_leg_duration_millis as f32;
        (
            control[0] + ((target[0] - control[0]) * leg) / second,
            control[1] + ((target[1] - control[1]) * leg) / second,
            transition.end_yaw_degrees,
        )
    };
    CameraSnapshot {
        position: [x, gameplay.camera_position[1], z],
        yaw_degrees: base + yaw,
        pitch_degrees: -(gameplay.aim.pitch_degrees + camera_bob_degrees(now)),
        vertical_fov_degrees: 50.0,
        free_flight: false,
    }
}

fn third_person_player(gameplay: &stalker_engine::GameplayState) -> Option<PlayerFrame> {
    if gameplay.mode != PlayMode::SublevelConnection || !gameplay.third_person_transition_active {
        return None;
    }
    let transition = &gameplay.transition;
    let elapsed = gameplay.simulation_time_millis as i32 - transition.started_at_millis;
    // The recovered first 500 ms turns the held camera toward the path; the
    // actor starts moving only when the two translation legs begin.
    if elapsed <= 500 {
        return None;
    }
    let leg_elapsed = elapsed - 500;
    if leg_elapsed >= transition.first_leg_duration_millis + transition.second_leg_duration_millis {
        return None;
    }
    let (position, path_yaw) = if leg_elapsed <= transition.first_leg_duration_millis {
        let progress = leg_elapsed as f32 / transition.first_leg_duration_millis as f32;
        (
            [
                transition.saved_camera_position[0]
                    + (transition.control_point[0] - transition.saved_camera_position[0])
                        * progress,
                0.0,
                transition.saved_camera_position[2]
                    + (transition.control_point[1] - transition.saved_camera_position[2])
                        * progress,
            ],
            transition.start_yaw_degrees,
        )
    } else {
        let progress = (leg_elapsed - transition.first_leg_duration_millis) as f32
            / transition.second_leg_duration_millis as f32;
        (
            [
                transition.control_point[0]
                    + (transition.walk_target[0] - transition.control_point[0]) * progress,
                0.0,
                transition.control_point[1]
                    + (transition.walk_target[1] - transition.control_point[1]) * progress,
            ],
            transition.end_yaw_degrees,
        )
    };
    let phase = gameplay.simulation_time_millis as i32 & 1000;
    Some(PlayerFrame {
        position,
        yaw_degrees: gameplay.base_camera_yaw_degrees as f32 + 180.0 + path_yaw,
        pose_time_ms: (2400 + (390 * phase) / 1000) as f32,
    })
}

/// The dynamic gameplay state a resident level renderer needs each frame,
/// derived from the engine's public [`GameSnapshot`]. The static side of the
/// same level -- placement manifest and asset names -- comes once from
/// [`world_render_bundle`]; this is everything that moves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameFrame {
    pub section_index: usize,
    /// The player camera in renderer convention (pitch is down-positive, as
    /// the shared inspection camera consumes it).
    pub camera: CameraSnapshot,
    pub enemies: Vec<EnemyFrame>,
    pub player: Option<PlayerFrame>,
    /// The frozen-while-paused world clock (`simulationTimeMillis`), which is
    /// what recovered world animation advances on.
    pub animation_time_milliseconds: f32,
    pub mode: PlayMode,
    pub paused: bool,
    /// `World.muzzleFlashSprite`: the additive billboard the recovered
    /// runtime strobes at the firing enemy's barrel. Carried through the
    /// frame rather than re-derived, because the original's writes are held
    /// values -- see [`stalker_engine::MuzzleFlash`].
    #[serde(default)]
    pub muzzle_flash: stalker_engine::MuzzleFlash,
    /// `World.enemyTargetMarkerSprite`: the blood billboard shown after a hit.
    #[serde(default)]
    pub target_marker: stalker_engine::TargetMarker,
}

/// The minimal honest HUD state of the gameplay slice: recovered player
/// combat numbers, no reconstructed chrome.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameHud {
    pub health: i32,
    pub maximum_health: i32,
    pub weapon_slot: i8,
    pub ammo: i32,
    pub money: i32,
    pub experience: i32,
    pub player_level: i32,
    pub mode: PlayMode,
    pub section_index: usize,
    pub paused: bool,
}

#[derive(Debug, Default)]
pub struct Presentation;

impl Presentation {
    pub fn extract_game(snapshot: &GameSnapshot) -> RenderSnapshot {
        let player = snapshot
            .entities
            .iter()
            .find(|entity| entity.id.as_str() == "player");
        let camera = player.map_or(
            CameraSnapshot {
                position: [0.0; 3],
                yaw_degrees: 0.0,
                pitch_degrees: 0.0,
                vertical_fov_degrees: 50.0,
                free_flight: false,
            },
            |player| CameraSnapshot {
                position: player.transform.position,
                yaw_degrees: player.transform.yaw_degrees,
                pitch_degrees: player.transform.pitch_degrees,
                vertical_fov_degrees: 50.0,
                free_flight: false,
            },
        );
        RenderSnapshot {
            logical_canvas: LogicalCanvas::FAITHFUL_N70,
            camera,
            clear_color: 0xff00_0000,
            level: None,
            section_index: None,
            animation_time_milliseconds: snapshot.now_milliseconds as f32,
            entities: snapshot
                .entities
                .iter()
                .map(|entity| RenderEntity {
                    id: entity.id.clone(),
                    position: entity.transform.position,
                    yaw_degrees: entity.transform.yaw_degrees,
                    visible: entity.health.is_none_or(|health| health.current > 0),
                })
                .collect(),
            text: snapshot
                .active_dialogue
                .as_ref()
                .map_or_else(Vec::new, |dialogue| {
                    let speeches =
                        dialogue
                            .speech
                            .iter()
                            .enumerate()
                            .map(|(index, speech)| TextRun {
                                key: speech.text.clone(),
                                arguments: Vec::new(),
                                position: [8.0, 132.0 + index as f32 * 12.0],
                            });
                    let choices =
                        dialogue
                            .choices
                            .iter()
                            .enumerate()
                            .map(|(index, choice)| TextRun {
                                key: choice.text.clone(),
                                arguments: Vec::new(),
                                position: [12.0, 168.0 + index as f32 * 12.0],
                            });
                    speeches.chain(choices).collect()
                }),
        }
    }

    /// Extracts the per-frame dynamic state a resident level renderer needs
    /// from a live game: player camera pose, enemy positions/visibility, the
    /// world clock, and the play mode. `None` until a level is loaded.
    pub fn extract_game_frame(snapshot: &GameSnapshot) -> Option<GameFrame> {
        let gameplay = snapshot.gameplay.as_ref()?;
        let section_index = gameplay.current_section;
        let enemies = (0..gameplay.enemies.count)
            .map(|index| {
                EnemyFrame {
                    // The character `Group`'s own translation, not the
                    // `enemyCurrentPositions` row: the row holds the
                    // *destination* the walk interpolates toward, and the
                    // node holds where the enemy actually is.
                    position: gameplay
                        .enemies
                        .node_translations
                        .get(index)
                        .copied()
                        .unwrap_or([0.0; 3]),
                    // `enemies.rendering_enabled`, not `enemies.visible`:
                    // the recovered runtime hides every undefeated enemy that
                    // is not the active one, so one live enemy is on screen at
                    // a time plus every corpse. `visible` is the
                    // spawn-connection gate the attack rules read, which is a
                    // different and larger set.
                    visible: gameplay
                        .enemies
                        .rendering_enabled
                        .get(index)
                        .copied()
                        .unwrap_or(false),
                    pose_time_ms: gameplay
                        .enemies
                        .pose_time_ms
                        .get(index)
                        .copied()
                        .unwrap_or(0) as f32,
                }
            })
            .collect();
        Some(GameFrame {
            section_index,
            camera: game_camera(gameplay),
            enemies,
            player: third_person_player(gameplay),
            animation_time_milliseconds: gameplay.simulation_time_millis as f32,
            mode: gameplay.mode,
            paused: snapshot.paused,
            muzzle_flash: gameplay.enemies.muzzle_flash,
            target_marker: gameplay.enemies.target_marker,
        })
    }

    /// The minimal honest HUD numbers of the gameplay slice. `None` until a
    /// level is loaded.
    pub fn extract_game_hud(snapshot: &GameSnapshot) -> Option<GameHud> {
        let gameplay = snapshot.gameplay.as_ref()?;
        let slot = gameplay.player.current_weapon_slot;
        Some(GameHud {
            health: gameplay.player.current_health,
            maximum_health: gameplay.player.maximum_health,
            weapon_slot: slot,
            ammo: gameplay
                .player
                .weapon_ammo_by_slot
                .get(slot.max(0) as usize)
                .copied()
                .unwrap_or(0),
            money: snapshot.money,
            experience: snapshot.attributes.get("experience").copied().unwrap_or(0),
            player_level: snapshot
                .attributes
                .get("player-level")
                .copied()
                .unwrap_or(0),
            mode: gameplay.mode,
            section_index: gameplay.current_section,
            paused: snapshot.paused,
        })
    }

    pub fn extract_inspection(snapshot: &InspectionSnapshot) -> RenderSnapshot {
        RenderSnapshot {
            logical_canvas: LogicalCanvas::FAITHFUL_N70,
            camera: snapshot.camera.into(),
            clear_color: snapshot.background_color,
            level: Some(snapshot.level.clone()),
            section_index: Some(snapshot.section_index),
            animation_time_milliseconds: snapshot.animation_time_milliseconds,
            entities: Vec::new(),
            text: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FreeCamera {
    pub pose: CameraSnapshot,
    pub movement_speed: f32,
    pub look_sensitivity: f32,
}

impl FreeCamera {
    pub fn from_snapshot(snapshot: CameraSnapshot, scene_radius: f32) -> Self {
        Self {
            pose: CameraSnapshot {
                free_flight: true,
                ..snapshot
            },
            movement_speed: scene_radius.max(0.0001) * 0.4,
            look_sensitivity: 0.1,
        }
    }

    pub fn look(&mut self, horizontal: f32, vertical: f32) {
        self.pose.yaw_degrees += horizontal * self.look_sensitivity;
        self.pose.pitch_degrees =
            (self.pose.pitch_degrees - vertical * self.look_sensitivity).clamp(-89.0, 89.0);
    }

    pub fn move_local(&mut self, right: f32, up: f32, forward: f32, seconds: f32) {
        let yaw = self.pose.yaw_degrees.to_radians();
        let forward_axis = [yaw.sin(), 0.0, -yaw.cos()];
        let right_axis = [yaw.cos(), 0.0, yaw.sin()];
        let distance = self.movement_speed * seconds.max(0.0);
        for axis in 0..3 {
            self.pose.position[axis] += (right_axis[axis] * right
                + forward_axis[axis] * forward
                + if axis == 1 { up } else { 0.0 })
                * distance;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stalker_content::ContentFingerprint;
    use stalker_engine::{
        AimState, ConnectionState, EncounterState, GameplayState, InteractiveState, PlayerCombat,
        TransitionState, ENEMY_MOVEMENT_CYCLE_MILLIS,
    };
    use std::collections::{BTreeMap, BTreeSet};

    fn slice_gameplay() -> GameplayState {
        GameplayState {
            mode: PlayMode::Playing,
            timed_mode_deadline_millis: 0,
            simulation_time_millis: 1_250,
            last_wall_clock_millis: 1_250,
            frame_delta_millis: 50,
            current_section: 1,
            current_connection: 0,
            camera_position: [243.0, 1.6, 12.0],
            base_camera_yaw_degrees: -18,
            player: PlayerCombat {
                current_health: 73,
                maximum_health: 100,
                weapon_ammo_by_slot: [9, 0, 0, 0],
                current_weapon_slot: 0,
                previous_weapon_slot: 0,
                weapon_accuracy_percent: 50,
                bullet_defense_percent: 0,
                anomaly_defense_percent: 0,
                radiation_defense_percent: 0,
                maximum_carry_weight_tenths: 350,
                attribute_upgrade_counts: [0; 3],
                equipped_item_ids_by_slot: [-1; 7],
                anti_radiation_active: false,
                anti_radiation_remaining_millis: 20_000,
                switch_animation_active: false,
                switch_started_at_millis: 0,
                reload_animation_active: false,
                reload_started_at_millis: 0,
                transition_sound_played: false,
                zoom_active: false,
                damage_latch: false,
                hostile_target_in_crosshair: false,
            },
            aim: AimState {
                yaw_degrees: 5.0,
                pitch_degrees: 10.0,
                ..AimState::default()
            },
            enemies: EncounterState {
                count: 3,
                active: 0,
                dying: 2,
                aimed: -100,
                defeated_count: 1,
                visible_undefeated: 2,
                single_remaining: false,
                // The spawn-connection gate says all three could be here;
                // `updateEnemyRuntime` then draws only the active one (0) and
                // the corpse (2). The two arrays deliberately disagree.
                visible: vec![true, true, true],
                rendering_enabled: vec![true, false, true],
                pose_time_ms: vec![300, 1_200, 2_000],
                inside_aim: vec![false; 3],
                direction: vec![2; 3],
                cycle_ends_at_millis: vec![0; 3],
                death_ends_at_millis: vec![0; 3],
                yaw_degrees: vec![0.0; 3],
                min_pitch_degrees: vec![0.0; 3],
                max_pitch_degrees: vec![0.0; 3],
                current_positions: vec![[1.0, 0.0, 2.0], [3.0, 0.0, 4.0], [5.0, 0.0, 6.0]],
                // The node is mid-walk, so it deliberately disagrees with the
                // destination row above: the renderer must read this one.
                node_translations: vec![[1.5, 0.0, 2.5], [3.0, 0.0, 4.0], [5.0, 0.0, 6.0]],
                muzzle_flash: stalker_engine::MuzzleFlash {
                    visible: true,
                    position: [1.5, 1.4, 3.2],
                },
                target_marker: stalker_engine::TargetMarker::default(),
                motion_start_positions: vec![[0.0; 3]; 3],
                damage_window_active: false,
                movement_cycle_millis: ENEMY_MOVEMENT_CYCLE_MILLIS,
                weapon_types: vec![0; 3],
                variants: vec![0; 3],
            },
            connections: ConnectionState::default(),
            interactives: InteractiveState::default(),
            interactive_visual_bounds: Vec::new(),
            player_weapon_disabled: false,
            map_disabled: false,
            aim_assist: true,
            transition: TransitionState::default(),
            interactive_trigger_codes: vec![Vec::new(), Vec::new()],
            clear_reward_items: vec![Vec::new(), Vec::new()],
            cleared_by_location: vec![vec![false, false]],
            defeated: vec![Vec::new(), vec![false, false, true]],
            last_radiation_tick_millis: 0,
            radiation_damage_active: false,
            current_location: 0,
            selected_location: 0,
            map_return_mode: PlayMode::Playing,
            map_travel_origin_section: 0,
            travel: stalker_engine::TravelState::default(),
            ending: stalker_engine::EndingState::default(),
            active_dialogue_interactive: None,
            slot_accurate_item_selection: true,
            preserve_shop_selection: true,
            counterparty_first_shop: true,
            shop: None,
            world_unloaded: false,
            third_person_transition_active: false,
            opening_narrative_pending: false,
            rig: stalker_engine::CharacterRig::default(),
        }
    }

    #[test]
    fn character_inspection_uses_the_neutral_rig_not_the_muzzle_locator() {
        let mut scene = stalker_scene::Scene::m3g_scaled_sprite_exhibit(
            "fixture.png".into(),
            64,
            stalker_scene::ScaledSprite::static_image(),
        )
        .unwrap();
        let primitive = scene.primitives[0].clone();
        scene.primitives = CHARACTER_BODY_USER_IDS
            .iter()
            .map(|user_id| {
                let mut primitive = primitive.clone();
                primitive.source_user_id = Some(*user_id);
                primitive
            })
            .collect();
        let mut locator = stalker_scene::outside_level_inspection_light();
        locator.user_id = stalker_engine::MUZZLE_FLASH_LIGHT_USER_ID;
        locator.mode = 130;
        scene.lights.push(locator.clone());

        assert!(prepare_character_inspection_scene(&mut scene));
        assert_eq!(scene.lights.len(), 1);
        assert_eq!(scene.lights[0].user_id, 0);
        assert_eq!(scene.lights[0].mode, 128);
        assert_eq!(scene.lights[0].intensity, 1.5);

        // A generic M3G palette that merely reuses user ID 50 is not enough
        // to identify the character container and must retain its real light.
        scene.primitives.truncate(1);
        scene.lights.clear();
        scene.lights.push(locator.clone());
        assert!(!prepare_character_inspection_scene(&mut scene));
        assert_eq!(scene.lights, [locator]);
    }

    fn slice_snapshot() -> GameSnapshot {
        GameSnapshot {
            content_fingerprint: ContentFingerprint([7; 32]),
            now_milliseconds: 1_250,
            random_state: 1,
            paused: false,
            flags: BTreeSet::new(),
            dialogue_phases: BTreeMap::new(),
            inventory: Vec::new(),
            quest_items: Vec::new(),
            money: 45,
            attributes: BTreeMap::from([
                ("experience".to_owned(), 60),
                ("player-level".to_owned(), 1),
            ]),
            entity_triggers: BTreeMap::new(),
            unlocked_locations: BTreeSet::new(),
            closed_locations: BTreeSet::new(),
            repeatable_locations: BTreeSet::new(),
            pending_travel_location: None,
            ending_triggered: false,
            level: Some(LevelId::new("levels/l0").unwrap()),
            gameplay: Some(slice_gameplay()),
            entities: Vec::new(),
            active_dialogue: None,
        }
    }

    /// The frame extraction carries the exact recovered camera pose into the
    /// renderer convention: yaw is base plus aim, and the up-positive aim
    /// pitch flips into the shared camera's down-positive pitch.
    #[test]
    fn game_frame_maps_the_recovered_pose_and_enemy_state() {
        let snapshot = slice_snapshot();
        let frame = Presentation::extract_game_frame(&snapshot).unwrap();
        assert_eq!(frame.section_index, 1);
        assert_eq!(frame.camera.position, [243.0, 1.6, 12.0]);
        assert_eq!(frame.camera.yaw_degrees, -13.0);
        assert_eq!(frame.camera.pitch_degrees, -10.0);
        assert!(!frame.camera.free_flight);
        assert_eq!(frame.animation_time_milliseconds, 1_250.0);
        assert_eq!(frame.mode, PlayMode::Playing);
        // The drawn set is `rendering_enabled`, which the recovered runtime
        // narrows to the active enemy plus corpses -- *not* the wider
        // spawn-connection gate in `visible`, which says all three are here.
        // Reading the wrong one is what put a second bandit on screen
        // animating off its own stale stance clock.
        assert_eq!(
            frame
                .enemies
                .iter()
                .map(|enemy| enemy.visible)
                .collect::<Vec<_>>(),
            [true, false, true]
        );
        assert_ne!(
            frame
                .enemies
                .iter()
                .map(|enemy| enemy.visible)
                .collect::<Vec<_>>(),
            snapshot.gameplay.as_ref().unwrap().enemies.visible,
            "the drawn set is not the spawn-connection gate"
        );
        // The drawn position is the character `Group`'s translation, not the
        // `enemyCurrentPositions` destination row.
        assert_eq!(frame.enemies[0].position, [1.5, 0.0, 2.5]);
        assert_ne!(
            frame.enemies[0].position,
            snapshot
                .gameplay
                .as_ref()
                .unwrap()
                .enemies
                .current_positions[0],
            "the drawn position is the node, not the walk destination"
        );
        // The strobe rides the frame too, at the world position the
        // recovered runtime wrote at the sprite.
        assert!(frame.muzzle_flash.visible);
        assert_eq!(frame.muzzle_flash.position, [1.5, 1.4, 3.2]);

        // The pose is the frame the runtime recorded where the original calls
        // `Group.animate`, passed straight through rather than re-derived: a
        // held frame is history and cannot be recomputed from the live stance.
        assert_eq!(
            frame
                .enemies
                .iter()
                .map(|enemy| enemy.pose_time_ms)
                .collect::<Vec<_>>(),
            [300.0, 1_200.0, 2_000.0]
        );
    }

    /// `animateSublevelConnection`'s camera path, phase by phase: the 500 ms
    /// yaw blend with the pitch dropped, leg 1 from the snapshot to the
    /// control point, leg 2 restarting its own clock toward the walk target
    /// at the settled end yaw, `applyCameraBob`'s bitwise-AND phase, and the
    /// third-person hold.
    #[test]
    fn the_transition_camera_walks_the_recovered_legs() {
        let mut snapshot = slice_snapshot();
        {
            let gameplay = snapshot.gameplay.as_mut().unwrap();
            gameplay.mode = PlayMode::SublevelConnection;
            gameplay.base_camera_yaw_degrees = 10;
            gameplay.aim.yaw_degrees = 20.0;
            gameplay.aim.pitch_degrees = 5.0;
            gameplay.transition = TransitionState {
                next_section: 0,
                source_viewpoint: 1,
                start_viewpoint: 0,
                first_leg_duration_millis: 1_000,
                second_leg_duration_millis: 2_000,
                started_at_millis: 0,
                control_point: [2.0, 7.0],
                endpoint_code: 2,
                start_yaw_degrees: -135.0,
                end_yaw_degrees: -45.0,
                saved_camera_position: [0.0, 1.6, 5.0],
                walk_target: [4.0, 5.0],
            };
            gameplay.camera_position = [0.0, 1.6, 5.0];
        }

        // The blend at 250 of 500 ms: yaw halfway from the aim to the path
        // yaw, pitch dropped by the bare setOrientation.
        snapshot.gameplay.as_mut().unwrap().simulation_time_millis = 250;
        let frame = Presentation::extract_game_frame(&snapshot).unwrap();
        assert_eq!(frame.camera.position, [0.0, 1.6, 5.0]);
        assert_eq!(frame.camera.yaw_degrees, 10.0 + (20.0 + (-155.0) * 0.5));
        assert_eq!(frame.camera.pitch_degrees, 0.0);

        // Leg 1 at 500 of 1000 ms (elapsed 1000): position halfway to the
        // control point; yaw halfway start->end; bob phase 1000 & 1000 =
        // 1000 -> offset 0.
        snapshot.gameplay.as_mut().unwrap().simulation_time_millis = 1_000;
        let frame = Presentation::extract_game_frame(&snapshot).unwrap();
        assert_eq!(frame.camera.position, [1.0, 1.6, 6.0]);
        assert_eq!(frame.camera.yaw_degrees, 10.0 + (-135.0 + 90.0 * 0.5));
        assert_eq!(frame.camera.pitch_degrees, -5.0);

        // Still leg 1 at 750 of 1000 ms (elapsed 1250): bob phase is the
        // recovered bitwise AND, 1250 & 1000 = 224 -> +0.448 degrees.
        snapshot.gameplay.as_mut().unwrap().simulation_time_millis = 1_250;
        let frame = Presentation::extract_game_frame(&snapshot).unwrap();
        assert_eq!(frame.camera.pitch_degrees, -(5.0 + 0.448));

        // Leg 2 at 500 of 2000 ms (elapsed 2000): its own clock restarts at
        // the first leg's end; the yaw has settled at the end yaw.
        snapshot.gameplay.as_mut().unwrap().simulation_time_millis = 2_000;
        let frame = Presentation::extract_game_frame(&snapshot).unwrap();
        assert_eq!(frame.camera.position, [2.5, 1.6, 6.5]);
        assert_eq!(frame.camera.yaw_degrees, 10.0 - 45.0);

        // A third-person transition leaves the camera at its held pose.
        snapshot
            .gameplay
            .as_mut()
            .unwrap()
            .third_person_transition_active = true;
        let frame = Presentation::extract_game_frame(&snapshot).unwrap();
        assert_eq!(frame.camera.position, [0.0, 1.6, 5.0]);
        assert_eq!(frame.camera.yaw_degrees, 30.0);
        assert_eq!(frame.camera.pitch_degrees, -5.0);
        let player = frame
            .player
            .expect("the detached camera walk draws its actor");
        assert_eq!(player.position, [2.5, 0.0, 6.5]);
        assert_eq!(player.yaw_degrees, 145.0);
        // `2000 & 1000 == 960`: the recovered walk clock is a bit mask, not
        // a modulo.
        assert_eq!(player.pose_time_ms, 2_774.0);
    }

    #[test]
    fn game_hud_reports_the_recovered_combat_numbers() {
        let hud = Presentation::extract_game_hud(&slice_snapshot()).unwrap();
        assert_eq!(hud.health, 73);
        assert_eq!(hud.maximum_health, 100);
        assert_eq!(hud.weapon_slot, 0);
        assert_eq!(hud.ammo, 9);
        assert_eq!(hud.money, 45);
        assert_eq!(hud.experience, 60);
        assert_eq!(hud.player_level, 1);
        assert_eq!(hud.section_index, 1);
        assert!(!hud.paused);
        let mut empty = slice_snapshot();
        empty.gameplay = None;
        assert!(Presentation::extract_game_hud(&empty).is_none());
        assert!(Presentation::extract_game_frame(&empty).is_none());
    }

    #[test]
    fn faithful_canvas_uses_centered_integer_scaling() {
        let placement = LogicalCanvas::FAITHFUL_N70.fit_integer(1280, 800);
        assert_eq!(placement.integer_scale, 3);
        assert_eq!([placement.width, placement.height], [528, 624]);
        assert_eq!([placement.x, placement.y], [376, 88]);
    }

    #[test]
    fn free_camera_is_unrestricted_but_pitch_is_bounded() {
        let mut camera = FreeCamera::from_snapshot(
            CameraSnapshot {
                position: [0.0; 3],
                yaw_degrees: 0.0,
                pitch_degrees: 0.0,
                vertical_fov_degrees: 50.0,
                free_flight: true,
            },
            10.0,
        );
        camera.look(100.0, -2_000.0);
        camera.move_local(0.0, 1.0, 1.0, 1.0);
        assert_eq!(camera.pose.pitch_degrees, 89.0);
        assert!(camera.pose.position[1] > 0.0);
        assert_ne!(camera.pose.position[2], 0.0);
    }

    #[test]
    fn stance_cycle_ramps_to_the_window_end_holds_and_returns() {
        let cycle = ENEMY_MOVEMENT_CYCLE_MILLIS;
        for stance in 0..5_i8 {
            let (start, end) = stance_animation_window(stance);
            // Every recovered window is a 200 ms slice of the 2,800 ms clip,
            // which is why the cycle and the clip are different numbers.
            assert_eq!(end - start, 200, "stance {stance}");
            assert_eq!(
                stance_cycle_pose_time_ms(stance, 0, cycle),
                start as f32,
                "stance {stance} enters at the window start"
            );
            // The ramp is `cycle / 2 - 750` long, so the hold begins at 250 ms
            // and runs to 1,750 ms of a 2,000 ms cycle.
            assert_eq!(stance_cycle_pose_time_ms(stance, 250, cycle), end as f32);
            assert_eq!(stance_cycle_pose_time_ms(stance, 1_000, cycle), end as f32);
            assert_eq!(stance_cycle_pose_time_ms(stance, 1_749, cycle), end as f32);
            assert_eq!(
                stance_cycle_pose_time_ms(stance, 1_750, cycle),
                (start + 200) as f32
            );
            assert_eq!(
                stance_cycle_pose_time_ms(stance, cycle, cycle),
                start as f32
            );
            // Mid-ramp is strictly inside the window, never outside it.
            let midpoint = stance_cycle_pose_time_ms(stance, 125, cycle);
            assert!(
                midpoint > start as f32 && midpoint < end as f32,
                "stance {stance}"
            );
        }
        // `EnemyStance.NONE` holds the frame the retreat interpolation ends at.
        assert_eq!(stance_cycle_pose_time_ms(-1, 500, cycle), 0.0);
    }

    #[test]
    fn the_death_fall_runs_each_stance_window_to_the_one_corpse_frame() {
        for stance in 0..5_i8 {
            let (start, end) = stance_death_window(stance);
            // The recovered switch pairs 0 with 4 and 1 through 3, and every
            // arm lands on the frame the corpse then holds.
            assert_eq!(start, if matches!(stance, 0 | 4) { 1500 } else { 1700 });
            assert_eq!(end as f32, ENEMY_CORPSE_POSE_MS);

            assert_eq!(stance_death_pose_time_ms(stance, 0), start as f32);
            assert_eq!(
                stance_death_pose_time_ms(stance, ENEMY_DEATH_FALL_MILLIS),
                end as f32
            );
            // Halfway through the fall is strictly inside the window.
            let midpoint = stance_death_pose_time_ms(stance, ENEMY_DEATH_FALL_MILLIS / 2);
            assert!(
                midpoint > start as f32 && midpoint < end as f32,
                "stance {stance}"
            );
            // The original stops animating past the window, so the body holds
            // the corpse frame however long it is asked for.
            assert_eq!(
                stance_death_pose_time_ms(stance, ENEMY_DEATH_FALL_MILLIS * 4),
                ENEMY_CORPSE_POSE_MS
            );
            assert_eq!(stance_death_pose_time_ms(stance, -1_000), start as f32);
            // The fall is a different span of the clip from the stance cycle,
            // so the two clocks can never be confused for one another.
            let (cycle_start, cycle_end) = stance_animation_window(stance);
            assert!(cycle_start < start && cycle_end < start, "stance {stance}");
        }
        // An unrecovered stance keeps the original's uninitialised locals.
        assert_eq!(stance_death_window(-1), (0, 0));
        assert_eq!(stance_death_pose_time_ms(-1, 250), 0.0);
    }

    #[test]
    fn enemy_archetype_table_matches_the_recovered_variant_ranges() {
        let expected = [
            ("pbandit.png", 22, 0),
            ("pbandit.png", 22, 1),
            ("pbandit.png", 23, 2),
            ("pbandit.png", 24, 3),
            ("pkiller.png", 22, 1),
            ("pkiller.png", 23, 2),
            ("pkiller.png", 24, 3),
            ("pstalker.png", 22, 1),
            ("pstalker.png", 23, 2),
            ("pstalker.png", 24, 3),
            ("psoldier.png", 22, 1),
            ("psoldier.png", 23, 2),
            ("psoldier.png", 24, 3),
        ];
        assert_eq!(expected.len(), ENEMY_ARCHETYPE_COUNT as usize);
        for (archetype, (texture, weapon, slot)) in (0_i8..).zip(expected) {
            assert_eq!(enemy_body_texture_name(archetype), Some(texture));
            assert_eq!(enemy_weapon_user_id(archetype), Some(weapon));
            assert_eq!(enemy_weapon_slot(archetype), Some(slot));
            assert!(weapon_slot_name(slot).is_some());
        }
        for outside in [-1_i8, ENEMY_ARCHETYPE_COUNT] {
            assert_eq!(enemy_body_texture_name(outside), None);
            assert_eq!(enemy_weapon_user_id(outside), None);
            assert_eq!(enemy_weapon_slot(outside), None);
        }
    }

    /// The content policy in `java/reconstruction/content/enemy-skins.toml`,
    /// derived from the payload rather than assumed.
    ///
    /// Twelve of the twenty M3G builds package `pstalker.png` alone and the
    /// original draws every enemy with it, so a bandit in one of those builds
    /// wears the stalker skin. Binding `pbandit.png` there names a file the
    /// archive does not contain and the model renders black.
    #[test]
    fn a_single_skin_build_dresses_every_enemy_in_the_skin_it_packages() {
        let four_faction = EnemySkinTier::of_build(|_| true);
        let single = EnemySkinTier::of_build(|texture| texture == "pstalker.png");

        assert_eq!(four_faction.label(), "four-faction");
        assert_eq!(single.label(), "single");
        assert_eq!(single.single_skin(), Some("pstalker.png"));
        assert_eq!(four_faction.single_skin(), None);
        assert_eq!(
            four_faction.packaged_textures().collect::<Vec<_>>(),
            FACTION_BODY_TEXTURES
        );
        assert_eq!(
            single.packaged_textures().collect::<Vec<_>>(),
            ["pstalker.png"]
        );
        assert!(single.packages("pstalker.png") && !single.packages("pbandit.png"));

        for archetype in 0..ENEMY_ARCHETYPE_COUNT {
            // The four-faction tier is exactly the recovered table.
            assert_eq!(
                four_faction.body_texture_name(archetype),
                enemy_body_texture_name(archetype)
            );
            // The single-skin tier binds only what the build ships.
            assert_eq!(single.body_texture_name(archetype), Some("pstalker.png"));
        }
        // Non-vacuity: the two tiers must actually disagree, or a tier-blind
        // implementation would satisfy this test.
        let bandit = 1;
        assert_eq!(four_faction.body_texture_name(bandit), Some("pbandit.png"));
        assert_ne!(
            single.body_texture_name(bandit),
            four_faction.body_texture_name(bandit)
        );

        // The archetype range stays validated in both tiers.
        for outside in [-1_i8, ENEMY_ARCHETYPE_COUNT] {
            assert_eq!(four_faction.body_texture_name(outside), None);
            assert_eq!(single.body_texture_name(outside), None);
        }

        // A build packaging none of the four cannot be classified as either.
        let none = EnemySkinTier::of_build(|_| false);
        assert_eq!(none.packaged_textures().count(), 0);
        assert_eq!(none.single_skin(), None);
    }
}
