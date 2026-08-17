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
    fly_pointer_direction, locality_fly_radius, profile_up_axis, up_axis_vector, Camera,
    CameraMode, FLY_KEYBOARD_RADII_PER_SECOND, FLY_POINTER_CLICK_RADII,
    FLY_POINTER_RADII_PER_SECOND,
};
pub use level::{
    enemy_body_texture_name, enemy_weapon_slot, enemy_weapon_user_id, level_inspection_runtime,
    level_inspection_sections, level_render_bundle, weapon_slot_name, world_render_bundle,
    EnemySkinTier, LevelBundleError, LevelRenderAsset, LevelRenderBundle, CHARACTER_BODY_USER_IDS,
    ENEMY_ARCHETYPE_COUNT, FACTION_BODY_TEXTURES,
};

use serde::{Deserialize, Serialize};
use stalker_content::{EntityId, LevelId, TextKey};
use stalker_engine::{GameSnapshot, InspectionCamera, InspectionSnapshot, PlayMode};

pub const FAITHFUL_LOGICAL_WIDTH: u32 = 176;
pub const FAITHFUL_LOGICAL_HEIGHT: u32 = 208;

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
/// runtime draws it at all (spawn-connection gating -- defeated enemies
/// remain as corpses, as the original keeps them), and the recovered
/// character-animation frame to pose `pers.m3g` at.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EnemyFrame {
    pub position: [f32; 3],
    pub visible: bool,
    /// The recovered `Scene.animate` frame for this enemy's composed
    /// character group (`animateEnemyMovement` / `animateEnemyDeath`):
    /// stance-window interpolation across the movement cycle, the death fall
    /// during the 500 ms window, and the frame-2000 corpse hold after it.
    pub pose_time_ms: f32,
}

/// `stanceAnimationWindow(byte)`: the recovered per-stance animation window
/// of the shared `pers.m3g` timeline.
///
/// The five windows are 200 ms slices of a 2,800 ms authored clip, so the
/// window bounds and the movement cycle they are stretched over
/// ([`stalker_engine::ENEMY_MOVEMENT_CYCLE_MILLIS`]) are deliberately
/// different numbers. `EnemyStance.NONE` (`-1`) and any unrecovered value
/// collapse to `(0, 0)`, matching the original's default arm.
pub fn stance_animation_window(stance: i8) -> (i32, i32) {
    match stance {
        0 => (300, 500),
        1 => (900, 1100),
        2 => (0, 200),
        3 => (1200, 1400),
        4 => (600, 800),
        _ => (0, 0),
    }
}

/// `animateEnemyMovement`'s pose clock for one stance: the stance window of
/// [`stance_animation_window`] interpolated across a movement cycle.
///
/// `elapsed_ms` is how far into the cycle the enemy is, `cycle_millis` the
/// cycle length the original reads from its own field
/// ([`stalker_engine::ENEMY_MOVEMENT_CYCLE_MILLIS`] in the recovered game).
/// The recovered shape is a ramp from the window start to its end over
/// `cycle/2 - 750` ms, a hold at the window end across the middle 1,500 ms,
/// and the mirrored ramp back. Both the live enemy clock and the museum's
/// character exhibit read the cycle through this one owner.
pub fn stance_cycle_pose_time_ms(stance: i8, elapsed_ms: i32, cycle_millis: i32) -> f32 {
    let (start, end) = stance_animation_window(stance);
    if stance < 0 {
        // Between stances the original leaves the last animated frame, which
        // the retreat interpolation ends at the window start.
        return start as f32;
    }
    let half = cycle_millis / 2;
    if elapsed_ms > half - 750 && elapsed_ms < half + 750 {
        return end as f32;
    }
    let span = half - 750;
    if span <= 0 || elapsed_ms > cycle_millis {
        return start as f32;
    }
    if elapsed_ms <= span {
        return (start + (end - start) * elapsed_ms.max(0) / span) as f32;
    }
    let remaining = cycle_millis - elapsed_ms;
    (start + (end - start) * remaining.max(0) / span) as f32
}

/// The length of the recovered death fall. `animateEnemyDeath` animates only
/// while the elapsed time is within this window and releases the dying slot
/// afterwards.
pub const ENEMY_DEATH_FALL_MILLIS: i32 = 500;

/// The museum stance selector's value for the death fall.
///
/// `EnemyStance` recovers 0-4 plus `NONE` (`-1`), and the fall is a *different
/// clock over the same clip* rather than a sixth stance -- it is entered by
/// dying, not by choosing it, and its window is a function of the stance the
/// enemy was already in. Exposing it one past the recovered range keeps that
/// distinction visible. The site export and the viewer share this constant so
/// the published option value and the viewer's reading of it cannot drift.
pub const DEATH_STANCE_SELECTOR: i8 = 5;

/// The clip frame every corpse holds once its fall is over.
///
/// Past the fall the original clears `dyingEnemyIndex` instead of animating
/// further, so the body simply keeps the last frame it reached -- which is the
/// end of every recovered death window.
pub const ENEMY_CORPSE_POSE_MS: f32 = 2_000.0;

/// `animateEnemyDeath(byte, byte)`: the frames the shared `pers.m3g` timeline
/// interpolates between while an enemy in `stance` drops.
///
/// The recovered switch pairs stances 0 and 4 against 1, 2 and 3, and every
/// arm ends on the same corpse frame. An unrecovered stance collapses to
/// `(0, 0)`, matching the original's uninitialised locals.
pub fn stance_death_window(stance: i8) -> (i32, i32) {
    match stance {
        0 | 4 => (1500, 2000),
        1..=3 => (1700, 2000),
        _ => (0, 0),
    }
}

/// `animateEnemyDeath`'s pose clock: the death window of
/// [`stance_death_window`] interpolated across the fall.
///
/// `elapsed_ms` is how far into the fall the enemy is. The original animates
/// only inside the window and releases the slot past it, so values outside are
/// clamped to the frames the body actually holds. Both the live enemy clock
/// and the museum's character exhibit read the fall through this one owner.
pub fn stance_death_pose_time_ms(stance: i8, elapsed_ms: i32) -> f32 {
    let (start, end) = stance_death_window(stance);
    let elapsed = elapsed_ms.clamp(0, ENEMY_DEATH_FALL_MILLIS);
    (start + (end - start) * elapsed / ENEMY_DEATH_FALL_MILLIS) as f32
}

/// The recovered pose clock of one enemy, derived statelessly from the
/// engine's public gameplay state with the original's integer arithmetic.
fn enemy_pose_time_ms(gameplay: &stalker_engine::GameplayState, index: usize) -> f32 {
    let now = gameplay.simulation_time_millis as i32;
    let stance = gameplay.enemies.direction.get(index).copied().unwrap_or(-1);
    let dying = gameplay.enemies.dying == index as i8;
    let defeated = gameplay
        .defeated
        .get(gameplay.current_section)
        .and_then(|section| section.get(index))
        .copied()
        .unwrap_or(false);
    if defeated || dying {
        // `animateEnemyDeath`: the fall interpolates to the corpse frame
        // across its window; past it the body holds that final frame.
        if !dying {
            return ENEMY_CORPSE_POSE_MS;
        }
        let elapsed = ENEMY_DEATH_FALL_MILLIS
            - (gameplay
                .enemies
                .death_ends_at_millis
                .get(index)
                .copied()
                .unwrap_or(0)
                - now);
        return stance_death_pose_time_ms(stance, elapsed);
    }
    let cycle = gameplay.enemies.movement_cycle_millis;
    let elapsed = cycle
        - (gameplay
            .enemies
            .cycle_ends_at_millis
            .get(index)
            .copied()
            .unwrap_or(0)
            - now);
    stance_cycle_pose_time_ms(stance, elapsed, cycle)
}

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
    /// The frozen-while-paused world clock (`simulationTimeMillis`), which is
    /// what recovered world animation advances on.
    pub animation_time_milliseconds: f32,
    pub mode: PlayMode,
    pub paused: bool,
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
                // Spawn-connection gating only: defeated enemies remain as
                // corpses at the recovered death-end frame, as the original
                // keeps them.
                let spawned = gameplay
                    .enemies
                    .visible
                    .get(index)
                    .copied()
                    .unwrap_or(false);
                EnemyFrame {
                    position: gameplay
                        .enemies
                        .current_positions
                        .get(index)
                        .copied()
                        .unwrap_or([0.0; 3]),
                    visible: spawned,
                    pose_time_ms: enemy_pose_time_ms(gameplay, index),
                }
            })
            .collect();
        Some(GameFrame {
            section_index,
            camera: game_camera(gameplay),
            enemies,
            animation_time_milliseconds: gameplay.simulation_time_millis as f32,
            mode: gameplay.mode,
            paused: snapshot.paused,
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
                visible: vec![true, false, true],
                inside_aim: vec![false; 3],
                direction: vec![2; 3],
                cycle_ends_at_millis: vec![0; 3],
                death_ends_at_millis: vec![0; 3],
                yaw_degrees: vec![0.0; 3],
                min_pitch_degrees: vec![0.0; 3],
                max_pitch_degrees: vec![0.0; 3],
                current_positions: vec![[1.0, 0.0, 2.0], [3.0, 0.0, 4.0], [5.0, 0.0, 6.0]],
                motion_start_positions: vec![[0.0; 3]; 3],
                damage_window_active: false,
                movement_cycle_millis: ENEMY_MOVEMENT_CYCLE_MILLIS,
                weapon_types: vec![0; 3],
                variants: vec![0; 3],
            },
            connections: ConnectionState::default(),
            interactives: InteractiveState::default(),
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
            inventory_order: Vec::new(),
            shop: None,
            world_unloaded: false,
            third_person_transition_active: false,
            opening_narrative_pending: false,
        }
    }

    fn slice_snapshot() -> GameSnapshot {
        GameSnapshot {
            content_fingerprint: ContentFingerprint([7; 32]),
            now_milliseconds: 1_250,
            random_state: 1,
            paused: false,
            flags: BTreeSet::new(),
            dialogue_phases: BTreeMap::new(),
            inventory: BTreeMap::new(),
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
        let frame = Presentation::extract_game_frame(&slice_snapshot()).unwrap();
        assert_eq!(frame.section_index, 1);
        assert_eq!(frame.camera.position, [243.0, 1.6, 12.0]);
        assert_eq!(frame.camera.yaw_degrees, -13.0);
        assert_eq!(frame.camera.pitch_degrees, -10.0);
        assert!(!frame.camera.free_flight);
        assert_eq!(frame.animation_time_milliseconds, 1_250.0);
        assert_eq!(frame.mode, PlayMode::Playing);
        // Enemy 0: spawned and alive -> drawn at its live position.
        // Enemy 1: spawn-connection gated -> hidden.
        // Enemy 2: defeated and dying -> drawn falling.
        assert_eq!(
            frame
                .enemies
                .iter()
                .map(|enemy| enemy.visible)
                .collect::<Vec<_>>(),
            [true, false, true]
        );
        assert_eq!(frame.enemies[0].position, [1.0, 0.0, 2.0]);

        // Recovered poses: enemy 0 (stance 2, cycle expiring at t=0 with the
        // clock at 1250 -> past the cycle) idles at its window start; enemy 2
        // is mid-death-fall (stance 2 -> 1700..2000 over 500 ms, elapsed
        // clamps to the full window with the deadline in the past -> 2000).
        assert_eq!(frame.enemies[0].pose_time_ms, 0.0);
        assert_eq!(frame.enemies[2].pose_time_ms, 2_000.0);

        let mut fallen = slice_snapshot();
        fallen.gameplay.as_mut().unwrap().enemies.dying = -1;
        let frame = Presentation::extract_game_frame(&fallen).unwrap();
        assert_eq!(
            frame
                .enemies
                .iter()
                .map(|enemy| enemy.visible)
                .collect::<Vec<_>>(),
            [true, false, true],
            "a defeated enemy past its death window remains as a corpse"
        );
        assert_eq!(
            frame.enemies[2].pose_time_ms, 2_000.0,
            "the corpse holds the recovered death-end frame"
        );

        // Mid-cycle movement poses: a live enemy inside the damage window
        // holds the stance window's end frame; on the approach it
        // interpolates with the original integer arithmetic.
        let mut moving = slice_snapshot();
        {
            let gameplay = moving.gameplay.as_mut().unwrap();
            // stance 3 -> window (1200, 1400); cycle 2000, half 1000.
            gameplay.enemies.direction[0] = 3;
            // elapsed = 2000 - (ends_at - now) = 1000 -> damage window.
            gameplay.enemies.cycle_ends_at_millis[0] = 2_250;
        }
        let frame = Presentation::extract_game_frame(&moving).unwrap();
        assert_eq!(frame.enemies[0].pose_time_ms, 1_400.0);
        {
            let gameplay = moving.gameplay.as_mut().unwrap();
            // elapsed = 125 of the 250 approach span -> halfway through.
            gameplay.enemies.cycle_ends_at_millis[0] = 3_125;
        }
        let frame = Presentation::extract_game_frame(&moving).unwrap();
        assert_eq!(frame.enemies[0].pose_time_ms, 1_300.0);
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
