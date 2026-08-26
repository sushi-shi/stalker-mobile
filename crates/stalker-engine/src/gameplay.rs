//! Faithful N70 gameplay simulation for a loaded level world.
//!
//! Every rule in this module is derived from the reviewed named Java source
//! (`GameState.java`, `World.java`) with the strict transliteration as the
//! executable reference; the differential gameplay oracle in
//! `transliteration/tools/stalker-gameplay-oracle` compares live traces
//! against the transliterated game frame by frame.
//!
//! Scope notes:
//! - Aim-window geometry runs on the recovered sine-table trigonometry
//!   (`crate::trig`): the table quantization decides window membership and
//!   snap angles, so closed-form `acos` is not observationally equivalent.
//!   The campaign oracle proved the classification flips near window edges;
//!   with the table in place, angles as well as discrete state compare
//!   exactly against the transliteration.
//! - Scene-graph side effects are presentation and are not simulated here
//!   (the muzzle-flash sprite, the target marker), and neither is any of the
//!   drawing itself. Two of them are exceptions on purpose: which enemies the
//!   recovered runtime *draws* and which clip frame it poses them at are
//!   history-dependent writes -- the original pushes them at scene nodes that
//!   then hold them, and deliberately stops pushing in places. A renderer
//!   cannot re-derive a held value from the current state, so
//!   `EncounterState` records both where the original writes them.

use crate::enemy_pose::{ENEMY_CORPSE_POSE_MS, ENEMY_DEATH_FALL_MILLIS};
use crate::items::{
    enemy_attack, enemy_weapon_type, first_aid_heal, item_id, item_weight_tenths, magazine_rule,
    money_pickup_value, rifle_magazine, trigger_code, weapon_slot, InventoryItem, InventoryItemId,
    ItemId, MerchantTier, TriggerCode, WeaponSlot,
};
use crate::random::JavaRandom;
use crate::{DialogueContext, GameEvent, HostCommand};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use stalker_scene::{Bounds, LevelMap, LevelMapSection};

const SECRET_TRADER_LOCATION: i32 = 1;
const SECRET_TRADER_SECTION: usize = 0;
/// Accepted gameplay repair: helping Whistler is saved, while the temporary
/// quest keys are intentionally cleared on every location load. The shipped
/// l9 graph nevertheless gates its only route to the Hollow/Flash stash on a
/// key the location cannot award. Let the persistent rescue outcome satisfy
/// that one edge without changing item 127 or any other keyed connection.
pub const WHISTLER_RESCUE_FLAG: &str = "gave-first-aid-to-whistler";
const SUBLEVEL_CAMERA_TURN_MILLIS: i32 = 500;
const WORLD_ANIMATION_PHASE_MASK: i32 = 1000;
const CAMERA_BOB_HALF_CYCLE_MILLIS: i32 = 500;
const CAMERA_BOB_PEAK_DEGREES: f32 = 2.0;
const THIRD_PERSON_FACING_OFFSET_DEGREES: i32 = 180;
const THIRD_PERSON_WALK_POSE_BASE_MILLIS: i32 = 2400;
const THIRD_PERSON_WALK_POSE_RANGE_MILLIS: i32 = 390;
use std::collections::{BTreeMap, BTreeSet};

/// `applyCameraBob()`'s pitch offset. The phase is the recovered bitwise AND,
/// not a modulo.
fn camera_bob_degrees(now_millis: i32) -> f32 {
    let phase = now_millis & WORLD_ANIMATION_PHASE_MASK;
    if phase > WORLD_ANIMATION_PHASE_MASK {
        // Unreachable for this mask; Java reapplies the bare pitch.
        0.0
    } else if phase <= CAMERA_BOB_HALF_CYCLE_MILLIS {
        (CAMERA_BOB_PEAK_DEGREES * phase as f32) / WORLD_ANIMATION_PHASE_MASK as f32
    } else {
        (CAMERA_BOB_PEAK_DEGREES * (WORLD_ANIMATION_PHASE_MASK - phase) as f32)
            / WORLD_ANIMATION_PHASE_MASK as f32
    }
}

/// `World.enemyMovementCycleMillis` outside the ending cutscene.
pub const ENEMY_MOVEMENT_CYCLE_MILLIS: i32 = 2000;
/// The `EnemyStance` every spawn starts in: `initializeEnemyRuntime` writes
/// `enemyMovementDirection[enemyIndex] = 2` for every enemy in the section, and
/// its movement cycle starts a full cycle from `simulationTimeMillis`. An
/// archival exhibit that shows a room without simulating combat is showing
/// exactly this state.
pub const ENEMY_SPAWN_STANCE: i8 = 2;
/// `EnemyStance.NONE`: written when a movement cycle expires, meaning no
/// stance is active. It is not a sixth animation window -- the original stops
/// animating rather than posing anything for it.
pub const ENEMY_STANCE_NONE: i8 = -1;
/// Half the width of the aimed-shot window once recoil is on, in degrees.
///
/// The recovered canvas is 176 pixels across a ~43-degree horizontal field,
/// so a degree is about four pixels and two degrees either side is roughly
/// the reticle sprite itself: what the player sees under the crosshair is
/// what they hit.
const CROSSHAIR_AIM_HALF_WIDTH_DEGREES: f32 = 2.0;

/// How long the recoil takes to reach the top of its ramp. The recovered
/// window is twice this: it spent the second half returning to the aim,
/// which this port replaces with a settle into the aim itself.
const WEAPON_RECOIL_RISE_MILLIS: i32 = 100;

/// `GameState.weaponSwitchDurationMillis` / `weaponReloadDurationMillis`.
pub const WEAPON_TRANSITION_DURATION_MILLIS: i32 = 1000;
/// `setTimedWorldMode(DEATH, 3000)`.
pub const DEATH_MODE_MILLIS: i32 = 3000;
/// `angleBetween2dRays`'s zero-length-ray sentinel.
pub const DEGENERATE_ANGLE: f32 = -500.0;
/// `World.MAX_SECTIONS`: the fixed width of the per-location cleared table.
pub const MAX_SECTIONS: usize = 15;
/// `AudioManager.vibrate(100)` in `GameState.applyDamage(int)`.
///
/// **The only vibration the recovered N70 build ever asks for.** One call
/// site, one duration, gated by `AudioManager.vibrationEnabled` and by
/// `vibrate`'s own refusal of a zero duration. `docs/VARIATION.md` records
/// that eight silent-firing builds double it to 200 ms instead; this tier
/// keeps 100.
///
/// It is emphatically *not* driven by a per-track table.
/// `AudioManager`'s static initialiser allocates `{0, 0, 0, 250, 0}` as a
/// **local**, never stores it in a field, never reads it, and returns --
/// audited as dead in `transliteration/audits/method-audit.toml` under
/// `AudioManager.<clinit>`. It is five elements wide for a six-track set,
/// with its lone non-zero at index 3, `SoundId.WEAPON_SWITCH`. Whatever it
/// was meant to be, nothing indexes it, so porting it would invent a
/// behaviour the game does not have.
pub const DAMAGE_VIBRATION_MILLIS: u32 = 100;

/// `setTimedWorldMode(ENDING, 5000)` after Ghost's final line.
pub const ENDING_MODE_MILLIS: i32 = 5000;

/// The world modes the gameplay world models (`WorldMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayMode {
    /// `LOAD_REQUESTED` (-2): a location load was asked for; the next frame
    /// routes it to `LoadLocation`.
    LoadRequested,
    /// `LOAD_LOCATION` (0): this frame performs the location load.
    LoadLocation,
    Playing,
    SublevelConnection,
    FinalizeSublevelConnection,
    Death,
    /// `WORLD_MAP` (5): the map-travel screen. `updateAndRenderFrame` skips
    /// `World.updateWorld` entirely while it is up, so the simulation clock
    /// freezes; the marker animation runs on the wall clock.
    WorldMap,
    Dialogue,
    /// `ENDING` (11): the timed final screen after Ghost's last line.
    Ending,
    /// `OPENING_NARRATIVE` (14): a true world mode in the bytecode — the
    /// first `LOAD_LOCATION` of a fresh campaign routes here instead of
    /// `PLAYING` while `openingNarrativePending` holds. `updateWorld` does
    /// NOT take the load-mode early return for it, so the simulation clock
    /// runs (the initial weapon-switch midpoint sound is audible under the
    /// narrative); `advanceWorldMode` has no case, gameplay input is locked
    /// to the dismissal, and `drawWorld` skips the 3D render.
    OpeningNarrative,
}

/// Player combat statics from `GameState` that neither the dialogue context
/// nor the ECS owns. Money, experience, player level, flags, and item counts
/// live in the shared campaign context; this struct owns the rest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerCombat {
    pub current_health: i32,
    pub maximum_health: i32,
    pub weapon_ammo_by_slot: [i32; weapon_slot::COUNT],
    pub current_weapon_slot: WeaponSlot,
    pub previous_weapon_slot: WeaponSlot,
    pub weapon_accuracy_percent: i32,
    pub bullet_defense_percent: i32,
    pub anomaly_defense_percent: i32,
    pub radiation_defense_percent: i32,
    pub maximum_carry_weight_tenths: i32,
    pub attribute_upgrade_counts: [i32; 3],
    /// The equipped artifacts' flat accuracy adjustment (Flash −10,
    /// Moonlight +6), tracked apart from the displayed stat so the shipped
    /// balance can re-derive the equipped weapon's effective accuracy. The
    /// recovered path never writes it.
    #[serde(default)]
    pub artifact_accuracy_delta: i32,
    #[serde(
        default = "empty_equipment_instance_slots",
        alias = "equipped_item_ids_by_slot",
        with = "equipment_instance_slots_wire"
    )]
    pub equipped_item_instance_ids_by_slot: [Option<InventoryItemId>; 7],
    pub anti_radiation_active: bool,
    pub anti_radiation_remaining_millis: i32,
    pub switch_animation_active: bool,
    pub switch_started_at_millis: i32,
    pub reload_animation_active: bool,
    pub reload_started_at_millis: i32,
    pub transition_sound_played: bool,
    pub zoom_active: bool,
    /// `damageAppliedForCurrentEnemyAction`.
    pub damage_latch: bool,
    /// `hostileTargetInCrosshair` — refreshed by the update tail, read by the
    /// *next* frame's fire handling, exactly as in the original frame order.
    pub hostile_target_in_crosshair: bool,
}

fn empty_equipment_instance_slots() -> [Option<InventoryItemId>; 7] {
    [None; 7]
}

mod equipment_instance_slots_wire {
    use super::*;

    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Wire {
        Current([Option<InventoryItemId>; 7]),
        Legacy([i16; 7]),
    }

    pub fn serialize<S>(
        slots: &[Option<InventoryItemId>; 7],
        serializer: S,
    ) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        slots.serialize(serializer)
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<[Option<InventoryItemId>; 7], D::Error>
    where
        D: Deserializer<'de>,
    {
        Ok(match Wire::deserialize(deserializer)? {
            Wire::Current(slots) => slots,
            // A legacy positive value is temporarily carried in the ID
            // newtype. Restore detects legacy inventory entries and resolves
            // these item types to their newly allocated occurrence IDs.
            Wire::Legacy(slots) => {
                slots.map(|raw| (raw >= 0).then_some(InventoryItemId(raw as u32)))
            }
        })
    }
}

impl PlayerCombat {
    /// `resetForNewGame()`'s player half.
    fn new_game() -> Self {
        Self {
            current_health: 100,
            maximum_health: 100,
            weapon_ammo_by_slot: [12, 0, 0, 0],
            current_weapon_slot: weapon_slot::PISTOL,
            previous_weapon_slot: weapon_slot::PISTOL,
            weapon_accuracy_percent: 50,
            bullet_defense_percent: 0,
            anomaly_defense_percent: 0,
            radiation_defense_percent: 0,
            maximum_carry_weight_tenths: 350,
            attribute_upgrade_counts: [0; 3],
            artifact_accuracy_delta: 0,
            equipped_item_instance_ids_by_slot: [None; 7],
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
        }
    }
}

/// Free-aim state (`World.aimYawDegrees` and friends).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AimState {
    pub yaw_degrees: f32,
    pub pitch_degrees: f32,
    pub snap_active: bool,
    pub snap_started_at_millis: i32,
    pub snap_start_yaw_degrees: f32,
    pub snap_start_pitch_degrees: f32,
    pub uses_low_target: bool,
}

impl Default for AimState {
    fn default() -> Self {
        Self {
            yaw_degrees: 0.0,
            pitch_degrees: 0.0,
            snap_active: false,
            snap_started_at_millis: -1,
            snap_start_yaw_degrees: 0.0,
            snap_start_pitch_degrees: 0.0,
            uses_low_target: false,
        }
    }
}

/// Per-section enemy runtime (`World`'s enemy statics for the loaded room).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EncounterState {
    pub count: usize,
    pub active: i8,
    pub dying: i8,
    /// `aimedEnemyIndex`, including Java's exact -100 refusal sentinel.
    pub aimed: i8,
    pub defeated_count: i8,
    pub visible_undefeated: i32,
    pub single_remaining: bool,
    pub visible: Vec<bool>,
    pub inside_aim: Vec<bool>,
    pub direction: Vec<i8>,
    pub cycle_ends_at_millis: Vec<i32>,
    pub death_ends_at_millis: Vec<i32>,
    pub yaw_degrees: Vec<f32>,
    pub min_pitch_degrees: Vec<f32>,
    pub max_pitch_degrees: Vec<f32>,
    pub current_positions: Vec<[f32; 3]>,
    pub motion_start_positions: Vec<[f32; 3]>,
    pub damage_window_active: bool,
    pub movement_cycle_millis: i32,
    pub weapon_types: Vec<i8>,
    pub variants: Vec<crate::items::EnemyArchetype>,
    /// Damage each enemy has taken this section, against
    /// [`crate::items::enemy_hit_points`]. The recovered game had no such
    /// state — one successful roll killed anything — so this is part of the
    /// accepted weapon balance and resets with the section.
    #[serde(default)]
    pub damage_taken: Vec<i32>,
    /// Whether the recovered runtime *draws* each enemy's character group.
    ///
    /// This is not [`Self::visible`]. That field is
    /// `enemyVisibleAtCurrentViewpoint`, the spawn-connection gate
    /// `canEnemyAttack` reads. This one is the scene node's rendering flag,
    /// which `updateEnemyVisibility` sets from the connection gate and
    /// `updateEnemyRuntime`'s final loop then *overwrites* with an entirely
    /// different rule: every undefeated enemy that is not the active one is
    /// switched off. The recovered game therefore shows one live enemy at a
    /// time plus every corpse, and a renderer that equates the two fields
    /// draws bystanders the original hides.
    #[serde(default)]
    pub rendering_enabled: Vec<bool>,
    /// The `pers.m3g` clip frame each enemy's character group is posed at.
    ///
    /// The original's `Group.animate(int)` is a *write* that the node then
    /// holds until the next one, and the recovered runtime deliberately stops
    /// writing in places -- a released stance, a finished fall, a frame whose
    /// death branch returns early. Recording the frame where the original
    /// calls `animate` reproduces those holds exactly; deriving it afresh
    /// from the current stance cannot, because a held frame is history.
    #[serde(default)]
    pub pose_time_ms: Vec<i32>,
    /// Where each enemy's character `Group` actually *stands*: the last value
    /// `Group.setTranslation(float, float, float)` wrote at it.
    ///
    /// This is not [`Self::current_positions`], and merging the two is a
    /// defect the port carried until the muzzle flash needed the difference.
    /// `enemyCurrentPositions` is a plain float array that
    /// `setEnemyPosition` fills with the *destination* of the walk a rolled
    /// stance picked; `animateEnemyMovement` reads it once per frame as
    /// `travelled = current - motionStart` and then moves the **node**, never
    /// the array. One array holding both makes `travelled` shrink toward zero
    /// every frame, so the walk collapses into the spawn point instead of
    /// crossing the room.
    #[serde(default)]
    pub node_translations: Vec<[f32; 3]>,
    /// The `Sprite3D` an enemy's shots strobe (`World.muzzleFlashSprite`).
    #[serde(default)]
    pub muzzle_flash: MuzzleFlash,
    /// `World.enemyTargetMarkerSprite`, the blood billboard placed on a hit.
    #[serde(default)]
    pub target_marker: TargetMarker,
}

/// `World.muzzleFlashSprite`'s two recovered writes.
///
/// The sprite is created once by `loadCombatEffectSprites` from
/// `Z1MeshLoader.createSprite(SPRITE_MUZZLE_FLASH)` -- `Hud.muzzleFlashImage`
/// (`/wm.png`) on an `ALPHA_ADD` appearance with a 0.6 alpha threshold -- and
/// parked under `sceneWorld` with rendering disabled. From then on
/// `animateEnemyMovement` is the only thing that turns it on, and three
/// places turn it off.
///
/// Both fields are *held* values, which is why they are recorded rather than
/// re-derived. `updateEnemyRuntime` reaches `animateEnemyMovement` only while
/// `activeEnemyIndex` names an undefeated enemy; on every other frame nothing
/// writes the flag at all and the sprite keeps whatever it last had. A
/// renderer that recomputes the strobe from the current clock would light a
/// flash on frames the original leaves dark.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct MuzzleFlash {
    /// `Sprite3D.setRenderingEnable(boolean)`.
    pub visible: bool,
    /// `Sprite3D.setTranslation(m[3], m[7], m[11])`: the world position of
    /// the firing enemy's `MUZZLE_FLASH_LIGHT` node. Written only on the lit
    /// half of the strobe, so while `visible` is false this is wherever the
    /// last shot was.
    pub position: [f32; 3],
}

/// The held scene state of `World.enemyTargetMarkerSprite`.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct TargetMarker {
    pub visible: bool,
    pub position: [f32; 3],
    /// The recovered recoil camera hides the marker once elapsed is strictly
    /// greater than 200 ms. Kept with the marker so a save cannot split the
    /// visibility clock from the sprite it owns.
    pub hide_after_millis: i32,
}

impl EncounterState {
    /// Sizes the recovered scene-node arrays against the rest of the slot
    /// arrays, for a save written before they existed.
    ///
    /// They are the character models' own state, so a save that predates them
    /// genuinely carries no answer: the honest fill is what
    /// `loadEnemyCharacterModel` leaves behind, nothing drawn and every group
    /// at frame 0, which the first `updateEnemyRuntime` roll then corrects.
    /// A group's translation is the one exception -- an unplaced group sits
    /// at the origin, which is a visible lie -- so it falls back to the
    /// destination the save does carry.
    fn resize_scene_arrays(&mut self) {
        let slots = self.direction.len();
        self.rendering_enabled.resize(slots, false);
        self.pose_time_ms.resize(slots, 0);
        self.damage_taken.resize(slots, 0);
        while self.node_translations.len() < slots {
            let index = self.node_translations.len();
            let fallback = self
                .current_positions
                .get(index)
                .copied()
                .unwrap_or([0.0; 3]);
            self.node_translations.push(fallback);
        }
        self.node_translations.truncate(slots);
    }

    fn empty() -> Self {
        Self {
            count: 0,
            active: -1,
            dying: -1,
            aimed: -100,
            defeated_count: 0,
            visible_undefeated: 0,
            single_remaining: false,
            visible: Vec::new(),
            inside_aim: Vec::new(),
            direction: Vec::new(),
            cycle_ends_at_millis: Vec::new(),
            death_ends_at_millis: Vec::new(),
            yaw_degrees: Vec::new(),
            min_pitch_degrees: Vec::new(),
            max_pitch_degrees: Vec::new(),
            current_positions: Vec::new(),
            motion_start_positions: Vec::new(),
            damage_window_active: false,
            movement_cycle_millis: ENEMY_MOVEMENT_CYCLE_MILLIS,
            weapon_types: Vec::new(),
            variants: Vec::new(),
            damage_taken: Vec::new(),
            rendering_enabled: Vec::new(),
            pose_time_ms: Vec::new(),
            node_translations: Vec::new(),
            muzzle_flash: MuzzleFlash::default(),
            target_marker: TargetMarker::default(),
        }
    }
}

/// Connection (viewpoint) aim windows for the loaded section.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ConnectionState {
    pub yaw_degrees: Vec<f32>,
    pub min_pitch_degrees: Vec<f32>,
    pub max_pitch_degrees: Vec<f32>,
    pub inside_aim: Vec<bool>,
    pub needs_no_item: Vec<bool>,
    pub nearby_connection: i8,
}

/// Interactive-entity aim windows for the loaded section.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct InteractiveState {
    pub yaw_degrees: Vec<f32>,
    /// Half-width of the yaw target. The recovered fallback is five degrees;
    /// model-backed character targets derive this from their posed geometry.
    #[serde(skip)]
    pub yaw_half_width_degrees: Vec<f32>,
    pub min_pitch_degrees: Vec<f32>,
    pub max_pitch_degrees: Vec<f32>,
    pub inside_aim: Vec<bool>,
    pub nearby_trigger: i8,
}

/// An in-flight section transition (`SUBLEVEL_CONNECTION` bookkeeping).
///
/// Beyond the leg durations, this carries everything
/// `animateSublevelConnection` reads to place the walking camera each frame,
/// so [`GameplayState::scene_pose`] can derive the exact recovered path
/// without a second mutable scene owner: the transition-path control point,
/// the derived start/end yaws (`computeTransitionYaw`), the camera snapshot
/// the legs interpolate from, and the walk-target viewpoint position
/// (`viewpointRecords[...][transitionPathEndpointCode - 1]`, resolved at
/// entry because the records cannot change mid-walk).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TransitionState {
    pub next_section: i8,
    pub source_viewpoint: i8,
    pub start_viewpoint: i8,
    pub first_leg_duration_millis: i32,
    pub second_leg_duration_millis: i32,
    pub started_at_millis: i32,
    /// `transitionControlX` / `transitionControlZ`.
    #[serde(default)]
    pub control_point: [f32; 2],
    /// `transitionPathEndpointCode`; Java rewrites it for every scanned
    /// path record, matching or not.
    #[serde(default)]
    pub endpoint_code: i8,
    /// `transitionStartYawDegrees` (the 180-degree result snaps to 0).
    #[serde(default)]
    pub start_yaw_degrees: f32,
    /// `transitionEndYawDegrees`.
    #[serde(default)]
    pub end_yaw_degrees: f32,
    /// `savedCameraPosition` (`snapshotCameraPosition()` at entry).
    #[serde(default)]
    pub saved_camera_position: [f32; 3],
    /// The X/Z of the walk-target viewpoint the second leg lands on.
    #[serde(default)]
    pub walk_target: [f32; 2],
    /// The footstep pulse already sounded, as (second leg, `legMillis / 800`).
    ///
    /// The recovered `legMillis % 800 < 100` window re-fired on every paint
    /// frame it contained — exactly one at the device's ~10 fps cadence. A
    /// modern frame rate puts several frames inside each window, so the
    /// pulse is edge-latched here: one footstep per window, whatever the
    /// frame rate.
    #[serde(default)]
    pub last_footstep_pulse: Option<(bool, i32)>,
}

impl Default for TransitionState {
    fn default() -> Self {
        Self {
            next_section: -1,
            source_viewpoint: -1,
            start_viewpoint: -1,
            first_leg_duration_millis: 0,
            second_leg_duration_millis: 0,
            started_at_millis: 0,
            control_point: [0.0; 2],
            endpoint_code: 0,
            start_yaw_degrees: 0.0,
            end_yaw_degrees: 0.0,
            saved_camera_position: [0.0; 3],
            walk_target: [0.0; 2],
            last_footstep_pulse: None,
        }
    }
}

/// The camera pose produced by the live gameplay state, in the recovered
/// world's coordinate and angle convention (pitch is up-positive).
///
/// This is derived state rather than another scene-graph owner. Keeping the
/// transition interpolation here means every renderer sees the same camera
/// path that gameplay timing selects.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GameplayCameraPose {
    pub position: [f32; 3],
    pub yaw_degrees: f32,
    pub pitch_degrees: f32,
}

/// The detached player model pose during a recovered third-person room walk.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GameplayPlayerPose {
    pub position: [f32; 3],
    pub yaw_degrees: f32,
    pub pose_time_ms: f32,
}

/// All player-owned scene nodes affected by `animateSublevelConnection`.
///
/// The original method always turns the camera during its first 500 ms, then
/// moves either the camera or the detached player model for the two path legs.
/// Exposing the pair together prevents consumers from reimplementing those
/// two phases independently.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GameplayScenePose {
    pub camera: GameplayCameraPose,
    pub player: Option<GameplayPlayerPose>,
}

#[derive(Debug, Clone, Copy)]
struct TransitionWalkPose {
    position_xz: [f32; 2],
    interpolated_yaw_degrees: f32,
    leg_yaw_degrees: f32,
}

/// The map-travel marker animation (`Hud.mapTravel*`). It runs on the host
/// wall clock, exactly as the original's `startMapTravelAnimation` reads
/// `System.currentTimeMillis()` rather than the frozen simulation clock.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct TravelState {
    pub active: bool,
    pub started_at_millis: i64,
    pub start_location: i8,
    /// A route interrupted by an encounter resumes from a point between two
    /// recovered location markers rather than snapping back to the origin.
    #[serde(default)]
    pub start_position: Option<[i32; 2]>,
    /// `Hud.mapTravelCompletePending`: the marker reached the destination on
    /// the previous paint; the next `GameState.update` saves and loads.
    pub complete_pending: bool,
}

/// The location-local state parked while a road ambush borrows the origin's
/// campaign location ID.
///
/// Ordinary location loads intentionally rebuild these tables. An ambush is
/// different: it interrupts a journey rather than completing it, so returning
/// to the origin must resume the room the player left instead of respawning
/// its enemies and rearming its rewards. The snapshot remains save-backed
/// until the post-ambush journey reaches either the origin (where it is
/// restored) or another location (where it is discarded).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncounterOriginState {
    pub location: i32,
    pub section: usize,
    pub connection: i8,
    pub defeated: Vec<Vec<bool>>,
    pub interactive_trigger_codes: Vec<Vec<TriggerCode>>,
    pub clear_reward_items: Vec<Vec<ItemId>>,
    pub loot_body_by_section: Vec<Option<usize>>,
    pub quest_items: Vec<ItemId>,
    pub map_available: bool,
}

/// The ending-cutscene clock state (`World.endingCutscene*`). The camera and
/// player tableau are presentation; the phase boundaries and the Ghost
/// dialogue they open are campaign state.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct EndingState {
    pub cutscene_started_at_millis: i32,
    pub second_phase: bool,
    pub second_phase_started_at_millis: i32,
}

/// The complete faithful gameplay state for one loaded level.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameplayState {
    pub mode: PlayMode,
    pub timed_mode_deadline_millis: i32,
    pub simulation_time_millis: i64,
    /// `World.lastWallClockMillis`: updated only when `updateClocks` runs, so
    /// time skipped by the load modes' early return is recovered (up to the
    /// 250 ms clamp) on the next simulated frame.
    pub last_wall_clock_millis: i64,
    pub frame_delta_millis: i32,
    pub current_section: usize,
    pub current_connection: i8,
    /// Camera position in world coordinates. Zero until the first
    /// `configureCameraAndAimBounds`, exactly as the Java statics start.
    pub camera_position: [f32; 3],
    pub base_camera_yaw_degrees: i32,
    pub player: PlayerCombat,
    pub aim: AimState,
    pub enemies: EncounterState,
    pub connections: ConnectionState,
    pub interactives: InteractiveState,
    /// Posed character bounds supplied by the shared presentation assembly.
    /// Derived content, not campaign state; saves never persist it.
    #[serde(skip)]
    pub interactive_visual_bounds: Vec<Vec<Option<Bounds>>>,
    /// Scene policy supplied by the resident host. Fire still activates a
    /// nearby connection or interactive, but cannot reach `fireWeapon`.
    /// Derived presentation/runtime state; saves never persist it.
    #[serde(skip)]
    pub player_weapon_disabled: bool,
    /// Scene policy supplied by the resident host. The right-soft-key map
    /// arm (and its weapon-toggle fallback) does nothing in a terminal scene.
    /// Derived runtime state; saves never persist it.
    #[serde(skip)]
    pub map_disabled: bool,
    pub transition: TransitionState,
    /// Mutable dialogue-trigger codes per section; consumed codes become 0,
    /// exactly as `setDialogueTriggerCode` writes into the level table.
    pub interactive_trigger_codes: Vec<Vec<TriggerCode>>,
    /// Section-clear reward items per section; awarded rewards become 0.
    pub clear_reward_items: Vec<Vec<ItemId>>,
    /// `World.sublevelClearedByLocation[17][15]`: cleared flags persist per
    /// location across travel even though `enemyDefeatedBySublevel` resets
    /// on every location load — the preserved respawn quirk.
    pub cleared_by_location: Vec<Vec<bool>>,
    /// **Accepted port addition.** Rooms the player has seen a door to, per
    /// location, in the same fixed shape as the cleared table.
    ///
    /// Standing in a room sees every door it has, so the rooms those doors
    /// lead to are *sensed*: the PDA map draws them as a glow with no detail,
    /// which is what the player knows — something is through there, but not
    /// what. A room can be both sensed and visited; the map prefers visited.
    #[serde(default)]
    pub sensed_by_location: Vec<Vec<bool>>,
    /// **Accepted port addition.** Which rooms the player has actually stood
    /// in, per location, in the same fixed shape as the cleared table.
    ///
    /// The recovered game records nothing of the kind: it never had a map of
    /// a location, so it never needed to know where you had been. The PDA map
    /// draws only these rooms, which is the whole point of carrying it.
    /// Cleared is not a substitute — a room can be walked through without a
    /// fight, and one can be cleared from its doorway.
    #[serde(default)]
    pub visited_by_location: Vec<Vec<bool>>,
    pub defeated: Vec<Vec<bool>>,
    pub last_radiation_tick_millis: i32,
    pub radiation_damage_active: bool,
    /// `World.currentLocationId`, moved at travel-confirm time — before the
    /// destination level is loaded, exactly as `handleMapTravelInput` does.
    pub current_location: i32,
    /// `World.selectedMapLocationId`.
    pub selected_location: i32,
    /// The mode the map screen returns to when confirming on the location
    /// the player is standing on (`World.previousWorldMode`).
    pub map_return_mode: PlayMode,
    /// `World.mapTravelOriginSublevelId`.
    pub map_travel_origin_section: i8,
    /// The location the campaign stood at before the current one, or -1.
    /// Memory for the ambush draw's back-to-back exclusion. It rides the
    /// save wire: keeping it session-only meant a save at the camp and a
    /// reload forgot the level just departed, and the very next journey
    /// could deal that level's ambush room — the one-camp-hop déjà vu the
    /// draw promises to exclude. Saves that predate the field restore as
    /// -1 and filter by origin alone, exactly the old behavior.
    #[serde(default = "previous_location_default")]
    pub previous_location: i32,
    /// Accepted encounter addition: while standing between locations, this
    /// is the exact recovered-map pixel where the ambush interrupted travel.
    #[serde(default)]
    pub map_position_override: Option<[i32; 2]>,
    /// The destination selected before the interruption. Opening the map
    /// after combat points back to it, but still waits for player confirmation.
    #[serde(default)]
    pub map_continuation_destination: Option<i32>,
    /// **Accepted port addition.** The one rolled ambush of the confirmed
    /// journey, whole: room, roster, reward, route point, and whether the
    /// player is actually standing in it yet. Rolled at the map-confirm
    /// button, resident once its room loads, gone when that room is cleared.
    /// It rides the save wire with the rest of the campaign state; there is
    /// no session-side half to fall out of step with.
    #[serde(default)]
    pub ambush: Option<crate::encounter::PlannedAmbush>,
    /// The departed location parked for a possible retreat after the ambush.
    /// This is separate from [`Self::ambush`] because clearing the standalone
    /// room spends the ambush plan before the player chooses which direction
    /// to travel from the interrupted route point.
    #[serde(default)]
    pub encounter_origin: Option<EncounterOriginState>,
    /// Whether ambush tables may roll at all (`GameConfig::random_encounters`).
    /// Session policy, installed with the other policy switches; the save
    /// value is overwritten on restore before any frame runs.
    #[serde(default)]
    pub random_encounters: bool,
    /// Per-section enemy slot whose rendered corpse opens that section's
    /// still-unclaimed [`Self::clear_reward_items`] entries. The table stays
    /// the one owner of unclaimed loot; this only remembers which body the
    /// player must search to reach it.
    #[serde(default)]
    pub loot_body_by_section: Vec<Option<usize>>,
    pub travel: TravelState,
    pub ending: EndingState,
    /// The interactive index that opened the live conversation
    /// (`GameState.dialogueEntityIndex`), for `clearDialogueEntityTrigger`.
    pub active_dialogue_interactive: Option<i8>,
    /// **Deliberate divergence, on by default.** A use or a sale takes the
    /// slot the player is pointing at.
    ///
    /// The recovered `removeInventoryItem(short)` takes an item *ID*, not a
    /// slot, and compacts the first match at or after slot 1; the equipment
    /// and trade screens read `inventoryItemIds[playerSelectedIndex]` and
    /// hand that ID over. So with two copies of one item in slots 1 and 3,
    /// using or selling the copy under the cursor deletes the copy in slot 1
    /// and the survivor slides left — the thing the player was looking at
    /// appears to move. That is faithful, and it is a device-era shortcut
    /// (one `short` is cheaper to pass than a slot plus a bounds check)
    /// rather than a design.
    ///
    /// With this set, the two screens name the slot they have selected and
    /// the removal takes exactly it. Only the screens change: a dialogue
    /// `take_item`, a reload consuming a magazine, and a quest removal all
    /// still name an ID and still get the recovered first-match scan,
    /// because that is all their callers know. Clear this to restore the
    /// recovered behavior exactly; the gameplay oracle drives it cleared so
    /// the compared slot sequence stays the reference's, and
    /// `the_recovered_removal_takes_the_first_match_not_the_selected_slot`
    /// pins it.
    ///
    /// Policy, not campaign state: the session installs it from
    /// [`crate::GameConfig`] on every construction and restore, exactly as
    /// it does the character rig, so no save can carry a rule.
    #[serde(skip, default = "slot_accurate_item_selection_default")]
    pub slot_accurate_item_selection: bool,
    /// **Deliberate divergence, on by default.** Exchange-screen cursors stay
    /// on their selected items after a transaction.
    ///
    /// The recovered screens reactivate both `ItemCarousel`s after every
    /// buy, sale, take, or give. Reactivation refreshes the item counts but
    /// also resets both selections to zero, making repeated purchases from
    /// anywhere but the first stock slot needlessly laborious. With this set,
    /// relatching refreshes the counts while preserving each valid selection;
    /// a selection is clamped only when removing an item made it fall past
    /// the end of a shrinking list. Clear it to restore the recovered reset.
    ///
    /// Policy, not campaign state: [`crate::GameConfig`] installs it on every
    /// construction and restore, so no save can carry a rule.
    #[serde(skip, default = "preserve_shop_selection_default")]
    pub preserve_shop_selection: bool,
    /// **Deliberate divergence, on by default.** Exchange screens initially
    /// focus counterparty stock so modern browsing follows the visible
    /// top-to-bottom order. The strict oracle restores player-first focus.
    #[serde(skip, default = "counterparty_first_shop_default")]
    pub counterparty_first_shop: bool,
    /// **Deliberate divergence, on by default.** A corpse or stash remains a
    /// real container: a pickup refused by the carry-weight gate stays in its
    /// loot list, and an item given from the player panel moves into that
    /// list instead of being destroyed.
    ///
    /// The recovered transfer screen removes either side's selected entry
    /// unconditionally. Clear this for the retail behavior; the gameplay
    /// oracle does so explicitly.
    #[serde(skip, default = "safe_transfer_pickups_default")]
    pub safe_transfer_pickups: bool,
    /// **Deliberate divergence, on by default.** Winning a room grants
    /// nothing by itself: the section's clear rewards stay in their table and
    /// the enemy killed last becomes the searchable body that opens them,
    /// exactly as an ambush corpse does — whatever the player's carry weight.
    /// Clear this to restore the recovered `awardLevelCompletionItems`
    /// automatic grant; the gameplay oracle drives it cleared. A standalone
    /// ambush stages its spoils on the corpse in either case, because the
    /// encounter is itself an addition with no recovered award to return to.
    ///
    /// Policy, not campaign state: [`crate::GameConfig`] installs it on every
    /// construction and restore, so no save can carry a rule.
    #[serde(skip, default = "corpse_clear_rewards_default")]
    pub corpse_clear_rewards: bool,
    /// **Deliberate divergence, on by default.** An emptied pistol clip must
    /// be reloaded before the pistol fires again.
    ///
    /// The recovered `fireWeapon` refilled the pistol to twelve in the same
    /// frame it reached zero, so the pistol never reloaded and its recovered
    /// reload animation was unreachable. Pistol ammunition remains infinite,
    /// so that reload needs no magazine item and always succeeds. Clear it to
    /// restore the recovered same-frame refill; the gameplay oracle drives it
    /// cleared.
    /// `weaponRecoilActive` / `weaponRecoilStartedAtMillis`: the window
    /// `fireWeapon` arms and the recoil settles.
    pub weapon_recoil_active: bool,
    pub weapon_recoil_started_at_millis: i32,
    /// Which step of the weapon's recoil pattern this shot is: the burst
    /// index, reset once the trigger has been off long enough
    /// (`RECOIL_PATTERN_RESET_MILLIS`) that the next shot starts a new burst.
    #[serde(default)]
    pub weapon_recoil_shot: u32,
    #[serde(skip, default = "modern_reload_flow_default")]
    pub modern_reload_flow: bool,
    /// **User setting, off by default.** Pulling the trigger on an empty
    /// magazine works the action instead of doing nothing.
    ///
    /// Policy, not campaign state, and the player owns it: the settings
    /// screen toggles it and the host persists it beside sound, vibration
    /// and aim assist. A rifle still needs a spare magazine, so an empty
    /// trigger pull stays inert exactly when a reload would be.
    #[serde(skip)]
    pub auto_reload: bool,
    /// **User setting, off by default.** A cleared room's remaining ordinary
    /// items enter the inventory at the kill — each announced by its item
    /// notification — instead of waiting on the searchable body. Off, the
    /// body search is the game's behaviour; the player who prefers the
    /// convenience opts in.
    ///
    /// Policy, not campaign state: the settings screen toggles it and the
    /// host persists it beside sound, vibration and aim assist.
    #[serde(skip)]
    pub auto_pickup: bool,
    /// **Deliberate divergence, on by default.** The accuracy-stat
    /// lifecycle: the effective accuracy derives from the equipped weapon's
    /// data-table base through purchased upgrades and artifact deltas, so
    /// levelling accuracy is real. The recovered `fireWeapon` overwrote the
    /// stat with the weapon's constant on every shot, making the panel's
    /// upgrades display-only; clearing this restores that lifecycle — the
    /// gameplay oracle drives it cleared. The tables themselves are the
    /// content's definitions, never selected by this flag.
    #[serde(skip, default = "derived_accuracy_stats_default")]
    pub derived_accuracy_stats: bool,
    /// **Deliberate divergence, on by default.** Swapping armor replaces its
    /// protection: activating one armor over another removes the replaced
    /// suit's stats before the new suit's apply.
    ///
    /// The recovered activation only adds — `assignEquippedItemSlot`
    /// overwrites the armor slot and `applyItemStatEffects(+1)` runs with no
    /// removal — so a swap stacked both suits' defense permanently. Clear
    /// this to restore that stacking; the gameplay oracle drives it cleared.
    #[serde(skip, default = "modern_armor_stats_default")]
    pub modern_armor_stats: bool,
    /// **Accepted port addition.** Pay each location's mission reward once
    /// per campaign, recorded under [`mission_reward_paid_flag`]. The
    /// recovered `commitMapTravelSelection` pays on every map open while
    /// the map is available — a farmable quirk the strict oracle keeps by
    /// clearing this.
    #[serde(skip, default = "single_mission_rewards_default")]
    pub single_mission_rewards: bool,
    /// **Deliberate divergence, on by default.** Every pickup announces
    /// itself on the HUD, not only money, and arriving somewhere names the
    /// place. The recovered game announces money alone.
    #[serde(skip, default = "item_notifications_default")]
    pub item_notifications: bool,
    /// Whether the recovered 300 ms enemy snap may steer free aim. This is
    /// host-configured policy rather than campaign state, so saves never
    /// carry it.
    ///
    /// It is also the one owner of the recoil switch. Recoil — the camera
    /// kick after a shot — has no setting of its own: it is on by default
    /// and turned off by aim assist, because the two are the same choice
    /// (a player who wants the game to help them aim does not want the shot
    /// fighting back). See [`Self::recoil_active`].
    #[serde(skip, default = "aim_assist_default")]
    pub aim_assist: bool,
    /// The live merchant or item-transfer screen, when one is up. While a
    /// screen is open the gameplay canvas is not painted at all, so the whole
    /// per-frame update — input, clocks, world — is skipped, exactly as the
    /// original's screen switch stops `updateAndRenderFrame`.
    #[serde(default)]
    pub shop: Option<ShopState>,
    /// `World.worldUnloaded`: true from boot until the first
    /// `loadSublevelRuntime`, and again after `unloadWorld`. The retail
    /// continue route opens the world map over an unloaded world, where the
    /// confirm-on-current-location arm falls through to a zero-length journey
    /// that reloads the whole location instead of returning to play.
    #[serde(default)]
    pub world_unloaded: bool,
    /// `World.thirdPersonTransitionActive`: latched by the transition-path
    /// bookkeeping (`computeTransitionYaw`'s `useDestination` argument, fed
    /// from `thirdPersonTransitionByLocation[currentLocationId]`), cleared by
    /// `finishSublevelConnection`. While it holds, the recovered Hud hides
    /// the weapon/reticle layer and `AudioManager.play` ducks the footstep.
    #[serde(default)]
    pub third_person_transition_active: bool,
    /// `World.openingNarrativePending`: set only by `resetForNewGame`, so the
    /// first location load of a fresh campaign enters `OPENING_NARRATIVE`;
    /// cleared by either recovered dismissal (the right soft key, or the
    /// scroll running out on the paint side).
    #[serde(default)]
    pub opening_narrative_pending: bool,
    /// The shared character rig's muzzle-flash locator, read once from
    /// `pers.m3g`.
    ///
    /// Content rather than campaign state, so it is deliberately **not** in
    /// the save record: `GameSession` re-reads it from the archive it is
    /// actually playing and installs it on every construction and restore. A
    /// record cannot therefore carry an offset that disagrees with its
    /// content. It lives on the state rather than on a signature because
    /// `animateEnemyMovement` needs it, and threading one content-derived
    /// constant through every frame entry point would put it on a dozen
    /// signatures.
    #[serde(skip)]
    pub rig: crate::CharacterRig,
    /// The authored data set this state runs on, installed by the session
    /// at every construction and restore exactly like the rig. Directly
    /// constructed states carry the shipped set, matching the policy-flag
    /// defaults.
    #[serde(skip, default = "crate::data::GameData::shipped")]
    pub data: std::sync::Arc<crate::data::GameData>,
}

/// Which of the two exchange screens is up (`InventoryContext.TRADE` /
/// `ITEM_TRANSFER`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShopScreen {
    /// `TradeScreen`: buy from the merchant list, sell from the inventory.
    Trade,
    /// `ItemTransferScreen`: take from the pickup list, give from the
    /// inventory.
    Transfer,
}

/// The engine-side state machine of the merchant and transfer screens: the
/// counterparty list (`GameState.merchantItemIds` / `pickupItemIds`), the
/// active panel, and the two carousel selections (`ItemCarousel` statics).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShopState {
    pub screen: ShopScreen,
    /// The merchant stock or pickup list. Merchant stock never shrinks; the
    /// pickup list loses each taken item.
    pub counterparty_items: Vec<ItemId>,
    /// Concrete carried occurrences offered by the player-side carousel.
    /// This list is initialized when the screen opens, purchases append to
    /// its end, and completed sales/gifts remove from it.
    #[serde(default)]
    pub player_item_ids: Vec<crate::items::InventoryItemId>,
    /// True while the player carousel is active. Shipped play opens on the
    /// counterparty; strict recovered policy opens on the player.
    pub player_panel_active: bool,
    /// `ItemCarousel.playerSelectedIndex`.
    pub player_selected: i32,
    /// `ItemCarousel.counterpartySelectedIndex`.
    pub counterparty_selected: i32,
    /// `ItemCarousel.playerItemCount`, latched at the last carousel activate.
    pub player_count: i32,
    /// `ItemCarousel.counterpartyItemCount`, latched at the last activate.
    pub counterparty_count: i32,
    /// Hidden `autumn_camp` policy: counterparty purchases skip the recovered
    /// debit and the player sale panel is unavailable. This prevents turning
    /// unlimited free stock into an unlimited money loop.
    #[serde(default)]
    pub counterparty_items_free: bool,
    /// `GameState.interactionWorldEntityIndex`: the interactive that opened
    /// the screen, for the transfer screen's trigger clear on the way out.
    pub entity_index: i8,
}

/// Commands the faithful input stage consumes in one frame.
#[derive(Debug, Clone, Default)]
pub struct FrameInput {
    pub fire: bool,
    pub aim_yaw_delta: f32,
    pub aim_pitch_delta: f32,
    pub reload: bool,
    pub use_first_aid: bool,
    pub dialogue_choice: Option<usize>,
    /// The right soft key's map arm (`EnterMapTravelScreen`); on the map
    /// screen the same key confirms.
    pub open_map: bool,
    /// Left/up on the map screen: the next available location.
    pub map_next: bool,
    /// Right/down on the map screen: the previous available location.
    pub map_previous: bool,
    /// LEFT on an exchange screen: the previous item of the active carousel.
    pub shop_previous: bool,
    /// RIGHT on an exchange screen: the next item of the active carousel.
    pub shop_next: bool,
    /// Recovered UP/DOWN behavior: switch the active panel directly.
    pub shop_switch_panel: bool,
    /// Modern combined-list step: counterparty inventory, then player.
    pub shop_browse_next: bool,
    /// Reverse of [`Self::shop_browse_next`].
    pub shop_browse_previous: bool,
    /// FIRE / left soft on an exchange screen: buy, sell, take, or give.
    pub shop_confirm: bool,
    /// Right soft on an exchange screen: leave it.
    pub shop_close: bool,
    /// The opening narrative's dismissal: the recovered right-soft skip, or
    /// the paint side reporting the scroll ran out
    /// (`Hud.openingNarrativeFinished`).
    pub dismiss_narrative: bool,
    /// The recovered digit-0 arm: enter the connection the player stands on.
    pub enter_current_connection: bool,
    /// The recovered pound-key arm: toggle the Enfield's telescopic sight.
    pub toggle_zoom: bool,
}

/// Host-visible effects the frame pushed.
#[derive(Debug, Default)]
pub struct FrameEffects {
    pub game: Vec<GameEvent>,
    pub host: Vec<HostCommand>,
    /// A speaker-range dialogue trigger fired; the session must start the
    /// bound conversation and enter `Dialogue` mode.
    pub begin_dialogue_speaker: Option<i16>,
    /// `advanceWorldMode`'s `LOAD_LOCATION` arm asked for this location's
    /// level; the session performs the shared `LevelWorld::build` and calls
    /// [`GameplayState::relocate`] in the same frame.
    pub load_location: Option<i32>,
    /// Leaving the map screen onto the world clears `simulationPaused`.
    pub unpause: bool,
}

/// `AudioManager.play`'s two MMAPI volume levels, normalized: 80 -> 0.8 for
/// the ordinary case, 50 -> 0.5 when the play is ducked.
pub const SOUND_VOLUME_NORMAL: f32 = 0.8;
pub const SOUND_VOLUME_DUCKED: f32 = 0.5;

/// The recovered quest tail's length (`questItemIds` is five slots wide).
pub const QUEST_ITEM_SLOTS: usize = 5;

/// The shipped value of [`GameplayState::slot_accurate_item_selection`].
fn slot_accurate_item_selection_default() -> bool {
    true
}

/// The shipped value of [`GameplayState::preserve_shop_selection`].
fn preserve_shop_selection_default() -> bool {
    true
}

/// The shipped value of [`GameplayState::derived_accuracy_stats`].
fn derived_accuracy_stats_default() -> bool {
    true
}

/// Boot value of [`GameplayState::previous_location`]: nowhere yet.
fn previous_location_default() -> i32 {
    -1
}

/// The shipped value of [`GameplayState::single_mission_rewards`].
fn single_mission_rewards_default() -> bool {
    true
}

/// The campaign flag one location's mission reward is recorded under once
/// the shipped once-per-quest policy pays it.
fn mission_reward_paid_flag(location: i32) -> String {
    format!(
        "{MISSION_REWARD_PAID_PREFIX}{}",
        crate::locations::location_name(location)
    )
}

/// Prefix of the per-location paid-mission-reward flags; a fresh campaign
/// starts with none paid.
const MISSION_REWARD_PAID_PREFIX: &str = "mission-reward-paid-";

/// The shipped value of [`GameplayState::modern_armor_stats`].
fn modern_armor_stats_default() -> bool {
    true
}

/// The shipped value of [`GameplayState::item_notifications`].
fn item_notifications_default() -> bool {
    true
}

/// The shipped value of [`GameplayState::modern_reload_flow`].
fn modern_reload_flow_default() -> bool {
    true
}

/// The shipped value of [`GameplayState::counterparty_first_shop`].
fn counterparty_first_shop_default() -> bool {
    true
}

/// The shipped value of [`GameplayState::safe_transfer_pickups`].
fn safe_transfer_pickups_default() -> bool {
    true
}

/// The shipped value of [`GameplayState::corpse_clear_rewards`].
fn corpse_clear_rewards_default() -> bool {
    true
}

/// Whether a clear reward is a record rather than a thing: quest keys, money
/// denominations, the map unlock, and the radio flag are granted at the
/// clear instead of waiting on the spoils body. Artifacts up to 130 and the
/// 131 quest device remain real searchable items.
fn direct_grant_reward(item: ItemId) -> bool {
    (item_id::QUEST_ITEM_127..=item_id::QUEST_ITEM_129).contains(&item)
        || (item_id::MONEY_100..=item_id::MONEY_75).contains(&item)
        || item == item_id::MAP_UNLOCK
        || item == item_id::RADIO
}

/// The recovered game always enables its 300 ms target snap. Modern hosts
/// seed the user-facing setting off, while strict construction keeps the
/// recovered policy unless it explicitly opts out.
fn aim_assist_default() -> bool {
    false
}

/// Java `(short)` narrowing retained for maximum health and carry capacity.
/// The modern campaign money owner is deliberately `i32`; the strict
/// transliteration preserves retail `moneyBalance` separately.
fn wrap_short(value: i32) -> i32 {
    value as i16 as i32
}

/// Java `(byte)` narrowing: the defense percentages and
/// `weaponAccuracyPercent` are bytes, so every write wraps at 8 bits.
fn wrap_byte(value: i32) -> i32 {
    value as i8 as i32
}

/// `hasInventoryItem(short)`: a scan of the carried slots. The quest tail is
/// invisible to it, exactly as it is to the original's loop over
/// `inventoryItemIds[0..inventoryItemCount]`.
fn has_item(context: &DialogueContext, raw: ItemId) -> bool {
    context.inventory.iter().any(|item| item.item_type == raw)
}

/// The recovered quest-key predicate plus the one reviewed campaign repair.
///
/// Whistler's flag is intentionally an alternate requirement rather than an
/// inserted quest item: quest items are location-local runtime state, whereas
/// the rescue outcome is already part of the retail save record.
fn connection_requirement_satisfied(
    data: &crate::data::GameData,
    current_location: i32,
    current_section: usize,
    needs_no_item: bool,
    viewpoint: &stalker_scene::LevelViewpoint,
    quest_items: &[ItemId],
    flags: &BTreeSet<String>,
) -> bool {
    needs_no_item
        || viewpoint
            .transition_index
            .is_some_and(|required| quest_items.contains(&ItemId(i16::from(required))))
        || data
            .connection_unlock_flag(
                current_location,
                current_section,
                viewpoint.destination_section_index,
                viewpoint.transition_index,
            )
            .is_some_and(|flag| flags.contains(flag))
}

/// `World.findNearbyUsableSublevelConnection()`, with the reviewed Whistler
/// repair included in the same engine-owned predicate used by gameplay input.
/// Presentation calls this query too, so an enterable door and its reticle can
/// never disagree about whether the recovered requirement is satisfied.
pub fn nearby_usable_connection_index(
    gameplay: &GameplayState,
    map: &LevelMap,
    quest_items: &[ItemId],
    flags: &BTreeSet<String>,
) -> Option<usize> {
    let section = map
        .sections
        .iter()
        .find(|section| section.index == gameplay.current_section)?;
    section
        .viewpoints
        .iter()
        .enumerate()
        .find_map(|(index, viewpoint)| {
            (index as i8 != gameplay.current_connection
                && gameplay.connections.inside_aim.get(index).copied() == Some(true)
                && connection_requirement_satisfied(
                    &gameplay.data,
                    gameplay.current_location,
                    gameplay.current_section,
                    gameplay
                        .connections
                        .needs_no_item
                        .get(index)
                        .copied()
                        .unwrap_or(false),
                    viewpoint,
                    quest_items,
                    flags,
                ))
            .then_some(index)
        })
}

/// The carry weight summed from the one inventory owner. Quest items are not
/// in the carried list at all and money never stays, so the sum matches the
/// original's incrementally-maintained `currentCarryWeightTenths`.
pub fn carried_weight_tenths(context: &DialogueContext) -> i32 {
    context
        .inventory
        .iter()
        .map(|item| item_weight_tenths(item.item_type))
        .sum()
}

fn attribute(context: &DialogueContext, key: &str) -> i32 {
    context.attributes.get(key).copied().unwrap_or(0)
}

fn set_attribute(context: &mut DialogueContext, key: &str, value: i32) {
    context.attributes.insert(key.to_owned(), value);
}

/// `isMapLocationAvailable(int)` over the campaign-owned location tables.
///
/// The current location is always available, whatever the three tables say:
/// the trailing `|| currentLocationId == locationId` overrides a closed
/// entry. **Except mid-encounter**: the campaign then only *borrows* the
/// origin's location id while the player stands on the road, and the
/// courtesy would offer a journey back into a spent one-time map whose
/// state a reload resets. With the override off, a one-time origin simply
/// disappears from the encounter map — no table lists it — while a camp
/// origin stays reachable through its repeatable entry.
pub fn is_map_location_available(
    context: &DialogueContext,
    current_location: i32,
    location: i32,
    in_encounter: bool,
) -> bool {
    let name = crate::locations::location_name(location);
    (!context.closed_locations.contains(&name)
        && (context.repeatable_locations.contains(&name)
            || context.unlocked_locations.contains(&name)))
        || (!in_encounter && current_location == location)
}

/// `hasAlternativeMapLocation()` — is there anywhere else to go? Starts at 1,
/// so being at location 0 with nothing unlocked answers no and the selection
/// keys do nothing at all.
pub fn has_alternative_map_location(
    context: &DialogueContext,
    current_location: i32,
    in_encounter: bool,
) -> bool {
    (1..crate::locations::LOCATION_COUNT as i32).any(|location| {
        location != current_location
            && is_map_location_available(context, current_location, location, in_encounter)
    })
}

/// `rebuildAvailableMapLocations()` as a derived query: the journal rows of
/// `(mission text ID, location)` pairs, in scan order. Starts at location 1,
/// so the crash site never appears, and a location absent from the mission
/// order is skipped because its text index is -1.
pub fn available_map_journal(
    context: &DialogueContext,
    current_location: i32,
    in_encounter: bool,
) -> Vec<(i32, i8)> {
    let mut rows = Vec::new();
    for location in 1..crate::locations::LOCATION_COUNT as i32 {
        if is_map_location_available(context, current_location, location, in_encounter) {
            let order_index = crate::locations::map_location_text_index(location);
            if order_index != -1 {
                rows.push((
                    order_index + crate::locations::MISSION_TEXT_BASE,
                    location as i8,
                ));
            }
        }
    }
    rows
}

impl GameplayState {
    /// Derives the one authoritative camera/player pose for the current
    /// gameplay frame.
    ///
    /// `animateSublevelConnection` has an easily missed split owner: its
    /// 500-ms prefix writes `activeCamera` even when the later walk is passed
    /// `thirdPersonPlayerGroup`. After the prefix, first-person locations move
    /// the camera and third-person locations leave that camera at the path's
    /// start yaw while moving the player group. The complete split lives here
    /// so presentation code only converts coordinate conventions.
    pub fn scene_pose(&self) -> GameplayScenePose {
        let base_yaw = self.base_camera_yaw_degrees as f32;
        // `updateWeaponRecoilCamera`: 6 degrees ramped up over the first
        // 100 ms and back down over the next, added to the pitch and taken
        // off the yaw. The recovered recoil rebuilds the camera as
        // `preRotate(pitch, X)` then `preRotate(yaw, Y)`, which composes to
        // the same `Ryaw * Rpitch` the ordinary `setOrientation` +
        // `postRotate` path builds, so the kick is exactly these two angles.
        let (recoil_pitch, recoil_yaw) = self.weapon_recoil_offset();
        let held_camera = GameplayCameraPose {
            position: self.camera_position,
            yaw_degrees: base_yaw + self.aim.yaw_degrees + recoil_yaw,
            pitch_degrees: self.aim.pitch_degrees + recoil_pitch,
        };
        let transition = &self.transition;
        if self.mode != PlayMode::SublevelConnection
            || transition.source_viewpoint == transition.start_viewpoint
        {
            return GameplayScenePose {
                camera: held_camera,
                player: None,
            };
        }

        let now_millis = self.simulation_time_millis as i32;
        let elapsed_millis = now_millis - transition.started_at_millis;
        if elapsed_millis <= SUBLEVEL_CAMERA_TURN_MILLIS {
            // The original stores the aim-relative blend before adding the
            // integer base yaw. Keep that grouping, and model bare
            // `setOrientation` dropping the old camera pitch.
            let blended_aim_yaw = self.aim.yaw_degrees
                + ((transition.start_yaw_degrees - self.aim.yaw_degrees) * elapsed_millis as f32)
                    / SUBLEVEL_CAMERA_TURN_MILLIS as f32;
            return GameplayScenePose {
                camera: GameplayCameraPose {
                    position: self.camera_position,
                    yaw_degrees: base_yaw + blended_aim_yaw,
                    pitch_degrees: 0.0,
                },
                player: None,
            };
        }

        let leg_elapsed_millis = elapsed_millis - SUBLEVEL_CAMERA_TURN_MILLIS;
        let walk = self.transition_walk_pose(leg_elapsed_millis);
        if self.third_person_transition_active {
            let player = (leg_elapsed_millis
                < transition.first_leg_duration_millis + transition.second_leg_duration_millis)
                .then(|| GameplayPlayerPose {
                    position: [walk.position_xz[0], 0.0, walk.position_xz[1]],
                    yaw_degrees: (self.base_camera_yaw_degrees + THIRD_PERSON_FACING_OFFSET_DEGREES)
                        as f32
                        + walk.leg_yaw_degrees,
                    pose_time_ms: (THIRD_PERSON_WALK_POSE_BASE_MILLIS
                        + (THIRD_PERSON_WALK_POSE_RANGE_MILLIS
                            * (now_millis & WORLD_ANIMATION_PHASE_MASK))
                            / WORLD_ANIMATION_PHASE_MASK) as f32,
                });
            GameplayScenePose {
                // The 500-ms prefix ends at this exact pose. Later calls move
                // only `thirdPersonPlayerGroup`, so the camera holds it.
                camera: GameplayCameraPose {
                    position: self.camera_position,
                    yaw_degrees: base_yaw + transition.start_yaw_degrees,
                    pitch_degrees: 0.0,
                },
                player,
            }
        } else {
            GameplayScenePose {
                camera: GameplayCameraPose {
                    position: [
                        walk.position_xz[0],
                        self.camera_position[1],
                        walk.position_xz[1],
                    ],
                    yaw_degrees: base_yaw + walk.interpolated_yaw_degrees,
                    pitch_degrees: self.aim.pitch_degrees + camera_bob_degrees(now_millis),
                },
                player: None,
            }
        }
    }

    /// The shared two-leg path calculation. The caller decides which scene
    /// node receives the result, exactly like `animateSublevelConnection`.
    fn transition_walk_pose(&self, leg_elapsed_millis: i32) -> TransitionWalkPose {
        let transition = &self.transition;
        if leg_elapsed_millis <= transition.first_leg_duration_millis {
            let elapsed = leg_elapsed_millis as f32;
            let duration = transition.first_leg_duration_millis as f32;
            TransitionWalkPose {
                position_xz: [
                    transition.saved_camera_position[0]
                        + ((transition.control_point[0] - transition.saved_camera_position[0])
                            * elapsed)
                            / duration,
                    transition.saved_camera_position[2]
                        + ((transition.control_point[1] - transition.saved_camera_position[2])
                            * elapsed)
                            / duration,
                ],
                interpolated_yaw_degrees: transition.start_yaw_degrees
                    + ((transition.end_yaw_degrees - transition.start_yaw_degrees) * elapsed)
                        / duration,
                leg_yaw_degrees: transition.start_yaw_degrees,
            }
        } else {
            let elapsed = (leg_elapsed_millis - transition.first_leg_duration_millis) as f32;
            let duration = transition.second_leg_duration_millis as f32;
            TransitionWalkPose {
                position_xz: [
                    transition.control_point[0]
                        + ((transition.walk_target[0] - transition.control_point[0]) * elapsed)
                            / duration,
                    transition.control_point[1]
                        + ((transition.walk_target[1] - transition.control_point[1]) * elapsed)
                            / duration,
                ],
                interpolated_yaw_degrees: transition.end_yaw_degrees,
                leg_yaw_degrees: transition.end_yaw_degrees,
            }
        }
    }

    /// Brings a restored save up to the current shape of the recovered state.
    ///
    /// `restore` installs a saved `GameplayState` verbatim rather than
    /// replaying a section load, so a save written before
    /// [`EncounterState::rendering_enabled`] and
    /// [`EncounterState::pose_time_ms`] existed would arrive with them empty
    /// and index out of bounds on the next frame.
    pub fn migrate_restored(&mut self) {
        self.enemies.resize_scene_arrays();
        // A save written before the PDA map existed carries no visited table.
        // An empty one is honest — that player's rooms were never recorded —
        // and it has to be the recovered shape before anything indexes it.
        if self.visited_by_location.len() != crate::locations::LOCATION_COUNT {
            self.visited_by_location =
                vec![vec![false; MAX_SECTIONS]; crate::locations::LOCATION_COUNT];
        }
        if self.sensed_by_location.len() != crate::locations::LOCATION_COUNT {
            self.sensed_by_location =
                vec![vec![false; MAX_SECTIONS]; crate::locations::LOCATION_COUNT];
        }
        let count = self
            .interactive_trigger_codes
            .get(self.current_section)
            .map_or(0, Vec::len)
            .max(10);
        self.interactives.yaw_half_width_degrees = vec![5.0; count];
        self.interactive_visual_bounds.clear();
    }

    /// Joins a restored trigger table with the staged map: a save written
    /// before a campaign-staged interactive existed carries the shorter
    /// recovered list, so the staged tail arrives with its map trigger code.
    /// Recovered indices never move — staging only ever appends — so a
    /// restored table is only ever extended, never reordered.
    pub(crate) fn reconcile_interactive_codes(&mut self, map: &LevelMap) {
        for (section_index, section) in map.sections.iter().enumerate() {
            let codes: Vec<TriggerCode> = section
                .instances
                .iter()
                .filter(|instance| instance.kind == stalker_scene::LevelInstanceKind::Interactive)
                .map(|instance| TriggerCode(i16::from(instance.state.unwrap_or(0))))
                .collect();
            match self.interactive_trigger_codes.get_mut(section_index) {
                Some(existing) if existing.len() < codes.len() => {
                    existing.extend_from_slice(&codes[existing.len()..]);
                }
                _ => {}
            }
        }
    }

    /// Resolves legacy type-based equipment slots and validates current
    /// instance references against the canonical inventory. One item type can
    /// appear in the loadout only once; duplicate artifacts carried by old
    /// saves remain carried but only the first stays equipped.
    pub(crate) fn migrate_inventory_references(
        &mut self,
        inventory: &mut Vec<InventoryItem>,
        legacy_type_references: bool,
    ) {
        let mut used_ids = Vec::new();
        let mut used_types = Vec::new();
        for reference in &mut self.player.equipped_item_instance_ids_by_slot {
            let Some(saved) = *reference else {
                continue;
            };
            let candidate = if legacy_type_references {
                let item_type = ItemId(saved.0 as i16);
                inventory
                    .iter()
                    .find(|item| item.item_type == item_type && !used_ids.contains(&item.id))
            } else {
                inventory.iter().find(|item| item.id == saved)
            };
            let Some(candidate) = candidate else {
                *reference = None;
                continue;
            };
            if used_ids.contains(&candidate.id) || used_types.contains(&candidate.item_type) {
                *reference = None;
                continue;
            }
            *reference = Some(candidate.id);
            used_ids.push(candidate.id);
            used_types.push(candidate.item_type);
        }
        self.keep_equipped_items_first(inventory);
    }

    /// `resetForNewGame` + `loadLocation`'s level-scoped state, then the
    /// first `loadSublevelRuntime` for the initial section and viewpoint.
    pub fn new_game(
        map: &LevelMap,
        rig: crate::CharacterRig,
        location: i32,
        context: &mut DialogueContext,
        random: &mut JavaRandom,
        initial_phases: &BTreeMap<String, i32>,
        effects: &mut FrameEffects,
    ) -> Self {
        // resetForNewGame: clear the campaign-owned player values.
        context.inventory.clear();
        context.next_inventory_item_id = 1;
        context.quest_items.clear();
        context.money = 0;
        set_attribute(context, "experience", 0);
        set_attribute(context, "player-level", 1);
        context.flags.remove("radio-available");
        context.flags.remove("map-available");
        context.flags.remove("ending-cutscene-active");
        context.flags.remove("gave-first-aid-to-whistler");
        context.flags.remove(CHOSE_TO_KILL_MANIKOVSKIY_FLAG);
        context
            .flags
            .retain(|flag| !flag.starts_with(MISSION_REWARD_PAID_PREFIX));
        context.ending_triggered = false;
        context.pending_travel_location = None;
        // World.resetForNewGame's three location tables: everything locked
        // and open, with the first camp (`locationRepeatable[1] = true`) the
        // one place a fresh game can already travel back to.
        context.unlocked_locations.clear();
        context.closed_locations.clear();
        context.repeatable_locations.clear();
        context
            .repeatable_locations
            .insert(crate::locations::location_name(1));
        context.dialogue_phases.clear();
        for (dialogue, phase) in initial_phases {
            if *phase != 0 {
                context.dialogue_phases.insert(
                    stalker_content::DialogueId::new(dialogue.clone())
                        .expect("ledger dialogue IDs are stable"),
                    *phase,
                );
            }
        }

        let mut state = Self {
            // The fresh campaign's first load routes to OPENING_NARRATIVE:
            // `resetForNewGame` raises `openingNarrativePending` and the
            // LOAD_LOCATION tail honors it.
            mode: PlayMode::OpeningNarrative,
            data: crate::data::GameData::shipped(),
            timed_mode_deadline_millis: 0,
            simulation_time_millis: 0,
            last_wall_clock_millis: 0,
            frame_delta_millis: 0,
            current_section: map.initial_section_index.unwrap_or(0),
            current_connection: map.initial_viewpoint_index.unwrap_or(0) as i8,
            camera_position: [0.0; 3],
            base_camera_yaw_degrees: 0,
            player: PlayerCombat::new_game(),
            aim: AimState::default(),
            enemies: EncounterState::empty(),
            connections: ConnectionState::default(),
            interactives: InteractiveState::default(),
            interactive_visual_bounds: Vec::new(),
            player_weapon_disabled: false,
            map_disabled: false,
            transition: TransitionState::default(),
            interactive_trigger_codes: map
                .sections
                .iter()
                .map(|section| {
                    section
                        .instances
                        .iter()
                        .filter(|instance| {
                            instance.kind == stalker_scene::LevelInstanceKind::Interactive
                        })
                        .map(|instance| TriggerCode(i16::from(instance.state.unwrap_or(0))))
                        .collect()
                })
                .collect(),
            clear_reward_items: map
                .sections
                .iter()
                .map(|section| {
                    section
                        .indices
                        .iter()
                        .map(|reward| ItemId(i16::from(*reward)))
                        .collect()
                })
                .collect(),
            cleared_by_location: vec![vec![false; MAX_SECTIONS]; crate::locations::LOCATION_COUNT],
            visited_by_location: vec![vec![false; MAX_SECTIONS]; crate::locations::LOCATION_COUNT],
            sensed_by_location: vec![vec![false; MAX_SECTIONS]; crate::locations::LOCATION_COUNT],
            defeated: map
                .sections
                .iter()
                .map(|section| vec![false; section.enemies.len()])
                .collect(),
            last_radiation_tick_millis: 0,
            radiation_damage_active: false,
            current_location: location,
            selected_location: location,
            map_return_mode: PlayMode::Playing,
            map_travel_origin_section: 0,
            previous_location: previous_location_default(),
            map_position_override: None,
            map_continuation_destination: None,
            ambush: None,
            encounter_origin: None,
            random_encounters: false,
            loot_body_by_section: vec![None; map.sections.len()],
            travel: TravelState::default(),
            ending: EndingState::default(),
            active_dialogue_interactive: None,
            slot_accurate_item_selection: slot_accurate_item_selection_default(),
            weapon_recoil_active: false,
            weapon_recoil_started_at_millis: 0,
            weapon_recoil_shot: 0,
            modern_reload_flow: modern_reload_flow_default(),
            auto_reload: false,
            auto_pickup: false,
            derived_accuracy_stats: derived_accuracy_stats_default(),
            modern_armor_stats: modern_armor_stats_default(),
            single_mission_rewards: single_mission_rewards_default(),
            item_notifications: item_notifications_default(),
            preserve_shop_selection: preserve_shop_selection_default(),
            counterparty_first_shop: counterparty_first_shop_default(),
            safe_transfer_pickups: safe_transfer_pickups_default(),
            corpse_clear_rewards: corpse_clear_rewards_default(),
            aim_assist: aim_assist_default(),
            shop: None,
            world_unloaded: true,
            third_person_transition_active: false,
            opening_narrative_pending: true,
            rig,
        };

        // resetForNewGame's tail: the pistol lands in slot 0 and is activated,
        // so a fresh game starts with a weapon switch in flight.
        state.add_inventory_item(context, item_id::FORT_12_PISTOL, effects);
        state.activate_inventory_item(context, item_id::FORT_12_PISTOL, effects);

        state.load_sublevel_runtime(map, context, random, effects);
        state
    }

    fn section<'map>(&self, map: &'map LevelMap) -> &'map LevelMapSection {
        &map.sections[self.current_section]
    }

    /// The dual-use link byte: -1 when absent, the raw stored byte otherwise
    /// (`sectionLinkTargetOrRadiationClass`).
    pub(crate) fn radiation_class(&self, map: &LevelMap) -> i32 {
        match &self.section(map).link {
            None => -1,
            Some(link) => link
                .section_index
                .map(|index| index as i32 + 1)
                .unwrap_or(0),
        }
    }

    // ------------------------------------------------------------------
    // Inventory (GameState.addInventoryItem / activateInventoryItem /
    // removeInventoryItem), on the campaign context's one ordered owner.
    // ------------------------------------------------------------------

    /// `addInventoryItem(short)`.
    pub fn add_inventory_item(
        &mut self,
        context: &mut DialogueContext,
        raw: ItemId,
        effects: &mut FrameEffects,
    ) -> bool {
        self.add_inventory_item_reserving(context, raw, 0, effects)
    }

    /// `addInventoryItem(short)` with the caller's already-committed weight.
    ///
    /// Java commits a rifle's weight (`tryApplyItemWeightDelta`) *before* the
    /// implicit magazine chain runs, so the magazine's own weight check sees
    /// the rifle already carried even though the rifle only lands in the
    /// inventory afterwards. The derived-weight model reproduces that exact
    /// order by threading the committed-but-not-yet-inserted weight through
    /// the recursion.
    fn add_inventory_item_reserving(
        &mut self,
        context: &mut DialogueContext,
        raw: ItemId,
        reserved_weight_tenths: i32,
        effects: &mut FrameEffects,
    ) -> bool {
        // Admission is data: the recovered set refuses item 106 outright.
        if raw == ItemId(0) || !self.data.carryable(raw) {
            return false;
        }
        if raw == item_id::RADIO {
            context.flags.insert("radio-available".to_owned());
            return true;
        }
        if (item_id::QUEST_ITEM_127..=item_id::QUEST_ITEM_129).contains(&raw) {
            // Quest items fill the five-slot tail and are silently dropped
            // when it is full. They never enter the carried slot order.
            if context.quest_items.len() < QUEST_ITEM_SLOTS {
                context.quest_items.push(raw);
                return true;
            }
            return false;
        }
        if carried_weight_tenths(context) + reserved_weight_tenths + item_weight_tenths(raw)
            > self.player.maximum_carry_weight_tenths
        {
            return false;
        }
        if let Some(magazine) = rifle_magazine(raw) {
            // The implicit magazine activates *before* the rifle lands in
            // the inventory, so on a first rifle it cannot load and the
            // magazine item stays held. Preserved quirk.
            self.add_inventory_item_reserving(
                context,
                magazine,
                reserved_weight_tenths + item_weight_tenths(raw),
                effects,
            );
            self.activate_inventory_item(context, magazine, effects);
        }
        context.push_inventory_item(raw);
        let is_money = (item_id::MONEY_100..=item_id::MONEY_75).contains(&raw);
        if is_money || raw == item_id::MAP_UNLOCK {
            self.activate_inventory_item(context, raw, effects);
        }
        // Money announces itself through the recovered notification; every
        // other pickup announces itself here, which is the same event told
        // the same way — except across a counter. An exchange screen is
        // already showing the player what they are taking, item by item, so
        // announcing it over the top says nothing they cannot see. What the
        // notification is *for* is the pickup nothing draws: loot that lands
        // in a pocket while the player is fighting.
        if !is_money && self.item_notifications && self.shop.is_none() {
            effects.game.push(GameEvent::ItemNotification { item: raw });
        }
        true
    }

    /// `removeInventoryItem(short)`: the pistol is refused outright, and the
    /// compaction scan starts at slot 1, so slot 0 — always the pistol in
    /// real play — is unremovable.
    ///
    /// The scan takes the **first** match, whatever slot the player is
    /// looking at. Callers that only hold an item ID — a dialogue
    /// `take_item`, a reload consuming a magazine, a quest removal — have
    /// nothing better to offer and keep this exact behavior. Callers that
    /// know the slot go through [`Self::remove_inventory_slot`].
    pub fn remove_inventory_item(&mut self, context: &mut DialogueContext, raw: ItemId) {
        // The pistol refusal is recovered. The first-acquired PDA is shipped
        // permanent kit: the recovered first-match scan simply passes over
        // that one occurrence, so a spare PDA remains removable.
        if raw == item_id::FORT_12_PISTOL {
            return;
        }
        let protected = crate::items::protected_pda(&context.inventory);
        let Some(position) = context
            .inventory
            .iter()
            .enumerate()
            .skip(1)
            .find(|(_, candidate)| candidate.item_type == raw && Some(candidate.id) != protected)
            .map(|(slot, _)| slot)
        else {
            return;
        };
        context.inventory.remove(position);
    }

    /// Removes exactly one named carried slot, keeping the recovered guards:
    /// the pistol is refused, and slot 0 is untouchable.
    ///
    /// See [`Self::slot_accurate_item_selection`] — this is the divergent
    /// half, reached only from the two screens that have a cursor.
    pub fn remove_inventory_slot(&mut self, context: &mut DialogueContext, slot: usize) {
        if slot == 0 || slot >= context.inventory.len() {
            return;
        }
        if crate::items::permanent_kit_occurrence(&context.inventory, slot) {
            return;
        }
        context.inventory.remove(slot);
    }

    /// One removal on behalf of a screen that has a cursor: the named slot
    /// when the modernization is on, the recovered first-match scan when it
    /// is off. `slot` must already hold `raw`.
    fn remove_selected_item(&mut self, context: &mut DialogueContext, raw: ItemId, slot: usize) {
        if self.slot_accurate_item_selection {
            self.remove_inventory_slot(context, slot);
        } else {
            self.remove_inventory_item(context, raw);
        }
    }

    /// The consumable removal inside `activateInventoryItem`, which knows a
    /// slot only when a carousel screen named one.
    fn remove_activated_item(
        &mut self,
        context: &mut DialogueContext,
        raw: ItemId,
        selected: Option<usize>,
    ) {
        match selected {
            Some(slot) => self.remove_selected_item(context, raw, slot),
            None => self.remove_inventory_item(context, raw),
        }
    }

    /// Replays one dialogue `give_item` through the faithful
    /// `addInventoryItem` path, so an over-limit grant is lost exactly as the
    /// original loses it.
    pub(crate) fn apply_dialogue_item_grant(
        &mut self,
        context: &mut DialogueContext,
        raw: ItemId,
        effects: &mut FrameEffects,
    ) {
        self.add_inventory_item(context, raw, effects);
    }

    /// Replays one dialogue `take_item` through the recovered
    /// deactivate-if-equipped removal — the Battery handover strips the
    /// equipped artifact's stats before the item leaves.
    pub(crate) fn apply_dialogue_item_take(
        &mut self,
        context: &mut DialogueContext,
        raw: ItemId,
        effects: &mut FrameEffects,
    ) {
        self.take_item_for_dialogue(context, raw, effects);
    }

    /// A dialogue's item removal (`advanceDialogue`'s take arms): the
    /// original deactivates an equipped item first — the Battery handover —
    /// then removes it through the ordinary path.
    fn take_item_for_dialogue(
        &mut self,
        context: &mut DialogueContext,
        raw: ItemId,
        effects: &mut FrameEffects,
    ) {
        if (item_id::QUEST_ITEM_127..=item_id::QUEST_ITEM_129).contains(&raw) {
            // Quest items leave through their own tail, never the carried
            // slot order.
            if let Some(slot) = context.quest_items.iter().position(|held| *held == raw) {
                context.quest_items.remove(slot);
            }
            return;
        }
        if self.is_item_type_equipped(&context.inventory, raw) {
            self.deactivate_inventory_item(context, raw, effects);
        }
        self.remove_inventory_item(context, raw);
    }

    /// ID-only recovered predicate, now resolved through occurrence identity.
    pub fn is_item_type_equipped(&self, inventory: &[InventoryItem], raw: ItemId) -> bool {
        self.player
            .equipped_item_instance_ids_by_slot
            .iter()
            .flatten()
            .any(|id| {
                inventory
                    .iter()
                    .find(|item| item.id == *id)
                    .is_some_and(|item| item.item_type == raw)
            })
    }

    /// Derives the carried occurrences represented by the recovered
    /// ID-based equipment slots. Each equipped slot consumes at most one
    /// matching inventory occurrence, in carried order, so duplicate items
    /// remain independently selectable without adding a second inventory
    /// owner to saves or runtime state.
    pub fn equipped_inventory_slots(&self, inventory: &[InventoryItem]) -> Vec<usize> {
        crate::items::EquipmentInventoryView::new(
            inventory,
            &self.player.equipped_item_instance_ids_by_slot,
        )
        .inventory_slots()
        .collect()
    }

    /// Whether one concrete carried occurrence is represented by an
    /// equipment slot.
    pub fn is_inventory_slot_equipped(&self, inventory: &[InventoryItem], slot: usize) -> bool {
        crate::items::EquipmentInventoryView::new(
            inventory,
            &self.player.equipped_item_instance_ids_by_slot,
        )
        .is_equipped(slot)
    }

    /// The one authoritative equipment-carousel action for this occurrence.
    pub fn inventory_slot_action(
        &self,
        inventory: &[InventoryItem],
        slot: usize,
    ) -> crate::items::InventorySlotAction {
        crate::items::inventory_slot_action(
            &self.player.equipped_item_instance_ids_by_slot,
            inventory,
            slot,
        )
    }

    /// Keeps the concrete occurrences represented by the equipment slots at
    /// the front of the one canonical carried list, in loadout order: rifle,
    /// pistol, armor, then artifacts. Unequipped occurrences retain their
    /// relative order.
    fn keep_equipped_items_first(&self, inventory: &mut Vec<InventoryItem>) {
        if !self.slot_accurate_item_selection {
            return;
        }
        let equipped_ids: Vec<_> = self
            .player
            .equipped_item_instance_ids_by_slot
            .iter()
            .flatten()
            .copied()
            .collect();
        let mut reordered = Vec::with_capacity(inventory.len());
        reordered.extend(equipped_ids.iter().filter_map(|equipped_id| {
            inventory
                .iter()
                .find(|item| item.id == *equipped_id)
                .copied()
        }));
        reordered.extend(
            inventory
                .iter()
                .filter(|item| !equipped_ids.contains(&item.id))
                .copied(),
        );
        *inventory = reordered;
    }

    /// Modern equipment-screen sort: equipped occurrences first, followed
    /// by weapons, armor, artifacts, first aid, anti-radiation medicine, and
    /// ammunition. Every category then uses raw item-type order; the shared
    /// item key carries the one requested quality exception for military
    /// first aid. Unknown and quest-like carried rows remain at the end.
    pub fn sort_inventory(&self, inventory: &mut Vec<InventoryItem>) {
        self.keep_equipped_items_first(inventory);
        let equipped_count = self.equipped_inventory_slots(inventory).len();
        inventory[equipped_count..]
            .sort_by_key(|item| crate::items::inventory_type_sort_key(item.item_type));
    }

    /// `activateInventoryItem(short)` for a caller that holds only an item
    /// ID: the implicit magazine chain, a pickup that self-activates, the
    /// numeric first-aid key. Every consumable it spends leaves through the
    /// recovered first-match scan.
    pub fn activate_inventory_item(
        &mut self,
        context: &mut DialogueContext,
        raw: ItemId,
        effects: &mut FrameEffects,
    ) {
        self.activate_item(context, raw, None, effects);
        self.keep_equipped_items_first(&mut context.inventory);
    }

    /// `activateInventoryItem(inventoryItemIds[playerSelectedIndex])` for a
    /// screen that has a cursor. See
    /// [`Self::slot_accurate_item_selection`]: this is the entry point that
    /// can spend the slot the player is pointing at rather than the first
    /// copy in the strip.
    pub fn activate_inventory_slot(
        &mut self,
        context: &mut DialogueContext,
        slot: usize,
        effects: &mut FrameEffects,
    ) {
        let Some(raw) = context.inventory.get(slot).map(|item| item.item_type) else {
            return;
        };
        if self.inventory_slot_action(&context.inventory, slot)
            == crate::items::InventorySlotAction::Disabled
        {
            return;
        }
        self.activate_item(context, raw, Some(slot), effects);
        self.keep_equipped_items_first(&mut context.inventory);
    }

    // The RADIO arm keeps the original's nested availability check rather
    // than a match guard, mirroring the bytecode's structure.
    #[allow(clippy::collapsible_match)]
    fn activate_item(
        &mut self,
        context: &mut DialogueContext,
        raw: ItemId,
        selected: Option<usize>,
        effects: &mut FrameEffects,
    ) {
        let selected_slot = selected.or_else(|| {
            context
                .inventory
                .iter()
                .position(|item| item.item_type == raw)
        });
        let equip_result =
            selected_slot.map_or(crate::items::EquipItemResult::NotEquipment, |slot| {
                crate::items::equip_item(
                    &mut self.player.equipped_item_instance_ids_by_slot,
                    &context.inventory,
                    slot,
                )
            });
        if equip_result == crate::items::EquipItemResult::AlreadyEquipped
            && crate::items::item_class(raw) == crate::items::ItemClass::Artifact
        {
            return;
        }
        // Shipped rule: a swap takes the replaced suit's protection off
        // first. The recovered activation never does — see the armor arm.
        if self.modern_armor_stats {
            if let crate::items::EquipItemResult::Equipped {
                replaced: Some(replaced),
            } = equip_result
            {
                if let Some(replaced) = context.inventory.iter().find(|item| item.id == replaced) {
                    if crate::items::item_class(replaced.item_type)
                        == crate::items::ItemClass::Armor
                    {
                        self.apply_item_stat_effects(replaced.item_type, -1);
                    }
                }
            }
        }
        match raw {
            item_id::MAP_UNLOCK => {
                // In location 10 the map unlock grants the radio instead.
                if self.current_location != 10 {
                    context.flags.insert("map-available".to_owned());
                } else {
                    context.flags.insert("radio-available".to_owned());
                }
                self.remove_activated_item(context, raw, selected);
            }
            item_id::FIELD_FIRST_AID_KIT | item_id::MILITARY_FIRST_AID_KIT => {
                let heal = first_aid_heal(raw).expect("both kits heal");
                self.player.current_health =
                    (self.player.current_health + heal).min(self.player.maximum_health);
                self.remove_activated_item(context, raw, selected);
            }
            item_id::ANTI_RADIATION_COMPLEX => {
                self.player.anti_radiation_active = true;
                self.remove_activated_item(context, raw, selected);
            }
            raw if crate::items::item_class(raw) == crate::items::ItemClass::Magazine => {
                let (slot, rifle, rounds) = magazine_rule(raw).expect("magazine range");
                if has_item(context, rifle) {
                    self.player.weapon_ammo_by_slot[slot] = rounds;
                    self.remove_activated_item(context, raw, selected);
                }
            }
            raw if crate::items::item_class(raw) == crate::items::ItemClass::Armor => {
                // The recovered arm applies the new suit's stats
                // unconditionally on top of whatever was already worn; the
                // shipped rule applies them only when the slot assignment
                // actually happened.
                if !self.modern_armor_stats
                    || matches!(equip_result, crate::items::EquipItemResult::Equipped { .. })
                {
                    self.apply_item_stat_effects(raw, 1)
                }
            }
            item_id::FORT_12_PISTOL => self.select_weapon_slot(weapon_slot::PISTOL),
            raw if crate::items::item_class(raw) == crate::items::ItemClass::Rifle => {
                self.select_weapon_slot(
                    WeaponSlot::from_raw((raw.0 - 116) as i8).expect("rifle range"),
                );
                let magazine = rifle_magazine(raw).expect("rifle range");
                if has_item(context, magazine) {
                    self.activate_inventory_item(context, magazine, effects);
                }
            }
            // All four recovered artifact slots are occupied: activation is
            // a no-op. Previously the missing assignment still applied the
            // fifth artifact's stats, leaving an invisible equipped effect.
            raw if crate::items::item_class(raw) == crate::items::ItemClass::Artifact
                && matches!(equip_result, crate::items::EquipItemResult::Equipped { .. }) =>
            {
                self.apply_item_stat_effects(raw, 1)
            }
            raw if crate::items::item_class(raw) == crate::items::ItemClass::Money => {
                let value = money_pickup_value(raw).expect("money range");
                context.money = context.money.wrapping_add(value);
                // `moneyNotificationAmount = value; Hud.startMoneyNotification()`.
                effects
                    .game
                    .push(GameEvent::MoneyNotification { amount: value });
                self.remove_activated_item(context, raw, selected);
            }
            item_id::RADIO => {
                // The right soft key's radio arm: the broadcast opens the
                // radio conversation synchronously, exactly as
                // `beginDialogue(21, 0)` does — entity index 0 is recorded
                // even though no interactive opened it.
                if context.flags.contains("radio-available") {
                    self.mode = PlayMode::Dialogue;
                    self.active_dialogue_interactive = Some(0);
                    effects.begin_dialogue_speaker = Some(21);
                }
            }
            _ => {}
        }
        self.clamp_player_stats();
    }

    /// `deactivateInventoryItem(short)`.
    ///
    /// The pistol returns immediately — before even clearing its slot — so
    /// it can never be taken off. Unequipping a rifle re-equips the pistol
    /// rather than leaving the player unarmed.
    pub fn deactivate_inventory_item(
        &mut self,
        context: &mut DialogueContext,
        raw: ItemId,
        effects: &mut FrameEffects,
    ) {
        if raw == item_id::FORT_12_PISTOL {
            return;
        }
        let Some(equipment_slot) = self
            .player
            .equipped_item_instance_ids_by_slot
            .iter()
            .position(|equipped| {
                equipped.is_some_and(|id| {
                    context
                        .inventory
                        .iter()
                        .find(|item| item.id == id)
                        .is_some_and(|item| item.item_type == raw)
                })
            })
        else {
            return;
        };
        self.player.equipped_item_instance_ids_by_slot[equipment_slot] = None;
        match raw {
            item_id::ANTI_RADIATION_COMPLEX => {
                self.player.anti_radiation_active = false;
            }
            raw if crate::items::item_class(raw) == crate::items::ItemClass::Armor => {
                self.apply_item_stat_effects(raw, -1)
            }
            raw if crate::items::item_class(raw) == crate::items::ItemClass::Rifle => {
                self.activate_inventory_item(context, item_id::FORT_12_PISTOL, effects);
            }
            raw if crate::items::item_class(raw) == crate::items::ItemClass::Artifact => {
                self.apply_item_stat_effects(raw, -1)
            }
            _ => {}
        }
        self.clamp_player_stats();
        self.keep_equipped_items_first(&mut context.inventory);
    }

    /// Unequips the concrete occurrence selected by the equipment carousel.
    /// Duplicate raw IDs no longer make an unequipped copy take off a
    /// different copy, and duplicate artifacts clear only one occupied slot.
    pub fn deactivate_inventory_slot(
        &mut self,
        context: &mut DialogueContext,
        inventory_slot: usize,
        effects: &mut FrameEffects,
    ) {
        let equipment = crate::items::EquipmentInventoryView::new(
            &context.inventory,
            &self.player.equipped_item_instance_ids_by_slot,
        );
        let Some(equipment_slot) = equipment.equipment_slot(inventory_slot) else {
            return;
        };
        let Some(raw) = context
            .inventory
            .get(inventory_slot)
            .map(|item| item.item_type)
        else {
            return;
        };
        if raw == item_id::FORT_12_PISTOL {
            return;
        }
        self.player.equipped_item_instance_ids_by_slot[equipment_slot] = None;
        match crate::items::item_class(raw) {
            crate::items::ItemClass::Armor => self.apply_item_stat_effects(raw, -1),
            crate::items::ItemClass::Rifle => {
                self.activate_inventory_item(context, item_id::FORT_12_PISTOL, effects)
            }
            crate::items::ItemClass::Artifact => self.apply_item_stat_effects(raw, -1),
            _ => {}
        }
        self.clamp_player_stats();
        self.keep_equipped_items_first(&mut context.inventory);
    }

    /// `adjustArmorProtectionStats(short, short, short, int)`: each stat
    /// clamps at zero on the way down, then narrows through the original's
    /// byte cast — a stack pushed past 127 wraps negative and the clamp on
    /// the *next* adjustment floors it, exactly as the bytecode does.
    fn adjust_armor_protection_stats(
        &mut self,
        bullet_delta: i32,
        radiation_delta: i32,
        anomaly_delta: i32,
        direction: i32,
    ) {
        self.player.bullet_defense_percent =
            wrap_byte((self.player.bullet_defense_percent + bullet_delta * direction).max(0));
        self.player.radiation_defense_percent =
            wrap_byte((self.player.radiation_defense_percent + radiation_delta * direction).max(0));
        self.player.anomaly_defense_percent =
            wrap_byte((self.player.anomaly_defense_percent + anomaly_delta * direction).max(0));
    }

    /// `applyItemStatEffects(short, int)`: the six recovered `ArmorStats`
    /// rows and the seven artifact effects. `direction` is +1 on equip and
    /// -1 on removal, so every effect is its own inverse; the carry-weight
    /// deltas are written as `n * direction * 10` — whole kilograms.
    fn apply_item_stat_effects(&mut self, raw: ItemId, direction: i32) {
        match raw {
            ItemId(110) => self.adjust_armor_protection_stats(10, 0, 10, direction),
            ItemId(111) => self.adjust_armor_protection_stats(15, 0, 0, direction),
            ItemId(112) => self.adjust_armor_protection_stats(25, 5, 5, direction),
            ItemId(113) => self.adjust_armor_protection_stats(45, 20, 30, direction),
            ItemId(114) => self.adjust_armor_protection_stats(30, 15, 20, direction),
            ItemId(115) => self.adjust_armor_protection_stats(20, 80, 90, direction),
            item_id::JELLYFISH => self.adjust_armor_protection_stats(5, -10, 0, direction),
            item_id::FIREBALL => {
                self.adjust_armor_protection_stats(10, 0, 0, direction);
                self.player.maximum_carry_weight_tenths =
                    wrap_short(self.player.maximum_carry_weight_tenths - 10 * direction * 10);
            }
            item_id::CRYSTAL => {
                self.adjust_armor_protection_stats(-5, 0, 0, direction);
                self.player.maximum_carry_weight_tenths =
                    wrap_short(self.player.maximum_carry_weight_tenths + 15 * direction * 10);
            }
            item_id::FLASH => {
                self.player.maximum_health =
                    wrap_short(self.player.maximum_health + 50 * direction);
                if self.derived_accuracy_stats {
                    self.player.artifact_accuracy_delta -= 10 * direction;
                } else {
                    self.player.weapon_accuracy_percent =
                        wrap_byte(self.player.weapon_accuracy_percent - 10 * direction);
                }
            }
            item_id::MOONLIGHT => {
                if self.derived_accuracy_stats {
                    self.player.artifact_accuracy_delta += 6 * direction;
                } else {
                    self.player.weapon_accuracy_percent =
                        wrap_byte(self.player.weapon_accuracy_percent + 6 * direction);
                }
                self.player.maximum_carry_weight_tenths =
                    wrap_short(self.player.maximum_carry_weight_tenths - 15 * direction * 10);
                self.adjust_armor_protection_stats(0, -5, 0, direction);
            }
            item_id::BATTERY => {
                self.adjust_armor_protection_stats(0, 10, -60, direction);
                self.player.maximum_carry_weight_tenths =
                    wrap_short(self.player.maximum_carry_weight_tenths + 10 * direction * 10);
                self.player.maximum_health =
                    wrap_short(self.player.maximum_health + 20 * direction);
            }
            item_id::HOLLOW => self.adjust_armor_protection_stats(0, 0, 15, direction),
            _ => {}
        }
    }

    /// `upgradeAttribute(byte)`: refused once the three counts have consumed
    /// the player level. Accuracy grows by a tenth of itself (compounding);
    /// health and carry weight grow by flat steps. Indices outside 0..=2 are
    /// unreachable from the character panel and are refused here.
    ///
    /// Under the shipped balance the accuracy arm writes nothing directly:
    /// the upgrade count is the owner, and the displayed stat re-derives
    /// from the equipped weapon so the point bought is real rather than a
    /// number the next shot overwrites (the recovered defect).
    pub fn upgrade_attribute(&mut self, context: &DialogueContext, attribute_index: usize) {
        if attribute_index >= self.player.attribute_upgrade_counts.len() {
            return;
        }
        let spent: i32 = self.player.attribute_upgrade_counts.iter().sum();
        if spent >= attribute(context, "player-level") {
            return;
        }
        match attribute_index {
            0 if !self.derived_accuracy_stats => {
                self.player.weapon_accuracy_percent = wrap_byte(
                    self.player.weapon_accuracy_percent
                        + self.player.weapon_accuracy_percent * 10 / 100,
                );
            }
            1 => {
                self.player.maximum_health = wrap_short(self.player.maximum_health + 10);
            }
            2 => {
                self.player.maximum_carry_weight_tenths =
                    wrap_short(self.player.maximum_carry_weight_tenths + 50);
            }
            _ => {}
        }
        self.player.attribute_upgrade_counts[attribute_index] += 1;
    }

    /// The shipped effective accuracy of one weapon: its balance-table base
    /// grown by the recovered +10%-of-itself integer step once per purchased
    /// accuracy upgrade, plus the equipped artifacts' flat adjustments,
    /// capped at the roll's own 100.
    fn effective_weapon_accuracy(&self, slot: WeaponSlot) -> i32 {
        let mut value = self.data.weapon_accuracy(slot);
        for _ in 0..self.player.attribute_upgrade_counts[0].max(0) {
            value += value * 10 / 100;
        }
        (value + self.player.artifact_accuracy_delta).clamp(0, 100)
    }

    /// The accuracy number the character panel shows. Under the shipped
    /// balance it derives from the equipped weapon at read time — never
    /// stored, so no construction order or stale stat can desynchronize it
    /// from what the next shot rolls. The recovered policy shows the
    /// recovered stat field with its recovered lifecycle.
    pub fn displayed_weapon_accuracy(&self) -> i32 {
        if self.derived_accuracy_stats {
            return self.effective_weapon_accuracy(self.player.current_weapon_slot);
        }
        self.player.weapon_accuracy_percent
    }

    /// `selectWeaponSlot(byte)`.
    fn select_weapon_slot(&mut self, slot: WeaponSlot) {
        if self.player.reload_animation_active {
            // The recovered guard drops the request outright, which leaves the
            // equipment screen and the hands disagreeing: the screen has
            // already moved the weapon out of its slot, and the room's frozen
            // clock means the reload cannot expire while the player is in
            // there, so the unequipped weapon stays in hand indefinitely.
            //
            // The shipped flow cancels the reload instead. Nothing is lost by
            // that: the recovered `reloadWeapon` spends the magazine and
            // refills the clip when it *starts*, so the animation is all that
            // remains to interrupt.
            if !self.modern_reload_flow {
                return;
            }
            self.player.reload_animation_active = false;
        }
        self.player.switch_animation_active = true;
        self.player.switch_started_at_millis = self.simulation_time_millis as i32;
        self.player.previous_weapon_slot = self.player.current_weapon_slot;
        self.player.current_weapon_slot = slot;
        self.player.transition_sound_played = false;
        if self.player.zoom_active {
            self.player.zoom_active = false;
        }
    }

    /// `clampPlayerStats()`: health clamps down to the maximum, percentages
    /// and the carry limit floor at zero, and nothing else has a bound.
    fn clamp_player_stats(&mut self) {
        self.player.current_health = self.player.current_health.min(self.player.maximum_health);
        self.player.weapon_accuracy_percent = self.player.weapon_accuracy_percent.max(0);
        self.player.maximum_carry_weight_tenths = self.player.maximum_carry_weight_tenths.max(0);
        self.player.bullet_defense_percent = self.player.bullet_defense_percent.max(0);
        self.player.anomaly_defense_percent = self.player.anomaly_defense_percent.max(0);
        self.player.radiation_defense_percent = self.player.radiation_defense_percent.max(0);
    }

    // ------------------------------------------------------------------
    // Trade (GameState.tryApplyTradeMoneyDelta / buyItem / sellItem) and
    // the merchant / item-transfer screen machines.
    // ------------------------------------------------------------------

    /// Under shipped policy, resolves the open shop's initialized occurrence
    /// list into current inventory slots; rendering and transactions both
    /// start from that list. Strict oracle policy retains the recovered
    /// on-demand carousel projection and type-based removal.
    pub fn shop_player_inventory_slots(
        &self,
        screen: ShopScreen,
        inventory: &[InventoryItem],
    ) -> Vec<usize> {
        let Some(shop) = self.shop.as_ref().filter(|shop| shop.screen == screen) else {
            return Vec::new();
        };
        if shop.counterparty_items_free {
            return Vec::new();
        }
        if !self.slot_accurate_item_selection {
            return (0..inventory.len()).collect();
        }
        shop.player_item_ids
            .iter()
            .filter_map(|id| inventory.iter().position(|candidate| candidate.id == *id))
            .collect()
    }

    /// Value view of [`Self::shop_player_inventory_slots`] for presentation.
    pub fn shop_player_inventory(
        &self,
        screen: ShopScreen,
        inventory: &[InventoryItem],
    ) -> Vec<ItemId> {
        self.shop_player_inventory_slots(screen, inventory)
            .into_iter()
            .map(|slot| inventory[slot].item_type)
            .collect()
    }

    /// `tryApplyTradeMoneyDelta(short)`'s signed item selector and margins —
    /// positive is the player selling at half price, negative the player
    /// buying at full price. Modern play keeps the balance in `i32` instead
    /// of applying retail's `(short)` narrowing. Only a buy that would leave
    /// the balance negative is refused and rolled back; a sell always credits.
    fn try_apply_trade_money_delta(&mut self, context: &mut DialogueContext, signed: i16) -> bool {
        let previous = context.money;
        let margin_percent: i32 = if signed > 0 { 50 } else { -100 };
        let price = self.data.item_price(ItemId(signed.unsigned_abs() as i16));
        context.money = context.money.wrapping_add(price * margin_percent / 100);
        if margin_percent >= 0 || context.money >= 0 {
            return true;
        }
        context.money = previous;
        false
    }

    /// `buyItem(short)`: the item is only added if the debit went through —
    /// but an add the weight gate then refuses still keeps the money spent.
    /// Preserved quirk.
    fn buy_item(&mut self, context: &mut DialogueContext, raw: ItemId, effects: &mut FrameEffects) {
        if self.try_apply_trade_money_delta(context, 0i16.wrapping_sub(raw.0)) {
            self.add_inventory_item(context, raw, effects);
        }
    }

    /// `sellItem(short)`: the recovered primitive credits unconditionally,
    /// deactivates an equipped item of that type, and removes through the
    /// original first-match scan. Strict oracle policy reaches this path;
    /// shipped play uses the initialized occurrence list below.
    fn sell_item_recovered(
        &mut self,
        context: &mut DialogueContext,
        raw: ItemId,
        slot: usize,
        effects: &mut FrameEffects,
    ) {
        self.try_apply_trade_money_delta(context, raw.0);
        if self.is_item_type_equipped(&context.inventory, raw) {
            self.deactivate_inventory_item(context, raw, effects);
        }
        self.remove_selected_item(context, raw, slot);
    }

    /// Shipped policy sells exactly one occurrence selected from the
    /// shop-owned sell list.
    fn sell_shop_item(
        &mut self,
        context: &mut DialogueContext,
        selected_id: crate::items::InventoryItemId,
    ) {
        let listed = self.shop.as_ref().is_some_and(|shop| {
            shop.screen == ShopScreen::Trade && shop.player_item_ids.contains(&selected_id)
        });
        let Some(slot) = context
            .inventory
            .iter()
            .position(|item| item.id == selected_id)
        else {
            return;
        };
        if !listed || self.is_inventory_slot_equipped(&context.inventory, slot) {
            return;
        }
        let raw = context.inventory[slot].item_type;
        self.try_apply_trade_money_delta(context, raw.0);
        self.remove_inventory_slot(context, slot);
        if let Some(shop) = self.shop.as_mut() {
            shop.player_item_ids.retain(|id| *id != selected_id);
        }
    }

    /// `ItemCarousel.activate` for both panels: the item counts latch and,
    /// under recovered policy, both selections reset to zero. The modern
    /// policy keeps a selection when it remains valid and clamps it only
    /// after a shrinking list removes its tail.
    fn relatch_shop_carousels(&mut self, context: &DialogueContext) {
        if let Some(shop) = self.shop.as_mut() {
            shop.player_item_ids.retain(|id| {
                context
                    .inventory
                    .iter()
                    .any(|candidate| candidate.id == *id)
            });
        }
        let player_count = self
            .shop
            .as_ref()
            .map(|shop| {
                self.shop_player_inventory_slots(shop.screen, &context.inventory)
                    .len() as i32
            })
            .unwrap_or(0);
        if let Some(shop) = self.shop.as_mut() {
            shop.player_count = player_count;
            shop.counterparty_count = shop.counterparty_items.len() as i32;
            if self.preserve_shop_selection {
                shop.player_selected = shop
                    .player_selected
                    .clamp(0, shop.player_count.saturating_sub(1).max(0));
                shop.counterparty_selected = shop
                    .counterparty_selected
                    .clamp(0, shop.counterparty_count.saturating_sub(1).max(0));
            } else {
                shop.player_selected = 0;
                shop.counterparty_selected = 0;
            }
            if shop.player_count == 0 {
                shop.player_panel_active = false;
            }
        }
    }

    /// Opens one of the two exchange screens with the counterparty list the
    /// dispatcher assembled.
    fn open_shop(
        &mut self,
        context: &DialogueContext,
        screen: ShopScreen,
        counterparty_items: Vec<ItemId>,
        entity_index: i8,
        effects: &mut FrameEffects,
    ) {
        let equipment = crate::items::EquipmentInventoryView::new(
            &context.inventory,
            &self.player.equipped_item_instance_ids_by_slot,
        );
        let player_item_ids = context
            .inventory
            .iter()
            .enumerate()
            .filter(|(slot, _)| {
                // The trade screen's sell list drops equipped occurrences
                // and the shipped permanent kit — the pistol and the first
                // PDA; a spare PDA sells like anything else. Transfer
                // screens keep the whole recovered view.
                screen == ShopScreen::Transfer
                    || (!equipment.is_equipped(*slot)
                        && !crate::items::permanent_kit_occurrence(&context.inventory, *slot))
            })
            .map(|(_, item)| item.id)
            .collect();
        self.shop = Some(ShopState {
            screen,
            counterparty_items,
            player_item_ids,
            player_panel_active: !self.counterparty_first_shop,
            player_selected: 0,
            counterparty_selected: 0,
            player_count: 0,
            counterparty_count: 0,
            counterparty_items_free: false,
            entity_index,
        });
        self.relatch_shop_carousels(context);
        let shop = self.shop.as_ref().expect("just opened");
        effects.game.push(match screen {
            ShopScreen::Trade => GameEvent::MerchantOpened {
                stock: shop.counterparty_items.clone(),
            },
            ShopScreen::Transfer => GameEvent::TransferOpened {
                items: shop.counterparty_items.clone(),
            },
        });
    }

    /// One `ItemCarousel.keyPressed` LEFT/RIGHT step on the active panel:
    /// LEFT wraps below zero onto the last item, RIGHT wraps past the
    /// latched count onto the first.
    fn move_shop_selection(&mut self, forward: bool) {
        let Some(shop) = self.shop.as_mut() else {
            return;
        };
        let (selected, count) = if shop.player_panel_active {
            (&mut shop.player_selected, shop.player_count)
        } else {
            (&mut shop.counterparty_selected, shop.counterparty_count)
        };
        if count <= 0 {
            return;
        }
        if forward {
            *selected += 1;
            if *selected >= count {
                *selected = 0;
            }
        } else {
            *selected -= 1;
            if *selected < 0 {
                *selected = count - 1;
            }
        }
    }

    /// One modern exchange-list step. Transaction state remains owned by the
    /// two real carousel cursors; this boundary only connects their ends into
    /// the visible counterparty-then-player order.
    fn browse_shop_selection(&mut self, forward: bool) {
        let Some(shop) = self.shop.as_mut() else {
            return;
        };
        if shop.player_count == 0 {
            shop.player_panel_active = false;
            if shop.counterparty_count <= 0 {
                return;
            }
            if forward {
                shop.counterparty_selected =
                    (shop.counterparty_selected + 1) % shop.counterparty_count;
            } else {
                shop.counterparty_selected =
                    (shop.counterparty_selected - 1).rem_euclid(shop.counterparty_count);
            }
            return;
        }
        if forward {
            if !shop.player_panel_active {
                if shop.counterparty_selected + 1 < shop.counterparty_count {
                    shop.counterparty_selected += 1;
                } else {
                    shop.player_panel_active = true;
                    shop.player_selected = 0;
                }
            } else if shop.player_selected + 1 < shop.player_count {
                shop.player_selected += 1;
            } else {
                shop.player_panel_active = false;
                shop.counterparty_selected = 0;
            }
        } else if shop.player_panel_active {
            if shop.player_selected > 0 {
                shop.player_selected -= 1;
            } else {
                shop.player_panel_active = false;
                shop.counterparty_selected = shop.counterparty_count.saturating_sub(1);
            }
        } else if shop.counterparty_selected > 0 {
            shop.counterparty_selected -= 1;
        } else {
            shop.player_panel_active = true;
            shop.player_selected = shop.player_count.saturating_sub(1);
        }
    }

    /// The FIRE / left-soft press on either exchange screen
    /// (`TradeScreen.keyPressed` / `ItemTransferScreen.keyPressed`).
    fn shop_confirm(&mut self, context: &mut DialogueContext, effects: &mut FrameEffects) {
        let Some(shop) = self.shop.clone() else {
            return;
        };
        match shop.screen {
            ShopScreen::Trade => {
                if !shop.player_panel_active
                    && shop
                        .counterparty_items
                        .get(shop.counterparty_selected as usize)
                        .copied()
                        .unwrap_or(ItemId(-1))
                        != ItemId(-1)
                {
                    let raw = shop.counterparty_items[shop.counterparty_selected as usize];
                    let previous_ids: Vec<_> =
                        context.inventory.iter().map(|item| item.id).collect();
                    if shop.counterparty_items_free {
                        self.add_inventory_item(context, raw, effects);
                    } else {
                        self.buy_item(context, raw, effects);
                    }
                    let purchased: Vec<_> = context
                        .inventory
                        .iter()
                        .filter(|item| !previous_ids.contains(&item.id))
                        .copied()
                        .collect();
                    if !shop.counterparty_items_free {
                        if let Some(active) = self.shop.as_mut() {
                            active
                                .player_item_ids
                                .extend(purchased.iter().map(|item| item.id));
                        }
                    }
                    // A successful purchase appends its item (after the
                    // recovered implicit-magazine chain for rifles). Keep the
                    // player strip focused on that exact new copy so its
                    // viewport follows the purchase instead of preserving an
                    // unrelated old cursor. A refused debit/weight gate leaves
                    // the selection untouched.
                    if let Some(purchased_id) = purchased
                        .iter()
                        .rfind(|item| item.item_type == raw)
                        .map(|item| item.id)
                    {
                        if let Some(shop) = self.shop.as_mut() {
                            shop.player_selected =
                                shop.player_item_ids
                                    .iter()
                                    .position(|id| *id == purchased_id)
                                    .unwrap_or(0) as i32;
                        }
                    }
                    self.relatch_shop_carousels(context);
                    // `if (merchantItemIds.length == 0)` — merchant stock
                    // never shrinks, so the close arm and the sell arm
                    // nested behind it are dead code in the original.
                } else if shop.player_panel_active {
                    if self.slot_accurate_item_selection {
                        let Some(&selected_id) =
                            shop.player_item_ids.get(shop.player_selected as usize)
                        else {
                            return;
                        };
                        self.sell_shop_item(context, selected_id);
                    } else {
                        let player_slots =
                            self.shop_player_inventory_slots(shop.screen, &context.inventory);
                        let Some(&slot) = player_slots.get(shop.player_selected as usize) else {
                            return;
                        };
                        let raw = context.inventory[slot].item_type;
                        self.sell_item_recovered(context, raw, slot, effects);
                    }
                    self.relatch_shop_carousels(context);
                }
            }
            ShopScreen::Transfer => {
                if !shop.player_panel_active
                    && shop
                        .counterparty_items
                        .get(shop.counterparty_selected as usize)
                        .copied()
                        .unwrap_or(ItemId(-1))
                        != ItemId(-1)
                {
                    let raw = shop.counterparty_items[shop.counterparty_selected as usize];
                    // Retail removes the entry even when the weight gate
                    // refuses it. Shipped play keeps the refused item in the
                    // corpse/stash, so the player can put something down and
                    // try again without losing the reward.
                    let previous_ids: Vec<_> =
                        context.inventory.iter().map(|item| item.id).collect();
                    let accepted = self.add_inventory_item(context, raw, effects);
                    let remove_from_body = accepted || !self.safe_transfer_pickups;
                    if let Some(shop) = self.shop.as_mut() {
                        if remove_from_body {
                            shop.counterparty_items
                                .remove(shop.counterparty_selected as usize);
                        }
                        shop.player_item_ids.extend(
                            context
                                .inventory
                                .iter()
                                .filter(|item| !previous_ids.contains(&item.id))
                                .map(|item| item.id),
                        );
                    }
                    self.relatch_shop_carousels(context);
                    let exhausted = self
                        .shop
                        .as_ref()
                        .is_some_and(|shop| shop.counterparty_items.is_empty());
                    if exhausted {
                        self.close_shop(true, effects);
                    }
                } else if shop.player_panel_active {
                    // Giving from the player panel: deactivate if equipped,
                    // then discard. The same cursor the sale uses names the
                    // slot that leaves.
                    if !self.slot_accurate_item_selection {
                        let player_slots =
                            self.shop_player_inventory_slots(shop.screen, &context.inventory);
                        let Some(&slot) = player_slots.get(shop.player_selected as usize) else {
                            return;
                        };
                        let raw = context.inventory[slot].item_type;
                        if self.is_inventory_slot_equipped(&context.inventory, slot) {
                            self.deactivate_inventory_item(context, raw, effects);
                        }
                        let before = context.inventory.len();
                        self.remove_selected_item(context, raw, slot);
                        if self.safe_transfer_pickups && context.inventory.len() < before {
                            if let Some(active) = self.shop.as_mut() {
                                active.counterparty_items.push(raw);
                            }
                        }
                        self.relatch_shop_carousels(context);
                        return;
                    }
                    let Some(&selected_id) =
                        shop.player_item_ids.get(shop.player_selected as usize)
                    else {
                        return;
                    };
                    let Some(slot) = context
                        .inventory
                        .iter()
                        .position(|item| item.id == selected_id)
                    else {
                        return;
                    };
                    let raw = context.inventory[slot].item_type;
                    if self.is_inventory_slot_equipped(&context.inventory, slot) {
                        self.deactivate_inventory_item(context, raw, effects);
                    }
                    if let Some(slot) = context
                        .inventory
                        .iter()
                        .position(|item| item.id == selected_id)
                    {
                        let before = context.inventory.len();
                        self.remove_inventory_slot(context, slot);
                        if context.inventory.len() < before {
                            if let Some(active) = self.shop.as_mut() {
                                active.player_item_ids.retain(|id| *id != selected_id);
                                if self.safe_transfer_pickups {
                                    active.counterparty_items.push(raw);
                                }
                            }
                        }
                    }
                    self.relatch_shop_carousels(context);
                }
            }
        }
    }

    /// The right-soft exit (`SOFT_RIGHT`): the trade screen leaves the
    /// merchant's trigger armed for the next visit, while the transfer
    /// screen spends the interaction's trigger on any exit.
    fn close_shop(&mut self, clear_trigger: bool, effects: &mut FrameEffects) {
        let Some(shop) = self.shop.take() else {
            return;
        };
        let spoils_body = shop.entity_index >= 0
            && self
                .interactive_trigger_codes
                .get(self.current_section)
                .and_then(|codes| codes.get(shop.entity_index as usize))
                .copied()
                == Some(trigger_code::SEARCH_SECTION_SPOILS);
        if spoils_body {
            // Whatever the player left behind returns to the section table,
            // the one owner of unclaimed loot, so the same corpse can be
            // searched again; the row retires once the body has nothing left
            // to give. Unlike the authored bodies below, this exit must not
            // spend the trigger while items remain.
            if let Some(items) = self.clear_reward_items.get_mut(self.current_section) {
                items.extend(shop.counterparty_items.iter().copied());
            }
            self.retire_empty_spoils_interactive();
        } else if clear_trigger && shop.entity_index >= 0 {
            if let Some(code) = self.interactive_trigger_codes[self.current_section]
                .get_mut(shop.entity_index as usize)
            {
                *code = trigger_code::NONE;
            }
        }
        effects.game.push(GameEvent::ShopClosed);
    }

    /// One frame of exchange-screen input. While a screen is up the world is
    /// not painted or updated at all, so this is the whole frame.
    fn handle_shop_input(
        &mut self,
        context: &mut DialogueContext,
        input: &FrameInput,
        effects: &mut FrameEffects,
    ) {
        let Some(shop) = self.shop.as_mut() else {
            return;
        };
        if input.shop_switch_panel {
            let target_count = if shop.player_panel_active {
                shop.counterparty_count
            } else {
                shop.player_count
            };
            if target_count > 0 {
                shop.player_panel_active = !shop.player_panel_active;
            }
        }
        if input.shop_previous {
            self.move_shop_selection(false);
        }
        if input.shop_next {
            self.move_shop_selection(true);
        }
        if input.shop_browse_previous {
            self.browse_shop_selection(false);
        }
        if input.shop_browse_next {
            self.browse_shop_selection(true);
        }
        if input.shop_confirm {
            self.shop_confirm(context, effects);
        }
        if input.shop_close {
            let clear = self
                .shop
                .as_ref()
                .map(|shop| shop.screen == ShopScreen::Transfer);
            if let Some(clear) = clear {
                self.close_shop(clear, effects);
            }
        }
    }

    // ------------------------------------------------------------------
    // Combat (GameState.fireWeapon / applyDamage / resolveHostileAttack /
    // recordEnemyDefeat), integer-exact.
    // ------------------------------------------------------------------

    /// `AudioManager.play(int)`'s volume selection: level 50 when the track
    /// is the footstep during a third-person transition or whenever the enemy
    /// damage window is open, level 80 otherwise. The hit cue is therefore
    /// always ducked — `applyDamage` only runs behind the damage window.
    fn play_sound(&self, effects: &mut FrameEffects, asset: &str) {
        let ducked = (asset == "footstep" && self.third_person_transition_active)
            || self.enemies.damage_window_active;
        effects.host.push(HostCommand::PlayAudio {
            asset: asset.to_owned(),
            volume: if ducked {
                SOUND_VOLUME_DUCKED
            } else {
                SOUND_VOLUME_NORMAL
            },
        });
    }

    /// `applyDamage(int)`.
    fn apply_damage(&mut self, amount: i32, effects: &mut FrameEffects) {
        self.player.damage_latch = true;
        self.player.current_health -= amount;
        if !self.radiation_damage_active {
            self.play_sound(effects, "rifle-fire");
        }
        effects.host.push(HostCommand::Vibrate {
            milliseconds: DAMAGE_VIBRATION_MILLIS,
        });
        effects.game.push(GameEvent::PlayerDamaged { amount });
    }

    /// `resolveHostileAttack()`, including its gate on the ending cutscene's
    /// second phase — the camera walk to the player is safe.
    fn resolve_hostile_attack(&mut self, random: &mut JavaRandom, effects: &mut FrameEffects) {
        if !self.enemies.damage_window_active
            || self.enemies.active == -1
            || self.ending.second_phase
            || self.player.damage_latch
        {
            return;
        }
        let weapon = self.enemies.weapon_types[self.enemies.active as usize];
        let Some((damage, threshold)) = enemy_attack(weapon) else {
            return;
        };
        let attack_hits = random.random_int(100) <= threshold;
        if attack_hits {
            let reduced = damage - (damage * self.player.bullet_defense_percent / 100);
            self.apply_damage(reduced, effects);
        }
    }

    /// `fireWeapon(byte)`.
    fn fire_weapon(
        &mut self,
        map: &LevelMap,
        context: &mut DialogueContext,
        random: &mut JavaRandom,
        effects: &mut FrameEffects,
    ) {
        let _ = context;
        if self.player.switch_animation_active || self.player.reload_animation_active {
            return;
        }
        let slot = self.player.current_weapon_slot;
        let index = slot as usize;
        let pistol_refills = slot == weapon_slot::PISTOL && !self.modern_reload_flow;
        if !(self.player.weapon_ammo_by_slot[index] > 0 || pistol_refills) {
            // The player's auto-reload setting: pulling the trigger on an
            // empty magazine works the action instead of doing nothing. A
            // rifle still needs a spare magazine — `reload_weapon` refuses
            // without one — so an empty trigger pull is inert exactly when a
            // reload would be.
            if self.auto_reload {
                self.reload_weapon(context, effects);
            }
            return;
        }
        let mut gunshot = "rifle-fire";
        // The recovered `fireWeapon` overwrites the player's accuracy stat
        // with the weapon's constant on every shot, which silently undoes
        // the character panel's accuracy upgrades and the artifacts before
        // the roll ever happens. The shipped balance derives the effective
        // value from the same base *through* those modifiers instead
        // (see [`Self::displayed_weapon_accuracy`]), so levelling accuracy
        // is real; the assignment below keeps the recovered stat lifecycle
        // (the field holds what the last shot rolled) in both modes.
        let accuracy = if self.derived_accuracy_stats {
            self.effective_weapon_accuracy(slot)
        } else {
            self.data.weapon_accuracy(slot)
        };
        {
            self.player.weapon_accuracy_percent = accuracy;
            self.player.weapon_ammo_by_slot[index] -= 1;
            if slot == weapon_slot::PISTOL {
                gunshot = "pistol-fire";
                // The recovered same-frame refill: the pistol never empties,
                // so it never reloads.
                if pistol_refills && self.player.weapon_ammo_by_slot[0] < 1 {
                    self.player.weapon_ammo_by_slot[0] = 12;
                }
            }
        }
        // `fireWeapon` arms the muzzle flash and the recoil together, before
        // the shot is resolved. The pattern step advances with the burst and
        // restarts once the trigger has been off long enough.
        let now = self.simulation_time_millis as i32;
        let continues_burst = self.weapon_recoil_shot > 0
            && now - self.weapon_recoil_started_at_millis
                <= crate::items::RECOIL_PATTERN_RESET_MILLIS;
        // A shot fired while the last one is still rising settles it first,
        // so every trigger pull contributes its step exactly once.
        if self.weapon_recoil_active {
            self.fold_weapon_recoil_into_aim(map);
        }
        self.weapon_recoil_shot = if continues_burst {
            self.weapon_recoil_shot.wrapping_add(1)
        } else {
            1
        };
        self.weapon_recoil_active = true;
        self.weapon_recoil_started_at_millis = now;
        self.play_sound(effects, gunshot);
        effects.game.push(GameEvent::Fired);
        if !self.player.hostile_target_in_crosshair
            || random.random_int(100) > self.player.weapon_accuracy_percent
        {
            return;
        }
        // The accuracy roll landed. Whether that finishes the enemy is the
        // accepted weapon balance; the recovered game had no health at all
        // and every landed shot was fatal.
        let aimed = self.enemies.aimed.max(0) as usize;
        let archetype = self
            .enemies
            .variants
            .get(aimed)
            .copied()
            .unwrap_or(crate::items::EnemyArchetype::PistolBandit);
        // The recovered set states the recovered one-shot as data — damage
        // 1 against hit points 1 — so one read serves both worlds and the
        // arithmetic below is the arithmetic the recovered arm always ran.
        let (damage, hit_points) = (
            self.data.weapon_damage(slot),
            self.data.enemy_hit_points(archetype),
        );
        if self.enemies.damage_taken.len() <= aimed {
            self.enemies.damage_taken.resize(aimed + 1, 0);
        }
        self.enemies.damage_taken[aimed] += damage;
        if self.enemies.damage_taken[aimed] < hit_points {
            // A survivor still bleeds. The recovered blood billboard only
            // ever marked a kill because a hit *was* a kill; showing it on
            // every landed shot is what tells the player their aim was good
            // and the enemy simply needs more.
            self.show_enemy_hit_marker(map, aimed);
            return;
        }
        self.record_enemy_defeat(map, context, random, effects);
    }

    /// Places `World.enemyTargetMarkerSprite` — the blood billboard — on one
    /// enemy and shows it for the recovered 200 ms.
    fn show_enemy_hit_marker(&mut self, map: &LevelMap, slot: usize) {
        let stance = self.enemies.direction[slot];
        if let Some(anchor_index) = crate::stance_target_anchor_index(stance) {
            let position = self.rig.target_anchor_world_position(
                anchor_index == 0,
                map.sections[self.current_section].enemies[slot].yaw_degrees,
                self.enemies.node_translations[slot],
                self.enemies.pose_time_ms[slot] as f32,
            );
            self.enemies.target_marker.position = position;
        }
        // The original enables the sprite even if the stance switch matched
        // no anchor, in which case it remains at its last position.
        self.enemies.target_marker.visible = true;
        self.enemies.target_marker.hide_after_millis = self.simulation_time_millis as i32 + 200;
    }

    /// `recordEnemyDefeat()`.
    fn record_enemy_defeat(
        &mut self,
        map: &LevelMap,
        context: &mut DialogueContext,
        random: &mut JavaRandom,
        effects: &mut FrameEffects,
    ) {
        let aimed = self.enemies.aimed;
        debug_assert!(
            aimed >= 0,
            "recordEnemyDefeat is only reachable behind hostileTargetInCrosshair"
        );
        let slot = aimed as usize;
        self.defeated[self.current_section][slot] = true;
        self.enemies.defeated_count += 1;
        // beginEnemyDeathAnimation.
        self.enemies.dying = aimed;
        self.enemies.death_ends_at_millis[slot] = self.simulation_time_millis as i32 + 500;
        self.show_enemy_hit_marker(map, slot);
        let variant = self.enemies.variants[slot];
        // The experience table is data: the shipped set pays for every
        // kill, the recovered set keeps its zero rows.
        let experience = self.data.kill_experience(variant);
        let total = attribute(context, "experience").wrapping_add(experience);
        set_attribute(context, "experience", total);
        effects.game.push(GameEvent::EnemyDefeated { enemy: slot });
        if self.enemies.count as i32 - self.enemies.defeated_count as i32 == 0 {
            // Winning grants no ordinary item by itself; an ambush works
            // this way even under the recovered policy, because the
            // encounter has no recovered award to fall back to.
            if self.corpse_clear_rewards || self.ambush_resident() {
                // Money, quest keys, and the map unlock never wait on a
                // body: they are granted at the clear, with their ordinary
                // notifications.
                self.grant_direct_clear_rewards(context, effects);
                if self.auto_pickup {
                    // The opt-in convenience: the remaining items also
                    // arrive directly, each announced by its notification.
                    self.award_level_completion_items(context, effects);
                } else if let Some(body) = self.loot_body_by_section.get_mut(self.current_section) {
                    // One fallen enemy, chosen at random, holds the whole
                    // haul; the session may still add an ambush's rolled
                    // road reward to the same body.
                    let count = self.enemies.count.max(1) as i32;
                    body.get_or_insert_with(|| random.random_int(count).max(0) as usize);
                }
                self.sync_spoils_interactive(map);
            } else {
                self.award_level_completion_items(context, effects);
            }
        }
    }

    /// Grants every clear reward that is a record rather than a thing — the
    /// quest keys, the money denominations, the map unlock, and the radio
    /// flag — leaving only real carried items in the section table for the
    /// body. A money row rendered as searchable "loot" is exactly the stale
    /// display this classification exists to prevent.
    fn grant_direct_clear_rewards(
        &mut self,
        context: &mut DialogueContext,
        effects: &mut FrameEffects,
    ) {
        for index in 0..self.clear_reward_items[self.current_section].len() {
            let item = self.clear_reward_items[self.current_section][index];
            if item != ItemId(0) && direct_grant_reward(item) {
                self.add_inventory_item(context, item, effects);
                self.clear_reward_items[self.current_section][index] = ItemId(0);
            }
        }
    }

    /// `awardLevelCompletionItems()`: each non-zero reward is granted once and
    /// cleared from the table. The recovered automatic grant, reachable only
    /// with [`Self::corpse_clear_rewards`] cleared as the strict oracle runs.
    fn award_level_completion_items(
        &mut self,
        context: &mut DialogueContext,
        effects: &mut FrameEffects,
    ) {
        for index in 0..self.clear_reward_items[self.current_section].len() {
            let item = self.clear_reward_items[self.current_section][index];
            if item != ItemId(0) {
                self.add_inventory_item(context, item, effects);
                self.clear_reward_items[self.current_section][index] = ItemId(0);
            }
        }
    }

    /// Removes the resident section's still-unclaimed clear rewards from the
    /// table, compacting the spent zero slots away. The positions stop
    /// meaning anything once the automatic per-index grant is out of the
    /// picture, and compaction keeps the close-time writeback from growing
    /// the table on every open/close cycle.
    fn take_section_clear_rewards(&mut self) -> Vec<ItemId> {
        let Some(items) = self.clear_reward_items.get_mut(self.current_section) else {
            return Vec::new();
        };
        items.drain(..).filter(|item| *item != ItemId(0)).collect()
    }

    /// Stages one more clear reward — an ambush's separately rolled road
    /// reward — through the same classification the kill uses: direct-grant
    /// IDs (and every ID once auto-pickup is on) enter the inventory, an
    /// ordinary item joins the section table on the spoils body.
    pub(crate) fn stage_clear_reward(
        &mut self,
        map: &LevelMap,
        context: &mut DialogueContext,
        item: ItemId,
        effects: &mut FrameEffects,
    ) {
        if direct_grant_reward(item)
            || self.auto_pickup
            || !(self.corpse_clear_rewards || self.ambush_resident())
        {
            self.add_inventory_item(context, item, effects);
        } else if let Some(items) = self.clear_reward_items.get_mut(self.current_section) {
            items.push(item);
        }
        self.sync_spoils_interactive(map);
    }

    /// Keeps the searchable-spoils interactive consistent with the section
    /// table: a live [`trigger_code::SEARCH_SECTION_SPOILS`] row with a
    /// corpse-shaped aim window while unclaimed items remain, no row
    /// otherwise. The row rides the ordinary interactive path — the select
    /// cursor, `findNearbyDialogueTrigger`, and the dispatch are exactly the
    /// l0s0 body's — so there is one search logic, not two.
    fn sync_spoils_interactive(&mut self, map: &LevelMap) {
        let section = self.current_section;
        let has_items = self
            .clear_reward_items
            .get(section)
            .is_some_and(|items| items.iter().any(|item| *item != ItemId(0)));
        let slot = self.loot_body_by_section.get(section).copied().flatten();
        let existing = self
            .interactive_trigger_codes
            .get(section)
            .and_then(|codes| {
                codes
                    .iter()
                    .position(|code| *code == trigger_code::SEARCH_SECTION_SPOILS)
            });
        match (has_items && slot.is_some(), existing) {
            (true, None) => {
                let Some(codes) = self.interactive_trigger_codes.get_mut(section) else {
                    return;
                };
                codes.push(trigger_code::SEARCH_SECTION_SPOILS);
                let index = codes.len() - 1;
                self.ensure_interactive_slot(index);
                self.configure_spoils_window(map, index, slot.expect("checked above"));
            }
            (true, Some(index)) => {
                self.ensure_interactive_slot(index);
                self.configure_spoils_window(map, index, slot.expect("checked above"));
            }
            (false, Some(index)) => {
                if let Some(codes) = self.interactive_trigger_codes.get_mut(section) {
                    codes.remove(index);
                }
            }
            (false, None) => {}
        }
    }

    /// Removes the spoils row once its table is empty; the close path's half
    /// of [`Self::sync_spoils_interactive`], which needs no map because an
    /// emptied body only ever loses its row.
    fn retire_empty_spoils_interactive(&mut self) {
        let section = self.current_section;
        if self
            .clear_reward_items
            .get(section)
            .is_some_and(|items| items.iter().any(|item| *item != ItemId(0)))
        {
            return;
        }
        if let Some(codes) = self.interactive_trigger_codes.get_mut(section) {
            codes.retain(|code| *code != trigger_code::SEARCH_SECTION_SPOILS);
        }
    }

    /// Grows the interactive runtime arrays to hold `index`, which the
    /// spoils row may push past the section's authored count.
    fn ensure_interactive_slot(&mut self, index: usize) {
        let interactives = &mut self.interactives;
        while interactives.inside_aim.len() <= index {
            interactives.inside_aim.push(false);
        }
        while interactives.yaw_degrees.len() <= index {
            interactives.yaw_degrees.push(0.0);
        }
        while interactives.yaw_half_width_degrees.len() <= index {
            interactives.yaw_half_width_degrees.push(5.0);
        }
        while interactives.min_pitch_degrees.len() <= index {
            interactives.min_pitch_degrees.push(0.0);
        }
        while interactives.max_pitch_degrees.len() <= index {
            interactives.max_pitch_degrees.push(0.0);
        }
    }

    /// Writes the spoils corpse's reticle window into the interactive row:
    /// the generous ±10-degree yaw and ±5-degree pitch forgiveness the body
    /// search has always had, around the rendered corpse.
    fn configure_spoils_window(&mut self, map: &LevelMap, index: usize, slot: usize) {
        let Some(&body) = self.enemies.node_translations.get(slot) else {
            return;
        };
        let camera = self.camera_position;
        let anchor = self.section(map).anchor;
        let yaw =
            angle_between_2d_rays(camera[0], camera[2], body[0], body[2], anchor[0], anchor[2])
                * orientation_sign(
                    [anchor[0] - camera[0], anchor[2] - camera[2]],
                    [body[0] - camera[0], body[2] - camera[2]],
                ) as f32;
        let (max_pitch, min_pitch) = pitch_window(
            camera,
            camera[1] - 1.6,
            [body[0], body[1] + 0.8, body[2]],
            body,
            camera[1] <= body[1] + 0.8,
        );
        self.interactives.yaw_degrees[index] = yaw;
        self.interactives.yaw_half_width_degrees[index] = 10.0;
        self.interactives.min_pitch_degrees[index] = min_pitch - 5.0;
        self.interactives.max_pitch_degrees[index] = max_pitch + 5.0;
    }

    /// `updatePlayerLevelFromExperience()`, including the preserved
    /// `Math.min(10, playerLevel)` defect in the final band.
    fn update_player_level_from_experience(
        &mut self,
        context: &mut DialogueContext,
        effects: &mut FrameEffects,
    ) {
        let experience = attribute(context, "experience");
        let level = attribute(context, "player-level");
        let updated = match experience {
            150..=209 => level.max(2),
            210..=289 => level.max(3),
            290..=389 => level.max(4),
            390..=529 => level.max(5),
            530..=669 => level.max(6),
            670..=809 => level.max(7),
            810..=1009 => level.max(8),
            1010..=1229 => level.max(9),
            experience if experience >= 1230 => level.min(10),
            _ => return,
        };
        set_attribute(context, "player-level", updated);
        if updated > level && self.item_notifications {
            effects
                .game
                .push(GameEvent::LevelNotification { level: updated });
        }
    }

    // ------------------------------------------------------------------
    // Enemy runtime (World.updateEnemyRuntime and its helpers).
    // ------------------------------------------------------------------

    /// `isEnemyMovementReady(byte)`.
    fn is_enemy_movement_ready(&self, enemy_index: i8) -> bool {
        if enemy_index == -1 {
            return true;
        }
        let deadline = self.enemies.cycle_ends_at_millis[enemy_index as usize];
        let remaining = self.enemies.count as i32 - self.enemies.defeated_count as i32;
        if remaining == 1 {
            return self.simulation_time_millis >= (deadline + 2000) as i64;
        }
        self.simulation_time_millis >= deadline as i64
    }

    /// `canEnemyAttack(byte)`, preserving the original's use of the *active*
    /// enemy's cooldown rather than the candidate's.
    fn can_enemy_attack(&self, enemy_index: i8) -> bool {
        self.enemies.visible[enemy_index as usize]
            && !self.defeated[self.current_section][enemy_index as usize]
            && self.is_enemy_movement_ready(self.enemies.active)
    }

    /// `updateEnemyVisibility()`'s data half: spawn-connection gating and the
    /// one writer of `visibleUndefeatedEnemyCount`.
    ///
    /// During the ending cutscene the original only re-enables each model's
    /// rendering: the count was already zeroed and the visibility flags stay
    /// stale, so no enemy blocks connections or interactions while the
    /// tableau plays.
    fn update_enemy_visibility(&mut self, map: &LevelMap, ending_cutscene_active: bool) {
        self.enemies.visible_undefeated = 0;
        if ending_cutscene_active {
            // The ending arm draws every enemy and leaves
            // `enemyVisibleAtCurrentViewpoint` untouched.
            for index in 0..self.enemies.count.min(self.enemies.rendering_enabled.len()) {
                self.enemies.rendering_enabled[index] = true;
            }
            return;
        }
        let section_index = self.current_section;
        let cleared = self.current_section_cleared();
        let section = self.section(map);
        let spawn_connections = section
            .enemies
            .iter()
            // Java compares `spawnConnection - 1 == currentConnectionIndex`;
            // a stored zero therefore matches the -1 dead-arrival index.
            .map(|enemy| {
                enemy
                    .viewpoint_index
                    .map(|index| index as i32)
                    .unwrap_or(-1)
            })
            .collect::<Vec<i32>>();
        for (index, spawn_connection) in spawn_connections.into_iter().enumerate() {
            let visible = spawn_connection == i32::from(self.current_connection);
            let defeated = self.defeated[section_index][index];
            if visible {
                self.enemies.visible[index] = true;
                if !defeated {
                    self.enemies.visible_undefeated += 1;
                }
            } else {
                self.enemies.visible[index] = false;
            }
            // The scene flag follows the connection gate, and is then forced
            // back on for a cleared section or an individual corpse.
            self.enemies.rendering_enabled[index] = visible || cleared || defeated;
        }
    }

    /// `updateEnemyRuntime()`'s state half, with the exact roll order:
    /// candidate, one conditional re-roll, then the stance.
    fn update_enemy_runtime(
        &mut self,
        map: &LevelMap,
        context: &mut DialogueContext,
        random: &mut JavaRandom,
        effects: &mut FrameEffects,
    ) {
        let enemy_count = self.enemies.count as i32;
        if enemy_count == 0 {
            return;
        }
        let section_index = self.current_section;
        let section = &map.sections[section_index];

        let mut enemy_index = random.random_int(enemy_count) as i8;
        // deltaZ is the ground Y of the *first* draw and is kept through the
        // re-roll and the lone-survivor override.
        let delta_z = section.enemies[enemy_index as usize].position[1];
        if enemy_index == self.enemies.active {
            enemy_index = random.random_int(enemy_count) as i8;
        }
        if enemy_count - self.enemies.defeated_count as i32 == 0 {
            self.aim.snap_active = false;
            // The first of the three `muzzleFlashSprite.setRenderingEnable
            // (false)` calls outside `animateEnemyMovement`: a room whose
            // enemies are all defeated cannot be firing. Note the guard does
            // *not* return unless something is dying, so a cleared room still
            // falls through to the rest of the method.
            self.enemies.muzzle_flash.visible = false;
            if self.enemies.dying != -1 {
                // The fall reads the stance of the *active* enemy, not of the
                // one dropping; the two are the same slot in every recovered
                // path but the original spells it this way.
                let stance = self.stance_of_active_enemy();
                self.animate_enemy_death(self.enemies.dying, stance);
                return;
            }
        }
        let stance = random.random_int(4) as i8;
        self.enemies.single_remaining = enemy_count - self.enemies.defeated_count as i32 == 1;
        if self.enemies.single_remaining {
            for scan in 0..enemy_count as usize {
                if !self.defeated[section_index][scan] {
                    enemy_index = scan as i8;
                    break;
                }
            }
        }

        let record = &section.enemies[enemy_index as usize];
        let stance_enabled = record.direction_flags[stance as usize] != 0;
        if stance_enabled && self.can_enemy_attack(enemy_index) && self.enemies.dying == -1 {
            let (delta_x, ground_y) = match stance {
                0 | 1 => (
                    record.alternate_positions[0][0],
                    record.alternate_positions[0][2],
                ),
                2 => (record.position[0], record.position[2]),
                3 | 4 => (
                    record.alternate_positions[1][0],
                    record.alternate_positions[1][2],
                ),
                _ => (0.0, 0.0),
            };
            self.player.damage_latch = false;
            self.enemies.direction[enemy_index as usize] = stance;
            self.compute_enemy_aim_bounds(map, enemy_index, stance);
            self.enemies.active = enemy_index;
            self.set_enemy_position(enemy_index, delta_x, delta_z, ground_y);
            let spawn = record.position;
            self.enemies.motion_start_positions[enemy_index as usize] =
                [spawn[0], spawn[1], spawn[2]];
            self.enemies.cycle_ends_at_millis[enemy_index as usize] =
                self.simulation_time_millis as i32 + self.enemies.movement_cycle_millis;
        }

        let ending_cutscene_active = context.flags.contains("ending-cutscene-active");
        if self.enemies.active != -1 && !self.defeated[section_index][self.enemies.active as usize]
        {
            let active = self.enemies.active;
            // The ending cutscene walks the active enemy through stance 2
            // regardless of what it rolled.
            let stance = if ending_cutscene_active {
                ENEMY_SPAWN_STANCE
            } else {
                self.enemies.direction[active as usize]
            };
            self.animate_enemy_movement(map, active, stance);
        }

        if ending_cutscene_active {
            for index in 0..enemy_count as usize {
                let spawn = map.sections[section_index].enemies[index].position;
                self.set_enemy_position(index as i8, spawn[0], spawn[1], spawn[2]);
                self.enemies.pose_time_ms[index] = 200;
            }
        }

        if self.enemies.dying != -1 && self.enemies.active != -1 {
            // The death branch: a dropping enemy stops shooting, and the
            // flash goes out on the same frame the fall starts rather than
            // waiting for the movement cycle to leave its firing window.
            self.enemies.muzzle_flash.visible = false;
            let stance = self.stance_of_active_enemy();
            self.animate_enemy_death(self.enemies.dying, stance);
            return;
        }
        self.apply_enemy_rendering_override(ending_cutscene_active);
        let _ = effects;
    }

    /// The stance `animateEnemyDeath` is called with: the *active* enemy's,
    /// which is what both recovered call sites pass.
    fn stance_of_active_enemy(&self) -> i8 {
        self.enemies
            .direction
            .get(self.enemies.active.max(0) as usize)
            .copied()
            .unwrap_or(ENEMY_STANCE_NONE)
    }

    /// `updateEnemyRuntime`'s final rendering loop.
    ///
    /// This is why `updateEnemyVisibility`'s decisions barely matter: that
    /// method spends its whole body working out which enemies belong to the
    /// current connection, and this loop then overwrites the flag with an
    /// entirely different rule that never mentions connections. Anything
    /// undefeated that is not the active enemy is switched off, so the
    /// recovered game shows exactly one live enemy at a time. A defeated
    /// enemy is left on and posed at the corpse frame instead.
    ///
    /// The loop is *skipped* on the frames whose death branch returns before
    /// it, which is why both callers of `animateEnemyDeath` return: on those
    /// frames the flags stay as `updateEnemyVisibility` left them and every
    /// spawned body, live or not, is drawn.
    fn apply_enemy_rendering_override(&mut self, ending_cutscene_active: bool) {
        let section_index = self.current_section;
        for index in 0..self.enemies.count {
            if ending_cutscene_active {
                self.enemies.rendering_enabled[index] = true;
                continue;
            }
            let defeated = self.defeated[section_index][index];
            if !defeated && index as i8 != self.enemies.active {
                self.enemies.rendering_enabled[index] = false;
            }
            if defeated {
                self.enemies.pose_time_ms[index] = ENEMY_CORPSE_POSE_MS as i32;
            }
        }
    }

    /// `setEnemyPosition(byte, float, float, float)`.
    ///
    /// Writes *both* owners on the same line: the `enemyCurrentPositions`
    /// row -- which is the destination the next walk interpolates toward --
    /// and the character `Group`'s own translation, which is where the enemy
    /// is drawn until `animateEnemyMovement` moves it again.
    fn set_enemy_position(&mut self, enemy_index: i8, x: f32, y: f32, z: f32) {
        self.enemies.current_positions[enemy_index as usize] = [x, y, z];
        self.enemies.node_translations[enemy_index as usize] = [x, y, z];
    }

    /// `animateEnemyMovement(byte, byte)`: the damage window, the walk
    /// interpolation, the past-cycle stance release, the `Group.animate`
    /// frame each of those pushes at the character group, and the
    /// muzzle-flash strobe.
    ///
    /// The middle 1,500 ms of the cycle is the firing hold: the enemy stands
    /// at its stance window's *end* frame and shoots while the muzzle-flash
    /// strobes. Only the two 250 ms edges walk, so the pose an enemy is seen
    /// in while it fires is `animationEndMillis` and nothing else.
    ///
    /// **The strobe's clock is the movement cycle, not the clip.** `elapsed`
    /// counts from the moment `updateEnemyRuntime` rolled this stance
    /// (`cycleEndsAt - now`, subtracted from the cycle length), and the flash
    /// is lit whenever `elapsed % 300 <= 150` inside the firing window: a
    /// 150 ms on, 150 ms off square wave, five full pulses across the 1,500
    /// ms hold of a 2,000 ms cycle. The cycle drops to 500 ms for the ending
    /// cutscene, where the window `(-500, 1,000)` swallows the whole cycle
    /// and the flash simply strobes for as long as the tableau runs.
    fn animate_enemy_movement(&mut self, map: &LevelMap, enemy_index: i8, stance: i8) {
        let slot = enemy_index as usize;
        let cycle = self.enemies.movement_cycle_millis;
        let elapsed =
            cycle - (self.enemies.cycle_ends_at_millis[slot] - self.simulation_time_millis as i32);
        let half = cycle / 2;
        // The unconditional entry write: every frame that reaches this method
        // starts with the flash dark, so a single frame outside the strobe's
        // lit half is enough to put it out.
        self.enemies.muzzle_flash.visible = false;
        if elapsed > half - 750 && elapsed < half + 750 {
            self.enemies.damage_window_active = true;
            self.enemies.pose_time_ms[slot] =
                crate::enemy_pose::stance_cycle_pose_time_ms(stance, elapsed, cycle) as i32;
            if elapsed % 300 > 150 {
                return;
            }
            // The lit half reads the light node of `enemyModelGroups
            // [activeEnemyIndex]` -- the *active* index, not the argument.
            // Every recovered call site passes the active enemy, so the two
            // agree; keeping the original's spelling keeps it that way if a
            // future caller does not.
            //
            // It also reads the node *after* the `Group.animate` above, and
            // `animate` walks the subtree: the locator is posed by the same
            // character clip as the body, so the muzzle swings with the arms.
            let active = self.enemies.active.max(0) as usize;
            let group = self
                .enemies
                .node_translations
                .get(active)
                .copied()
                .unwrap_or([0.0; 3]);
            let yaw = map.sections[self.current_section]
                .enemies
                .get(active)
                .map(|enemy| enemy.yaw_degrees)
                .unwrap_or(0.0);
            let posed_at = self
                .enemies
                .pose_time_ms
                .get(active)
                .copied()
                .unwrap_or_default() as f32;
            self.enemies.muzzle_flash.position =
                self.rig.muzzle_flash_world_position(yaw, group, posed_at);
            self.enemies.muzzle_flash.visible = true;
            return;
        }
        self.enemies.damage_window_active = false;
        if elapsed > cycle {
            // The stance is released *without* animating, so the group keeps
            // the frame the retreat ramp left it on.
            self.enemies.direction[slot] = ENEMY_STANCE_NONE;
            return;
        }
        let travelled_x =
            self.enemies.current_positions[slot][0] - self.enemies.motion_start_positions[slot][0];
        let travelled_z =
            self.enemies.current_positions[slot][2] - self.enemies.motion_start_positions[slot][2];
        let ground_y = map.sections[self.current_section].enemies[slot].position[1];
        let span = half - 750;
        // The original's two locals, zero until a ramp arm assigns them.
        // Exactly one arm runs on every frame that gets this far, because the
        // gap between them is the firing window that already returned.
        let mut progress = 0.0f32;
        let mut step = 0.0f32;
        if elapsed <= span {
            progress = self.enemies.motion_start_positions[slot][0]
                + ((travelled_x * elapsed as f32) / span as f32);
            step = self.enemies.motion_start_positions[slot][2]
                + ((travelled_z * elapsed as f32) / span as f32);
            self.enemies.pose_time_ms[slot] =
                crate::enemy_pose::stance_cycle_pose_time_ms(stance, elapsed, cycle) as i32;
        }
        if elapsed >= half + 750 {
            let remaining = cycle - elapsed;
            progress = self.enemies.motion_start_positions[slot][0]
                + ((travelled_x * remaining as f32) / span as f32);
            step = self.enemies.motion_start_positions[slot][2]
                + ((travelled_z * remaining as f32) / span as f32);
            self.enemies.pose_time_ms[slot] =
                crate::enemy_pose::stance_cycle_pose_time_ms(stance, elapsed, cycle) as i32;
        }
        // The walk moves the *node*, never `enemyCurrentPositions`: that row
        // stays on the destination so `travelled` keeps measuring the whole
        // leg rather than shrinking toward zero each frame.
        self.enemies.node_translations[slot] = [progress, ground_y, step];
    }

    /// `animateEnemyDeath(byte, byte)`: the 500 ms fall over the death window
    /// of `stance`, and the only per-frame release of `dyingEnemyIndex`.
    ///
    /// Past the window the original stops animating instead of clamping, so
    /// the body simply keeps the corpse frame it reached.
    fn animate_enemy_death(&mut self, enemy_index: i8, stance: i8) {
        let slot = enemy_index as usize;
        let elapsed = ENEMY_DEATH_FALL_MILLIS
            - (self.enemies.death_ends_at_millis[slot] - self.simulation_time_millis as i32);
        if elapsed <= ENEMY_DEATH_FALL_MILLIS {
            self.enemies.pose_time_ms[slot] =
                crate::enemy_pose::stance_death_pose_time_ms(stance, elapsed) as i32;
        } else {
            self.enemies.dying = -1;
            self.enemies.target_marker.visible = false;
        }
    }

    /// `acquireEnemyAim()`: the crosshair query that also drives the 300 ms
    /// aim snap.
    fn acquire_enemy_aim(&mut self, ending_cutscene_active: bool) -> bool {
        let scan = self.enemies.active;
        self.enemies.aimed = -100;
        if scan < 0 {
            return false;
        }
        let index = scan as usize;
        if !self.enemies.inside_aim[index]
            || self.defeated[self.current_section][index]
            || !self.enemies.visible[index]
            || self.current_section_cleared()
        {
            self.aim.snap_active = false;
            return false;
        }
        self.enemies.aimed = scan;
        if self.aim_assist && !ending_cutscene_active {
            if self.aim.snap_started_at_millis == -1 {
                self.aim.snap_started_at_millis = self.simulation_time_millis as i32;
                self.aim.snap_start_yaw_degrees = self.aim.yaw_degrees;
                self.aim.snap_start_pitch_degrees = self.aim.pitch_degrees;
            }
            let elapsed = self.simulation_time_millis - self.aim.snap_started_at_millis as i64;
            if elapsed < 300 {
                self.aim.yaw_degrees = self.aim.snap_start_yaw_degrees
                    + (((self.enemies.yaw_degrees[index] - self.aim.snap_start_yaw_degrees)
                        * elapsed as f32)
                        / 300.0);
                let divisor = if self.aim.uses_low_target { 4 } else { 2 };
                let target_pitch = self.enemies.max_pitch_degrees[index]
                    - ((self.enemies.max_pitch_degrees[index]
                        - self.enemies.min_pitch_degrees[index])
                        / divisor as f32);
                self.aim.pitch_degrees = self.aim.snap_start_pitch_degrees
                    + (((target_pitch - self.aim.snap_start_pitch_degrees) * elapsed as f32)
                        / 300.0);
            } else {
                self.aim.snap_started_at_millis = -1;
            }
        }
        self.aim.snap_active = self.aim_assist;
        if !self.aim_assist {
            self.aim.snap_started_at_millis = -1;
        }
        true
    }

    /// `updateActiveEnemyAimBounds()`.
    ///
    /// The recovered test is a generous box around the enemy: ten degrees of
    /// yaw either side and the body's pitch window padded by five. On a
    /// 176x208 canvas that yaw span is about a third of the screen, so a
    /// cursor visibly off the target still counted as pointed at it.
    ///
    /// With recoil on, aiming is the point, so the window tightens to the
    /// reticle itself — [`CROSSHAIR_AIM_HALF_WIDTH_DEGREES`] of yaw and the
    /// body's own unpadded pitch extent, which is already a real hitbox.
    /// Turning recoil off restores the recovered box along with the
    /// recovered kick, so the forgiving original remains one setting away.
    fn update_active_enemy_aim_bounds(&mut self) {
        let active = self.enemies.active;
        if active < 0 {
            return;
        }
        let index = active as usize;
        let (yaw_half_width, pitch_padding) = if self.recoil_active() {
            (CROSSHAIR_AIM_HALF_WIDTH_DEGREES, 0.0)
        } else {
            (10.0, 5.0)
        };
        if self.aim.yaw_degrees <= self.enemies.yaw_degrees[index] - yaw_half_width
            || self.aim.yaw_degrees >= self.enemies.yaw_degrees[index] + yaw_half_width
            || self.aim.pitch_degrees < self.enemies.min_pitch_degrees[index] - pitch_padding
            || self.aim.pitch_degrees > self.enemies.max_pitch_degrees[index] + pitch_padding
        {
            self.enemies.inside_aim[index] = false;
        } else {
            self.enemies.inside_aim[index] = self.enemies.direction[index] != -1;
        }
    }

    /// Whether the weapon kicks after a shot. Derived from [`Self::aim_assist`]
    /// — recoil is on unless aim assist is — so there is one owner, not a
    /// second mirrored switch to fall out of step with it.
    pub fn recoil_active(&self) -> bool {
        !self.aim_assist
    }

    /// Whether the loaded level is a standalone ambush room. Derived from
    /// the one plan: true exactly while [`Self::ambush`] is resident.
    pub fn ambush_resident(&self) -> bool {
        self.ambush.as_ref().is_some_and(|plan| plan.resident)
    }

    /// Parks precisely the state a location load would otherwise rebuild.
    /// Campaign-wide state (health, inventory, experience, dialogue phases)
    /// remains live while the encounter runs and is therefore never rolled
    /// back when this snapshot is restored.
    fn remember_encounter_origin(&mut self, context: &DialogueContext) {
        self.encounter_origin = Some(EncounterOriginState {
            location: self.current_location,
            section: self.current_section,
            connection: self.current_connection,
            defeated: self.defeated.clone(),
            interactive_trigger_codes: self.interactive_trigger_codes.clone(),
            clear_reward_items: self.clear_reward_items.clone(),
            loot_body_by_section: self.loot_body_by_section.clone(),
            quest_items: context.quest_items.clone(),
            map_available: context.flags.contains("map-available"),
        });
    }

    /// `updateSublevelCleared()`, redundant first write included.
    fn update_sublevel_cleared(&mut self, map: &LevelMap) {
        if self.ambush_resident() {
            // A standalone encounter room borrows a campaign location only so
            // shared arrays remain addressable. Clearing it must not mark the
            // origin's section zero as cleared.
            return;
        }
        let enemy_count = self.section(map).enemies.len();
        if enemy_count == 0 {
            self.cleared_by_location[self.current_location as usize][self.current_section] = true;
        }
        let defeated = self.defeated[self.current_section]
            .iter()
            .filter(|defeated| **defeated)
            .count();
        self.cleared_by_location[self.current_location as usize][self.current_section] =
            defeated == enemy_count;
    }

    /// The campaign's persistent clear bit for the resident room. A random
    /// encounter borrows its route origin only to keep shared location arrays
    /// addressable; it must never inherit that origin room's cleared state.
    fn current_section_cleared(&self) -> bool {
        !self.ambush_resident()
            && self
                .cleared_by_location
                .get(self.current_location.max(0) as usize)
                .and_then(|sections| sections.get(self.current_section))
                .copied()
                .unwrap_or(false)
    }

    /// `updateNearbyConnections()`: +/-10 degree yaw window against an `int`
    /// truncation of the stored yaw, gated on the mid-combat lock.
    fn update_nearby_connections(&mut self, map: &LevelMap) {
        if !self.current_section_cleared() && self.enemies.visible_undefeated != 0 {
            return;
        }
        let count = self.section(map).viewpoints.len();
        for index in 0..count {
            let yaw = self.connections.yaw_degrees[index] as i32;
            let inside = !(self.aim.yaw_degrees <= (yaw - 10) as f32
                || self.aim.yaw_degrees >= (yaw + 10) as f32
                || self.aim.pitch_degrees < self.connections.min_pitch_degrees[index]
                || self.aim.pitch_degrees > self.connections.max_pitch_degrees[index]);
            self.connections.inside_aim[index] = inside;
        }
    }

    /// `updateNearbyInteractives()`: +/-5.0 degree float window.
    fn update_nearby_interactives(&mut self, map: &LevelMap) {
        if !self.current_section_cleared() && self.enemies.visible_undefeated != 0 {
            return;
        }
        let count = self.interactive_trigger_codes[self.current_section].len();
        for index in 0..count {
            let trigger = self.interactive_trigger_codes[self.current_section][index];
            if self.turning_tutorial_body_locked(trigger) {
                // The body is physically present for the visual tutorial, but
                // it has no live aim target until both bandits are down.
                self.interactives.inside_aim[index] = false;
                continue;
            }
            let yaw = self.interactives.yaw_degrees[index];
            let half_width = self
                .interactives
                .yaw_half_width_degrees
                .get(index)
                .copied()
                .unwrap_or(5.0);
            self.interactives.inside_aim[index] = !(self.aim.yaw_degrees <= yaw - half_width
                || self.aim.yaw_degrees >= yaw + half_width
                || self.aim.pitch_degrees < self.interactives.min_pitch_degrees[index]
                || self.aim.pitch_degrees > self.interactives.max_pitch_degrees[index]);
        }
        let _ = map;
    }

    /// The one content-specific interaction lock requested by the opening
    /// tutorial. `cleared_by_location[0][1]` only becomes true after l0s1's
    /// two authored enemies have both been defeated, and persists when the
    /// player walks back into l0s0.
    /// Restores the authored trigger code of the interactive an abandoned
    /// conversation was opened on.
    ///
    /// The recovered spend rule clears a placed body as soon as its
    /// speaker's stored entity trigger reads `none` — including a stale
    /// `none` written by the same speaker's farewell in an earlier level
    /// (Kobold's l15 goodbye reaches into his l16 placement). Completing
    /// the conversation makes that harmless, but dismissing it mid-graph
    /// would leave the interactive dead with its business undone: at l16
    /// s0 that is a hard softlock, because Kobold's handover is the only
    /// key to the section's only exit. An abandoned conversation therefore
    /// spends nothing.
    pub(crate) fn rearm_active_interactive(&mut self, map: &LevelMap) {
        let Some(index) = self.active_dialogue_interactive else {
            return;
        };
        let index = index.max(0) as usize;
        let section = self.current_section;
        let Some(authored) = map
            .sections
            .get(section)
            .into_iter()
            .flat_map(|section| &section.instances)
            .filter(|instance| instance.kind == stalker_scene::LevelInstanceKind::Interactive)
            .nth(index)
            .map(|instance| TriggerCode(i16::from(instance.state.unwrap_or(0))))
        else {
            return;
        };
        if let Some(code) = self
            .interactive_trigger_codes
            .get_mut(section)
            .and_then(|codes| codes.get_mut(index))
        {
            if *code == trigger_code::NONE && authored != trigger_code::NONE {
                *code = authored;
            }
        }
    }

    fn turning_tutorial_body_locked(&self, trigger: TriggerCode) -> bool {
        let Some(until_cleared) =
            self.data
                .interaction_lock(self.current_location, self.current_section, trigger)
        else {
            return false;
        };
        !self
            .cleared_by_location
            .get(self.current_location.max(0) as usize)
            .and_then(|sections| sections.get(until_cleared))
            .copied()
            .unwrap_or(false)
    }

    /// `findNearbyUsableSublevelConnection()`: a query that records its
    /// answer.
    ///
    /// `connectionNeedsNoItem` short-circuits before the quest-item search,
    /// so a free connection never consults the quest slots; a gated one is
    /// unlocked *for you* exactly when its recovered required item ID sits
    /// among the carried quest items.
    fn find_nearby_usable_sublevel_connection(
        &mut self,
        map: &LevelMap,
        context: &DialogueContext,
    ) -> bool {
        if let Some(index) =
            nearby_usable_connection_index(self, map, &context.quest_items, &context.flags)
        {
            self.connections.nearby_connection = index as i8;
            true
        } else {
            false
        }
    }

    /// `findNearbyDialogueTrigger()`.
    fn find_nearby_dialogue_trigger(&mut self) -> bool {
        let codes = &self.interactive_trigger_codes[self.current_section];
        for (index, code) in codes.iter().enumerate() {
            if self.interactives.inside_aim[index] && *code != trigger_code::NONE {
                self.interactives.nearby_trigger = index as i8;
                return true;
            }
        }
        false
    }

    /// `dispatchWorldEntityInteraction(byte)`: the complete recovered
    /// dispatch. The three merchant tiers open the trade screen with their
    /// stock lists, speaker codes start conversations, direct-grant codes
    /// (above 126, or exactly the map unlock) go straight into the inventory
    /// and spend the trigger, the scripted 25..=58 band mixes synchronous
    /// awards with pickup screens, and every other code is itself an item ID
    /// offered on the one-item transfer screen.
    fn dispatch_world_entity_interaction(
        &mut self,
        context: &mut DialogueContext,
        entity_index: i8,
        effects: &mut FrameEffects,
    ) {
        let trigger = self.interactive_trigger_codes[self.current_section][entity_index as usize];
        // Input consumes the proximity result from the previous world update.
        // Keep the tutorial lock here as well as in target acquisition so a
        // stale aimed-at bit cannot open the body on the frame before combat.
        if self.turning_tutorial_body_locked(trigger) {
            return;
        }
        let clear_trigger = |state: &mut Self| {
            state.interactive_trigger_codes[state.current_section][entity_index as usize] =
                trigger_code::NONE;
        };
        if trigger == trigger_code::NONE || trigger <= trigger_code::SPEAKER_RANGE_LAST {
            if let Some(mut tier) = MerchantTier::from_trigger(trigger) {
                // A promotion is data; only the campaign question it names
                // stays code.
                if let Some((promoted, requirement)) =
                    self.data
                        .merchant_promotion(self.current_location, self.current_section, tier)
                {
                    let satisfied = match requirement {
                        crate::data::PromotionRequirement::CoffeeQuestComplete => {
                            secret_trader_unlocked(context)
                        }
                    };
                    if satisfied {
                        tier = promoted;
                    }
                }
                // A stock row whose type the player already owns as
                // permanent kit would be dead stock — the first PDA can
                // never leave the inventory — so it leaves the list.
                let stock: Vec<ItemId> = self
                    .data
                    .merchant_stock(tier)
                    .iter()
                    .copied()
                    .filter(|&row| !crate::items::permanent_kit_type_owned(&context.inventory, row))
                    .collect();
                self.open_shop(context, ShopScreen::Trade, stock, entity_index, effects);
                return;
            }
            if trigger != trigger_code::NONE {
                // `beginDialogue` enters DIALOGUE mode synchronously inside
                // `GameState.update`, freezing this frame's world clock; an
                // exhausted phase (-1) opens nothing.
                let phase = stalker_content::n70_dialogue_bindings()
                    .iter()
                    .find(|binding| binding.speaker_id == trigger.0)
                    .map(|binding| {
                        stalker_content::DialogueId::new(binding.id.clone())
                            .ok()
                            .and_then(|id| context.dialogue_phases.get(&id).copied())
                            .unwrap_or(binding.initial_phase)
                    });
                if let Some(phase) = phase {
                    if phase >= 0 {
                        self.mode = PlayMode::Dialogue;
                        self.active_dialogue_interactive = Some(entity_index);
                        effects.begin_dialogue_speaker = Some(trigger.0);
                    }
                }
            }
            return;
        }
        if !(trigger_code::UNLOCK_MAP_AND_PICKUP_131..=trigger_code::SCRIPTED_LAST)
            .contains(&trigger)
        {
            if trigger > trigger_code::DIRECT_ITEM_GRANT_ABOVE
                || ItemId(trigger.0) == item_id::MAP_UNLOCK
            {
                self.add_inventory_item(context, ItemId(trigger.0), effects);
                clear_trigger(self);
                return;
            }
            // A body trigger the definitions declare offers its authored
            // list through the recovered transfer screen — a body that
            // carries two things is exactly what that screen is for. The
            // codes live in the repository level sources; the data owns
            // what they hand over, and the recovered set declares none.
            if let Some(items) = self.data.trigger_transfer(trigger) {
                let items = items.to_vec();
                self.open_shop(context, ShopScreen::Transfer, items, entity_index, effects);
                return;
            }
            if trigger == trigger_code::SEARCH_SECTION_SPOILS {
                // The fallen enemy holding the section's unclaimed clear
                // rewards, searched exactly like the authored bodies above.
                // The table stays the owner of anything the player leaves;
                // the close path returns leftovers to it.
                let items = self.take_section_clear_rewards();
                self.open_shop(context, ShopScreen::Transfer, items, entity_index, effects);
                return;
            }
            if trigger == trigger_code::PICKUP_HOLLOW_AND_MAGAZINE {
                self.open_shop(
                    context,
                    ShopScreen::Transfer,
                    vec![item_id::HOLLOW, item_id::AKS_74U_MAGAZINE],
                    entity_index,
                    effects,
                );
                return;
            }
            if trigger != trigger_code::AWARD_QUEST_ITEMS_127_140 {
                self.open_shop(
                    context,
                    ShopScreen::Transfer,
                    vec![ItemId(trigger.0)],
                    entity_index,
                    effects,
                );
                return;
            }
            self.add_inventory_item(context, item_id::QUEST_ITEM_127, effects);
            self.add_inventory_item(context, item_id::MONEY_100, effects);
            clear_trigger(self);
            return;
        }
        match trigger {
            trigger_code::UNLOCK_MAP_AND_PICKUP_131 => {
                context.flags.insert("map-available".to_owned());
                self.open_shop(
                    context,
                    ShopScreen::Transfer,
                    vec![item_id::QUEST_ITEM_131],
                    entity_index,
                    effects,
                );
            }
            trigger_code::AWARD_QUEST_ITEMS_140_128 => {
                self.add_inventory_item(context, item_id::MONEY_100, effects);
                self.add_inventory_item(context, item_id::QUEST_ITEM_128, effects);
                clear_trigger(self);
            }
            trigger_code::AWARD_127_AND_PICKUP_FLASH => {
                self.add_inventory_item(context, item_id::QUEST_ITEM_127, effects);
                self.open_shop(
                    context,
                    ShopScreen::Transfer,
                    vec![item_id::FLASH],
                    entity_index,
                    effects,
                );
            }
            trigger_code::PICKUP_MILITARY_FIRST_AID_KIT => {
                self.open_shop(
                    context,
                    ShopScreen::Transfer,
                    vec![item_id::MILITARY_FIRST_AID_KIT],
                    entity_index,
                    effects,
                );
            }
            trigger_code::PICKUP_GROZA_OC_14 => {
                self.open_shop(
                    context,
                    ShopScreen::Transfer,
                    vec![item_id::GROZA_OC_14],
                    entity_index,
                    effects,
                );
            }
            trigger_code::PICKUP_FIELD_FIRST_AID_KIT => {
                self.open_shop(
                    context,
                    ShopScreen::Transfer,
                    vec![item_id::FIELD_FIRST_AID_KIT],
                    entity_index,
                    effects,
                );
            }
            trigger_code::UNLOCK_MAP_AND_PICKUP_BATTERY => {
                context.flags.insert("map-available".to_owned());
                self.open_shop(
                    context,
                    ShopScreen::Transfer,
                    vec![item_id::BATTERY, item_id::MILITARY_FIRST_AID_KIT],
                    entity_index,
                    effects,
                );
            }
            trigger_code::PICKUP_AK_47 => {
                self.open_shop(
                    context,
                    ShopScreen::Transfer,
                    vec![item_id::AK_47],
                    entity_index,
                    effects,
                );
            }
            trigger_code::UNLOCK_MAP_ONLY => {
                context.flags.insert("map-available".to_owned());
                clear_trigger(self);
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------
    // Section transitions (World.tryEnterSublevelConnection and the
    // SUBLEVEL_CONNECTION / FINALIZE_SUBLEVEL_CONNECTION mode arms).
    // ------------------------------------------------------------------

    /// `tryEnterAdjacentLevel(byte)`: the death-animation guard plus the
    /// world's own transition test.
    fn try_enter_adjacent_level(&mut self, map: &LevelMap, connection_index: i8) {
        if self.enemies.dying != -1 {
            return;
        }
        self.try_enter_sublevel_connection(map, connection_index);
    }

    /// `tryEnterSublevelConnection(byte)`, including the dead-connection
    /// quirk that records `transitionStartViewpointIndex` before bailing.
    fn try_enter_sublevel_connection(&mut self, map: &LevelMap, connection_index: i8) {
        if !(self.current_section_cleared() || self.enemies.visible_undefeated == 0) {
            return;
        }
        self.transition.start_viewpoint = self.current_connection;
        let section = self.section(map);
        let destination = &section.viewpoints[connection_index as usize];
        self.transition.next_section = destination
            .destination_section_index
            .map(|index| index as i8)
            .unwrap_or(-1);
        if self.transition.next_section < 0 {
            return;
        }
        self.current_connection = destination
            .destination_viewpoint_index
            .map(|index| index as i8)
            .unwrap_or(-1);
        self.transition.source_viewpoint = connection_index;
        self.enter_sublevel_connection_mode(map);
    }

    /// `setWorldMode(SUBLEVEL_CONNECTION)`'s transition-path bookkeeping:
    /// the path scan, `computeTransitionYaw`, and `snapshotCameraPosition`.
    fn enter_sublevel_connection_mode(&mut self, map: &LevelMap) {
        self.mode = PlayMode::SublevelConnection;
        if self.transition.source_viewpoint != self.transition.start_viewpoint {
            let section = &map.sections[self.current_section];
            let start_code = self.transition.start_viewpoint as i32 + 1;
            for path in &section.transition_paths {
                // `(byte)(float - byte)` on the combined endpoint column;
                // Java stores every scanned code, matching or not.
                let endpoint = path.combined_endpoint_code as i32 - start_code;
                self.transition.endpoint_code = endpoint as i8;
                if endpoint == self.transition.source_viewpoint as i32 + 1 {
                    self.transition.control_point = [path.position[0], path.position[2]];
                    let (first, second) = if endpoint - 1 > self.transition.start_viewpoint as i32 {
                        (path.duration_codes[0], path.duration_codes[1])
                    } else {
                        (path.duration_codes[1], path.duration_codes[0])
                    };
                    self.transition.first_leg_duration_millis = (first as i32 * 1000) / 3;
                    self.transition.second_leg_duration_millis = (second as i32 * 1000) / 3;
                    break;
                }
            }
            // The walk target `viewpointRecords[...][endpointCode - 1]`,
            // resolved once — the records cannot change mid-walk.
            let target_index = i32::from(self.transition.endpoint_code) - 1;
            self.transition.walk_target = usize::try_from(target_index)
                .ok()
                .and_then(|index| section.viewpoints.get(index))
                .map(|viewpoint| [viewpoint.position[0], viewpoint.position[2]])
                .unwrap_or(self.transition.control_point);
            // `computeTransitionYaw(start, thirdPersonTransitionByLocation
            // [currentLocationId] == 1)`: the two signed 2D ray angles, with
            // the third-person flag latched as a side effect.
            self.third_person_transition_active =
                crate::locations::THIRD_PERSON_TRANSITION_BY_LOCATION
                    .get(self.current_location.max(0) as usize)
                    .copied()
                    .unwrap_or(false);
            let camera = self.camera_position;
            let anchor = section.anchor;
            let control = self.transition.control_point;
            let start_viewpoint = section
                .viewpoints
                .get(self.transition.start_viewpoint.max(0) as usize)
                .map(|viewpoint| viewpoint.position)
                .unwrap_or([0.0; 3]);
            let target = self.transition.walk_target;
            let first_yaw = angle_between_2d_rays(
                camera[0], camera[2], control[0], control[1], anchor[0], anchor[2],
            ) * f32::from(orientation_sign(
                [anchor[0] - camera[0], anchor[2] - camera[2]],
                [control[0] - camera[0], control[1] - camera[2]],
            ));
            let second_yaw = (180.0
                - angle_between_2d_rays(
                    control[0],
                    control[1],
                    target[0],
                    target[1],
                    start_viewpoint[0],
                    start_viewpoint[2],
                ))
                * f32::from(orientation_sign(
                    [target[0] - control[0], target[1] - control[1]],
                    [
                        start_viewpoint[0] - control[0],
                        start_viewpoint[2] - control[1],
                    ],
                ));
            self.transition.start_yaw_degrees = if first_yaw != 180.0 { first_yaw } else { 0.0 };
            self.transition.end_yaw_degrees = self.transition.start_yaw_degrees + second_yaw;
            self.transition.started_at_millis = self.simulation_time_millis as i32;
            self.transition.last_footstep_pulse = None;
            // snapshotCameraPosition().
            self.transition.saved_camera_position = self.camera_position;
        }
    }

    /// `advanceWorldMode`'s `SUBLEVEL_CONNECTION` arm:
    /// `animateSublevelConnection`'s walk arms and completion test when a
    /// real path is walked, the immediate `finishSublevelConnection()` when
    /// the connection re-enters its own viewpoint.
    fn advance_sublevel_connection(&mut self, map: &LevelMap, effects: &mut FrameEffects) {
        if self.transition.source_viewpoint == self.transition.start_viewpoint {
            self.finish_sublevel_connection(map, effects);
            return;
        }
        let elapsed = self.simulation_time_millis as i32 - self.transition.started_at_millis;
        if elapsed <= SUBLEVEL_CAMERA_TURN_MILLIS {
            // The initial aim-to-path yaw blend: no walk, no footstep.
            return;
        }
        let leg_elapsed = elapsed - SUBLEVEL_CAMERA_TURN_MILLIS;
        if leg_elapsed
            >= self.transition.first_leg_duration_millis
                + self.transition.second_leg_duration_millis
        {
            self.finish_sublevel_connection(map, effects);
            return;
        }
        // The walk arms share one footstep pulse on the per-leg clock: leg 1
        // measures from the blend's end (`index4 = index3`), leg 2 subtracts
        // the first leg's duration before the modulo.
        let second_leg = leg_elapsed > self.transition.first_leg_duration_millis;
        let leg_millis = if second_leg {
            leg_elapsed - self.transition.first_leg_duration_millis
        } else {
            leg_elapsed
        };
        if leg_millis % 800 < 100 {
            // One footstep per recovered pulse window; see
            // `TransitionState::last_footstep_pulse`.
            let pulse = (second_leg, leg_millis / 800);
            if self.transition.last_footstep_pulse != Some(pulse) {
                self.transition.last_footstep_pulse = Some(pulse);
                self.play_sound(effects, "footstep");
            }
        }
    }

    /// `finishSublevelConnection()`: clear the third-person latch, publish
    /// the destination section, reset the active-sublevel state, and enter
    /// FINALIZE — whose `setWorldMode` stops the audio channel.
    fn finish_sublevel_connection(&mut self, map: &LevelMap, effects: &mut FrameEffects) {
        self.third_person_transition_active = false;
        self.current_section = self.transition.next_section.max(0) as usize;
        self.reset_active_sublevel_state(map);
        self.mode = PlayMode::FinalizeSublevelConnection;
        effects.host.push(HostCommand::StopAudio);
    }

    /// `resetActiveSublevelState()`'s data half.
    fn reset_active_sublevel_state(&mut self, map: &LevelMap) {
        for inside in self.connections.inside_aim.iter_mut() {
            *inside = false;
        }
        for inside in self.enemies.inside_aim.iter_mut() {
            *inside = false;
        }
        self.aim.yaw_degrees = 0.0;
        self.aim.pitch_degrees = 0.0;
        self.last_radiation_tick_millis = self.simulation_time_millis as i32;
        self.aim.snap_active = false;
        let section = self.section(map);
        self.connections.needs_no_item = section
            .viewpoints
            .iter()
            .map(|viewpoint| viewpoint.transition_kind == 0)
            .collect();
        self.connections.inside_aim = vec![false; section.viewpoints.len().max(5)];
        self.interactives.inside_aim = vec![
            false;
            self.interactive_trigger_codes[self.current_section]
                .len()
                .max(10)
        ];
        self.enemies.inside_aim = vec![false; 10];
        self.enemies.dying = -1;
    }

    /// `loadSublevelRuntime`'s state half: enemy runtime initialization (with
    /// its tail roll into `updateEnemyRuntime`) followed by
    /// `configureCameraAndAimBounds`.
    fn load_sublevel_runtime(
        &mut self,
        map: &LevelMap,
        context: &mut DialogueContext,
        random: &mut JavaRandom,
        effects: &mut FrameEffects,
    ) {
        let section_index = self.current_section;
        // Standing in a room is what puts it on the PDA map. This is the one
        // place every arrival passes through — a new game, a section walk, a
        // location load and a restore all end here — so it is the one place
        // that needs to say so.
        let location_index = self.current_location.max(0) as usize;
        if let Some(location) = self.visited_by_location.get_mut(location_index) {
            if let Some(visited) = location.get_mut(section_index) {
                *visited = true;
            }
        }
        // Every door this room has is a room the player now knows exists.
        let doors: Vec<usize> = map.sections[section_index]
            .viewpoints
            .iter()
            .filter_map(|viewpoint| viewpoint.destination_section_index)
            .collect();
        if let Some(location) = self.sensed_by_location.get_mut(location_index) {
            for door in doors {
                if let Some(sensed) = location.get_mut(door) {
                    *sensed = true;
                }
            }
        }
        let section = &map.sections[section_index];
        let count = section.enemies.len();
        // `World.enemyMovementCycleMillis` is a static: 2000 from
        // `resetForNewGame`, 500 from `beginEndingCutscene`, and never reset
        // by a section or location load. `enemyDamageWindowActive` is another
        // untouched static: `initializeEnemyRuntime` never clears it, so a
        // window left open by the previous section's fight stays open into
        // the next room until its own enemy walk rewrites it.
        // `aimedEnemyIndex` is likewise only ever written by
        // `acquireEnemyAim`: it boots at 0 and carries whatever value the
        // last PLAYING frame left across every load.
        let movement_cycle_millis = self.enemies.movement_cycle_millis;
        let damage_window_active = self.enemies.damage_window_active;
        let aimed = self.enemies.aimed;
        // `instantiateSublevelRuntime` runs `loadCombatEffectSprites` before
        // this method, and that method's tail is an unconditional
        // `muzzleFlashSprite.setRenderingEnable(false)` on the *same* sprite
        // object -- it is created once and reused for the whole session. The
        // translation is not reset, so the parked sprite keeps the world
        // position of the last shot fired in the previous room.
        let muzzle_flash = MuzzleFlash {
            visible: false,
            position: self.enemies.muzzle_flash.position,
        };
        let target_marker = TargetMarker {
            visible: false,
            ..self.enemies.target_marker
        };
        self.enemies = EncounterState {
            count,
            aimed,
            visible: vec![false; count.max(10)],
            inside_aim: vec![false; count.max(10)],
            direction: vec![ENEMY_SPAWN_STANCE; count.max(10)],
            // A character group composed by `loadEnemyCharacterModel` has
            // never been animated, so it sits at frame 0 until the first
            // `updateEnemyRuntime` roll poses it, and it is switched off by
            // `loadEnemyCharacterModel`'s own `setRenderingEnable(false)`.
            rendering_enabled: vec![false; count.max(10)],
            pose_time_ms: vec![0; count.max(10)],
            cycle_ends_at_millis: vec![
                self.simulation_time_millis as i32 + movement_cycle_millis;
                count.max(10)
            ],
            movement_cycle_millis,
            damage_window_active,
            death_ends_at_millis: vec![self.simulation_time_millis as i32 + 500; count.max(10)],
            yaw_degrees: vec![0.0; count.max(10)],
            min_pitch_degrees: vec![0.0; count.max(10)],
            max_pitch_degrees: vec![0.0; count.max(10)],
            current_positions: section
                .enemies
                .iter()
                .map(|enemy| enemy.position)
                .chain(std::iter::repeat([0.0; 3]))
                .take(count.max(10))
                .collect(),
            // `initializeEnemyRuntime` calls `setEnemyPosition` and then
            // `Group.setTranslation` with the same spawn coordinates, so the
            // array and the node agree exactly once per section -- here.
            node_translations: section
                .enemies
                .iter()
                .map(|enemy| enemy.position)
                .chain(std::iter::repeat([0.0; 3]))
                .take(count.max(10))
                .collect(),
            muzzle_flash,
            target_marker,
            motion_start_positions: vec![[0.0; 3]; count.max(10)],
            weapon_types: section
                .enemies
                .iter()
                .map(|enemy| {
                    crate::items::EnemyArchetype::from_raw(enemy.archetype)
                        .map(enemy_weapon_type)
                        .unwrap_or(0)
                })
                .chain(std::iter::repeat(0))
                .take(count.max(10))
                .collect(),
            variants: section
                .enemies
                .iter()
                .map(|enemy| {
                    // Corpus archetypes are all recovered values; a record
                    // outside the table falls to the unarmed tutorial tier
                    // exactly as the raw tables treated it.
                    crate::items::EnemyArchetype::from_raw(enemy.archetype)
                        .unwrap_or(crate::items::EnemyArchetype::PistolBandit)
                })
                .chain(std::iter::repeat(
                    crate::items::EnemyArchetype::PistolBandit,
                ))
                .take(count.max(10))
                .collect(),
            // Wounds do not survive a section load: the recovered runtime
            // rebuilds its whole encounter table here.
            damage_taken: vec![0; count.max(10)],
            ..EncounterState::empty()
        };
        self.connections.needs_no_item = section
            .viewpoints
            .iter()
            .map(|viewpoint| viewpoint.transition_kind == 0)
            .collect();
        self.connections.inside_aim = vec![false; section.viewpoints.len().max(5)];
        self.connections.yaw_degrees = vec![0.0; section.viewpoints.len().max(5)];
        self.connections.min_pitch_degrees = vec![0.0; section.viewpoints.len().max(5)];
        self.connections.max_pitch_degrees = vec![0.0; section.viewpoints.len().max(5)];
        let interactive_count = self.interactive_trigger_codes[section_index].len();
        self.interactives.inside_aim = vec![false; interactive_count.max(10)];
        self.interactives.yaw_degrees = vec![0.0; interactive_count.max(10)];
        self.interactives.yaw_half_width_degrees = vec![5.0; interactive_count.max(10)];
        self.interactives.min_pitch_degrees = vec![0.0; interactive_count.max(10)];
        self.interactives.max_pitch_degrees = vec![0.0; interactive_count.max(10)];

        // `loadSublevelRuntime` is where `worldUnloaded` drops: a drawable
        // world exists again from here on.
        self.world_unloaded = false;

        if count == 0 {
            self.award_level_completion_items(context, effects);
        }
        // initializeEnemyRuntime tail-calls updateEnemyVisibility, whose last
        // line is the first updateEnemyRuntime roll — before the camera and
        // aim bounds are configured, exactly as in the original.
        let ending = context.flags.contains("ending-cutscene-active");
        self.update_enemy_visibility(map, ending);
        self.update_enemy_runtime(map, context, random, effects);

        self.configure_camera_and_aim_bounds(map);
    }

    /// `advanceWorldMode` `FINALIZE_SUBLEVEL_CONNECTION` arm, including the
    /// recovered ending trigger: arriving at the last location's section 6
    /// through arrival viewpoint 0 begins the ending cutscene.
    fn finalize_sublevel_connection(
        &mut self,
        map: &LevelMap,
        context: &mut DialogueContext,
        random: &mut JavaRandom,
        effects: &mut FrameEffects,
    ) {
        self.load_sublevel_runtime(map, context, random, effects);
        self.mode = PlayMode::Playing;
        effects.game.push(GameEvent::SectionEntered {
            section: self.current_section,
        });
        if self.current_location == crate::locations::LOCATION_COUNT as i32 - 1
            && self.current_section == 6
            && self.current_connection == 0
        {
            self.begin_ending_cutscene(context, effects);
        }
    }

    /// `World.beginEndingCutscene()`'s state half: Kobold's phase moves to 2,
    /// his finale conversation opens synchronously, the enemy movement cycle
    /// accelerates to 500 ms, and the cutscene clock starts. The third-person
    /// tableau setup is presentation.
    fn begin_ending_cutscene(&mut self, context: &mut DialogueContext, effects: &mut FrameEffects) {
        context.dialogue_phases.insert(
            stalker_content::DialogueId::new("kobold").expect("ledger dialogue IDs are stable"),
            2,
        );
        // `beginDialogue(KOBOLD, 0)`: entity index 0 is recorded for the
        // trigger clear even though section 6 has no interactives.
        self.mode = PlayMode::Dialogue;
        self.active_dialogue_interactive = Some(0);
        effects.begin_dialogue_speaker = Some(19);
        self.enemies.movement_cycle_millis = 500;
        self.ending.cutscene_started_at_millis = self.simulation_time_millis as i32;
    }

    /// `updateCameraAndEndingCutscene()`'s campaign-state half for ordinary
    /// play frames: the two timed cutscene phases and the Ghost handoff. The
    /// camera/tableau motion is presentation and lives with the renderer.
    fn update_ending_cutscene(
        &mut self,
        context: &mut DialogueContext,
        effects: &mut FrameEffects,
    ) {
        let cutscene_active = context.flags.contains("ending-cutscene-active");
        if cutscene_active && !self.ending.second_phase {
            let elapsed =
                self.simulation_time_millis as i32 - self.ending.cutscene_started_at_millis;
            if elapsed > 6_000 {
                self.ending.second_phase_started_at_millis = self.simulation_time_millis as i32;
                self.ending.second_phase = true;
            }
            return;
        }
        if !self.ending.second_phase {
            return;
        }
        let elapsed =
            self.simulation_time_millis as i32 - self.ending.second_phase_started_at_millis;
        if elapsed > 3_750 {
            context.flags.remove("ending-cutscene-active");
            // `beginDialogue(GHOST, 0)`.
            self.mode = PlayMode::Dialogue;
            self.active_dialogue_interactive = Some(0);
            effects.begin_dialogue_speaker = Some(20);
            self.ending.second_phase = false;
        }
    }

    // ------------------------------------------------------------------
    // Map travel (GameState.isMapLocationAvailable / enterMapTravelScreen /
    // commitMapTravelSelection / handleMapTravelInput and the WORLD_MAP
    // mode's marker animation).
    // ------------------------------------------------------------------

    /// `enterMapTravelScreen()`.
    pub(crate) fn enter_map_travel_screen(&mut self, context: &mut DialogueContext) {
        self.map_return_mode = self.mode;
        self.mode = PlayMode::WorldMap;
        self.commit_map_travel_selection(context);
        if let Some(destination) = self.map_continuation_destination {
            if is_map_location_available(
                context,
                self.current_location,
                destination,
                self.ambush_resident(),
            ) {
                self.selected_location = destination;
            }
        }
    }

    /// `commitMapTravelSelection()`.
    ///
    /// Runs on *arrival*, not on departure: it fires the moment the map
    /// opens, with `currentLocationId` already moved to wherever the last
    /// journey ended, so the mission rewards below are paid for the location
    /// the player has just reached — and are paid **again on every map open**
    /// while standing there with the map available, the preserved farmable
    /// quirk. The whole reward and closing half is gated on `mapAvailable`.
    fn commit_map_travel_selection(&mut self, context: &mut DialogueContext) {
        self.selected_location = self.current_location;
        if !context.flags.contains("map-available") {
            return;
        }
        let current = self.current_location;
        let name = crate::locations::location_name(current);
        let repeatable = crate::locations::CAMP_LOCATIONS.contains(&current);
        if repeatable {
            context.repeatable_locations.insert(name.clone());
            context.closed_locations.remove(&name);
        } else {
            context.repeatable_locations.remove(&name);
            context.closed_locations.insert(name);
        }
        let mut phase = |dialogue: &str, value: i32| {
            context.dialogue_phases.insert(
                stalker_content::DialogueId::new(dialogue).expect("ledger dialogue IDs are stable"),
                value,
            );
        };
        let order = crate::locations::MAP_LOCATION_ORDER;
        let mut experience = 0i32;
        if current == i32::from(order[0]) {
            phase("rusty", 3);
            experience = 20;
        }
        if current == i32::from(order[1]) {
            phase("rusty", 5);
            experience = 90;
        }
        if current == i32::from(order[2]) {
            phase("galosh", 1);
            experience = 40;
        }
        if current == i32::from(order[3]) {
            experience = 110;
        }
        if current == i32::from(order[5]) {
            phase("muzzle", 2);
            experience = 25;
        }
        if current == i32::from(order[6]) {
            phase("parent", 2);
            experience = 155;
        }
        if current == i32::from(order[7]) {
            experience = 250;
        }
        if current == i32::from(order[9]) {
            phase("parent", 4);
            experience = 32;
        }
        if current == i32::from(order[10]) {
            phase("belomor", 2);
            experience = 135;
        }
        if current == i32::from(order[11]) {
            phase("hose", 2);
            experience = 330;
        }
        if current == i32::from(order[12]) {
            experience = 375;
        }
        if experience != 0 {
            // The recovered commit pays this location's mission reward on
            // every map open while the map is available — the farmable
            // quirk the strict oracle keeps. The shipped policy records
            // the payment and pays each quest exactly once.
            let paid = mission_reward_paid_flag(current);
            if !self.single_mission_rewards || context.flags.insert(paid) {
                let total = attribute(context, "experience").wrapping_add(experience);
                set_attribute(context, "experience", total);
            }
        }
    }

    /// `handleMapTravelInput()`'s three arms, in the recovered order. The
    /// confirm arm additionally makes the journey's one ambush decision —
    /// the roll happens at the button, and its whole result is stored as
    /// [`Self::ambush`] before any travel frame advances.
    fn handle_map_travel_input(
        &mut self,
        context: &mut DialogueContext,
        input: &FrameInput,
        now_milliseconds: i64,
        random: &mut JavaRandom,
        effects: &mut FrameEffects,
    ) {
        // Confirm: right soft key, fire, or digit 5 — ignored entirely while
        // the marker is moving.
        if input.fire || input.open_map {
            if self.travel.active {
                return;
            }
            // Mid-route after a cleared ambush the marker stands at the
            // stored fractional pixel, not at any location: confirming the
            // origin is then a real journey back the way they came, not the
            // recovered map close — the standalone ambush room is nowhere to
            // stay.
            if self.selected_location == self.current_location
                && !self.world_unloaded
                && self.map_position_override.is_none()
            {
                self.mode = self.map_return_mode;
                effects.unpause = true;
                return;
            }
            // Over an unloaded world — the retail continue route — the
            // current location falls through here: it is always available,
            // so confirming it starts a zero-length journey whose completion
            // saves and reloads the whole location. Preserved quirk.
            if !is_map_location_available(
                context,
                self.current_location,
                self.selected_location,
                self.ambush_resident(),
            ) {
                return;
            }
            // startMapTravelAnimation: the wall clock, not the frozen
            // simulation clock.
            self.travel.started_at_millis = now_milliseconds;
            self.travel.start_location = self.current_location as i8;
            self.travel.start_position = self.map_position_override;
            self.travel.active = true;
            self.map_travel_origin_section = self.current_section as i8;
            // One journey, one ambush decision, made here at the button. A
            // stale plan cannot outlive its journey; the roads that never
            // roll are the continuation from a cleared ambush's fractional
            // point (its non-location start is the cooldown), the recovered
            // zero-length reload-in-place, and both exits of the mandatory
            // opening tutorial.
            self.ambush = None;
            let continuation = self.travel.start_position.is_some();
            // A real-location departure cannot belong to an older ambush.
            // A continuation from the fractional route point deliberately
            // keeps its parked origin until that leg chooses where to land.
            if !continuation {
                self.encounter_origin = None;
            }
            let tutorial_exit = self.current_location == 0
                && matches!(self.current_section, 0 | 1)
                && self.selected_location == 1;
            if self.random_encounters
                && !continuation
                && self.selected_location != self.current_location
                && !tutorial_exit
            {
                // The ambush tables are data the recovered set simply
                // lacks, so a JAR session never rolls one whatever the
                // policy flag says.
                let data = std::sync::Arc::clone(&self.data);
                if let Some(tables) = data.encounters() {
                    self.ambush = crate::encounter::plan(
                        tables,
                        self.current_location,
                        self.previous_location,
                        self.selected_location,
                        crate::encounter::MAX_ENCOUNTER_ENEMIES,
                        random,
                    );
                    if self.ambush.is_some() {
                        self.remember_encounter_origin(context);
                    }
                }
            }
            self.previous_location = self.current_location;
            self.current_location = self.selected_location;
            return;
        }

        if input.map_next {
            // The next available location, wrapping past 16 to 1; the inner
            // arm resets to 0 at 16 so the scan can reach location 0 from
            // the top even though the forward wrap never starts there.
            if has_alternative_map_location(context, self.current_location, self.ambush_resident())
            {
                loop {
                    self.selected_location += 1;
                    if self.selected_location > crate::locations::LOCATION_COUNT as i32 - 1 {
                        self.selected_location = 1;
                    }
                    if is_map_location_available(
                        context,
                        self.current_location,
                        self.selected_location,
                        self.ambush_resident(),
                    ) {
                        break;
                    } else if self.selected_location == crate::locations::LOCATION_COUNT as i32 - 1
                    {
                        self.selected_location = 0;
                    }
                }
            }
        }

        if input.map_previous {
            // The previous available location. Its floor is 0 only when the
            // player stands at the crash site, and the scan then breaks on
            // reaching 0 whether or not it is available.
            let at_start_location = self.current_location == 0;
            if has_alternative_map_location(context, self.current_location, self.ambush_resident())
            {
                loop {
                    self.selected_location -= 1;
                    if self.selected_location < if at_start_location { 0 } else { 1 } {
                        self.selected_location = crate::locations::LOCATION_COUNT as i32 - 1;
                    }
                    if at_start_location && self.selected_location == 0 {
                        break;
                    }
                    if is_map_location_available(
                        context,
                        self.current_location,
                        self.selected_location,
                        self.ambush_resident(),
                    ) {
                        break;
                    }
                }
            }
        }
    }

    /// `Hud.drawMapTravelMarker`'s completion half: the map paint at the end
    /// of a WORLD_MAP frame detects the marker's arrival on the wall clock.
    /// The duration is `1000 * pixelDistance / 30`, and the *current*
    /// selection supplies the endpoint — moving the selection mid-journey
    /// changes the remaining duration, exactly as the original recomputes it
    /// every paint.
    fn detect_travel_completion(
        &mut self,
        now_milliseconds: i64,
        map_positions: Option<&[[i32; 2]; crate::locations::LOCATION_COUNT]>,
    ) {
        if self.mode != PlayMode::WorldMap || !self.travel.active {
            return;
        }
        let elapsed = now_milliseconds.wrapping_sub(self.travel.started_at_millis) as i32;
        let duration = map_positions
            .map(|positions| {
                let start = self
                    .travel
                    .start_position
                    .unwrap_or_else(|| positions[self.travel.start_location.max(0) as usize]);
                let end = positions[self.selected_location.max(0) as usize];
                let dx = end[0] - start[0];
                let dy = end[1] - start[1];
                let distance = ((dx * dx + dy * dy) as f64).sqrt() as i32;
                1000 * distance / 30
            })
            .unwrap_or(0);
        if let (Some(positions), Some(route)) = (
            map_positions,
            self.ambush
                .as_ref()
                .filter(|plan| !plan.resident)
                .map(|plan| plan.route),
        ) {
            if duration > 0
                && elapsed.saturating_mul(1_000) >= duration * i32::from(route.fraction_per_mille)
            {
                // The plan owns the road: the marker pixel, the borrowed
                // origin id, and the protected continuation all come from
                // the route rolled at the confirm, so a save, a reload, and
                // the post-combat map land on the same point.
                self.map_position_override = route.map_position(positions);
                self.map_continuation_destination = Some(route.destination_location);
                self.current_location = route.origin_location;
                self.travel.active = false;
                self.travel.start_location = -1;
                self.travel.start_position = None;
                self.travel.complete_pending = false;
                self.mode = PlayMode::LoadRequested;
                return;
            }
        }
        if elapsed > duration || duration <= 0 {
            self.travel.active = false;
            self.travel.complete_pending = true;
            self.travel.start_location = -1;
            self.travel.start_position = None;
            self.map_position_override = None;
            self.map_continuation_destination = None;
            // A plan that never boarded dies with its journey. The fraction
            // always fires before arrival, so this is pure self-healing for
            // a state restored out of thin air.
            self.ambush = None;
        }
    }

    /// `loadLocation`'s campaign-state half over the freshly built shared
    /// level construction, mid-campaign (no `resetForNewGame`).
    ///
    /// `resetLocationRuntimeState` is the recovered surprise: an ordinary
    /// location load drops the map (`mapAvailable = false`), wipes the five
    /// quest slots, and resets the defeated table — while the per-location
    /// cleared table persists. The accepted encounter-origin snapshot is the
    /// one exception: a road interruption resumes, rather than reloads, the
    /// departed location when the player retreats to it.
    pub(crate) fn relocate(
        &mut self,
        map: &LevelMap,
        location: i32,
        context: &mut DialogueContext,
        random: &mut JavaRandom,
        effects: &mut FrameEffects,
    ) {
        self.current_location = location;
        // Loading the standalone encounter keeps its parked origin. The next
        // ordinary location load consumes that snapshot: a retreat restores
        // it, while continuing elsewhere discards it and takes the recovered
        // reset path below.
        let restored_origin = if self.ambush.is_none() {
            self.encounter_origin
                .take()
                .filter(|origin| origin.location == location)
        } else {
            None
        };
        if let Some(origin) = restored_origin {
            self.loot_body_by_section = origin.loot_body_by_section;
            self.defeated = origin.defeated;
            self.interactive_trigger_codes = origin.interactive_trigger_codes;
            self.clear_reward_items = origin.clear_reward_items;
            self.current_section = origin.section;
            self.current_connection = origin.connection;
            context.quest_items = origin.quest_items;
            if origin.map_available {
                context.flags.insert("map-available".to_owned());
            } else {
                context.flags.remove("map-available");
            }
        } else {
            self.loot_body_by_section = vec![None; map.sections.len()];
            // resetLocationRuntimeState.
            context.flags.remove("map-available");
            context.quest_items.clear();
            self.defeated = map
                .sections
                .iter()
                .map(|section| vec![false; section.enemies.len()])
                .collect();
            // parseLevel rebuilds the interactive trigger and reward tables
            // and republishes the level's own arrival section and viewpoint.
            self.interactive_trigger_codes = map
                .sections
                .iter()
                .map(|section| {
                    section
                        .instances
                        .iter()
                        .filter(|instance| {
                            instance.kind == stalker_scene::LevelInstanceKind::Interactive
                        })
                        .map(|instance| TriggerCode(i16::from(instance.state.unwrap_or(0))))
                        .collect()
                })
                .collect();
            self.clear_reward_items = map
                .sections
                .iter()
                .map(|section| {
                    section
                        .indices
                        .iter()
                        .map(|reward| ItemId(i16::from(*reward)))
                        .collect()
                })
                .collect();
            self.current_section = map.initial_section_index.unwrap_or(0);
            self.current_connection = map.initial_viewpoint_index.unwrap_or(0) as i8;
        }
        self.interactive_visual_bounds.clear();
        // resetActiveSublevelState's aim and radiation baselines. The
        // recovered reset zeroes the aim and drops the snap flag but
        // **preserves** `aimSnapStartedAtMillis` and the snap start pose:
        // the stale timestamp makes the first snap episode after a load
        // spend one frame expiring it before re-latching, and the campaign
        // oracle proved that one-frame phase is observable in the snap
        // interpolation whenever an enemy moves mid-snap.
        self.aim.yaw_degrees = 0.0;
        self.aim.pitch_degrees = 0.0;
        self.aim.snap_active = false;
        self.last_radiation_tick_millis = self.simulation_time_millis as i32;
        self.transition = TransitionState::default();
        self.active_dialogue_interactive = None;
        self.load_sublevel_runtime(map, context, random, effects);
        // `advanceWorldMode`'s LOAD_LOCATION tail: `PLAYING` unless the
        // fresh campaign's opening narrative is still pending.
        self.mode = if self.opening_narrative_pending {
            PlayMode::OpeningNarrative
        } else {
            PlayMode::Playing
        };
        effects.game.push(GameEvent::SectionEntered {
            section: self.current_section,
        });
    }

    /// `finishSublevelConnection`'s exact tail for the placement diagnostic:
    /// publish the destination section and arrival viewpoint, reset the
    /// active-sublevel state, and leave the world finalizing so the next
    /// ordinary frame runs the production loader.
    pub(crate) fn enter_section_diagnostic(
        &mut self,
        map: &LevelMap,
        section: usize,
        viewpoint: usize,
    ) {
        self.transition.next_section = section as i8;
        self.current_connection = viewpoint as i8;
        self.current_section = section;
        self.reset_active_sublevel_state(map);
        self.mode = PlayMode::FinalizeSublevelConnection;
    }

    /// The kobold finale jump: `travel_to_location` without the map screen.
    /// The closed/repeatable bookkeeping for the target runs at departure,
    /// exactly as the recovered KOBOLD phase-1 arm computes it inline, and
    /// the world is left asking to load (`LOAD_REQUESTED`); no save is
    /// written on this path.
    pub(crate) fn travel_directly_to(&mut self, context: &mut DialogueContext, location: i32) {
        self.map_travel_origin_section = self.current_section as i8;
        self.previous_location = self.current_location;
        self.current_location = location;
        let name = crate::locations::location_name(location);
        let repeatable = crate::locations::CAMP_LOCATIONS.contains(&location);
        if repeatable {
            context.repeatable_locations.insert(name.clone());
            context.closed_locations.remove(&name);
        } else {
            context.repeatable_locations.remove(&name);
            context.closed_locations.insert(name);
        }
        self.mode = PlayMode::LoadRequested;
    }

    /// The retail continue route (`ResourceAction.LOAD_SAVED_GAME`):
    /// `loadGame()` restores the record's fields onto boot statics, then
    /// `enterMapTravelScreen()` opens the world map over an *unloaded* world.
    /// Everything the record does not carry stays at its boot value — the
    /// per-location cleared table, the quest slots, the map and radio flags,
    /// and the anti-radiation charge are all lost, exactly as the original
    /// loses them.
    ///
    /// `saved` is the gameplay state the engine save captured at the frame
    /// the reference wrote its record (the travel-completion save).
    pub(crate) fn continue_saved_game(
        map: &LevelMap,
        rig: crate::CharacterRig,
        context: &mut DialogueContext,
        saved: &GameplayState,
    ) -> Self {
        let mut state = Self {
            mode: PlayMode::Playing,
            data: std::sync::Arc::clone(&saved.data),
            timed_mode_deadline_millis: 0,
            simulation_time_millis: 0,
            last_wall_clock_millis: 0,
            frame_delta_millis: 0,
            // `World.currentSublevelId` / `currentConnectionIndex` boot
            // statics; `parseLevel` has not run, so the per-section tables
            // are empty until the confirm reloads the location.
            current_section: 0,
            current_connection: 0,
            camera_position: [0.0; 3],
            base_camera_yaw_degrees: 0,
            player: PlayerCombat {
                current_health: saved.player.current_health,
                maximum_health: saved.player.maximum_health,
                weapon_ammo_by_slot: saved.player.weapon_ammo_by_slot,
                current_weapon_slot: saved.player.current_weapon_slot,
                previous_weapon_slot: saved.player.current_weapon_slot,
                weapon_accuracy_percent: saved.player.weapon_accuracy_percent,
                bullet_defense_percent: saved.player.bullet_defense_percent,
                anomaly_defense_percent: saved.player.anomaly_defense_percent,
                radiation_defense_percent: saved.player.radiation_defense_percent,
                maximum_carry_weight_tenths: saved.player.maximum_carry_weight_tenths,
                attribute_upgrade_counts: saved.player.attribute_upgrade_counts,
                artifact_accuracy_delta: saved.player.artifact_accuracy_delta,
                equipped_item_instance_ids_by_slot: saved.player.equipped_item_instance_ids_by_slot,
                ..PlayerCombat::new_game()
            },
            aim: AimState::default(),
            enemies: EncounterState {
                // `World.aimedEnemyIndex` boots at 0; the -100 refusal
                // sentinel is only ever written by `acquireEnemyAim`, which
                // has not run yet.
                aimed: 0,
                ..EncounterState::empty()
            },
            connections: ConnectionState::default(),
            interactives: InteractiveState::default(),
            interactive_visual_bounds: Vec::new(),
            player_weapon_disabled: false,
            map_disabled: false,
            transition: TransitionState::default(),
            interactive_trigger_codes: vec![Vec::new(); map.sections.len()],
            clear_reward_items: vec![Vec::new(); map.sections.len()],
            cleared_by_location: vec![vec![false; MAX_SECTIONS]; crate::locations::LOCATION_COUNT],
            visited_by_location: vec![vec![false; MAX_SECTIONS]; crate::locations::LOCATION_COUNT],
            sensed_by_location: vec![vec![false; MAX_SECTIONS]; crate::locations::LOCATION_COUNT],
            defeated: vec![Vec::new(); map.sections.len()],
            last_radiation_tick_millis: 0,
            radiation_damage_active: false,
            current_location: saved.current_location,
            selected_location: saved.current_location,
            map_return_mode: PlayMode::Playing,
            map_travel_origin_section: 0,
            previous_location: previous_location_default(),
            map_position_override: saved.map_position_override,
            map_continuation_destination: saved.map_continuation_destination,
            // The one plan travels whole. A record written mid-ambush keeps
            // its resident room addressable on the continue map (the spent
            // origin stays delisted); the next confirm starts a fresh
            // journey and retires it.
            ambush: saved.ambush.clone(),
            encounter_origin: saved.encounter_origin.clone(),
            random_encounters: saved.random_encounters,
            // The record restores over an unloaded world; the reward tables
            // are rebuilt empty until the confirm reloads the location, so no
            // corpse has anything left to give.
            loot_body_by_section: vec![None; map.sections.len()],
            travel: TravelState {
                active: false,
                started_at_millis: 0,
                // `Hud.mapTravelStartLocation` is the one Hud field in the
                // record.
                start_location: saved.travel.start_location,
                start_position: saved.travel.start_position,
                complete_pending: false,
            },
            ending: EndingState::default(),
            active_dialogue_interactive: None,
            slot_accurate_item_selection: saved.slot_accurate_item_selection,
            weapon_recoil_active: false,
            weapon_recoil_started_at_millis: 0,
            weapon_recoil_shot: 0,
            modern_reload_flow: saved.modern_reload_flow,
            auto_reload: saved.auto_reload,
            auto_pickup: saved.auto_pickup,
            derived_accuracy_stats: saved.derived_accuracy_stats,
            modern_armor_stats: saved.modern_armor_stats,
            single_mission_rewards: saved.single_mission_rewards,
            item_notifications: saved.item_notifications,
            preserve_shop_selection: saved.preserve_shop_selection,
            counterparty_first_shop: saved.counterparty_first_shop,
            safe_transfer_pickups: saved.safe_transfer_pickups,
            corpse_clear_rewards: saved.corpse_clear_rewards,
            aim_assist: saved.aim_assist,
            shop: None,
            world_unloaded: true,
            third_person_transition_active: false,
            // `openingNarrativePending` is only ever raised by
            // `resetForNewGame`; the continue route boots without it.
            opening_narrative_pending: false,
            rig,
        };
        // `loadGame` re-runs `selectWeaponSlot(currentWeaponSlot)` on the
        // restored slot, so a continued game starts with a weapon switch in
        // flight, exactly like a new one.
        state.select_weapon_slot(saved.player.current_weapon_slot);
        // `enterMapTravelScreen()`: the WORLD_MAP mode plus the arrival
        // commit — which pays nothing here because the map flag is a boot
        // static the record never carries.
        state.enter_map_travel_screen(context);
        state
    }

    // ------------------------------------------------------------------
    // Aim geometry: closed-form equivalents of the recovered trigonometry.
    // ------------------------------------------------------------------

    /// Installs target bounds derived from the shared renderer's posed
    /// character geometry. Ordinary interactives and hosts without assembled
    /// geometry retain the recovered placement-point target.
    pub(crate) fn configure_interactive_visual_bounds(
        &mut self,
        map: &LevelMap,
        bounds: Vec<Vec<Option<Bounds>>>,
    ) {
        self.interactive_visual_bounds = bounds;
        self.compute_interactive_aim_bounds(map);
    }

    /// `configureCameraAndAimBounds(byte, byte)`'s data half.
    fn configure_camera_and_aim_bounds(&mut self, map: &LevelMap) {
        let section = &map.sections[self.current_section];
        let connection = self.current_connection.max(0) as usize;
        let Some(viewpoint) = section.viewpoints.get(connection) else {
            return;
        };
        self.camera_position = viewpoint.position;
        let camera = self.camera_position;
        let anchor = section.anchor;
        // The probe ray points ten units toward negative Z from the camera,
        // so its difference vector is exactly [0, -10].
        let sign = orientation_sign([0.0, -10.0], [anchor[0] - camera[0], anchor[2] - camera[2]]);
        let facing = section_facing_yaw(camera, anchor);
        self.base_camera_yaw_degrees = sign as i32 * (facing as i32);

        for index in 0..section.viewpoints.len() {
            self.compute_connection_aim_bounds(map, index);
        }
        for index in 0..section.enemies.len() {
            let stance = self.enemies.direction[index];
            self.compute_enemy_aim_bounds(map, index as i8, stance);
        }
        self.compute_interactive_aim_bounds(map);
    }

    /// This frame's kick as `(pitch, yaw)` degrees.
    ///
    /// Zero while the player has the setting off, and outside the rise.
    /// The shape is the weapon's own pattern step; the ramp across the rise
    /// is the recovered `(6.0 * elapsed) / 200.0` curve — note the
    /// parenthesisation, never `6.0 * (elapsed / 200.0)` — normalised so the
    /// step is reached at the top of it, three degrees at 100 ms. The
    /// recovered camera then rolled that same ramp back down and returned
    /// exactly to the aim, so a burst left the player pointing where they
    /// started.
    ///
    /// This port keeps the rise and drops the return: at the top of the ramp
    /// [`Self::settle_weapon_recoil`] folds the offset into the aim itself,
    /// so the shot has actually moved the gun and the player pulls back down.
    /// The camera never jumps, because the fold adds exactly what the offset
    /// stops contributing.
    pub fn weapon_recoil_offset(&self) -> (f32, f32) {
        if !self.recoil_active() || !self.weapon_recoil_active {
            return (0.0, 0.0);
        }
        let elapsed = self.simulation_time_millis as i32 - self.weapon_recoil_started_at_millis;
        if !(0..=WEAPON_RECOIL_RISE_MILLIS).contains(&elapsed) {
            return (0.0, 0.0);
        }
        // The recovered ramp reaches three degrees at the top of the rise;
        // dividing by that turns it into the 0..1 progress the step scales.
        let progress = ((6.0 * elapsed as f32) / 200.0) / 3.0;
        let (pitch, yaw) = self.weapon_recoil_step();
        (pitch * progress, yaw * progress)
    }

    /// The step of the current weapon's pattern this shot lands on.
    fn weapon_recoil_step(&self) -> (f32, f32) {
        let pattern = self.data.weapon_recoil(self.player.current_weapon_slot);
        if pattern.is_empty() || self.weapon_recoil_shot == 0 {
            return (0.0, 0.0);
        }
        pattern[(self.weapon_recoil_shot as usize - 1) % pattern.len()]
    }

    /// Folds a finished kick into the aim and closes the window.
    ///
    /// Both halves happen together on purpose: the offset the camera loses is
    /// exactly the aim it gains, so the frame the recoil settles on is
    /// visually identical to the one before it.
    fn settle_weapon_recoil(&mut self, map: &LevelMap) {
        if !self.weapon_recoil_active
            || self.simulation_time_millis as i32 - self.weapon_recoil_started_at_millis
                <= WEAPON_RECOIL_RISE_MILLIS
        {
            return;
        }
        self.fold_weapon_recoil_into_aim(map);
    }

    /// Folds the current kick into the aim now, whatever the rise has
    /// reached. Firing again mid-rise takes this path: a burst is a *sum* of
    /// its pattern steps, so a shot that has not finished rising still owes
    /// the aim its step — dropping it would make fast fire recoil less than
    /// slow fire, which is exactly backwards.
    fn fold_weapon_recoil_into_aim(&mut self, map: &LevelMap) {
        let (pitch, yaw) = if self.recoil_active() {
            self.weapon_recoil_step()
        } else {
            (0.0, 0.0)
        };
        self.weapon_recoil_active = false;
        if pitch == 0.0 && yaw == 0.0 {
            return;
        }
        // Through the recovered clamps, so a kick can never point the aim
        // somewhere the player could not have aimed themselves.
        self.aim.pitch_degrees = (self.aim.pitch_degrees + pitch).clamp(-50.0, 50.0);
        self.aim.yaw_degrees = self.clamp_aim_yaw(map, self.aim.yaw_degrees + yaw);
    }

    /// `computeEnemyAimBounds(byte, byte, byte)`.
    fn compute_enemy_aim_bounds(&mut self, map: &LevelMap, enemy_index: i8, stance: i8) {
        let section = &map.sections[self.current_section];
        let record = &section.enemies[enemy_index as usize];
        let camera = self.camera_position;
        let anchor = section.anchor;
        let eye_height = camera[1] - 1.6;
        self.aim.uses_low_target = stance == 0 || stance == 4;
        let ground = record.position[1];
        let high_target_y = ground
            + if self.aim.uses_low_target {
                1.099_999_9
            } else {
                1.8
            };
        let low_target_y = if self.aim.uses_low_target {
            ground
        } else {
            ground + 0.9
        };
        let (spawn_x, spawn_z) = match stance {
            0 | 1 => (
                record.alternate_positions[0][0],
                record.alternate_positions[0][2],
            ),
            2 => (record.position[0], record.position[2]),
            3 | 4 => (
                record.alternate_positions[1][0],
                record.alternate_positions[1][2],
            ),
            _ => (0.0, 0.0),
        };
        let index = enemy_index as usize;
        let yaw =
            angle_between_2d_rays(camera[0], camera[2], spawn_x, spawn_z, anchor[0], anchor[2]);
        let sign = orientation_sign(
            [anchor[0] - camera[0], anchor[2] - camera[2]],
            [spawn_x - camera[0], spawn_z - camera[2]],
        );
        self.enemies.yaw_degrees[index] = yaw * sign as f32;
        let (max_pitch, min_pitch) = pitch_window(
            camera,
            eye_height,
            [spawn_x, high_target_y, spawn_z],
            [spawn_x, low_target_y, spawn_z],
            high_target_y <= camera[1],
        );
        self.enemies.max_pitch_degrees[index] = max_pitch;
        self.enemies.min_pitch_degrees[index] = min_pitch;
    }

    /// `computeConnectionAimBounds(byte, byte)`.
    fn compute_connection_aim_bounds(&mut self, map: &LevelMap, connection_index: usize) {
        let section = &map.sections[self.current_section];
        let viewpoint = &section.viewpoints[connection_index];
        let camera = self.camera_position;
        let anchor = section.anchor;
        let eye_height = camera[1] - 1.6;
        let high_target_y = viewpoint.position[1] + 0.4;
        let low_target_y = high_target_y - 2.0;
        let yaw = angle_between_2d_rays(
            camera[0],
            camera[2],
            viewpoint.position[0],
            viewpoint.position[2],
            anchor[0],
            anchor[2],
        );
        let sign = orientation_sign(
            [anchor[0] - camera[0], anchor[2] - camera[2]],
            [
                viewpoint.position[0] - camera[0],
                viewpoint.position[2] - camera[2],
            ],
        );
        self.connections.yaw_degrees[connection_index] = yaw * sign as f32;
        if viewpoint.destination_section_index.is_none() {
            self.connections.yaw_degrees[connection_index] = DEGENERATE_ANGLE;
        }
        let (max_pitch, min_pitch) = pitch_window(
            camera,
            eye_height,
            [viewpoint.position[0], high_target_y, viewpoint.position[2]],
            [viewpoint.position[0], low_target_y, viewpoint.position[2]],
            high_target_y <= camera[1],
        );
        self.connections.max_pitch_degrees[connection_index] = max_pitch;
        self.connections.min_pitch_degrees[connection_index] = min_pitch;
    }

    /// `computeInteractiveAimBounds(byte, byte)` for every interactive of the
    /// current section. Note the negation sense is the *opposite* of the
    /// connection variant: it negates when the camera is at or below the high
    /// target.
    pub(crate) fn compute_interactive_aim_bounds(&mut self, map: &LevelMap) {
        let section = &map.sections[self.current_section];
        let camera = self.camera_position;
        let anchor = section.anchor;
        let eye_height = camera[1] - 1.6;
        let interactives = section
            .instances
            .iter()
            .filter(|instance| instance.kind == stalker_scene::LevelInstanceKind::Interactive)
            .collect::<Vec<_>>();
        for (index, instance) in interactives.iter().enumerate() {
            // A dead speaker's body lies at the corpse spot, not the seat:
            // its window is the spoils shape around the same position the
            // presenter draws the body at, so the hitbox is the model.
            let code = self
                .interactive_trigger_codes
                .get(self.current_section)
                .and_then(|codes| codes.get(index))
                .copied()
                .unwrap_or(trigger_code::NONE);
            if trigger_code::is_speaker_body_code(code) {
                let body = speaker_corpse_position(section, instance.position);
                let yaw = angle_between_2d_rays(
                    camera[0], camera[2], body[0], body[2], anchor[0], anchor[2],
                ) * orientation_sign(
                    [anchor[0] - camera[0], anchor[2] - camera[2]],
                    [body[0] - camera[0], body[2] - camera[2]],
                ) as f32;
                let (max_pitch, min_pitch) = pitch_window(
                    camera,
                    camera[1] - 1.6,
                    [body[0], body[1] + 0.8, body[2]],
                    body,
                    camera[1] <= body[1] + 0.8,
                );
                self.interactives.yaw_degrees[index] = yaw;
                self.interactives.yaw_half_width_degrees[index] = 10.0;
                self.interactives.min_pitch_degrees[index] = min_pitch - 5.0;
                self.interactives.max_pitch_degrees[index] = max_pitch + 5.0;
                continue;
            }
            let high_target_y = instance.position[1] + 1.5;
            let low_target_y = high_target_y - 1.5;
            let yaw = angle_between_2d_rays(
                camera[0],
                camera[2],
                instance.position[0],
                instance.position[2],
                anchor[0],
                anchor[2],
            );
            let sign = orientation_sign(
                [anchor[0] - camera[0], anchor[2] - camera[2]],
                [
                    instance.position[0] - camera[0],
                    instance.position[2] - camera[2],
                ],
            );
            self.interactives.yaw_degrees[index] = yaw * sign as f32;
            self.interactives.yaw_half_width_degrees[index] = 5.0;
            let (max_pitch, min_pitch) = pitch_window(
                camera,
                eye_height,
                [instance.position[0], high_target_y, instance.position[2]],
                [instance.position[0], low_target_y, instance.position[2]],
                camera[1] <= high_target_y,
            );
            self.interactives.max_pitch_degrees[index] = max_pitch;
            self.interactives.min_pitch_degrees[index] = min_pitch;

            let Some(bounds) = self
                .interactive_visual_bounds
                .get(self.current_section)
                .and_then(|section| section.get(index))
                .copied()
                .flatten()
            else {
                continue;
            };
            self.apply_interactive_visual_bounds(index, anchor, bounds);
        }
        // The spoils row sits past the authored instances, so the loop above
        // never reaches it; its window comes from the rendered corpse. This
        // is what restores the window when a section with an unsearched body
        // is re-entered.
        let spoils = self
            .interactive_trigger_codes
            .get(self.current_section)
            .and_then(|codes| {
                codes
                    .iter()
                    .position(|code| *code == trigger_code::SEARCH_SECTION_SPOILS)
            });
        if let (Some(index), Some(slot)) = (
            spoils,
            self.loot_body_by_section
                .get(self.current_section)
                .copied()
                .flatten(),
        ) {
            self.ensure_interactive_slot(index);
            self.configure_spoils_window(map, index, slot);
        }
    }

    /// Projects an expanded posed-model AABB into the same yaw/pitch space as
    /// the recovered aim cursor. Ten percent per edge is enough forgiveness
    /// for low-resolution pointing without turning a lying body into a large
    /// invisible upright target again.
    fn apply_interactive_visual_bounds(&mut self, index: usize, anchor: [f32; 3], bounds: Bounds) {
        let mut minimum = bounds.minimum;
        let mut maximum = bounds.maximum;
        for axis in 0..3 {
            let margin = (maximum[axis] - minimum[axis]).max(0.0) * 0.1;
            minimum[axis] -= margin;
            maximum[axis] += margin;
        }

        let camera = self.camera_position;
        let mut min_yaw = f32::INFINITY;
        let mut max_yaw = f32::NEG_INFINITY;
        let mut min_pitch = f32::INFINITY;
        let mut max_pitch = f32::NEG_INFINITY;
        for x in [minimum[0], maximum[0]] {
            for y in [minimum[1], maximum[1]] {
                for z in [minimum[2], maximum[2]] {
                    let yaw =
                        angle_between_2d_rays(camera[0], camera[2], x, z, anchor[0], anchor[2])
                            * orientation_sign(
                                [anchor[0] - camera[0], anchor[2] - camera[2]],
                                [x - camera[0], z - camera[2]],
                            ) as f32;
                    let horizontal = ((x - camera[0]).powi(2) + (z - camera[2]).powi(2)).sqrt();
                    let pitch = (y - camera[1]).atan2(horizontal).to_degrees();
                    min_yaw = min_yaw.min(yaw);
                    max_yaw = max_yaw.max(yaw);
                    min_pitch = min_pitch.min(pitch);
                    max_pitch = max_pitch.max(pitch);
                }
            }
        }
        let yaw_span = max_yaw - min_yaw;
        if !min_yaw.is_finite()
            || !max_yaw.is_finite()
            || !min_pitch.is_finite()
            || !max_pitch.is_finite()
            || yaw_span <= 0.0
            || yaw_span >= 180.0
        {
            return;
        }
        self.interactives.yaw_degrees[index] = (min_yaw + max_yaw) * 0.5;
        self.interactives.yaw_half_width_degrees[index] = yaw_span * 0.5;
        self.interactives.min_pitch_degrees[index] = min_pitch;
        self.interactives.max_pitch_degrees[index] = max_pitch;
    }

    // ------------------------------------------------------------------
    // Radiation (World.updateRadiationDamage).
    // ------------------------------------------------------------------

    fn radiation_tick_due(&mut self) -> bool {
        if (self.simulation_time_millis as i32 - self.last_radiation_tick_millis) < 1000 {
            return false;
        }
        self.last_radiation_tick_millis = self.simulation_time_millis as i32;
        true
    }

    fn update_radiation_damage(&mut self, map: &LevelMap, effects: &mut FrameEffects) {
        if self.player.anti_radiation_active {
            self.player.anti_radiation_remaining_millis -= self.frame_delta_millis;
            if self.player.anti_radiation_remaining_millis <= 0 {
                self.player.anti_radiation_active = false;
                self.player.anti_radiation_remaining_millis = 20_000;
            }
        }
        let class = self.radiation_class(map);
        if class == -1 {
            self.radiation_damage_active = false;
        } else if self.radiation_tick_due() {
            if !self.player.anti_radiation_active {
                let raw_damage = if class > 0 { 7 } else { 4 };
                self.radiation_damage_active = true;
                let average = (self.player.anomaly_defense_percent
                    + self.player.radiation_defense_percent)
                    / 2;
                let mitigated = raw_damage * average / 100;
                self.apply_damage(raw_damage - mitigated, effects);
            }
        } else if self.simulation_time_millis - self.last_radiation_tick_millis as i64 >= 500 {
            self.radiation_damage_active = false;
        }
    }

    // ------------------------------------------------------------------
    // The per-frame pipeline, in GameplayScreen.updateAndRenderFrame order.
    // ------------------------------------------------------------------

    /// One faithful frame at wall-clock time `now_milliseconds`. Dialogue
    /// mode input is handled by the session (the dialogue machine lives
    /// there); `updateAndRenderFrame` skips `World.updateWorld` entirely for
    /// the DIALOGUE and WORLD_MAP screens, so the world clock freezes during
    /// both exactly as the original's mode list does.
    #[allow(clippy::too_many_arguments)]
    pub fn frame(
        &mut self,
        map: &LevelMap,
        context: &mut DialogueContext,
        random: &mut JavaRandom,
        input: &FrameInput,
        now_milliseconds: i64,
        paused: bool,
        map_positions: Option<&[[i32; 2]; crate::locations::LOCATION_COUNT]>,
        effects: &mut FrameEffects,
    ) {
        // While a merchant or transfer screen is up, the gameplay canvas is
        // not the active screen: `updateAndRenderFrame` never runs, so no
        // input, no clocks, and no world update — only the screen's own key
        // handling. The press that *closes* the screen resumes the gameplay
        // canvas mid-frame, so that same host frame continues as an ordinary
        // input-less gameplay frame — its keys were consumed by the screen —
        // recovering the wall-clock gap (clamped to 250 ms) exactly as
        // `updateClocks` does on the device.
        let consumed = FrameInput::default();
        let mut input = input;
        if self.shop.is_some() {
            self.handle_shop_input(context, input, effects);
            if self.shop.is_some() {
                return;
            }
            input = &consumed;
        }

        // GameState.update: handleGameplayInput first, unconditionally.
        self.handle_gameplay_input(
            map,
            context,
            random,
            input,
            now_milliseconds,
            paused,
            effects,
        );

        // `if (Hud.mapTravelCompletePending)`: the marker reached the
        // destination on the previous paint. The save is written and the
        // world is asked to load `currentLocationId`, which the confirm arm
        // has already moved to the chosen location.
        if self.travel.complete_pending {
            self.travel.complete_pending = false;
            effects.host.push(HostCommand::PersistSave);
            self.mode = PlayMode::LoadRequested;
        }

        // Weapon-transition midpoint sounds, both gated on one latch.
        let elapsed_since_reload =
            self.simulation_time_millis - self.player.reload_started_at_millis as i64;
        if self.player.reload_animation_active
            && elapsed_since_reload >= (WEAPON_TRANSITION_DURATION_MILLIS / 2) as i64
            && !self.player.transition_sound_played
        {
            self.play_sound(effects, "weapon-reload");
            self.player.transition_sound_played = true;
        }
        let elapsed_since_switch =
            self.simulation_time_millis - self.player.switch_started_at_millis as i64;
        if self.player.switch_animation_active
            && elapsed_since_switch >= (WEAPON_TRANSITION_DURATION_MILLIS / 2) as i64
            && !self.player.transition_sound_played
        {
            self.play_sound(effects, "weapon-switch");
            self.player.transition_sound_played = true;
        }

        // The update tail requires PLAYING.
        if self.mode == PlayMode::Playing {
            self.update_player_level_from_experience(context, effects);
            let ending = context.flags.contains("ending-cutscene-active");
            self.player.hostile_target_in_crosshair = self.acquire_enemy_aim(ending);
            self.resolve_hostile_attack(random, effects);
        }

        // World.updateWorld for the mode selected *before* the update. The
        // three load modes take the early return: `advanceWorldMode` only,
        // no clock update and no timed-mode expiry. WORLD_MAP and DIALOGUE
        // never reach `updateWorld` at all.
        let frame_mode = self.mode;
        match frame_mode {
            PlayMode::LoadRequested
            | PlayMode::LoadLocation
            | PlayMode::FinalizeSublevelConnection => {
                self.advance_world_mode(map, context, random, effects);
            }
            PlayMode::Playing
            | PlayMode::SublevelConnection
            | PlayMode::Death
            | PlayMode::Ending
            // OPENING_NARRATIVE is NOT in updateWorld's early-return list:
            // the clocks run under the narrative.
            | PlayMode::OpeningNarrative => {
                // updateClocks.
                self.frame_delta_millis = 250
                    .min(now_milliseconds.wrapping_sub(self.last_wall_clock_millis) as i32)
                    .max(0);
                self.last_wall_clock_millis = now_milliseconds;
                if !paused {
                    self.simulation_time_millis += i64::from(self.frame_delta_millis);
                }
                self.advance_world_mode(map, context, random, effects);
                self.expire_timed_world_mode(effects);
            }
            PlayMode::WorldMap | PlayMode::Dialogue => {}
        }

        if self.enemies.target_marker.visible
            && self.simulation_time_millis as i32 > self.enemies.target_marker.hide_after_millis
        {
            self.enemies.target_marker.visible = false;
        }

        // Hud.drawWeaponAndMuzzleFlash's animation releases. The release
        // lives inside the weapon draw, which only `Hud.render`'s
        // fall-through reaches: not on a screen mode (the loads, the opening
        // narrative, DEATH, WORLD_MAP, DIALOGUE, ENDING), not during the
        // ending cutscene, not during a third-person transition, and not
        // while the zoom reticle replaces the weapon layer. Everywhere else
        // the simulation clock is frozen or the weapon paints every frame,
        // so gating here keeps the release frame-exact.
        let weapon_painted = matches!(self.mode, PlayMode::Playing | PlayMode::SublevelConnection)
            && !context.flags.contains("ending-cutscene-active")
            && !self.third_person_transition_active
            && !self.player.zoom_active;
        if weapon_painted {
            if self.player.reload_animation_active
                && self.simulation_time_millis as i32 - self.player.reload_started_at_millis
                    > WEAPON_TRANSITION_DURATION_MILLIS
            {
                self.player.reload_animation_active = false;
            }
            if self.player.switch_animation_active
                && self.simulation_time_millis as i32 - self.player.switch_started_at_millis
                    > WEAPON_TRANSITION_DURATION_MILLIS
            {
                self.player.switch_animation_active = false;
            }
        }

        // The map screen's own paint (drawMapTravelScreen) closes the frame;
        // its marker-arrival test is the completion latch the next frame's
        // update consumes.
        self.detect_travel_completion(now_milliseconds, map_positions);
        self.settle_cleared_ambush(map, context, map_positions, effects);
    }

    /// The end of an ambush the player is actually standing in: the last
    /// enemy of the loaded standalone room is down, so the plan is spent and
    /// the road resumes from its fractional point.
    ///
    /// The `resident` gate is the whole safety argument. It flips inside the
    /// load that makes the ambush room the current level, so the kill ledger
    /// consulted here can never belong to any other level — in particular
    /// not to a cleared room the player just departed, which is how an
    /// interrupted journey once collapsed into a phantom reload of its own
    /// origin.
    fn settle_cleared_ambush(
        &mut self,
        map: &LevelMap,
        context: &mut DialogueContext,
        map_positions: Option<&[[i32; 2]; crate::locations::LOCATION_COUNT]>,
        effects: &mut FrameEffects,
    ) {
        if !self.ambush_resident()
            || self.current_section != 0
            || self.enemies.dying != -1
            || !self
                .defeated
                .first()
                .is_some_and(|defeated| !defeated.is_empty() && defeated.iter().all(|down| *down))
        {
            return;
        }
        let plan = self.ambush.take().expect("gated on a resident plan");
        // The journey they set out on does not resume by itself — the road
        // took them somewhere, and where to go next is the map's question
        // again, which is theirs to answer from the interrupted point.
        self.current_location = plan.route.origin_location;
        self.map_continuation_destination = Some(plan.route.destination_location);
        if let Some(position) =
            map_positions.and_then(|positions| plan.route.map_position(positions))
        {
            self.map_position_override = Some(position);
        }
        // Standalone encounter maps deliberately have no connection. The map
        // is their exit, restored only after the final enemy so it cannot be
        // used to abandon the fight.
        context.flags.insert("map-available".to_owned());
        // The copied room's ordinary rewards already wait in the section
        // table with a corpse marked to hold them; only the separately
        // rolled road reward still has to join them, through the same
        // classification the kill used (money is granted outright, an item
        // joins the body).
        if let Some(reward) = plan.reward {
            self.stage_clear_reward(map, context, reward, effects);
        }
    }

    /// `handleGameplayInput()`'s recovered arms.
    #[allow(clippy::too_many_arguments)]
    fn handle_gameplay_input(
        &mut self,
        map: &LevelMap,
        context: &mut DialogueContext,
        random: &mut JavaRandom,
        input: &FrameInput,
        now_milliseconds: i64,
        paused: bool,
        effects: &mut FrameEffects,
    ) {
        if matches!(
            self.mode,
            PlayMode::SublevelConnection
                | PlayMode::Death
                | PlayMode::Ending
                | PlayMode::FinalizeSublevelConnection
                | PlayMode::LoadLocation
                | PlayMode::LoadRequested
        ) || context.flags.contains("ending-cutscene-active")
        {
            return;
        }
        // `case OPENING_NARRATIVE:` — the one recovered arm is the dismissal
        // (the right soft key; the scroll-finished pre-check in
        // `GameState.update` converges on the same transition).
        if self.mode == PlayMode::OpeningNarrative {
            if input.dismiss_narrative {
                self.opening_narrative_pending = false;
                self.mode = PlayMode::Playing;
            }
            return;
        }
        if self.mode != PlayMode::Playing {
            // `case WORLD_MAP:` -> handleMapTravelInput(). Dialogue-mode
            // choices are handled by the session.
            if self.mode == PlayMode::WorldMap {
                self.handle_map_travel_input(context, input, now_milliseconds, random, effects);
            }
            return;
        }
        if paused {
            return;
        }
        if input.fire {
            if self.find_nearby_usable_sublevel_connection(map, context) {
                let connection = self.connections.nearby_connection;
                self.try_enter_adjacent_level(map, connection);
            } else if self.find_nearby_dialogue_trigger() {
                let entity = self.interactives.nearby_trigger;
                self.dispatch_world_entity_interaction(context, entity, effects);
            } else if !self.player_weapon_disabled {
                self.fire_weapon(map, context, random, effects);
            }
        }
        // The right soft key's recovered arm order: the radio broadcast
        // first, then the map, then the pistol/long-gun toggle.
        if input.open_map && !self.map_disabled {
            if self.player.zoom_active {
                self.player.zoom_active = false;
            }
            if context.flags.contains("radio-available") {
                self.activate_inventory_item(context, item_id::RADIO, effects);
            } else if context.flags.contains("map-available") {
                self.enter_map_travel_screen(context);
            } else {
                self.toggle_pistol_and_long_gun(context, effects);
            }
        }
        if input.aim_yaw_delta != 0.0 && !self.aim.snap_active {
            self.aim.yaw_degrees =
                self.clamp_aim_yaw(map, self.aim.yaw_degrees + input.aim_yaw_delta);
        }
        if input.aim_pitch_delta != 0.0 && !self.aim.snap_active {
            self.aim.pitch_degrees =
                (self.aim.pitch_degrees + input.aim_pitch_delta).clamp(-50.0, 50.0);
        }
        if input.reload {
            self.reload_weapon(context, effects);
        }
        // The recovered pound-key arm: `if (currentWeaponSlot == 3)` — only
        // the Enfield L85S carries the telescopic sight, and the toggle is a
        // silent no-op on every other slot. The FOV change is presentation
        // (`GameState.setPerspective(30, ...)` vs 50); reload, weapon switch,
        // and the right soft key drop the zoom through their own arms.
        if input.toggle_zoom && self.player.current_weapon_slot == weapon_slot::ENFIELD_L85S {
            self.player.zoom_active = !self.player.zoom_active;
        }
        if input.use_first_aid {
            if has_item(context, item_id::FIELD_FIRST_AID_KIT) {
                self.activate_inventory_item(context, item_id::FIELD_FIRST_AID_KIT, effects);
            } else if has_item(context, item_id::MILITARY_FIRST_AID_KIT) {
                self.activate_inventory_item(context, item_id::MILITARY_FIRST_AID_KIT, effects);
            }
        }
        // The recovered digit-0 arm: `tryEnterAdjacentLevel` through the
        // connection the player is standing on. FIRE can never re-enter it
        // (`findNearbyUsableSublevelConnection` skips the current index),
        // and its own aim window is degenerate because the camera stands in
        // it, so this key is the only way back through an arrival door.
        if input.enter_current_connection {
            let connection = self.current_connection;
            self.try_enter_adjacent_level(map, connection);
        }
    }

    /// `clampAimYaw(float)`: the window is `[-maxYaw, minYaw]` from the
    /// current connection's stored bound columns.
    fn clamp_aim_yaw(&self, map: &LevelMap, yaw: f32) -> f32 {
        let section = self.section(map);
        let Some(viewpoint) = section
            .viewpoints
            .get(self.current_connection.max(0) as usize)
        else {
            return yaw;
        };
        let min_yaw = f32::from(viewpoint.yaw_limits_degrees[0]);
        let max_yaw = f32::from(viewpoint.yaw_limits_degrees[1]);
        if yaw <= -max_yaw {
            return -max_yaw;
        }
        if yaw >= min_yaw {
            return min_yaw;
        }
        yaw
    }

    /// Whether the weapon in a slot is already carrying a full clip.
    ///
    /// The pistol's twelve are the recovered refill; a rifle's capacity is the
    /// magazine that loads it, so the two answers come from the same recovered
    /// tables the reload itself reads.
    fn weapon_is_full(&self, slot: WeaponSlot) -> bool {
        let loaded = self
            .player
            .weapon_ammo_by_slot
            .get(slot.index())
            .copied()
            .unwrap_or(0);
        let capacity = if slot == weapon_slot::PISTOL {
            12
        } else {
            crate::items::magazine_rule_for_slot(slot).map_or(0, |(_, rounds)| rounds)
        };
        capacity > 0 && loaded >= capacity
    }

    /// `reloadWeapon(byte)`: the pistol refuses, a rifle needs its magazine,
    /// and a failed reload has already dropped the zoom.
    fn reload_weapon(&mut self, context: &mut DialogueContext, effects: &mut FrameEffects) {
        let slot = self.player.current_weapon_slot;
        if self.player.switch_animation_active {
            return;
        }
        // A full weapon has nothing to reload. The recovered `reloadWeapon`
        // never asks: it spends the magazine and refills a clip that was
        // already full, which costs the player a magazine for nothing.
        if self.modern_reload_flow && self.weapon_is_full(slot) {
            return;
        }
        // The pistol's ammunition is infinite: its reload needs no magazine
        // item and always succeeds, which is what keeps the accepted
        // empty-clip rule from ever stranding a player. Everything else —
        // the animation, its duration, the zoom drop — is the recovered
        // rifle path.
        if slot == weapon_slot::PISTOL {
            if !self.modern_reload_flow {
                // The recovered pistol has no reload at all.
                return;
            }
            self.player.zoom_active = false;
            self.player.weapon_ammo_by_slot[weapon_slot::PISTOL.index()] = 12;
            self.player.transition_sound_played = false;
            self.player.reload_animation_active = true;
            self.player.reload_started_at_millis = self.simulation_time_millis as i32;
            return;
        }
        self.player.zoom_active = false;
        let magazine = match slot {
            weapon_slot::AK_47 => item_id::AKS_74U_MAGAZINE,
            weapon_slot::GROZA_OC_14 => item_id::GROZA_OC_14_MAGAZINE,
            weapon_slot::ENFIELD_L85S => item_id::ENFIELD_L85S_MAGAZINE,
            _ => return,
        };
        if !has_item(context, magazine) {
            return;
        }
        self.activate_inventory_item(context, magazine, effects);
        self.player.transition_sound_played = false;
        self.player.reload_animation_active = true;
        self.player.reload_started_at_millis = self.simulation_time_millis as i32;
    }

    /// `togglePistolAndLongGun()`: the right soft key's last arm. With the
    /// pistol out it activates whatever rifle sits in the equipped rifle
    /// slot (-1 when none, which activates nothing); with a rifle out it
    /// activates the pistol. The zoom drop is presentation.
    fn toggle_pistol_and_long_gun(
        &mut self,
        context: &mut DialogueContext,
        effects: &mut FrameEffects,
    ) {
        let target = if self.player.current_weapon_slot == weapon_slot::PISTOL {
            let Some(id) = self.player.equipped_item_instance_ids_by_slot[0] else {
                return;
            };
            let Some(item) = context.inventory.iter().find(|item| item.id == id) else {
                return;
            };
            item.item_type
        } else {
            item_id::FORT_12_PISTOL
        };
        self.activate_inventory_item(context, target, effects);
        if self.player.zoom_active {
            self.player.zoom_active = false;
        }
    }

    /// `advanceWorldMode()`'s recovered arms.
    fn advance_world_mode(
        &mut self,
        map: &LevelMap,
        context: &mut DialogueContext,
        random: &mut JavaRandom,
        effects: &mut FrameEffects,
    ) {
        match self.mode {
            // LOAD_REQUESTED routes to LOAD_LOCATION; the next frame loads.
            // `setWorldMode(LOAD_LOCATION)` stops the audio channel on entry.
            PlayMode::LoadRequested => {
                self.mode = PlayMode::LoadLocation;
                effects.host.push(HostCommand::StopAudio);
            }
            // The session performs the shared `LevelWorld::build` and calls
            // `relocate` before this frame returns to the caller.
            PlayMode::LoadLocation => {
                effects.load_location = Some(self.current_location);
            }
            PlayMode::Playing => {
                self.update_sublevel_cleared(map);
                // The recoil's settle half. The rising offset itself is
                // derived in `scene_pose`, so the camera cannot hold a stale
                // kick between the two owners.
                self.settle_weapon_recoil(map);
                let ending = context.flags.contains("ending-cutscene-active");
                self.update_enemy_visibility(map, ending);
                self.update_enemy_runtime(map, context, random, effects);
                self.update_active_enemy_aim_bounds();
                self.update_nearby_connections(map);
                self.update_nearby_interactives(map);
                self.update_radiation_damage(map, effects);
                if self.player.current_health <= 0 {
                    self.timed_mode_deadline_millis =
                        (self.simulation_time_millis as i32).wrapping_add(DEATH_MODE_MILLIS);
                    self.mode = PlayMode::Death;
                    effects.game.push(GameEvent::PlayerDied);
                }
                // The camera update runs last — after the death check —
                // and carries the ending cutscene's timed state machine.
                self.update_ending_cutscene(context, effects);
            }
            PlayMode::SublevelConnection => {
                self.advance_sublevel_connection(map, effects);
            }
            PlayMode::FinalizeSublevelConnection => {
                self.finalize_sublevel_connection(map, context, random, effects);
            }
            // Cases 4 (DEATH) and 5 (WORLD_MAP) are bare returns in the
            // bytecode; DIALOGUE, ENDING, and OPENING_NARRATIVE fall outside
            // the tableswitch.
            PlayMode::Death
            | PlayMode::WorldMap
            | PlayMode::Dialogue
            | PlayMode::Ending
            | PlayMode::OpeningNarrative => {}
        }
    }

    /// `expireTimedWorldMode()`: the deadline is compared every frame with no
    /// armed flag. Only DEATH and ENDING have cases; both return the game to
    /// the menu, which the session reports as its terminal events.
    fn expire_timed_world_mode(&mut self, effects: &mut FrameEffects) {
        if self.simulation_time_millis as i32 >= self.timed_mode_deadline_millis {
            match self.mode {
                PlayMode::Death => effects.game.push(GameEvent::GameOver),
                PlayMode::Ending => effects.game.push(GameEvent::CampaignCompleted),
                _ => {}
            }
        }
    }
}

// ----------------------------------------------------------------------
// Closed-form angle helpers (reviewed equivalents of the recovered
// sine-table trigonometry; see the module note).
// ----------------------------------------------------------------------

fn distance_2d(ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    crate::trig::distance_2d(ax, ay, bx, by)
}

fn distance_3d(ax: f32, ay: f32, az: f32, bx: f32, by: f32, bz: f32) -> f32 {
    crate::trig::distance_3d(ax, ay, az, bx, by, bz)
}

/// The recovered sine-table `acosDegrees`: the quantization decides whether
/// an aim rests inside a window, so closed-form `acos` is not
/// observationally equivalent (see `crate::trig`).
fn acos_degrees(cosine: f32) -> f32 {
    crate::trig::acos_degrees(cosine) as f32
}

/// `orientationSign(float[], float[])`: zero counts as negative.
fn orientation_sign(first: [f32; 2], second: [f32; 2]) -> i8 {
    if (first[1] * second[0]) - (first[0] * second[1]) > 0.0 {
        1
    } else {
        -1
    }
}

/// `angleBetween2dRays(...)` with the zero-length sentinel.
fn angle_between_2d_rays(
    origin_x: f32,
    origin_y: f32,
    first_x: f32,
    first_y: f32,
    second_x: f32,
    second_y: f32,
) -> f32 {
    let to_first = distance_2d(origin_x, origin_y, first_x, first_y);
    let to_second = distance_2d(origin_x, origin_y, second_x, second_y);
    let between = distance_2d(first_x, first_y, second_x, second_y);
    if to_first == 0.0 || to_second == 0.0 {
        return DEGENERATE_ANGLE;
    }
    acos_degrees(
        ((to_first * to_first) + (to_second * to_second) - (between * between))
            / ((2.0 * to_first) * to_second),
    )
}

/// `angleBetween3dRays(...)`, degenerate rays yielding NaN as the original's
/// unguarded division does.
#[allow(clippy::too_many_arguments)]
fn angle_between_3d_rays(
    origin_x: f32,
    origin_y: f32,
    origin_z: f32,
    first_x: f32,
    first_y: f32,
    first_z: f32,
    second_x: f32,
    second_y: f32,
    second_z: f32,
) -> f32 {
    let to_first = distance_3d(origin_x, origin_y, origin_z, first_x, first_y, first_z);
    let to_second = distance_3d(origin_x, origin_y, origin_z, second_x, second_y, second_z);
    let between = distance_3d(first_x, first_y, first_z, second_x, second_y, second_z);
    let cosine = ((to_first * to_first) + (to_second * to_second) - (between * between))
        / ((2.0 * to_first) * to_second);
    if cosine.is_nan() {
        return f32::NAN;
    }
    acos_degrees(cosine)
}

/// The shared pitch-window measurement of the three `compute*AimBounds`
/// methods: two 3D ray angles against the eye ray, negated per `negate`.
fn pitch_window(
    camera: [f32; 3],
    eye_height: f32,
    high_target: [f32; 3],
    low_target: [f32; 3],
    negate: bool,
) -> (f32, f32) {
    let high = angle_between_3d_rays(
        camera[0],
        camera[1],
        camera[2],
        high_target[0],
        high_target[1],
        high_target[2],
        camera[0],
        eye_height,
        camera[2],
    );
    let low = angle_between_3d_rays(
        camera[0],
        camera[1],
        camera[2],
        low_target[0],
        low_target[1],
        low_target[2],
        camera[0],
        eye_height,
        camera[2],
    );
    if negate {
        (-(90.0 - high), -(90.0 - low))
    } else {
        (high - 90.0, low - 90.0)
    }
}

/// `computeSectionFacingYaw(int)`: the law-of-cosines path against a north
/// probe point, preserving the `-1.0` case's radians defect.
fn section_facing_yaw(camera: [f32; 3], anchor: [f32; 3]) -> f32 {
    let north_z = camera[2] - 1.0;
    let to_anchor = distance_2d(camera[0], camera[2], anchor[0], anchor[2]);
    let to_north = distance_2d(camera[0], camera[2], camera[0], north_z);
    let across = distance_2d(anchor[0], anchor[2], camera[0], north_z);
    let cosine = ((to_anchor * to_anchor) + (to_north * to_north) - (across * across))
        / ((2.0 * to_anchor) * to_north);
    if cosine == -1.0 {
        return std::f32::consts::PI;
    }
    acos_degrees(cosine)
}

/// Accepted gameplay aid: Parent's recovered dialogue phase is already the
/// save-backed owner of the coffee-maker battery quest. Derive the late armor
/// stock from that owner instead of adding a second flag to the dialogue graph.
pub fn secret_trader_unlocked(context: &DialogueContext) -> bool {
    context
        .dialogue_phases
        .iter()
        .any(|(dialogue, phase)| dialogue.as_str() == "parent" && *phase >= 3)
}

/// The campaign site whose Basic-tier merchant [`secret_trader_unlocked`]
/// promotes: `(location, section_index)`, the same pair
/// `dispatch_world_entity_interaction` checks before upgrading the tier.
pub const SECRET_TRADER_SITE: (i32, usize) = (SECRET_TRADER_LOCATION, SECRET_TRADER_SECTION);

/// Accepted port addition: once Whistler was rescued (his first-aid quest —
/// never after his death or a refusal, which leave the flag unset) and
/// Parent's coffee quest is complete, the campaign seats him at the l1s0
/// campfire with a one-line dismissal. Both facts already have save-backed
/// owners — the rescue flag and Parent's phase — so no new state is added.
/// See `docs/BEHAVIORAL_DIFFERENCES.md`.
pub fn whistler_retired_to_camp(context: &DialogueContext) -> bool {
    context.flags.contains(WHISTLER_RESCUE_FLAG) && secret_trader_unlocked(context)
}

/// The campfire site the retirement stages: the same `(location, section)`
/// pair whose Basic merchant the coffee quest promotes.
pub const WHISTLER_CAMP_SITE: (i32, usize) = (SECRET_TRADER_LOCATION, SECRET_TRADER_SECTION);

/// The section-local index of the interactive the unlock promotes: the
/// entity at the secret site whose trigger code is the Basic merchant tier.
///
/// The position is counted among the section's interactives — the same
/// filtered order `interactive_trigger_codes` is built over and the
/// placement graph publishes as `kind_index` — so presentation reskins
/// exactly the entity gameplay promotes, from this one owner, instead of
/// mirroring a hardcoded index.
/// Whether Whistler was refused and died where he lay: his speaker trigger
/// is spent while the rescue flag never rose. Both give branches raise the
/// flag before spending the trigger, so this combination can only mean the
/// refusal — the shipped l4 stages his corpse and the l9 stash stays locked
/// for that save, which is the refusal's real price.
pub fn whistler_refused_dead(context: &DialogueContext) -> bool {
    context
        .entity_triggers
        .get(whistler_entity())
        .map(String::as_str)
        == Some("none")
        && !context.flags.contains(WHISTLER_RESCUE_FLAG)
}

/// Whistler's campaign entity: the one ID his dialogue actions address.
/// Every comparison against him goes through this owner instead of a
/// repeated string literal.
pub fn whistler_entity() -> &'static stalker_content::EntityId {
    static ENTITY: std::sync::OnceLock<stalker_content::EntityId> = std::sync::OnceLock::new();
    ENTITY.get_or_init(|| stalker_content::EntityId::new("whistler").expect("constant entity ID"))
}

/// Whistler's home: the l4 room where the wounded stalker waits.
pub const WHISTLER_SITE: (i32, usize) = (4, 8);

/// The section-local index of Whistler's placed character among l4 s8's
/// interactives, resolved from the map exactly like the secret trader's.
pub fn whistler_interactive_index(map: &LevelMap) -> Option<usize> {
    map.sections
        .get(WHISTLER_SITE.1)?
        .instances
        .iter()
        .filter(|instance| instance.kind == stalker_scene::LevelInstanceKind::Interactive)
        .position(|instance| instance.state == Some(16))
}

/// Manikovskiy's home: the l10 room where the scientist waits with his
/// guards.
pub const MANIKOVSKIY_SITE: (i32, usize) = (10, 6);

/// How far a dead speaker's corpse is pulled toward the room's entry
/// viewpoint, so the flat pose clears the wall behind the seat.
pub const SPEAKER_CORPSE_PULL: f32 = 2.2;

/// The spot a dead speaker's corpse lies at: the authored seat pulled
/// toward the section's entry viewpoint. The single owner — the engine's
/// aim window and the presenter's posed body both read it, so the hitbox
/// is tied to the model the player sees.
pub fn speaker_corpse_position(
    section: &stalker_scene::LevelMapSection,
    seat: [f32; 3],
) -> [f32; 3] {
    let mut translation = seat;
    if let Some(viewpoint) = section.viewpoints.first() {
        let dx = viewpoint.position[0] - translation[0];
        let dz = viewpoint.position[2] - translation[2];
        let length = (dx * dx + dz * dz).sqrt();
        if length > f32::EPSILON {
            let pull = SPEAKER_CORPSE_PULL.min(length * 0.7);
            translation[0] += dx / length * pull;
            translation[2] += dz / length * pull;
        }
    }
    translation
}

/// The campaign flag the kill choice records. One owner for the literal
/// the reset, the restore, and the death staging all read.
pub const CHOSE_TO_KILL_MANIKOVSKIY_FLAG: &str = "chose-to-kill-manikovskiy";

/// Manikovskiy's campaign entity: the one ID his dialogue actions address.
pub fn manikovskiy_entity() -> &'static stalker_content::EntityId {
    static ENTITY: std::sync::OnceLock<stalker_content::EntityId> = std::sync::OnceLock::new();
    ENTITY
        .get_or_init(|| stalker_content::EntityId::new("manikovskiy").expect("constant entity ID"))
}

/// Whether the campaign shot Manikovskiy where he sits: the kill choice's
/// recorded flag. His seated character then holds the corpse frame and his
/// interactive carries whichever authored body trigger the death rolled.
pub fn manikovskiy_killed(context: &DialogueContext) -> bool {
    context.flags.contains(CHOSE_TO_KILL_MANIKOVSKIY_FLAG)
}

/// The section-local index of Manikovskiy's placed character among l10 s6's
/// interactive instances, from his recovered speaker trigger (17).
pub fn manikovskiy_interactive_index(map: &LevelMap) -> Option<usize> {
    map.sections
        .get(MANIKOVSKIY_SITE.1)?
        .instances
        .iter()
        .filter(|instance| instance.kind == stalker_scene::LevelInstanceKind::Interactive)
        .position(|instance| instance.state == Some(17))
}

pub fn secret_trader_interactive_index(map: &LevelMap) -> Option<usize> {
    map.sections
        .get(SECRET_TRADER_SITE.1)?
        .instances
        .iter()
        .filter(|instance| instance.kind == stalker_scene::LevelInstanceKind::Interactive)
        .position(|instance| {
            MerchantTier::from_trigger(TriggerCode(i16::from(instance.state.unwrap_or(0))))
                == Some(MerchantTier::Basic)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use stalker_scene::{Bounds, LevelMapSection};

    #[test]
    fn helping_whistler_unlocks_only_the_shipped_l9_stash_dead_end() {
        let gated_stash = stalker_scene::LevelViewpoint {
            position: [0.0; 3],
            destination_section_index: Some(8),
            destination_viewpoint_index: Some(0),
            yaw_limits_degrees: [0; 2],
            transition_kind: 1,
            transition_index: Some(127),
        };
        let shipped = crate::data::GameData::shipped();
        let mut context = DialogueContext::default();
        assert!(!connection_requirement_satisfied(
            &shipped,
            9,
            4,
            false,
            &gated_stash,
            &context.quest_items,
            &context.flags,
        ));

        context.flags.insert(WHISTLER_RESCUE_FLAG.to_owned());
        assert!(connection_requirement_satisfied(
            &shipped,
            9,
            4,
            false,
            &gated_stash,
            &context.quest_items,
            &context.flags,
        ));
        // The recovered set declares no repair: the same flags open nothing.
        assert!(!connection_requirement_satisfied(
            &crate::data::GameData::recovered(),
            9,
            4,
            false,
            &gated_stash,
            &context.quest_items,
            &context.flags,
        ));

        let mut map = synthetic_map();
        let template = map.sections[0].clone();
        map.sections = (0..=4)
            .map(|index| LevelMapSection {
                index,
                ..template.clone()
            })
            .collect();
        map.initial_section_index = Some(4);
        map.initial_viewpoint_index = Some(0);
        map.sections[4].viewpoints = vec![gated_stash.clone()];
        let mut state_context = DialogueContext::default();
        let mut random = JavaRandom::new(1);
        let mut effects = FrameEffects::default();
        let mut state = GameplayState::new_game(
            &map,
            crate::CharacterRig::default(),
            9,
            &mut state_context,
            &mut random,
            &BTreeMap::new(),
            &mut effects,
        );
        state.current_connection = -1;
        state.connections.inside_aim[0] = true;
        assert_eq!(
            nearby_usable_connection_index(
                &state,
                &map,
                &state_context.quest_items,
                &state_context.flags,
            ),
            None,
        );
        state_context.flags.insert(WHISTLER_RESCUE_FLAG.to_owned());
        assert_eq!(
            nearby_usable_connection_index(
                &state,
                &map,
                &state_context.quest_items,
                &state_context.flags,
            ),
            Some(0),
            "the query shared by input and HUD sees the rescued-stalker key",
        );

        assert!(!connection_requirement_satisfied(
            &shipped,
            4,
            4,
            false,
            &gated_stash,
            &context.quest_items,
            &context.flags,
        ));
        assert!(!connection_requirement_satisfied(
            &shipped,
            9,
            3,
            false,
            &gated_stash,
            &context.quest_items,
            &context.flags,
        ));

        context.flags.remove(WHISTLER_RESCUE_FLAG);
        context.quest_items.push(ItemId(127));
        assert!(connection_requirement_satisfied(
            &shipped,
            9,
            4,
            false,
            &gated_stash,
            &context.quest_items,
            &context.flags,
        ));
    }

    /// A save written before the character-model arrays existed restores with
    /// them empty, and `restore` installs the saved state verbatim instead of
    /// replaying a section load -- so without the migration the next frame
    /// indexes out of bounds.
    #[test]
    fn a_save_without_the_character_model_arrays_is_resized_on_restore() {
        let mut enemies = EncounterState {
            count: 2,
            direction: vec![ENEMY_SPAWN_STANCE; 10],
            ..EncounterState::empty()
        };
        assert!(enemies.rendering_enabled.is_empty());
        assert!(enemies.pose_time_ms.is_empty());
        enemies.resize_scene_arrays();
        assert_eq!(
            enemies.rendering_enabled,
            vec![false; 10],
            "a restored model is not drawn until the runtime says so"
        );
        assert_eq!(
            enemies.pose_time_ms,
            vec![0; 10],
            "a restored model sits at the frame a freshly composed group does"
        );
        // Re-running it is a no-op: a current save keeps its own values.
        enemies.pose_time_ms[0] = 1_400;
        enemies.rendering_enabled[0] = true;
        enemies.resize_scene_arrays();
        assert_eq!(enemies.pose_time_ms[0], 1_400);
        assert!(enemies.rendering_enabled[0]);
    }

    fn synthetic_map() -> LevelMap {
        LevelMap {
            source_format: "test".into(),
            version: 1,
            initial_section_index: Some(0),
            initial_viewpoint_index: Some(0),
            object_registry: None,
            sections: vec![LevelMapSection {
                index: 0,
                anchor: [0.0, 0.0, -5.0],
                heading_degrees: 0.0,
                tag: 0,
                ambient_light_color: 0,
                ambient_light_intensity: 1.0,
                background_color: 0,
                viewpoints: vec![stalker_scene::LevelViewpoint {
                    position: [0.0, 1.6, 5.0],
                    destination_section_index: None,
                    destination_viewpoint_index: None,
                    yaw_limits_degrees: [54, 65],
                    transition_kind: 0,
                    transition_index: None,
                }],
                transition_paths: Vec::new(),
                instances: Vec::new(),
                enemies: Vec::new(),
                indices: Vec::new(),
                link: None,
            }],
            bounds: Bounds {
                minimum: [-1.0; 3],
                maximum: [1.0; 3],
                center: [0.0; 3],
                radius: 1.0,
            },
        }
    }

    /// A one-enemy section for the muzzle-flash and walk clocks.
    fn one_enemy_map(yaw_degrees: f32, spawn: [f32; 3], alternate: [f32; 3]) -> LevelMap {
        let mut map = synthetic_map();
        map.sections[0].enemies = vec![stalker_scene::LevelEnemy {
            position: spawn,
            alternate_positions: [alternate, alternate],
            yaw_degrees,
            viewpoint_index: Some(0),
            direction_flags: [1; 5],
            archetype: 0,
        }];
        map
    }

    /// A state standing in that section with one live enemy, its stance
    /// rolled at `simulation_time_millis == 0`.
    fn firing_state(map: &LevelMap, rig: crate::CharacterRig) -> GameplayState {
        let mut context = DialogueContext::default();
        let mut random = JavaRandom::new(1);
        let mut effects = FrameEffects::default();
        let mut state = GameplayState::new_game(
            map,
            rig,
            0,
            &mut context,
            &mut random,
            &BTreeMap::new(),
            &mut effects,
        );
        state.mode = PlayMode::Playing;
        state.enemies.active = 0;
        state.enemies.direction[0] = ENEMY_SPAWN_STANCE;
        state.enemies.cycle_ends_at_millis[0] = ENEMY_MOVEMENT_CYCLE_MILLIS;
        state.enemies.motion_start_positions[0] = map.sections[0].enemies[0].position;
        state.enemies.current_positions[0] = map.sections[0].enemies[0].alternate_positions[0];
        state.enemies.node_translations[0] = map.sections[0].enemies[0].position;
        state
    }

    #[test]
    fn disabling_aim_assist_keeps_target_detection_without_locking_free_aim() {
        let map = one_enemy_map(0.0, [0.0, 0.0, 0.0], [4.0, 0.0, 0.0]);
        let mut state = firing_state(&map, crate::CharacterRig::default());
        state.enemies.inside_aim[0] = true;
        state.enemies.visible[0] = true;
        state.enemies.yaw_degrees[0] = 12.0;
        state.aim.yaw_degrees = -4.0;
        state.aim_assist = false;

        assert!(state.acquire_enemy_aim(false));
        assert_eq!(state.enemies.aimed, 0, "the firing target remains acquired");
        assert_eq!(state.aim.yaw_degrees, -4.0, "the target may not steer aim");
        assert!(!state.aim.snap_active, "manual aim must remain writable");
        assert_eq!(state.aim.snap_started_at_millis, -1);
    }

    #[test]
    fn an_encounter_does_not_inherit_its_route_origins_cleared_combat_gate() {
        let map = one_enemy_map(0.0, [0.0, 0.0, 0.0], [4.0, 0.0, 0.0]);
        let mut state = firing_state(&map, crate::CharacterRig::default());
        state.enemies.inside_aim[0] = true;
        state.enemies.visible[0] = true;
        state.cleared_by_location[0][0] = true;

        assert!(
            !state.acquire_enemy_aim(false),
            "an ordinary cleared campaign room stays non-hostile"
        );
        state.ambush = Some(resident_ambush());
        assert!(
            state.acquire_enemy_aim(false),
            "the standalone encounter must remain targetable and damageable"
        );
        state.player.hostile_target_in_crosshair = true;
        state.player.switch_animation_active = false;
        let mut context = DialogueContext::default();
        let mut effects = FrameEffects::default();
        let mut random = JavaRandom::new(4);
        for _ in 0..100 {
            state.player.weapon_ammo_by_slot[weapon_slot::PISTOL.index()] = 12;
            state.fire_weapon(&map, &mut context, &mut random, &mut effects);
            if state.defeated[0][0] {
                break;
            }
        }
        assert!(
            state.defeated[0][0],
            "a landed encounter shot must reach the ordinary damage path"
        );
    }

    #[test]
    fn clear_rewards_wait_on_a_selectable_spoils_body() {
        let mut map = one_enemy_map(0.0, [0.0, 0.0, 0.0], [4.0, 0.0, 0.0]);
        map.sections[0].indices = vec![
            item_id::FIELD_FIRST_AID_KIT.0 as u8,
            item_id::QUEST_ITEM_127.0 as u8,
            item_id::MONEY_100.0 as u8,
            item_id::AKS_74U_MAGAZINE.0 as u8,
        ];
        let mut state = firing_state(&map, crate::CharacterRig::default());
        state.enemies.aimed = 0;
        let mut context = DialogueContext::default();
        // Real-play inventory shape: the pistol owns slot 0, which the
        // recovered money self-activation relies on (its removal scan skips
        // slot 0).
        context.push_inventory_item(item_id::FORT_12_PISTOL);
        let mut effects = FrameEffects::default();
        let mut random = JavaRandom::new(7);
        let authored_interactives = state.interactive_trigger_codes[0].len();

        state.record_enemy_defeat(&map, &mut context, &mut random, &mut effects);

        // The special records never wait on the body: the quest key and the
        // money enter directly, only the two carried items remain staged.
        assert!(
            context.quest_items.contains(&item_id::QUEST_ITEM_127),
            "the quest key is granted at the clear"
        );
        assert_eq!(context.money, 100, "the money record becomes balance");
        assert_eq!(
            context
                .inventory
                .iter()
                .map(|item| item.item_type)
                .collect::<Vec<_>>(),
            vec![item_id::FORT_12_PISTOL],
            "ordinary items are not auto-granted and no money row remains"
        );
        assert_eq!(state.loot_body_by_section[0], Some(0));
        assert_eq!(
            state.clear_reward_items[0],
            vec![
                item_id::FIELD_FIRST_AID_KIT,
                ItemId(0),
                ItemId(0),
                item_id::AKS_74U_MAGAZINE
            ],
            "the section table stays the owner of the unclaimed items"
        );

        // The body is one more interactive: the same trigger table and aim
        // windows the l0s0 body uses, so the select cursor finds it.
        let spoils_index = authored_interactives;
        assert_eq!(
            state.interactive_trigger_codes[0].get(spoils_index),
            Some(&trigger_code::SEARCH_SECTION_SPOILS)
        );

        // An ambush's separately rolled road reward joins the same table.
        state.stage_clear_reward(
            &map,
            &mut context,
            item_id::ANTI_RADIATION_COMPLEX,
            &mut effects,
        );
        let loot = vec![
            item_id::FIELD_FIRST_AID_KIT,
            item_id::AKS_74U_MAGAZINE,
            item_id::ANTI_RADIATION_COMPLEX,
        ];
        assert!(
            state.shop.is_none(),
            "winning must not open the body automatically"
        );
        state.aim.yaw_degrees = state.interactives.yaw_degrees[spoils_index];
        state.aim.pitch_degrees = (state.interactives.min_pitch_degrees[spoils_index]
            + state.interactives.max_pitch_degrees[spoils_index])
            / 2.0;
        state.interactives.inside_aim[spoils_index] = true;
        state.handle_gameplay_input(
            &map,
            &mut context,
            &mut JavaRandom::new(2),
            &FrameInput {
                fire: true,
                ..FrameInput::default()
            },
            100,
            false,
            &mut effects,
        );
        assert_eq!(
            state.shop.as_ref().unwrap().counterparty_items,
            loot,
            "FIRE on the selected corpse opens its complete haul"
        );

        // Leaving without taking anything returns the spoils to the section
        // table on the same corpse, so it can be searched again.
        state.handle_shop_input(
            &mut context,
            &FrameInput {
                shop_close: true,
                ..FrameInput::default()
            },
            &mut effects,
        );
        assert_eq!(state.clear_reward_items[0], loot);
        assert_eq!(state.loot_body_by_section[0], Some(0));
        assert_eq!(
            state.interactive_trigger_codes[0].get(spoils_index),
            Some(&trigger_code::SEARCH_SECTION_SPOILS),
            "an unemptied body keeps its trigger"
        );

        // Emptying the body retires the row: search everything out.
        state.interactives.inside_aim[spoils_index] = true;
        state.handle_gameplay_input(
            &map,
            &mut context,
            &mut JavaRandom::new(2),
            &FrameInput {
                fire: true,
                ..FrameInput::default()
            },
            200,
            false,
            &mut effects,
        );
        for _ in 0..loot.len() {
            state.handle_shop_input(
                &mut context,
                &FrameInput {
                    shop_confirm: true,
                    ..FrameInput::default()
                },
                &mut effects,
            );
        }
        assert_eq!(
            context
                .inventory
                .iter()
                .map(|item| item.item_type)
                .collect::<Vec<_>>(),
            std::iter::once(item_id::FORT_12_PISTOL)
                .chain(loot.iter().copied())
                .collect::<Vec<_>>(),
            "taking everything moves the haul into the inventory"
        );
        assert!(
            !state.interactive_trigger_codes[0].contains(&trigger_code::SEARCH_SECTION_SPOILS),
            "an emptied body stops being a target"
        );
    }

    #[test]
    fn auto_pickup_grants_the_ordinary_items_at_the_kill() {
        let mut map = one_enemy_map(0.0, [0.0, 0.0, 0.0], [4.0, 0.0, 0.0]);
        map.sections[0].indices = vec![
            item_id::FIELD_FIRST_AID_KIT.0 as u8,
            item_id::AKS_74U_MAGAZINE.0 as u8,
        ];
        let mut state = firing_state(&map, crate::CharacterRig::default());
        state.auto_pickup = true;
        state.enemies.aimed = 0;
        let mut context = DialogueContext::default();
        let mut effects = FrameEffects::default();
        let mut random = JavaRandom::new(7);

        state.record_enemy_defeat(&map, &mut context, &mut random, &mut effects);

        assert_eq!(
            context
                .inventory
                .iter()
                .map(|item| item.item_type)
                .collect::<Vec<_>>(),
            vec![item_id::FIELD_FIRST_AID_KIT, item_id::AKS_74U_MAGAZINE],
            "the opt-in grants the items directly"
        );
        assert!(
            !state.interactive_trigger_codes[0].contains(&trigger_code::SEARCH_SECTION_SPOILS),
            "nothing is left to search"
        );
    }

    #[test]
    fn clearing_corpse_clear_rewards_restores_the_recovered_automatic_award() {
        let mut map = one_enemy_map(0.0, [0.0, 0.0, 0.0], [4.0, 0.0, 0.0]);
        map.sections[0].indices = vec![
            item_id::FIELD_FIRST_AID_KIT.0 as u8,
            item_id::AKS_74U_MAGAZINE.0 as u8,
        ];
        let mut state = firing_state(&map, crate::CharacterRig::default());
        state.corpse_clear_rewards = false;
        state.enemies.aimed = 0;
        let mut context = DialogueContext::default();
        let mut effects = FrameEffects::default();
        let mut random = JavaRandom::new(7);

        state.record_enemy_defeat(&map, &mut context, &mut random, &mut effects);

        assert_eq!(
            context
                .inventory
                .iter()
                .map(|item| item.item_type)
                .collect::<Vec<_>>(),
            vec![item_id::FIELD_FIRST_AID_KIT, item_id::AKS_74U_MAGAZINE],
            "the oracle policy grants the recovered award at the kill"
        );
        assert_eq!(state.clear_reward_items[0], vec![ItemId(0), ItemId(0)]);
        assert_eq!(state.loot_body_by_section[0], None);

        // A standalone ambush still stages its spoils on the corpse: the
        // encounter is an addition with no recovered award to return to.
        state.defeated[0][0] = false;
        state.enemies.defeated_count = 0;
        state.ambush = Some(resident_ambush());
        state.clear_reward_items[0] = vec![item_id::FIELD_FIRST_AID_KIT];
        let before = context.inventory.len();
        state.record_enemy_defeat(&map, &mut context, &mut random, &mut effects);
        assert_eq!(context.inventory.len(), before);
        assert_eq!(state.loot_body_by_section[0], Some(0));
        assert_eq!(
            state.clear_reward_items[0],
            vec![item_id::FIELD_FIRST_AID_KIT]
        );
    }

    /// The recovered strobe: dark outside the firing window, and inside it a
    /// 150 ms on / 150 ms off square wave on the *movement cycle's* clock.
    ///
    /// The trap this pins is the 2,000 ms cycle being confused with the
    /// 2,800 ms `pers.m3g` clip. `elapsed` here is time since
    /// `updateEnemyRuntime` rolled the stance, and the flash is lit whenever
    /// `elapsed % 300 <= 150` -- five pulses across the 1,500 ms hold, the
    /// first of them starting at 300 ms rather than at the window's own 250
    /// ms edge.
    #[test]
    fn the_muzzle_flash_strobes_on_the_movement_cycle_inside_the_firing_window() {
        let map = one_enemy_map(0.0, [0.0, 0.0, 0.0], [4.0, 0.0, 0.0]);
        let rig = crate::CharacterRig::from_muzzle_flash_transform(stalker_scene::NodeTransform {
            translation: [0.0, 1.4, 0.717],
            ..Default::default()
        });
        let mut state = firing_state(&map, rig);
        let cycle = ENEMY_MOVEMENT_CYCLE_MILLIS;

        let mut lit = Vec::new();
        for elapsed in 0..=cycle {
            state.simulation_time_millis = elapsed as i64;
            state.animate_enemy_movement(&map, 0, ENEMY_SPAWN_STANCE);
            if state.enemies.muzzle_flash.visible {
                lit.push(elapsed);
            }
        }

        // Collapse the lit milliseconds into pulses.
        let mut pulses: Vec<(i32, i32)> = Vec::new();
        for millisecond in lit {
            match pulses.last_mut() {
                Some(last) if last.1 + 1 == millisecond => last.1 = millisecond,
                _ => pulses.push((millisecond, millisecond)),
            }
        }
        // Five 150 ms pulses on 300 ms centres, the first at 300 ms rather
        // than at the window's own 250 ms edge, and the last ending at 1,650
        // -- 100 ms before the window closes.
        assert_eq!(
            pulses,
            vec![
                (300, 450),
                (600, 750),
                (900, 1_050),
                (1_200, 1_350),
                (1_500, 1_650),
            ]
        );
        // And it is not the clip's clock: `pers.m3g` is 2,800 ms long and
        // would put the pulses somewhere else entirely.
        assert_eq!(cycle, 2_000);
    }

    /// The ending cutscene shortens the movement cycle to 500 ms, and the
    /// firing window is written in absolute milliseconds either side of the
    /// half -- so at that cycle it becomes `(-500, 1,000)` and swallows the
    /// whole cycle. The tableau's enemy therefore never walks and never
    /// leaves the window: it stands there strobing for as long as the
    /// cutscene runs.
    ///
    /// Java's remainder keeps the sign of its dividend, so the negative half
    /// of that window is *lit* rather than dark. Rust's `%` agrees, and this
    /// pins that they do.
    #[test]
    fn the_ending_cutscenes_short_cycle_leaves_the_flash_permanently_striking() {
        let map = one_enemy_map(0.0, [0.0, 0.0, 0.0], [4.0, 0.0, 0.0]);
        let mut state = firing_state(&map, crate::CharacterRig::default());
        // `beginEndingCutscene`: the cycle accelerates and nothing resets the
        // deadline, so the whole cycle sits inside the firing window.
        state.enemies.movement_cycle_millis = 500;
        state.enemies.cycle_ends_at_millis[0] = 500;

        let mut lit = 0usize;
        let mut dark = 0usize;
        let mut walked = false;
        for now in 0..500 {
            state.simulation_time_millis = now as i64;
            state.animate_enemy_movement(&map, 0, ENEMY_SPAWN_STANCE);
            assert!(
                state.enemies.damage_window_active,
                "the whole 500 ms cycle is inside the firing window at {now}"
            );
            if state.enemies.muzzle_flash.visible {
                lit += 1;
            } else {
                dark += 1;
            }
            walked |= state.enemies.node_translations[0] != [0.0, 0.0, 0.0];
        }
        assert!(!walked, "the tableau's enemy never walks");
        assert!(lit > 100 && dark > 100, "{lit} lit, {dark} dark");

        // A negative elapsed -- the cycle deadline still ahead -- is inside
        // the window and on the lit half of Java's signed remainder.
        state.simulation_time_millis = 0;
        state.enemies.cycle_ends_at_millis[0] = 700;
        state.animate_enemy_movement(&map, 0, ENEMY_SPAWN_STANCE);
        assert!(
            state.enemies.muzzle_flash.visible,
            "elapsed is -200, and -200 % 300 is -200 -- at most 150, so lit. \
             An unsigned remainder would read 200 here and go dark."
        );
    }

    /// The strobe places the sprite at the *firing enemy's barrel*, which is
    /// the group's own translation plus the rig's yawed muzzle offset -- not
    /// at the enemy's feet and not at the walk destination.
    #[test]
    fn the_flash_sits_at_the_firing_enemys_muzzle() {
        let map = one_enemy_map(90.0, [10.0, 0.0, -4.0], [14.0, 0.0, -4.0]);
        let rig = crate::CharacterRig::from_muzzle_flash_transform(stalker_scene::NodeTransform {
            translation: [0.0, 1.4, 0.717],
            ..Default::default()
        });
        let mut state = firing_state(&map, rig);
        state.enemies.node_translations[0] = [12.0, 0.0, -4.0];
        state.simulation_time_millis = 900;
        state.animate_enemy_movement(&map, 0, ENEMY_SPAWN_STANCE);

        assert!(state.enemies.muzzle_flash.visible);
        let position = state.enemies.muzzle_flash.position;
        // Ninety degrees about +Y sends the rig's forward (+Z) to +X, so the
        // barrel leads the body along X and stands 1.4 above the ground.
        assert!((position[0] - 12.717).abs() < 1e-4, "{position:?}");
        assert!((position[1] - 1.4).abs() < 1e-4, "{position:?}");
        assert!((position[2] + 4.0).abs() < 1e-4, "{position:?}");
        assert_ne!(
            position, state.enemies.node_translations[0],
            "the flash is at the barrel, not at the enemy's origin"
        );
    }

    #[test]
    fn a_defeat_places_and_enables_the_blood_marker_at_the_stance_anchor() {
        let map = one_enemy_map(0.0, [10.0, 0.0, -4.0], [14.0, 0.0, -4.0]);
        let rig = crate::CharacterRig::from_target_anchor_transforms(
            stalker_scene::NodeTransform {
                translation: [0.0, 0.6, 0.2],
                ..Default::default()
            },
            stalker_scene::NodeTransform {
                translation: [0.0, 1.4, 0.2],
                ..Default::default()
            },
        );
        let mut state = firing_state(&map, rig);
        state.enemies.aimed = 0;
        state.enemies.direction[0] = ENEMY_SPAWN_STANCE;
        state.enemies.node_translations[0] = [10.0, 0.0, -4.0];
        state.simulation_time_millis = 1_000;
        let mut context = DialogueContext::default();
        let mut effects = FrameEffects::default();
        let mut random = JavaRandom::new(7);

        state.record_enemy_defeat(&map, &mut context, &mut random, &mut effects);

        assert!(state.enemies.target_marker.visible);
        assert_eq!(state.enemies.target_marker.position, [10.0, 1.4, -3.8]);
        assert_eq!(state.enemies.target_marker.hide_after_millis, 1_200);
    }

    /// A survivor bleeds too. The recovered game placed the blood billboard
    /// only in `recordEnemyDefeat`, which was complete while a landed shot
    /// *was* a kill; with faction hit points, a hit that leaves the enemy
    /// standing must still show that the aim was good.
    #[test]
    fn a_survived_hit_places_the_blood_marker_without_defeating_the_enemy() {
        let map = one_enemy_map(0.0, [10.0, 0.0, -4.0], [14.0, 0.0, -4.0]);
        let rig = crate::CharacterRig::from_target_anchor_transforms(
            stalker_scene::NodeTransform {
                translation: [0.0, 0.6, 0.2],
                ..Default::default()
            },
            stalker_scene::NodeTransform {
                translation: [0.0, 1.4, 0.2],
                ..Default::default()
            },
        );
        let mut state = firing_state(&map, rig);
        state.player.switch_animation_active = false;
        state.player.current_weapon_slot = weapon_slot::PISTOL;
        state.player.hostile_target_in_crosshair = true;
        state.enemies.aimed = 0;
        state.enemies.direction[0] = ENEMY_SPAWN_STANCE;
        state.enemies.node_translations[0] = [10.0, 0.0, -4.0];
        // A mercenary: three hit points against the pistol's one damage.
        state.enemies.variants[0] = crate::items::EnemyArchetype::MercenaryAk47;
        state.simulation_time_millis = 1_000;
        let mut context = DialogueContext::default();
        let mut effects = FrameEffects::default();
        // A generator whose first rolls all land the shot, so the test
        // measures the hit-point rule rather than the accuracy roll.
        let mut random = JavaRandom::new(4);

        let mut landed = 0;
        while landed < 2 {
            state.player.weapon_ammo_by_slot[weapon_slot::PISTOL.index()] = 12;
            state.enemies.target_marker.visible = false;
            state.fire_weapon(&map, &mut context, &mut random, &mut effects);
            if !state.enemies.target_marker.visible {
                // The roll missed; misses draw no blood and cost only ammunition.
                continue;
            }
            landed += 1;
            assert_eq!(
                state.enemies.target_marker.position,
                [10.0, 1.4, -3.8],
                "the blood sits on the enemy's stance anchor, hit {landed}",
            );
            assert!(
                !state.defeated[state.current_section][0],
                "a mercenary survives {landed} pistol hits",
            );
        }

        state.player.weapon_ammo_by_slot[weapon_slot::PISTOL.index()] = 12;
        while !state.defeated[state.current_section][0] {
            state.fire_weapon(&map, &mut context, &mut random, &mut effects);
            state.player.weapon_ammo_by_slot[weapon_slot::PISTOL.index()] = 12;
        }
        assert!(
            state.enemies.target_marker.visible,
            "the kill bleeds as well"
        );
    }

    /// The walk moves the character group across the whole leg the rolled
    /// stance picked.
    ///
    /// This is the failure that one shared position array caused: with the
    /// destination row overwritten by each frame's interpolation,
    /// `travelled` shrinks every frame and the enemy converges back onto its
    /// spawn point instead of crossing to the alternate position.
    #[test]
    fn the_walk_reaches_the_destination_the_roll_picked() {
        let map = one_enemy_map(0.0, [0.0, 0.0, 0.0], [4.0, 0.0, 0.0]);
        let mut state = firing_state(&map, crate::CharacterRig::default());
        let span = ENEMY_MOVEMENT_CYCLE_MILLIS / 2 - 750;

        // Walk the outbound ramp in the frame steps a real host takes.
        for elapsed in (0..=span).step_by(40) {
            state.simulation_time_millis = elapsed as i64;
            state.animate_enemy_movement(&map, 0, ENEMY_SPAWN_STANCE);
        }
        state.simulation_time_millis = span as i64;
        state.animate_enemy_movement(&map, 0, ENEMY_SPAWN_STANCE);
        assert!(
            (state.enemies.node_translations[0][0] - 4.0).abs() < 1e-4,
            "the enemy stopped at {:?} instead of its destination",
            state.enemies.node_translations[0]
        );
        // The destination row is untouched by the walk: it is what
        // `travelled` measures against.
        assert_eq!(state.enemies.current_positions[0], [4.0, 0.0, 0.0]);

        // The return ramp brings it back to the spawn point.
        state.simulation_time_millis = ENEMY_MOVEMENT_CYCLE_MILLIS as i64;
        state.animate_enemy_movement(&map, 0, ENEMY_SPAWN_STANCE);
        assert!(
            state.enemies.node_translations[0][0].abs() < 1e-4,
            "the enemy did not walk back: {:?}",
            state.enemies.node_translations[0]
        );
    }

    /// A plan still riding the marker toward its rolled fraction.
    fn riding_ambush(
        origin: i32,
        destination: i32,
        fraction: u16,
    ) -> crate::encounter::PlannedAmbush {
        crate::encounter::PlannedAmbush {
            map: crate::encounter::EncounterMap {
                level: 21,
                map_location: 7,
            },
            archetypes: Vec::new(),
            reward: None,
            route: crate::encounter::EncounterRoute {
                origin_location: origin,
                destination_location: destination,
                fraction_per_mille: fraction,
            },
            resident: false,
        }
    }

    /// A plan whose standalone room is the loaded level.
    fn resident_ambush() -> crate::encounter::PlannedAmbush {
        crate::encounter::PlannedAmbush {
            resident: true,
            ..riding_ambush(0, 1, 500)
        }
    }

    fn fresh() -> (GameplayState, DialogueContext, JavaRandom) {
        let map = synthetic_map();
        let mut context = DialogueContext::default();
        let mut random = JavaRandom::new(1);
        let mut effects = FrameEffects::default();
        let mut state = GameplayState::new_game(
            &map,
            crate::CharacterRig::default(),
            0,
            &mut context,
            &mut random,
            &BTreeMap::from([("kobold".to_owned(), 1)]),
            &mut effects,
        );
        // A fresh campaign opens on the narrative; these fixtures exercise
        // play, so dismiss it through the recovered input arm.
        let dismiss = FrameInput {
            dismiss_narrative: true,
            ..FrameInput::default()
        };
        state.handle_gameplay_input(
            &map,
            &mut context,
            &mut random,
            &dismiss,
            0,
            false,
            &mut effects,
        );
        assert_eq!(state.mode, PlayMode::Playing);
        (state, context, random)
    }

    /// `resetForNewGame` raises `openingNarrativePending`, so the fresh
    /// campaign's first load lands in the OPENING_NARRATIVE world mode; the
    /// recovered dismissal enters play and clears the pending flag.
    #[test]
    fn a_new_game_opens_on_the_opening_narrative() {
        let map = synthetic_map();
        let mut context = DialogueContext::default();
        let mut random = JavaRandom::new(1);
        let mut effects = FrameEffects::default();
        let mut state = GameplayState::new_game(
            &map,
            crate::CharacterRig::default(),
            0,
            &mut context,
            &mut random,
            &BTreeMap::new(),
            &mut effects,
        );
        assert_eq!(state.mode, PlayMode::OpeningNarrative);
        assert!(state.opening_narrative_pending);
        // OPENING_NARRATIVE is not in updateWorld's early-return list: the
        // simulation clock runs under the narrative.
        let mut effects = FrameEffects::default();
        state.frame(
            &map,
            &mut context,
            &mut random,
            &FrameInput::default(),
            200,
            false,
            None,
            &mut effects,
        );
        assert_eq!(state.mode, PlayMode::OpeningNarrative);
        assert_eq!(state.simulation_time_millis, 200);
        // The dismissal (right soft, or the scroll running out) enters play.
        let mut effects = FrameEffects::default();
        state.frame(
            &map,
            &mut context,
            &mut random,
            &FrameInput {
                dismiss_narrative: true,
                ..FrameInput::default()
            },
            300,
            false,
            None,
            &mut effects,
        );
        assert_eq!(state.mode, PlayMode::Playing);
        assert!(!state.opening_narrative_pending);
    }

    #[test]
    fn a_new_game_carries_the_recovered_baseline() {
        let (state, context, _) = fresh();
        assert_eq!(state.player.current_health, 100);
        assert_eq!(state.player.weapon_ammo_by_slot, [12, 0, 0, 0]);
        assert!(state.player.switch_animation_active);
        assert_eq!(context.money, 0);
        assert_eq!(context.inventory, vec![item_id::FORT_12_PISTOL]);
        assert_eq!(context.attributes["player-level"], 1);
        assert_eq!(
            context
                .dialogue_phases
                .get(&stalker_content::DialogueId::new("kobold").unwrap()),
            Some(&1)
        );
    }

    /// Every band raises the level with `max`, except the last: at 1230 or
    /// more experience the original applies `Math.min(10, playerLevel)`,
    /// which lowers toward 10, so level 10 is unreachable through this path.
    #[test]
    fn experience_bands_preserve_the_level_ten_defect() {
        let (mut state, mut context, _) = fresh();
        let mut effects = FrameEffects::default();
        for (experience, expected) in [
            (0, 1),
            (149, 1),
            (150, 2),
            (390, 5),
            (1009, 8),
            (1010, 9),
            (1229, 9),
        ] {
            context.attributes.insert("player-level".into(), 1);
            context.attributes.insert("experience".into(), experience);
            effects.game.clear();
            state.update_player_level_from_experience(&mut context, &mut effects);
            assert_eq!(
                context.attributes["player-level"], expected,
                "experience {experience}"
            );
            assert_eq!(
                effects.game,
                (expected > 1)
                    .then_some(GameEvent::LevelNotification { level: expected })
                    .into_iter()
                    .collect::<Vec<_>>(),
                "experience {experience} announces exactly an actual level increase"
            );
        }
        // The defective final band: min(10, level) leaves a level-1 player at
        // 1 and a level-9 player at 9; only a level above 10 would drop.
        for (level, expected) in [(1, 1), (9, 9), (12, 10)] {
            context.attributes.insert("player-level".into(), level);
            context.attributes.insert("experience".into(), 2000);
            effects.game.clear();
            state.update_player_level_from_experience(&mut context, &mut effects);
            assert_eq!(
                context.attributes["player-level"], expected,
                "level {level}"
            );
            assert!(
                effects.game.is_empty(),
                "the defective final band never raises a level"
            );
        }

        state.item_notifications = false;
        context.attributes.insert("player-level".into(), 1);
        context.attributes.insert("experience".into(), 150);
        state.update_player_level_from_experience(&mut context, &mut effects);
        assert_eq!(context.attributes["player-level"], 2);
        assert!(
            effects.game.is_empty(),
            "the notification policy only gates chrome"
        );
    }

    #[test]
    fn quest_items_cap_at_five_slots_and_the_pistol_cannot_be_removed() {
        let (mut state, mut context, _) = fresh();
        let mut effects = FrameEffects::default();
        for _ in 0..7 {
            state.add_inventory_item(&mut context, item_id::QUEST_ITEM_127, &mut effects);
        }
        assert_eq!(
            context.quest_items,
            vec![item_id::QUEST_ITEM_127; 5],
            "the sixth and seventh quest items are silently dropped"
        );
        assert_eq!(
            context.inventory,
            vec![item_id::FORT_12_PISTOL],
            "the quest tail never reaches the carried slots"
        );
        state.remove_inventory_item(&mut context, item_id::FORT_12_PISTOL);
        assert_eq!(context.inventory, vec![item_id::FORT_12_PISTOL]);
    }

    #[test]
    fn the_carry_weight_gate_rejects_and_money_self_activates() {
        let (mut state, mut context, _) = fresh();
        let mut effects = FrameEffects::default();
        // 350 tenths limit; the pistol already weighs 10.
        state.player.maximum_carry_weight_tenths = 12;
        state.add_inventory_item(&mut context, item_id::AK_47, &mut effects);
        assert!(
            !has_item(&context, item_id::AK_47),
            "an over-limit rifle is refused"
        );
        state.player.maximum_carry_weight_tenths = 350;
        state.add_inventory_item(&mut context, item_id::MONEY_100, &mut effects);
        assert_eq!(context.money, 100);
        assert!(
            !has_item(&context, item_id::MONEY_100),
            "money pickups consume themselves"
        );
        assert!(
            effects
                .game
                .iter()
                .any(|event| matches!(event, crate::GameEvent::MoneyNotification { amount: 100 })),
            "the self-activation reported startMoneyNotification's amount"
        );
    }

    /// The first PDA is shipped permanent kit, like the pistol: no sale, no
    /// gift, no removal. A spare PDA is ordinary goods, and the merchants
    /// keep selling theirs either way.
    #[test]
    fn the_first_pda_is_permanent_kit_and_spares_are_ordinary() {
        let map = map_with_interactive(1);
        let mut context = DialogueContext::default();
        let mut random = JavaRandom::new(1);
        let mut effects = FrameEffects::default();
        let mut state = GameplayState::new_game(
            &map,
            crate::CharacterRig::default(),
            0,
            &mut context,
            &mut random,
            &BTreeMap::new(),
            &mut effects,
        );

        state.add_inventory_item(&mut context, crate::items::PDA, &mut effects);
        let first = crate::items::protected_pda(&context.inventory).expect("the PDA is carried");
        state.add_inventory_item(&mut context, crate::items::PDA, &mut effects);
        assert_eq!(
            crate::items::protected_pda(&context.inventory),
            Some(first),
            "the first acquired occurrence stays the protected one"
        );

        // The recovered scan removes the spare and passes over the first.
        state.remove_inventory_item(&mut context, crate::items::PDA);
        assert_eq!(
            context
                .inventory
                .iter()
                .filter(|item| item.item_type == crate::items::PDA)
                .map(|item| item.id)
                .collect::<Vec<_>>(),
            vec![first],
            "the spare left; the first PDA cannot"
        );
        let slot = context
            .inventory
            .iter()
            .position(|item| item.id == first)
            .expect("the protected PDA is carried");
        state.remove_inventory_item(&mut context, crate::items::PDA);
        state.remove_inventory_slot(&mut context, slot);
        assert!(
            has_item(&context, crate::items::PDA),
            "no removal path takes the protected occurrence"
        );

        // A carried PDA removes the trader row — the protected occurrence
        // can never leave the inventory, so the offer would be dead stock.
        // The sell list still offers exactly the spare.
        state.add_inventory_item(&mut context, crate::items::PDA, &mut effects);
        state.dispatch_world_entity_interaction(&mut context, 0, &mut effects);
        assert!(
            !state
                .shop
                .as_ref()
                .expect("the merchant opened")
                .counterparty_items
                .contains(&crate::items::PDA),
            "an owned PDA leaves the merchant stock"
        );
        let listed_pdas = state
            .shop_player_inventory(ShopScreen::Trade, &context.inventory)
            .iter()
            .filter(|item| **item == crate::items::PDA)
            .count();
        assert_eq!(
            listed_pdas, 1,
            "exactly the spare PDA is sellable; the first is equipped kit"
        );
    }

    /// **Shipped addition.** Merchants offer the PDA only while the player
    /// carries none. Buying one makes it the protected first occurrence,
    /// which no sale or gift can remove, so the trader row disappears with
    /// the purchase and never returns.
    #[test]
    fn merchants_offer_the_pda_only_until_one_is_owned() {
        let map = map_with_interactive(1);
        let mut context = DialogueContext::default();
        let mut random = JavaRandom::new(1);
        let mut effects = FrameEffects::default();
        let mut state = GameplayState::new_game(
            &map,
            crate::CharacterRig::default(),
            0,
            &mut context,
            &mut random,
            &BTreeMap::new(),
            &mut effects,
        );

        state.dispatch_world_entity_interaction(&mut context, 0, &mut effects);
        assert!(
            state
                .shop
                .as_ref()
                .expect("the merchant opened")
                .counterparty_items
                .contains(&crate::items::PDA),
            "with no PDA carried the merchant offers one"
        );
        state.close_shop(false, &mut effects);

        state.add_inventory_item(&mut context, crate::items::PDA, &mut effects);
        state.dispatch_world_entity_interaction(&mut context, 0, &mut effects);
        assert!(
            !state
                .shop
                .as_ref()
                .expect("the merchant reopened")
                .counterparty_items
                .contains(&crate::items::PDA),
            "one owned PDA removes the trader row for good"
        );
    }

    /// A level point spent on carry weight is real: the +50-tenths step
    /// raises the same gate `addInventoryItem` checks, so a pickup refused
    /// one tenth short fits after the upgrade. Unlike the accuracy stat,
    /// nothing ever rewrites the carry maximum, so the point persists.
    #[test]
    fn a_weight_point_raises_the_carry_gate_by_five() {
        let (mut state, mut context, _) = fresh();
        let mut effects = FrameEffects::default();
        context.attributes.insert("player-level".into(), 1);
        // Room for everything carried, one tenth short of the rifle.
        state.player.maximum_carry_weight_tenths =
            carried_weight_tenths(&context) + item_weight_tenths(item_id::AK_47) - 1;
        state.add_inventory_item(&mut context, item_id::AK_47, &mut effects);
        assert!(
            !has_item(&context, item_id::AK_47),
            "one tenth short refuses the rifle"
        );

        state.upgrade_attribute(&context, 2);
        assert_eq!(state.player.attribute_upgrade_counts, [0, 0, 1]);
        state.add_inventory_item(&mut context, item_id::AK_47, &mut effects);
        assert!(
            has_item(&context, item_id::AK_47),
            "the +5.0 carry point admits the refused rifle"
        );
    }

    /// A fresh game after `resetForNewGame`: only location 1 is repeatable
    /// and location 0 is where the player stands, so exactly those two are
    /// available — and the crash site never appears in the journal.
    #[test]
    fn a_fresh_game_offers_exactly_one_destination_and_an_empty_journal() {
        let (_, context, _) = fresh();
        let available: Vec<i32> = (0..17)
            .filter(|id| is_map_location_available(&context, 0, *id, false))
            .collect();
        assert_eq!(available, vec![0, 1], "the crash site and the first camp");
        assert!(has_alternative_map_location(&context, 0, false));
        // Location 1 is repeatable but absent from `mapLocationOrder`, so the
        // journal is empty on a fresh game.
        assert!(available_map_journal(&context, 0, false).is_empty());
    }

    /// A closed location is unavailable — unless you are standing on it.
    #[test]
    fn the_current_location_overrides_a_closed_entry() {
        let mut context = DialogueContext::default();
        let name = crate::locations::location_name(5);
        context.unlocked_locations.insert(name.clone());
        context.closed_locations.insert(name);
        assert!(!is_map_location_available(&context, 0, 5, false));
        assert!(is_map_location_available(&context, 5, 5, false));
    }

    /// Mid-encounter the current-location courtesy is off: a spent
    /// one-time origin disappears from the map — no table lists it — while
    /// a camp origin stays reachable through its repeatable entry. The
    /// recovered map keeps the courtesy.
    #[test]
    fn an_encounter_map_lists_no_spent_origin() {
        let mut context = DialogueContext::default();
        context
            .closed_locations
            .insert(crate::locations::location_name(3));
        context
            .repeatable_locations
            .insert(crate::locations::location_name(1));
        assert!(
            !is_map_location_available(&context, 3, 3, true),
            "the spent origin is gone from the encounter map"
        );
        assert!(
            is_map_location_available(&context, 3, 1, true),
            "the camp stays reachable"
        );
        assert!(
            is_map_location_available(&context, 3, 3, false),
            "the recovered map keeps the current-location courtesy"
        );
    }

    /// The back-to-back ambush exclusion survives a save. `previous_location`
    /// rides the wire — a camp save and reload must still remember the level
    /// just departed — while a save that predates the field restores as -1
    /// and filters by origin alone.
    #[test]
    fn the_previous_location_survives_the_save_wire() {
        let map = one_enemy_map(0.0, [0.0, 0.0, 0.0], [4.0, 0.0, 0.0]);
        let mut context = DialogueContext::default();
        let mut random = JavaRandom::new(1);
        let mut effects = FrameEffects::default();
        let mut state = GameplayState::new_game(
            &map,
            crate::CharacterRig::default(),
            0,
            &mut context,
            &mut random,
            &BTreeMap::new(),
            &mut effects,
        );
        state.previous_location = 3;
        let wire = serde_json::to_string(&state).unwrap();
        assert!(wire.contains("\"previous_location\":3"));
        let restored: GameplayState = serde_json::from_str(&wire).unwrap();
        assert_eq!(restored.previous_location, 3);

        let legacy = wire.replace("\"previous_location\":3,", "");
        assert!(!legacy.contains("previous_location"));
        let restored: GameplayState = serde_json::from_str(&legacy).unwrap();
        assert_eq!(restored.previous_location, -1, "pre-field saves forget");
    }

    /// The whole ambush plan rides the campaign save wire as one value —
    /// there is no session-side half for a save or reload to shear off.
    #[test]
    fn the_ambush_plan_rides_the_save_wire_whole() {
        let (mut state, _, _) = fresh();
        state.ambush = Some(riding_ambush(3, 6, 250));
        let wire = serde_json::to_string(&state).unwrap();
        let restored: GameplayState = serde_json::from_str(&wire).unwrap();
        assert_eq!(restored.ambush, state.ambush);

        let legacy = serde_json::to_string(&{
            let (mut bare, _, _) = fresh();
            bare.ambush = None;
            bare
        })
        .unwrap();
        let restored: GameplayState =
            serde_json::from_str(&legacy.replace("\"ambush\":null,", "")).unwrap();
        assert_eq!(restored.ambush, None, "pre-field saves carry no plan");
    }

    /// The confirm arm's roll guards: neither mandatory tutorial exit from
    /// l0 to the stalkers' camp may insert a fight, while the same shipped
    /// tables do roll ambushes on an ordinary road to a camp.
    #[test]
    fn the_tutorial_departure_never_rolls_and_an_ordinary_road_can() {
        let confirm = FrameInput {
            fire: true,
            ..FrameInput::default()
        };
        for section in [0usize, 1] {
            for seed in 0..64i64 {
                let (mut state, mut context, _) = fresh();
                state.random_encounters = true;
                state.current_section = section;
                context
                    .unlocked_locations
                    .insert(crate::locations::location_name(1));
                state.enter_map_travel_screen(&mut context);
                state.selected_location = 1;
                let mut random = JavaRandom::new(seed);
                let mut effects = FrameEffects::default();
                state.handle_map_travel_input(&mut context, &confirm, 0, &mut random, &mut effects);
                assert!(state.travel.active, "the tutorial journey departs");
                assert_eq!(state.ambush, None, "the tutorial exit stays safe");
            }
        }

        let mut rolled = 0;
        for seed in 0..64i64 {
            let (mut state, mut context, _) = fresh();
            state.random_encounters = true;
            state.current_location = 3;
            context
                .unlocked_locations
                .insert(crate::locations::location_name(6));
            state.enter_map_travel_screen(&mut context);
            state.selected_location = 6;
            let mut random = JavaRandom::new(seed);
            let mut effects = FrameEffects::default();
            state.handle_map_travel_input(&mut context, &confirm, 0, &mut random, &mut effects);
            if let Some(plan) = &state.ambush {
                rolled += 1;
                assert_eq!(plan.route.origin_location, 3);
                assert_eq!(plan.route.destination_location, 6);
                assert_ne!(plan.map.map_location, 3, "no copy of the origin");
                assert!(!plan.resident);
            }
        }
        assert!(rolled > 0, "the shipped tables ambush an ordinary road");
    }

    /// Confirming while the marker is moving is ignored; confirming on the
    /// location you are standing on returns to the previous mode instead of
    /// travelling; and confirming a reachable destination moves
    /// `currentLocationId` immediately while the marker only catches up
    /// later.
    #[test]
    fn map_confirm_arms_follow_the_recovered_branches() {
        let (mut state, mut context, mut random) = fresh();
        context.flags.insert("map-available".to_owned());
        state.enter_map_travel_screen(&mut context);
        assert_eq!(state.mode, PlayMode::WorldMap);
        assert_eq!(state.selected_location, 0);

        // Mid-journey confirms are consumed without restarting the journey.
        state.travel.active = true;
        state.current_location = 3;
        state.selected_location = 5;
        let confirm = FrameInput {
            fire: true,
            ..FrameInput::default()
        };
        let mut effects = FrameEffects::default();
        state.handle_map_travel_input(&mut context, &confirm, 7_000, &mut random, &mut effects);
        assert_eq!(state.current_location, 3, "the journey did not restart");

        // Confirming where you stand returns to the previous mode.
        state.travel.active = false;
        state.selected_location = 3;
        state.handle_map_travel_input(&mut context, &confirm, 7_000, &mut random, &mut effects);
        assert_eq!(state.mode, PlayMode::Playing);
        assert!(effects.unpause);

        // Confirming a reachable destination starts the wall-clock journey.
        state.enter_map_travel_screen(&mut context);
        state.current_location = 0;
        state.selected_location = 1;
        state.current_section = 2;
        let mut effects = FrameEffects::default();
        state.handle_map_travel_input(&mut context, &confirm, 9_000, &mut random, &mut effects);
        assert!(state.travel.active);
        assert_eq!(state.travel.started_at_millis, 9_000);
        assert_eq!(state.travel.start_location, 0);
        assert_eq!(state.map_travel_origin_section, 2);
        assert_eq!(state.current_location, 1);
    }

    #[test]
    fn an_encounter_interrupts_the_marker_and_the_next_leg_resumes_from_that_point() {
        let (mut state, mut context, mut random) = fresh();
        context.flags.insert("map-available".to_owned());
        state.enter_map_travel_screen(&mut context);
        state.selected_location = 1;
        let confirm = FrameInput {
            fire: true,
            ..FrameInput::default()
        };
        let mut effects = FrameEffects::default();
        state.handle_map_travel_input(&mut context, &confirm, 0, &mut random, &mut effects);
        assert!(state.travel.active);
        assert_eq!(state.previous_location, 0);
        assert_eq!(state.current_location, 1);

        let mut positions = [[0, 0]; crate::locations::LOCATION_COUNT];
        positions[1] = [30, 0];
        state.ambush = Some(riding_ambush(0, 1, 500));
        state.detect_travel_completion(500, Some(&positions));
        assert_eq!(state.mode, PlayMode::LoadRequested);
        assert_eq!(state.current_location, 0);
        assert_eq!(state.map_position_override, Some([15, 0]));
        assert_eq!(state.map_continuation_destination, Some(1));
        assert!(!state.travel.active);
        assert!(
            state.ambush.as_ref().is_some_and(|plan| !plan.resident),
            "the plan awaits its room; only the load makes it resident"
        );

        // Clearing the encounter restores map availability in the session.
        // Opening it points at the interrupted destination, but confirmation
        // is still the player's action and starts at the fractional dot.
        state.ambush = None;
        state.mode = PlayMode::Playing;
        state.enter_map_travel_screen(&mut context);
        assert_eq!(state.selected_location, 1);
        effects = FrameEffects::default();
        state.handle_map_travel_input(&mut context, &confirm, 1_000, &mut random, &mut effects);
        assert_eq!(state.travel.start_position, Some([15, 0]));

        state.detect_travel_completion(1_501, Some(&positions));
        assert!(state.travel.complete_pending);
        assert_eq!(state.map_position_override, None);
        assert_eq!(state.map_continuation_destination, None);
    }

    /// **Shipped addition.** After a cleared ambush the marker stands at the
    /// route's fractional pixel, not at any location, so confirming the
    /// origin is a real journey back the way the player came — not the
    /// recovered map close, which would strand them in the standalone ambush
    /// room. The retreat resumes from the stored dot; its non-location start
    /// point already suppresses a second ambush.
    #[test]
    fn confirming_the_origin_after_an_ambush_travels_back_instead_of_closing() {
        let (mut state, mut context, mut random) = fresh();
        // Arm the roll for real: the continuation guard, not a disabled
        // policy, must be what keeps the retreat ambush-free.
        state.random_encounters = true;
        context.flags.insert("map-available".to_owned());
        state.enter_map_travel_screen(&mut context);
        state.selected_location = 1;
        let confirm = FrameInput {
            fire: true,
            ..FrameInput::default()
        };
        let mut effects = FrameEffects::default();
        state.handle_map_travel_input(&mut context, &confirm, 0, &mut random, &mut effects);
        let mut positions = [[0, 0]; crate::locations::LOCATION_COUNT];
        positions[1] = [30, 0];
        state.ambush = Some(riding_ambush(0, 1, 500));
        state.detect_travel_completion(500, Some(&positions));
        assert_eq!(state.map_position_override, Some([15, 0]));

        // The reopened map preselects the interrupted destination; stepping
        // the selection back to the origin and confirming starts the
        // retreat instead of closing the screen.
        state.ambush = None;
        state.mode = PlayMode::Playing;
        state.enter_map_travel_screen(&mut context);
        assert_eq!(state.selected_location, 1, "the interrupted destination");
        state.selected_location = 0;
        effects = FrameEffects::default();
        state.handle_map_travel_input(&mut context, &confirm, 1_000, &mut random, &mut effects);
        assert_eq!(
            state.mode,
            PlayMode::WorldMap,
            "the confirm is not the recovered close"
        );
        assert!(state.travel.active, "the retreat is a real journey");
        assert_eq!(state.travel.start_position, Some([15, 0]));
        assert!(
            state.ambush.is_none(),
            "a continuation from the fractional dot never rolls"
        );

        state.detect_travel_completion(2_000, Some(&positions));
        assert!(
            state.travel.complete_pending,
            "the retreat lands at the origin and reloads it"
        );
        assert_eq!(state.current_location, 0);
        assert_eq!(state.map_position_override, None);
    }

    /// The encounter room may rebuild its own runtime, but a retreat must
    /// consume the parked origin exactly once. In particular, defeated
    /// enemies and already-spent rewards/triggers cannot respawn merely
    /// because an ambush interrupted the road.
    #[test]
    fn returning_from_an_ambush_restores_the_departed_location() {
        let map = one_enemy_map(0.0, [0.0, 0.0, 0.0], [4.0, 0.0, 0.0]);
        let (mut state, mut context, mut random) = fresh();
        let mut effects = FrameEffects::default();
        state.current_location = 3;
        state.current_section = 0;
        state.current_connection = 0;
        state.defeated = vec![vec![true]];
        state.cleared_by_location[3][0] = true;
        state.interactive_trigger_codes = vec![vec![TriggerCode(0)]];
        state.clear_reward_items = vec![vec![ItemId(0)]];
        state.loot_body_by_section = vec![Some(0)];
        context.quest_items = vec![ItemId(127)];
        context.flags.insert("map-available".to_owned());
        state.remember_encounter_origin(&context);

        // The parked state is save-backed, including the defeated ledger.
        let wire = serde_json::to_vec(&state).unwrap();
        state = serde_json::from_slice(&wire).unwrap();
        assert_eq!(
            state
                .encounter_origin
                .as_ref()
                .expect("the origin rides the save wire")
                .defeated,
            vec![vec![true]]
        );

        // Boarding the ambush takes the normal reset path for the standalone
        // room but does not consume the origin snapshot.
        state.ambush = Some(riding_ambush(3, 6, 500));
        state.relocate(&map, 3, &mut context, &mut random, &mut effects);
        assert_eq!(state.defeated, vec![vec![false]]);
        assert!(state.encounter_origin.is_some());

        // The other choice is intentionally ordinary: landing anywhere but
        // the origin consumes the snapshot without transplanting its local
        // state into the destination.
        let mut onward = state.clone();
        let mut onward_context = context.clone();
        onward.ambush = None;
        onward.relocate(&map, 6, &mut onward_context, &mut random, &mut effects);
        assert_eq!(onward.defeated, vec![vec![false]]);
        assert!(onward.encounter_origin.is_none());
        assert!(onward_context.quest_items.is_empty());
        assert!(!onward_context.flags.contains("map-available"));

        // Clearing the ambush spends its plan. Landing back at location 3
        // now restores the exact local tables and location-only context.
        state.ambush = None;
        state.relocate(&map, 3, &mut context, &mut random, &mut effects);
        assert_eq!(state.defeated, vec![vec![true]]);
        assert!(state.enemies.rendering_enabled[0]);
        assert_eq!(state.enemies.pose_time_ms[0], ENEMY_CORPSE_POSE_MS as i32);
        assert_eq!(state.interactive_trigger_codes, vec![vec![TriggerCode(0)]]);
        assert_eq!(state.clear_reward_items, vec![vec![ItemId(0)]]);
        assert_eq!(state.loot_body_by_section, vec![Some(0)]);
        assert_eq!(context.quest_items, vec![ItemId(127)]);
        assert!(context.flags.contains("map-available"));
        assert!(
            state.encounter_origin.is_none(),
            "the restored origin is consumed exactly once"
        );
    }

    /// `commitMapTravelSelection` pays the arrival reward only once the map
    /// is available, and closes a non-camp location behind the player.
    #[test]
    fn arriving_pays_the_mission_reward_and_closes_the_location() {
        let (mut state, mut context, _) = fresh();
        // Location 3 is `mapLocationOrder[0]`, worth 20 experience.
        state.current_location = 3;
        state.commit_map_travel_selection(&mut context);
        assert_eq!(
            attribute(&context, "experience"),
            0,
            "nothing is paid before the map is unlocked"
        );

        context.flags.insert("map-available".to_owned());
        state.commit_map_travel_selection(&mut context);
        assert_eq!(attribute(&context, "experience"), 20);
        assert_eq!(
            context
                .dialogue_phases
                .get(&stalker_content::DialogueId::new("rusty").unwrap()),
            Some(&3)
        );
        let name = crate::locations::location_name(3);
        assert!(context.closed_locations.contains(&name));
        assert!(!context.repeatable_locations.contains(&name));

        // Location 6 is a camp: repeatable, never closed.
        state.current_location = 6;
        state.commit_map_travel_selection(&mut context);
        let camp = crate::locations::location_name(6);
        assert!(context.repeatable_locations.contains(&camp));
        assert!(!context.closed_locations.contains(&camp));
    }

    /// The recovered commit pays a location's mission reward on every map
    /// open while the map is available — a farmable quirk. The shipped
    /// policy records the payment per quest and pays exactly once; the
    /// oracle clears the policy and keeps the recovered behavior.
    #[test]
    fn mission_rewards_pay_once_per_quest_under_the_shipped_policy() {
        let (mut state, mut context, _) = fresh();
        context.flags.insert("map-available".to_owned());
        state.current_location = 3;

        assert!(state.single_mission_rewards, "the shipped default");
        state.commit_map_travel_selection(&mut context);
        assert_eq!(attribute(&context, "experience"), 20);
        state.commit_map_travel_selection(&mut context);
        state.commit_map_travel_selection(&mut context);
        assert_eq!(
            attribute(&context, "experience"),
            20,
            "the same quest never pays twice"
        );
        assert!(
            context
                .flags
                .contains("mission-reward-paid-kill-bandits-forest-road"),
            "the payment is recorded under the quest's own flag, got {:?}",
            context.flags
        );
        // Another location's quest still pays its own reward once.
        state.current_location = 10;
        state.commit_map_travel_selection(&mut context);
        assert_eq!(attribute(&context, "experience"), 270);
        state.commit_map_travel_selection(&mut context);
        assert_eq!(attribute(&context, "experience"), 270);

        // The strict recovered policy keeps the farm.
        let (mut state, mut context, _) = fresh();
        context.flags.insert("map-available".to_owned());
        state.single_mission_rewards = false;
        state.current_location = 3;
        state.commit_map_travel_selection(&mut context);
        state.commit_map_travel_selection(&mut context);
        assert_eq!(
            attribute(&context, "experience"),
            40,
            "the recovered commit pays on every map open"
        );
    }

    /// The forward scan wraps past 16 to 1 and can only reach location 0
    /// through the inner reset at 16; the backward scan's floor depends on
    /// standing at the crash site.
    #[test]
    fn map_selection_wraps_follow_the_recovered_scans() {
        let (mut state, mut context, mut random) = fresh();
        state.mode = PlayMode::WorldMap;
        // Fresh game at location 0: available locations are 0 and 1.
        state.current_location = 0;
        state.selected_location = 0;
        let next = FrameInput {
            map_next: true,
            ..FrameInput::default()
        };
        let previous = FrameInput {
            map_previous: true,
            ..FrameInput::default()
        };
        let mut effects = FrameEffects::default();
        state.handle_map_travel_input(&mut context, &next, 0, &mut random, &mut effects);
        assert_eq!(state.selected_location, 1);
        // Forward again: the scan passes 2..16 (all unavailable), resets to 0
        // at 16 — a transient the loop immediately increments past — and
        // comes to rest back on 1. The forward scan can never rest on 0.
        state.handle_map_travel_input(&mut context, &next, 0, &mut random, &mut effects);
        assert_eq!(state.selected_location, 1);
        // Backward at the crash site: from 1 the floor breaks at 0 whether
        // or not it is available; from 0 the scan wraps to 16 and walks down
        // to available 1.
        state.handle_map_travel_input(&mut context, &previous, 0, &mut random, &mut effects);
        assert_eq!(
            state.selected_location, 0,
            "the crash-site floor breaks at 0"
        );
        state.handle_map_travel_input(&mut context, &previous, 0, &mut random, &mut effects);
        assert_eq!(state.selected_location, 1);

        // Away from the crash site the backward floor is 1.
        state.current_location = 6;
        context
            .repeatable_locations
            .insert(crate::locations::location_name(6));
        state.selected_location = 6;
        state.handle_map_travel_input(&mut context, &previous, 0, &mut random, &mut effects);
        assert_eq!(state.selected_location, 1);
    }

    /// The kobold finale jump: departure-time bookkeeping and the load
    /// request, with no save on this path.
    #[test]
    fn the_direct_travel_jump_closes_the_target_and_requests_the_load() {
        let (mut state, mut context, _) = fresh();
        state.current_location = 15;
        state.current_section = 8;
        state.travel_directly_to(&mut context, 16);
        assert_eq!(state.current_location, 16);
        assert_eq!(state.map_travel_origin_section, 8);
        assert_eq!(state.mode, PlayMode::LoadRequested);
        let name = crate::locations::location_name(16);
        assert!(context.closed_locations.contains(&name));
        assert!(!context.repeatable_locations.contains(&name));
        assert!(
            !secret_trader_unlocked(&context),
            "travel does not substitute for completing Parent's coffee quest"
        );
    }

    /// Artifact equipping applies the recovered stat rows and deactivation
    /// reverses them exactly; the pistol can never be deactivated.
    #[test]
    fn artifact_stats_apply_and_reverse_through_the_recovered_rows() {
        let (mut state, mut context, _) = fresh();
        let mut effects = FrameEffects::default();
        state.add_inventory_item(&mut context, item_id::BATTERY, &mut effects);
        state.activate_inventory_item(&mut context, item_id::BATTERY, &mut effects);
        assert_eq!(state.player.radiation_defense_percent, 10);
        assert_eq!(state.player.anomaly_defense_percent, 0, "clamped at zero");
        assert_eq!(state.player.maximum_carry_weight_tenths, 450);
        assert_eq!(state.player.maximum_health, 120);
        let battery_id = context
            .inventory
            .iter()
            .find(|item| item.item_type == item_id::BATTERY)
            .expect("Battery is carried")
            .id;
        assert_eq!(
            state.player.equipped_item_instance_ids_by_slot[3],
            Some(battery_id)
        );
        assert!(state.is_item_type_equipped(&context.inventory, item_id::BATTERY));

        state.deactivate_inventory_item(&mut context, item_id::BATTERY, &mut effects);
        assert_eq!(state.player.radiation_defense_percent, 0);
        assert_eq!(state.player.maximum_carry_weight_tenths, 350);
        assert_eq!(state.player.maximum_health, 100);
        assert_eq!(state.player.equipped_item_instance_ids_by_slot[3], None);
        // Health is clamped down with the maximum.
        assert_eq!(state.player.current_health, 100);

        // The pistol refuses deactivation outright.
        state.deactivate_inventory_item(&mut context, item_id::FORT_12_PISTOL, &mut effects);
        assert!(state.player.equipped_item_instance_ids_by_slot[1].is_some());
    }

    #[test]
    fn carried_occurrences_have_unique_ids_and_duplicate_artifacts_do_not_stack() {
        let (mut state, mut context, _) = fresh();
        let mut effects = FrameEffects::default();
        state.add_inventory_item(&mut context, item_id::BATTERY, &mut effects);
        state.add_inventory_item(&mut context, item_id::BATTERY, &mut effects);
        let batteries: Vec<_> = context
            .inventory
            .iter()
            .filter(|item| item.item_type == item_id::BATTERY)
            .copied()
            .collect();
        assert_eq!(batteries.len(), 2);
        assert_ne!(batteries[0].id, batteries[1].id);

        let first = context
            .inventory
            .iter()
            .position(|item| item.id == batteries[0].id)
            .expect("first Battery occurrence");
        state.activate_inventory_slot(&mut context, first, &mut effects);
        let second = context
            .inventory
            .iter()
            .position(|item| item.id == batteries[1].id)
            .expect("second Battery occurrence");
        state.activate_inventory_slot(&mut context, second, &mut effects);

        assert_eq!(
            state
                .player
                .equipped_item_instance_ids_by_slot
                .iter()
                .filter(|equipped| equipped.is_some())
                .count(),
            2,
            "only the pistol and one Battery are equipped"
        );
        assert_eq!(state.player.radiation_defense_percent, 10);
        assert!(!state.is_inventory_slot_equipped(&context.inventory, second));
    }

    #[test]
    fn equipment_carousel_cannot_use_a_magazine_as_an_equip_action() {
        let (mut state, mut context, _) = fresh();
        let mut effects = FrameEffects::default();
        let rifle = context.push_inventory_item(item_id::AK_47);
        let rifle_slot = context
            .inventory
            .iter()
            .position(|item| item.id == rifle)
            .expect("rifle occurrence");
        state.activate_inventory_slot(&mut context, rifle_slot, &mut effects);
        state.player.weapon_ammo_by_slot[1] = 0;
        let magazine = context.push_inventory_item(item_id::AKS_74U_MAGAZINE);
        let magazine_slot = context
            .inventory
            .iter()
            .position(|item| item.id == magazine)
            .expect("magazine occurrence");

        assert_eq!(
            state.inventory_slot_action(&context.inventory, magazine_slot),
            crate::items::InventorySlotAction::Disabled
        );
        state.activate_inventory_slot(&mut context, magazine_slot, &mut effects);
        assert_eq!(state.player.weapon_ammo_by_slot[1], 0);
        assert!(context.inventory.iter().any(|item| item.id == magazine));
    }

    #[test]
    fn equipping_moves_that_occurrence_to_the_front_without_losing_identity() {
        let (mut state, mut context, _) = fresh();
        let mut effects = FrameEffects::default();
        context.push_inventory_item(item_id::FIELD_FIRST_AID_KIT);
        let battery = context.push_inventory_item(item_id::BATTERY);
        state.activate_inventory_slot(&mut context, 2, &mut effects);

        assert_eq!(context.inventory[0].item_type, item_id::FORT_12_PISTOL);
        assert_eq!(context.inventory[1].id, battery);
        assert_eq!(context.inventory[2].item_type, item_id::FIELD_FIRST_AID_KIT);
    }

    #[test]
    fn inventory_sort_keeps_equipment_first_then_uses_gameplay_categories() {
        let (mut state, mut context, _) = fresh();
        let mut effects = FrameEffects::default();
        context.push_inventory_item(item_id::ENFIELD_L85S_MAGAZINE);
        context.push_inventory_item(item_id::GROZA_OC_14_MAGAZINE);
        context.push_inventory_item(item_id::AKS_74U_MAGAZINE);
        context.push_inventory_item(item_id::FIELD_FIRST_AID_KIT);
        context.push_inventory_item(item_id::MILITARY_FIRST_AID_KIT);
        context.push_inventory_item(item_id::HOLLOW);
        context.push_inventory_item(item_id::LEATHER_JACKET);
        context.push_inventory_item(item_id::AK_47);
        context.push_inventory_item(item_id::ANTI_RADIATION_COMPLEX);
        context.push_inventory_item(item_id::ECOLOGIST_SSP_99);
        context.push_inventory_item(item_id::CHAIN_ARMOR_JACKET);
        context.push_inventory_item(item_id::STALKER_OVERALLS);
        context.push_inventory_item(item_id::SEVA_FLAK_JACKET);
        context.push_inventory_item(item_id::MERCENARY_OVERALLS);
        context.push_inventory_item(item_id::FLASH);
        context.push_inventory_item(item_id::CRYSTAL);
        context.push_inventory_item(item_id::MOONLIGHT);
        context.push_inventory_item(item_id::FIREBALL);
        context.push_inventory_item(item_id::JELLYFISH);
        let battery = context.push_inventory_item(item_id::BATTERY);
        let battery_slot = context
            .inventory
            .iter()
            .position(|item| item.id == battery)
            .expect("Battery occurrence");
        state.activate_inventory_slot(&mut context, battery_slot, &mut effects);

        state.sort_inventory(&mut context.inventory);
        let item_types: Vec<_> = context
            .inventory
            .iter()
            .map(|item| item.item_type)
            .collect();
        assert_eq!(
            item_types,
            vec![
                item_id::FORT_12_PISTOL,
                item_id::BATTERY,
                item_id::AK_47,
                item_id::LEATHER_JACKET,
                item_id::CHAIN_ARMOR_JACKET,
                item_id::MERCENARY_OVERALLS,
                item_id::SEVA_FLAK_JACKET,
                item_id::STALKER_OVERALLS,
                item_id::ECOLOGIST_SSP_99,
                item_id::JELLYFISH,
                item_id::FIREBALL,
                item_id::CRYSTAL,
                item_id::FLASH,
                item_id::MOONLIGHT,
                item_id::HOLLOW,
                item_id::MILITARY_FIRST_AID_KIT,
                item_id::FIELD_FIRST_AID_KIT,
                item_id::ANTI_RADIATION_COMPLEX,
                item_id::AKS_74U_MAGAZINE,
                item_id::GROZA_OC_14_MAGAZINE,
                item_id::ENFIELD_L85S_MAGAZINE,
            ]
        );
    }

    #[test]
    fn equipped_occurrences_always_follow_loadout_order() {
        let (mut state, mut context, _) = fresh();
        let mut effects = FrameEffects::default();
        for item in [item_id::BATTERY, item_id::LEATHER_JACKET, item_id::AK_47] {
            let id = context.push_inventory_item(item);
            let slot = context
                .inventory
                .iter()
                .position(|candidate| candidate.id == id)
                .expect("new occurrence");
            state.activate_inventory_slot(&mut context, slot, &mut effects);
        }

        assert_eq!(
            context
                .inventory
                .iter()
                .take(4)
                .map(|item| item.item_type)
                .collect::<Vec<_>>(),
            vec![
                item_id::AK_47,
                item_id::FORT_12_PISTOL,
                item_id::LEATHER_JACKET,
                item_id::BATTERY,
            ]
        );
    }

    #[test]
    fn a_fifth_artifact_cannot_equip_or_apply_hidden_stats() {
        let (mut state, mut context, _) = fresh();
        let mut effects = FrameEffects::default();
        for artifact in (item_id::JELLYFISH.0..=item_id::MOONLIGHT.0).map(ItemId) {
            state.add_inventory_item(&mut context, artifact, &mut effects);
        }
        for artifact in (item_id::JELLYFISH.0..item_id::MOONLIGHT.0).map(ItemId) {
            state.activate_inventory_item(&mut context, artifact, &mut effects);
        }
        let equipped_types: Vec<_> = state.player.equipped_item_instance_ids_by_slot[3..7]
            .iter()
            .map(|equipped| {
                equipped
                    .and_then(|id| context.inventory.iter().find(|item| item.id == id))
                    .map(|item| item.item_type)
                    .unwrap_or(ItemId(-1))
            })
            .collect();
        assert_eq!(
            equipped_types,
            vec![
                item_id::JELLYFISH,
                item_id::FIREBALL,
                item_id::CRYSTAL,
                item_id::FLASH,
            ]
        );
        let stats_before_fifth = (
            state.player.weapon_accuracy_percent,
            state.player.radiation_defense_percent,
            state.player.maximum_carry_weight_tenths,
        );

        state.activate_inventory_item(&mut context, item_id::MOONLIGHT, &mut effects);

        assert!(!state.is_item_type_equipped(&context.inventory, item_id::MOONLIGHT));
        assert_eq!(
            (
                state.player.weapon_accuracy_percent,
                state.player.radiation_defense_percent,
                state.player.maximum_carry_weight_tenths,
            ),
            stats_before_fifth,
            "the refused fifth artifact cannot leave an invisible stat effect"
        );
    }

    /// The armor-swap policy pair. Shipped: activating one suit over another
    /// replaces its protection, so wearing chain (15) and then leather (10)
    /// leaves exactly leather's defense. Recovered (`modern_armor_stats`
    /// cleared): `assignEquippedItemSlot` overwrites the slot and
    /// `applyItemStatEffects(+1)` runs with no removal, so the same swap
    /// stacks both suits — the campaign oracle's bullet_defense 25 with only
    /// the leather jacket worn.
    #[test]
    fn an_armor_swap_replaces_stats_only_under_the_shipped_policy() {
        for (modern, expected) in [(true, 10), (false, 25)] {
            let (mut state, mut context, _) = fresh();
            let mut effects = FrameEffects::default();
            state.modern_armor_stats = modern;
            state.add_inventory_item(&mut context, item_id::CHAIN_ARMOR_JACKET, &mut effects);
            state.add_inventory_item(&mut context, item_id::LEATHER_JACKET, &mut effects);
            state.activate_inventory_item(&mut context, item_id::CHAIN_ARMOR_JACKET, &mut effects);
            assert_eq!(state.player.bullet_defense_percent, 15);
            state.activate_inventory_item(&mut context, item_id::LEATHER_JACKET, &mut effects);
            assert_eq!(
                state.player.bullet_defense_percent, expected,
                "modern_armor_stats = {modern}"
            );
            let jacket = context
                .inventory
                .iter()
                .find(|held| **held == item_id::LEATHER_JACKET)
                .expect("the jacket is carried")
                .id;
            assert_eq!(
                state.player.equipped_item_instance_ids_by_slot[2],
                Some(jacket),
                "both policies leave the leather jacket worn"
            );
        }
    }

    /// The kill-experience table is data, not a policy flag: the shipped
    /// set pays for every defeated enemy while the recovered set keeps its
    /// zero rows (the Groza/Enfield bandits and the AK military), and which
    /// one a session runs on is decided by the content it loaded.
    #[test]
    fn the_shipped_balance_pays_experience_for_every_defeated_enemy() {
        for (data, expected) in [
            (crate::data::GameData::shipped(), 1),
            (crate::data::GameData::recovered(), 0),
        ] {
            let map = one_enemy_map(0.0, [0.0, 0.0, 0.0], [4.0, 0.0, 0.0]);
            let mut state = firing_state(&map, crate::CharacterRig::default());
            state.data = data;
            state.enemies.aimed = 0;
            state.enemies.variants[0] = crate::items::EnemyArchetype::BanditGroza;
            let mut context = DialogueContext::default();
            let mut effects = FrameEffects::default();
            let mut random = JavaRandom::new(7);
            state.record_enemy_defeat(&map, &mut context, &mut random, &mut effects);
            assert_eq!(
                attribute(&context, "experience"),
                expected,
                "the installed data set decides the award"
            );
        }
        for archetype in crate::items::EnemyArchetype::ALL {
            assert!(
                crate::data::GameData::shipped().kill_experience(archetype) > 0,
                "{archetype:?} must be worth something under the shipped table"
            );
        }
    }

    /// The abandoned-conversation re-arm: a body cleared by the recovered
    /// stale-spend rule gets its authored code back, while a body whose
    /// authored state is empty stays empty.
    #[test]
    fn rearming_restores_the_authored_code_after_an_abandoned_conversation() {
        let map = map_with_interactive(19);
        let mut context = DialogueContext::default();
        let mut random = JavaRandom::new(1);
        let mut effects = FrameEffects::default();
        let mut state = GameplayState::new_game(
            &map,
            crate::CharacterRig::default(),
            16,
            &mut context,
            &mut random,
            &BTreeMap::new(),
            &mut effects,
        );
        state.active_dialogue_interactive = Some(0);
        state.interactive_trigger_codes[0][0] = trigger_code::NONE;
        state.rearm_active_interactive(&map);
        assert_eq!(
            state.interactive_trigger_codes[0][0],
            TriggerCode(19),
            "the authored speaker code returns"
        );

        // A spent code with no authored value stays spent.
        let empty = map_with_interactive(0);
        state.interactive_trigger_codes[0][0] = trigger_code::NONE;
        state.rearm_active_interactive(&empty);
        assert_eq!(state.interactive_trigger_codes[0][0], trigger_code::NONE);
    }

    /// Deactivating a rifle re-equips the pistol instead of leaving the
    /// player unarmed.
    #[test]
    fn deactivating_a_rifle_hands_back_to_the_pistol() {
        let (mut state, mut context, _) = fresh();
        let mut effects = FrameEffects::default();
        state.add_inventory_item(&mut context, item_id::AK_47, &mut effects);
        state.activate_inventory_item(&mut context, item_id::AK_47, &mut effects);
        assert_eq!(state.player.current_weapon_slot, weapon_slot::AK_47);
        state.deactivate_inventory_item(&mut context, item_id::AK_47, &mut effects);
        assert_eq!(state.player.current_weapon_slot, weapon_slot::PISTOL);
        assert_eq!(state.player.equipped_item_instance_ids_by_slot[0], None);
    }

    /// The trade arithmetic: buying debits the full price and refuses only
    /// a negative balance; selling an unequipped item credits half.
    #[test]
    fn buy_and_sell_follow_the_recovered_trade_rules() {
        let (mut state, mut context, _) = fresh();
        let mut effects = FrameEffects::default();
        // Broke: the buy is refused and rolled back.
        state.buy_item(&mut context, item_id::FIELD_FIRST_AID_KIT, &mut effects);
        assert_eq!(context.money, 0);
        assert!(!has_item(&context, item_id::FIELD_FIRST_AID_KIT));

        context.money = 250;
        state.buy_item(&mut context, item_id::LEATHER_JACKET, &mut effects);
        assert_eq!(context.money, 50);
        assert!(has_item(&context, item_id::LEATHER_JACKET));

        // Equipment is not sellable even if a stale caller names its slot.
        state.activate_inventory_item(&mut context, item_id::LEATHER_JACKET, &mut effects);
        assert_eq!(state.player.bullet_defense_percent, 10);
        let jacket = context
            .inventory
            .iter()
            .position(|held| *held == item_id::LEATHER_JACKET)
            .expect("the jacket is carried");
        let jacket_id = context.inventory[jacket].id;
        state.open_shop(&context, ShopScreen::Trade, Vec::new(), 0, &mut effects);
        state.sell_shop_item(&mut context, jacket_id);
        assert_eq!(context.money, 50);
        assert_eq!(state.player.bullet_defense_percent, 10);
        assert!(has_item(&context, item_id::LEATHER_JACKET));

        state.shop = None;
        state.deactivate_inventory_slot(&mut context, jacket, &mut effects);
        state.open_shop(&context, ShopScreen::Trade, Vec::new(), 0, &mut effects);
        state.sell_shop_item(&mut context, jacket_id);
        assert!(context.inventory.iter().all(|item| item.id != jacket_id));
        assert_eq!(context.money, 150);
        assert_eq!(state.player.bullet_defense_percent, 0);
        assert!(!has_item(&context, item_id::LEATHER_JACKET));
        assert_eq!(state.player.equipped_item_instance_ids_by_slot[2], None);
    }

    #[test]
    fn modern_money_crosses_the_retail_short_ceiling_without_narrowing() {
        let (mut state, mut context, _) = fresh();
        let mut effects = FrameEffects::default();
        context.money = i32::from(i16::MAX) - 7;

        state.add_inventory_item(&mut context, item_id::MONEY_100, &mut effects);
        assert_eq!(context.money, 32_860, "pickups retain the i32 balance");

        assert!(state.try_apply_trade_money_delta(&mut context, item_id::BATTERY.0));
        assert_eq!(
            context.money, 33_260,
            "selling credits half the Battery price without short wrapping"
        );
        assert!(
            state.try_apply_trade_money_delta(&mut context, 0i16.wrapping_sub(item_id::BATTERY.0))
        );
        assert_eq!(
            context.money, 32_460,
            "buying debits the full price while preserving the i32 owner"
        );
    }

    #[test]
    fn trade_stock_subtracts_one_occurrence_for_each_equipped_copy() {
        let (mut state, mut context, _) = fresh();
        let mut effects = FrameEffects::default();
        let battery = context.push_inventory_item(item_id::BATTERY);
        context.push_inventory_item(item_id::FIELD_FIRST_AID_KIT);
        let duplicate = context.push_inventory_item(item_id::BATTERY);
        state.player.equipped_item_instance_ids_by_slot[3] = Some(battery);
        state.open_shop(&context, ShopScreen::Trade, Vec::new(), 0, &mut effects);

        assert_eq!(
            state.shop_player_inventory_slots(ShopScreen::Trade, &context.inventory),
            vec![2, 3],
            "the equipped pistol and one Battery copy leave the sell list"
        );
        assert_eq!(
            state.shop_player_inventory(ShopScreen::Trade, &context.inventory),
            vec![item_id::FIELD_FIRST_AID_KIT, item_id::BATTERY],
            "the duplicate unequipped Battery remains sellable"
        );
        context.push_inventory_item(item_id::FIREBALL);
        assert_eq!(
            state.shop_player_inventory(ShopScreen::Trade, &context.inventory),
            vec![item_id::FIELD_FIRST_AID_KIT, item_id::BATTERY],
            "an unrelated inventory mutation cannot enter the initialized sell list"
        );
        state.sell_shop_item(&mut context, duplicate);
        assert_eq!(context.money, 400);
        assert_eq!(
            state.player.equipped_item_instance_ids_by_slot[3],
            Some(battery),
            "selling the equal unequipped copy cannot unequip this occurrence"
        );
        assert_eq!(
            state.shop_player_inventory(ShopScreen::Trade, &context.inventory),
            vec![item_id::FIELD_FIRST_AID_KIT],
            "the equipped Battery remains absent after its duplicate is sold"
        );

        state.shop = None;
        state.open_shop(&context, ShopScreen::Transfer, Vec::new(), 0, &mut effects);
        assert_eq!(
            state.shop_player_inventory_slots(ShopScreen::Transfer, &context.inventory),
            vec![0, 1, 2, 3],
            "item-transfer screens initialize from the complete remaining inventory"
        );
    }

    /// A buy the weight gate then refuses still keeps the money spent — the
    /// preserved pay-and-lose quirk.
    #[test]
    fn an_overweight_buy_keeps_the_money_spent() {
        let (mut state, mut context, _) = fresh();
        let mut effects = FrameEffects::default();
        context.money = 2000;
        state.player.maximum_carry_weight_tenths = 12; // pistol already weighs 10
        state.buy_item(&mut context, item_id::AK_47, &mut effects);
        assert_eq!(
            context.money,
            2000 - state.data.item_price(item_id::AK_47),
            "the full price is gone",
        );
        assert!(
            !has_item(&context, item_id::AK_47),
            "the rifle never landed"
        );
    }

    /// Java commits a rifle's weight before the implicit magazine chain, so
    /// a magazine that no longer fits on top of the rifle is refused even
    /// though the rifle itself still lands.
    #[test]
    fn the_implicit_magazine_sees_the_rifle_weight_committed() {
        let (mut state, mut context, _) = fresh();
        let mut effects = FrameEffects::default();
        // Pistol 10 + AK 36 = 46; the magazine's 3 would need 49.
        state.player.maximum_carry_weight_tenths = 47;
        state.add_inventory_item(&mut context, item_id::AK_47, &mut effects);
        assert!(has_item(&context, item_id::AK_47));
        assert!(
            !has_item(&context, item_id::AKS_74U_MAGAZINE),
            "the magazine was refused on top of the committed rifle weight"
        );
    }

    // ------------------------------------------------------------------
    // The deliberate divergence: a use or a sale takes the selected slot.
    // See `GameplayState::slot_accurate_item_selection`.
    // ------------------------------------------------------------------

    /// Two copies of one item, at carried slots 1 and 3, with something
    /// else between them so the survivor's position is observable.
    fn two_copies_apart() -> (GameplayState, DialogueContext) {
        let (mut state, mut context, _) = fresh();
        let mut effects = FrameEffects::default();
        state.add_inventory_item(&mut context, item_id::FIELD_FIRST_AID_KIT, &mut effects);
        state.add_inventory_item(&mut context, item_id::JELLYFISH, &mut effects);
        state.add_inventory_item(&mut context, item_id::FIELD_FIRST_AID_KIT, &mut effects);
        assert_eq!(
            context.inventory,
            vec![
                item_id::FORT_12_PISTOL,
                ItemId(101),
                ItemId(120),
                ItemId(101)
            ],
            "the fixture the player reported: copies in slots 1 and 3"
        );
        (state, context)
    }

    /// The recovered behavior, kept reachable and kept tested.
    ///
    /// `removeInventoryItem(short)` takes an ID and compacts the first match
    /// at or after slot 1, so using the copy the cursor is on deletes the
    /// *other* one and the survivor slides left under the cursor.
    #[test]
    fn the_recovered_removal_takes_the_first_match_not_the_selected_slot() {
        let (mut state, mut context) = two_copies_apart();
        state.slot_accurate_item_selection = false;
        let mut effects = FrameEffects::default();
        state.activate_inventory_slot(&mut context, 3, &mut effects);
        assert_eq!(
            context.inventory,
            vec![item_id::FORT_12_PISTOL, ItemId(120), ItemId(101)],
            "the recovered scan spent slot 1 and slid slot 3 down to slot 2"
        );
    }

    /// The modernization: the slot under the cursor is the slot that leaves.
    #[test]
    fn the_modernization_spends_the_slot_the_player_selected() {
        let (mut state, mut context) = two_copies_apart();
        assert!(
            state.slot_accurate_item_selection,
            "the modernization ships on"
        );
        let mut effects = FrameEffects::default();
        state.activate_inventory_slot(&mut context, 3, &mut effects);
        assert_eq!(
            context.inventory,
            vec![item_id::FORT_12_PISTOL, ItemId(101), ItemId(120)],
            "the selected copy left and nothing before it moved"
        );
    }

    /// Shipped policy removes the initialized sell-list occurrence; strict
    /// oracle policy retains the recovered type-based first-match removal.
    #[test]
    fn the_sale_of_a_duplicate_uses_the_shop_occurrence_list() {
        let (mut state, mut context) = two_copies_apart();
        let selected_id = context.inventory[3].id;
        let mut effects = FrameEffects::default();
        state.open_shop(&context, ShopScreen::Trade, Vec::new(), 0, &mut effects);
        state.sell_shop_item(&mut context, selected_id);
        assert_eq!(
            context.inventory,
            vec![item_id::FORT_12_PISTOL, ItemId(101), ItemId(120)]
        );
    }

    /// The modernization reaches the two screens and nothing else: a caller
    /// that only holds an ID still gets the recovered first-match scan, with
    /// the flag on.
    #[test]
    fn an_id_only_caller_keeps_the_recovered_scan_under_the_modernization() {
        let (mut state, mut context) = two_copies_apart();
        assert!(state.slot_accurate_item_selection);
        // The numeric first-aid key and a dialogue `take_item` both name an
        // item, never a slot.
        state.remove_inventory_item(&mut context, item_id::FIELD_FIRST_AID_KIT);
        assert_eq!(
            context.inventory,
            vec![item_id::FORT_12_PISTOL, ItemId(120), ItemId(101)],
            "an ID-only removal still takes the first match"
        );
    }

    #[test]
    fn strict_shop_policy_retains_the_recovered_full_dynamic_carousel() {
        let (mut state, mut context) = two_copies_apart();
        state.slot_accurate_item_selection = false;
        let mut effects = FrameEffects::default();
        state.open_shop(&context, ShopScreen::Trade, Vec::new(), 0, &mut effects);
        assert_eq!(
            state.shop_player_inventory_slots(ShopScreen::Trade, &context.inventory),
            vec![0, 1, 2, 3],
            "retail includes equipped rows in the trade carousel"
        );

        context.push_inventory_item(item_id::FIREBALL);
        assert_eq!(
            state.shop_player_inventory_slots(ShopScreen::Trade, &context.inventory),
            vec![0, 1, 2, 3, 4],
            "retail reconstructs the live carousel instead of using the modern snapshot"
        );

        let selected_slot = 3;
        state.sell_item_recovered(
            &mut context,
            item_id::FIELD_FIRST_AID_KIT,
            selected_slot,
            &mut effects,
        );
        assert_eq!(
            context.inventory,
            vec![
                item_id::FORT_12_PISTOL,
                item_id::JELLYFISH,
                item_id::FIELD_FIRST_AID_KIT,
                item_id::FIREBALL,
            ],
            "retail removes the first matching type rather than the selected occurrence"
        );
    }

    /// Slot 0 is the pistol and stays unremovable through the new entry
    /// point, exactly as the recovered guard makes it through the old one.
    #[test]
    fn the_slot_removal_still_refuses_slot_zero_and_the_pistol() {
        let (mut state, mut context) = two_copies_apart();
        state.remove_inventory_slot(&mut context, 0);
        state.remove_inventory_slot(&mut context, 99);
        assert_eq!(
            context.inventory,
            vec![
                item_id::FORT_12_PISTOL,
                ItemId(101),
                ItemId(120),
                ItemId(101)
            ]
        );
    }

    /// The carried slot order: the pistol holds slot 0 forever, removals
    /// compact from slot 1 upward, and quest items never enter the order.
    #[test]
    fn the_inventory_slot_order_matches_the_original_compaction() {
        let (mut state, mut context, _) = fresh();
        let mut effects = FrameEffects::default();
        state.add_inventory_item(&mut context, item_id::JELLYFISH, &mut effects);
        state.add_inventory_item(&mut context, item_id::FIREBALL, &mut effects);
        state.add_inventory_item(&mut context, item_id::JELLYFISH, &mut effects);
        state.add_inventory_item(&mut context, item_id::QUEST_ITEM_127, &mut effects);
        assert_eq!(
            context.inventory,
            vec![
                item_id::FORT_12_PISTOL,
                ItemId(120),
                ItemId(121),
                ItemId(120)
            ]
        );
        state.remove_inventory_item(&mut context, item_id::JELLYFISH);
        assert_eq!(
            context.inventory,
            vec![item_id::FORT_12_PISTOL, ItemId(121), ItemId(120)],
            "the first copy from slot 1 upward leaves"
        );
        state.remove_inventory_item(&mut context, item_id::FORT_12_PISTOL);
        assert_eq!(context.inventory[0], item_id::FORT_12_PISTOL);
    }

    fn map_with_interactive(code: u8) -> LevelMap {
        let mut map = synthetic_map();
        map.sections[0]
            .instances
            .push(stalker_scene::LevelInstance {
                kind: stalker_scene::LevelInstanceKind::Interactive,
                position: [0.0, 0.0, 0.0],
                rotation_degrees: [0.0; 3],
                scale: 1.0,
                object_index: None,
                raw_controls: Vec::new(),
                state: Some(code),
            });
        map
    }

    #[test]
    fn posed_character_bounds_replace_the_upright_placement_target() {
        let map = map_with_interactive(101);
        let mut context = DialogueContext::default();
        let mut random = JavaRandom::new(1);
        let mut effects = FrameEffects::default();
        let mut state = GameplayState::new_game(
            &map,
            crate::CharacterRig::default(),
            0,
            &mut context,
            &mut random,
            &BTreeMap::new(),
            &mut effects,
        );
        assert_eq!(state.interactives.yaw_degrees[0], 0.0);
        assert_eq!(state.interactives.yaw_half_width_degrees[0], 5.0);

        state.configure_interactive_visual_bounds(
            &map,
            vec![vec![Some(Bounds {
                minimum: [2.0, 0.0, -0.5],
                maximum: [2.5, 0.5, 0.5],
                center: [2.25, 0.25, 0.0],
                radius: 1.0,
            })]],
        );
        let visual_yaw = state.interactives.yaw_degrees[0];
        assert!(visual_yaw.abs() > 15.0, "target follows the offset model");
        assert!(state.interactives.yaw_half_width_degrees[0] < 10.0);
        assert!(state.interactives.max_pitch_degrees[0] < -5.0);

        state.aim.yaw_degrees = visual_yaw;
        state.aim.pitch_degrees = (state.interactives.min_pitch_degrees[0]
            + state.interactives.max_pitch_degrees[0])
            * 0.5;
        state.update_nearby_interactives(&map);
        assert!(state.interactives.inside_aim[0]);
        state.aim.yaw_degrees = 0.0;
        state.update_nearby_interactives(&map);
        assert!(!state.interactives.inside_aim[0]);
    }

    #[test]
    fn the_l0_turning_body_is_inert_until_l0s1_is_clear() {
        let map = map_with_interactive(
            u8::try_from(trigger_code::PICKUP_JACKET_AND_ANTI_RADIATION.0).unwrap(),
        );
        let mut context = DialogueContext::default();
        let mut random = JavaRandom::new(1);
        let mut effects = FrameEffects::default();
        let mut state = GameplayState::new_game(
            &map,
            crate::CharacterRig::default(),
            0,
            &mut context,
            &mut random,
            &BTreeMap::new(),
            &mut effects,
        );
        state.mode = PlayMode::Playing;
        state.aim.yaw_degrees = state.interactives.yaw_degrees[0];
        state.aim.pitch_degrees = (state.interactives.min_pitch_degrees[0]
            + state.interactives.max_pitch_degrees[0])
            * 0.5;
        state.update_nearby_interactives(&map);
        assert!(!state.interactives.inside_aim[0]);
        state.interactives.inside_aim[0] = true;
        state.dispatch_world_entity_interaction(&mut context, 0, &mut effects);
        assert!(
            state.shop.is_none(),
            "a stale target cannot bypass the lock"
        );

        state.cleared_by_location[0][1] = true;
        state.update_nearby_interactives(&map);
        assert!(state.interactives.inside_aim[0]);
        state.dispatch_world_entity_interaction(&mut context, 0, &mut effects);
        assert_eq!(state.shop.as_ref().unwrap().screen, ShopScreen::Transfer);
    }

    /// Trigger code 1 opens the basic six-line merchant; under recovered
    /// policy buying and selling relatch both carousels to zero, and the
    /// right-soft exit leaves the merchant's trigger armed for the next visit.
    #[test]
    fn a_merchant_trigger_opens_the_trade_screen_and_trades() {
        let map = map_with_interactive(1);
        let mut context = DialogueContext::default();
        let mut random = JavaRandom::new(1);
        let mut effects = FrameEffects::default();
        let mut state = GameplayState::new_game(
            &map,
            crate::CharacterRig::default(),
            0,
            &mut context,
            &mut random,
            &BTreeMap::new(),
            &mut effects,
        );
        state.preserve_shop_selection = false;
        state.counterparty_first_shop = false;
        context.money = 500;
        state.dispatch_world_entity_interaction(&mut context, 0, &mut effects);
        let shop = state.shop.as_ref().expect("the trade screen is up");
        assert_eq!(shop.screen, ShopScreen::Trade);
        // The shipped map item this merchant leads with, then the recovered
        // tier-1 rows.
        assert_eq!(
            shop.counterparty_items,
            vec![
                crate::items::PDA,
                ItemId(101),
                ItemId(103),
                ItemId(107),
                ItemId(117),
                ItemId(110),
                ItemId(111)
            ],
        );
        assert!(
            !shop.player_panel_active,
            "the equipped pistol leaves no player stock to focus"
        );
        assert_eq!(shop.counterparty_count, 7);
        assert_eq!(shop.player_count, 0);

        // The merchant panel is already active; wrap the selection left onto
        // the last line, which is the recovered list's own last row — chain
        // armor, 400 — because the shipped map item leads the stock instead.
        let mut input = FrameInput {
            shop_previous: true,
            ..FrameInput::default()
        };
        state.handle_shop_input(&mut context, &input, &mut effects);
        let shop = state.shop.as_ref().unwrap();
        assert!(!shop.player_panel_active);
        assert_eq!(shop.counterparty_selected, 6);
        assert_eq!(shop.counterparty_items[6], item_id::CHAIN_ARMOR_JACKET);
        input = FrameInput {
            shop_confirm: true,
            ..FrameInput::default()
        };
        state.handle_shop_input(&mut context, &input, &mut effects);
        assert_eq!(context.money, 100);
        assert!(has_item(&context, ItemId(111)));
        let shop = state.shop.as_ref().unwrap();
        assert_eq!(
            shop.counterparty_selected, 0,
            "activate reset the selection"
        );
        assert_eq!(shop.counterparty_items.len(), 7, "stock never shrinks");
        assert_eq!(shop.player_count, 1);
        let bought_jacket = context
            .inventory
            .iter()
            .find(|item| item.item_type == item_id::CHAIN_ARMOR_JACKET)
            .expect("the bought jacket")
            .id;
        assert_eq!(shop.player_item_ids, vec![bought_jacket]);

        // The bought, unequipped jacket is the only player-side item and can
        // be sold; the equipped pistol never enters that list.
        input = FrameInput {
            shop_switch_panel: true,
            ..FrameInput::default()
        };
        state.handle_shop_input(&mut context, &input, &mut effects);
        input = FrameInput {
            shop_confirm: true,
            ..FrameInput::default()
        };
        state.handle_shop_input(&mut context, &input, &mut effects);
        assert_eq!(context.money, 300);
        assert!(!has_item(&context, ItemId(111)));
        assert!(state.shop.as_ref().unwrap().player_item_ids.is_empty());

        // The exit leaves the merchant reusable.
        input = FrameInput {
            shop_close: true,
            ..FrameInput::default()
        };
        state.handle_shop_input(&mut context, &input, &mut effects);
        assert!(state.shop.is_none());
        assert_eq!(state.interactive_trigger_codes[0][0], TriggerCode(1));
    }

    #[test]
    fn completing_the_coffee_quest_adds_late_armor_only_to_the_l1s0_trader() {
        let map = map_with_interactive(1);
        let mut context = DialogueContext::default();
        let mut random = JavaRandom::new(1);
        let mut effects = FrameEffects::default();
        let mut state = GameplayState::new_game(
            &map,
            crate::CharacterRig::default(),
            SECRET_TRADER_LOCATION,
            &mut context,
            &mut random,
            &BTreeMap::new(),
            &mut effects,
        );

        state.current_location = SECRET_TRADER_LOCATION;
        state.dispatch_world_entity_interaction(&mut context, 0, &mut effects);
        assert!(
            !state
                .shop
                .as_ref()
                .unwrap()
                .counterparty_items
                .contains(&item_id::SEVA_FLAK_JACKET),
            "the secret stock is not available before completing the coffee quest"
        );

        state.shop = None;
        context.money = 500;
        let registry = stalker_content::n70_localization_registry();
        let source = stalker_content::N70_DIALOGUE_SOURCES
            .iter()
            .find_map(|(name, source)| (*name == "parent").then_some(*source))
            .expect("the recovered Parent dialogue is installed");
        let graph = std::sync::Arc::new(
            stalker_content::compile_dialogue(source, Some(&registry))
                .expect("the recovered Parent dialogue compiles"),
        );
        let mut dialogue =
            crate::DialogueMachine::start(std::sync::Arc::clone(&graph), 0, &mut context)
                .expect("the coffee quest opens");
        dialogue.choose(0, &mut context).unwrap();
        dialogue.choose(0, &mut context).unwrap();
        dialogue.choose(1, &mut context).unwrap();
        assert!(dialogue.is_finished());
        assert!(secret_trader_unlocked(&context));

        let mut battery_context = DialogueContext::default();
        battery_context.push_inventory_item(item_id::BATTERY);
        let mut battery_dialogue = crate::DialogueMachine::start(graph, 2, &mut battery_context)
            .expect("the battery hand-in opens");
        battery_dialogue.choose(0, &mut battery_context).unwrap();
        assert!(battery_dialogue.is_finished());
        assert!(secret_trader_unlocked(&battery_context));

        state.dispatch_world_entity_interaction(&mut context, 0, &mut effects);
        assert_eq!(
            state.shop.as_ref().unwrap().counterparty_items,
            crate::data::GameData::shipped().merchant_stock(MerchantTier::Secret),
            "l1s0 replaces ordinary equipment with the focused secret stock"
        );

        state.shop = None;
        state.current_location = 6;
        state.dispatch_world_entity_interaction(&mut context, 0, &mut effects);
        let other_stock = &state.shop.as_ref().unwrap().counterparty_items;
        assert!(
            [item_id::SEVA_FLAK_JACKET, item_id::ECOLOGIST_SSP_99]
                .iter()
                .all(|armor| !other_stock.contains(armor)),
            "other traders keep the recovered stock"
        );
    }

    #[test]
    fn autumn_camp_stock_buys_every_artifact_without_debiting_money() {
        let map = map_with_interactive(1);
        let mut context = DialogueContext::default();
        let mut random = JavaRandom::new(1);
        let mut effects = FrameEffects::default();
        let mut state = GameplayState::new_game(
            &map,
            crate::CharacterRig::default(),
            0,
            &mut context,
            &mut random,
            &BTreeMap::new(),
            &mut effects,
        );
        state.mode = PlayMode::Playing;
        state.player.switch_animation_active = false;
        state.player_weapon_disabled = true;
        state.map_disabled = true;
        context.flags.insert("map-available".to_owned());
        effects = FrameEffects::default();
        let fire = FrameInput {
            fire: true,
            ..FrameInput::default()
        };
        let ammo_before = state.player.weapon_ammo_by_slot;
        state.handle_gameplay_input(
            &map,
            &mut context,
            &mut random,
            &fire,
            0,
            false,
            &mut effects,
        );
        assert_eq!(state.player.weapon_ammo_by_slot, ammo_before);
        assert!(!effects.game.contains(&GameEvent::Fired));

        state.handle_gameplay_input(
            &map,
            &mut context,
            &mut random,
            &FrameInput {
                open_map: true,
                ..FrameInput::default()
            },
            0,
            false,
            &mut effects,
        );
        assert_eq!(state.mode, PlayMode::Playing);

        state.interactives.inside_aim[0] = true;
        state.handle_gameplay_input(
            &map,
            &mut context,
            &mut random,
            &fire,
            0,
            false,
            &mut effects,
        );
        let all_artifacts: Vec<ItemId> = (120..=126).map(ItemId).collect();
        let shop = state.shop.as_mut().expect("merchant opened");
        shop.counterparty_items = all_artifacts.clone();
        shop.counterparty_count = all_artifacts.len() as i32;
        shop.counterparty_selected = 0;
        shop.player_panel_active = false;
        shop.counterparty_items_free = true;

        for artifact in all_artifacts.iter().copied() {
            state.shop.as_mut().unwrap().counterparty_selected = i32::from(artifact.0 - 120);
            state.handle_shop_input(
                &mut context,
                &FrameInput {
                    shop_confirm: true,
                    ..FrameInput::default()
                },
                &mut effects,
            );
        }
        assert_eq!(context.money, 0);
        for artifact in all_artifacts.iter().copied() {
            assert!(
                has_item(&context, artifact),
                "artifact {artifact:?} was free"
            );
        }
        assert_eq!(
            state.shop.as_ref().unwrap().counterparty_items,
            all_artifacts,
            "the free stock remains unlimited"
        );
        let carried_before = context.inventory.len();
        state.handle_shop_input(
            &mut context,
            &FrameInput {
                shop_switch_panel: true,
                ..FrameInput::default()
            },
            &mut effects,
        );
        assert!(
            !state.shop.as_ref().unwrap().player_panel_active,
            "the terminal free shop has no player sale panel"
        );
        state.handle_shop_input(
            &mut context,
            &FrameInput {
                shop_confirm: true,
                ..FrameInput::default()
            },
            &mut effects,
        );
        assert_eq!(context.money, 0, "free stock cannot be sold back");
        assert_eq!(context.inventory.len(), carried_before + 1);
    }

    #[test]
    fn modern_shop_browsing_walks_counterparty_then_player_inventory() {
        let map = map_with_interactive(1);
        let mut context = DialogueContext::default();
        let mut random = JavaRandom::new(1);
        let mut effects = FrameEffects::default();
        let mut state = GameplayState::new_game(
            &map,
            crate::CharacterRig::default(),
            0,
            &mut context,
            &mut random,
            &BTreeMap::new(),
            &mut effects,
        );
        state.add_inventory_item(&mut context, item_id::FIELD_FIRST_AID_KIT, &mut effects);
        state.dispatch_world_entity_interaction(&mut context, 0, &mut effects);
        let shop = state.shop.as_ref().unwrap();
        assert!(!shop.player_panel_active, "merchant stock owns first focus");
        assert_eq!(shop.counterparty_selected, 0);

        for expected in 1..shop.counterparty_count {
            state.handle_shop_input(
                &mut context,
                &FrameInput {
                    shop_browse_next: true,
                    ..FrameInput::default()
                },
                &mut effects,
            );
            let shop = state.shop.as_ref().unwrap();
            assert!(!shop.player_panel_active);
            assert_eq!(shop.counterparty_selected, expected);
        }
        state.handle_shop_input(
            &mut context,
            &FrameInput {
                shop_browse_next: true,
                ..FrameInput::default()
            },
            &mut effects,
        );
        let shop = state.shop.as_ref().unwrap();
        assert!(shop.player_panel_active);
        assert_eq!(shop.player_selected, 0);

        state.handle_shop_input(
            &mut context,
            &FrameInput {
                shop_browse_previous: true,
                ..FrameInput::default()
            },
            &mut effects,
        );
        let shop = state.shop.as_ref().unwrap();
        assert!(!shop.player_panel_active);
        assert_eq!(
            shop.counterparty_selected,
            shop.counterparty_count - 1,
            "reverse crosses the same strip boundary"
        );
    }

    /// The shipped exchange policy refreshes carousel counts without making
    /// the player navigate back to the item after every purchase. Shrinking
    /// lists retain the cursor too, except when their tail moves before it.
    #[test]
    fn the_modern_exchange_policy_preserves_and_clamps_cursors() {
        let map = map_with_interactive(1);
        let mut context = DialogueContext::default();
        let mut random = JavaRandom::new(1);
        let mut effects = FrameEffects::default();
        let mut state = GameplayState::new_game(
            &map,
            crate::CharacterRig::default(),
            0,
            &mut context,
            &mut random,
            &BTreeMap::new(),
            &mut effects,
        );
        assert!(state.preserve_shop_selection);
        context.money = 1_000;
        state.dispatch_world_entity_interaction(&mut context, 0, &mut effects);

        state.handle_shop_input(
            &mut context,
            &FrameInput {
                shop_next: true,
                ..FrameInput::default()
            },
            &mut effects,
        );
        state.handle_shop_input(
            &mut context,
            &FrameInput {
                shop_next: true,
                ..FrameInput::default()
            },
            &mut effects,
        );
        state.handle_shop_input(
            &mut context,
            &FrameInput {
                shop_confirm: true,
                ..FrameInput::default()
            },
            &mut effects,
        );
        let shop = state.shop.as_ref().unwrap();
        assert_eq!(shop.counterparty_selected, 2);
        assert_eq!(shop.player_count, 1, "the bought magazine relatched");
        assert_eq!(
            shop.player_selected, 0,
            "the player strip follows the newly bought item"
        );

        // A relatch after a shrinking transfer list never leaves a cursor
        // indexing beyond its new tail.
        let shop = state.shop.as_mut().unwrap();
        shop.counterparty_items.truncate(2);
        shop.counterparty_selected = 5;
        state.relatch_shop_carousels(&context);
        assert_eq!(state.shop.as_ref().unwrap().counterparty_selected, 1);
        state.shop.as_mut().unwrap().counterparty_items.clear();
        state.relatch_shop_carousels(&context);
        assert_eq!(state.shop.as_ref().unwrap().counterparty_selected, 0);
    }

    #[test]
    fn buying_a_rifle_focuses_the_rifle_after_its_implicit_magazine() {
        let map = map_with_interactive(1);
        let mut context = DialogueContext::default();
        let mut random = JavaRandom::new(1);
        let mut effects = FrameEffects::default();
        let mut state = GameplayState::new_game(
            &map,
            crate::CharacterRig::default(),
            0,
            &mut context,
            &mut random,
            &BTreeMap::new(),
            &mut effects,
        );
        state.dispatch_world_entity_interaction(&mut context, 0, &mut effects);
        let shop = state.shop.as_mut().unwrap();
        shop.counterparty_items = vec![item_id::AK_47];
        shop.counterparty_count = 1;
        shop.counterparty_items_free = true;

        state.handle_shop_input(
            &mut context,
            &FrameInput {
                shop_confirm: true,
                ..FrameInput::default()
            },
            &mut effects,
        );

        assert_eq!(
            context.inventory,
            vec![
                item_id::FORT_12_PISTOL,
                item_id::AKS_74U_MAGAZINE,
                item_id::AK_47
            ]
        );
        assert_eq!(state.shop.as_ref().unwrap().player_selected, 0);
    }

    /// An ordinary item code opens the one-item transfer screen; taking the
    /// item exhausts the list, closes the screen, and spends the trigger.
    #[test]
    fn an_item_trigger_opens_the_transfer_screen_and_spends_itself() {
        let map = map_with_interactive(101);
        let mut context = DialogueContext::default();
        let mut random = JavaRandom::new(1);
        let mut effects = FrameEffects::default();
        let mut state = GameplayState::new_game(
            &map,
            crate::CharacterRig::default(),
            0,
            &mut context,
            &mut random,
            &BTreeMap::new(),
            &mut effects,
        );
        state.dispatch_world_entity_interaction(&mut context, 0, &mut effects);
        let shop = state.shop.as_ref().expect("the transfer screen is up");
        assert_eq!(shop.screen, ShopScreen::Transfer);
        assert_eq!(shop.counterparty_items, vec![ItemId(101)]);

        let input = FrameInput {
            shop_confirm: true,
            ..FrameInput::default()
        };
        state.handle_shop_input(&mut context, &input, &mut effects);
        assert!(has_item(&context, ItemId(101)));
        assert!(state.shop.is_none(), "the exhausted list closed the screen");
        assert_eq!(state.interactive_trigger_codes[0][0], trigger_code::NONE);
    }

    #[test]
    fn shipped_body_loot_keeps_overweight_items_and_accepts_items_put_down() {
        let map = map_with_interactive(item_id::FIELD_FIRST_AID_KIT.0 as u8);
        let mut context = DialogueContext::default();
        let mut random = JavaRandom::new(1);
        let mut effects = FrameEffects::default();
        let mut state = GameplayState::new_game(
            &map,
            crate::CharacterRig::default(),
            0,
            &mut context,
            &mut random,
            &BTreeMap::new(),
            &mut effects,
        );
        state.add_inventory_item(&mut context, item_id::LEATHER_JACKET, &mut effects);
        state.player.maximum_carry_weight_tenths = carried_weight_tenths(&context);
        state.dispatch_world_entity_interaction(&mut context, 0, &mut effects);

        state.handle_shop_input(
            &mut context,
            &FrameInput {
                shop_confirm: true,
                ..FrameInput::default()
            },
            &mut effects,
        );
        assert_eq!(
            state.shop.as_ref().unwrap().counterparty_items,
            vec![item_id::FIELD_FIRST_AID_KIT],
            "the weight gate must leave refused loot on the body",
        );
        assert!(!has_item(&context, item_id::FIELD_FIRST_AID_KIT));

        // Put the jacket into the body. That makes enough room to take the
        // medkit without ever leaving the transfer screen.
        state.handle_shop_input(
            &mut context,
            &FrameInput {
                shop_switch_panel: true,
                shop_next: true,
                ..FrameInput::default()
            },
            &mut effects,
        );
        state.handle_shop_input(
            &mut context,
            &FrameInput {
                shop_confirm: true,
                ..FrameInput::default()
            },
            &mut effects,
        );
        assert!(!has_item(&context, item_id::LEATHER_JACKET));
        assert_eq!(
            state.shop.as_ref().unwrap().counterparty_items,
            vec![item_id::FIELD_FIRST_AID_KIT, item_id::LEATHER_JACKET],
        );

        state.handle_shop_input(
            &mut context,
            &FrameInput {
                shop_switch_panel: true,
                shop_confirm: true,
                ..FrameInput::default()
            },
            &mut effects,
        );
        assert!(has_item(&context, item_id::FIELD_FIRST_AID_KIT));
        assert_eq!(
            state.shop.as_ref().unwrap().counterparty_items,
            vec![item_id::LEATHER_JACKET],
        );
    }

    #[test]
    fn strict_body_loot_preserves_the_recovered_destructive_weight_gate() {
        let map = map_with_interactive(item_id::FIELD_FIRST_AID_KIT.0 as u8);
        let mut context = DialogueContext::default();
        let mut random = JavaRandom::new(1);
        let mut effects = FrameEffects::default();
        let mut state = GameplayState::new_game(
            &map,
            crate::CharacterRig::default(),
            0,
            &mut context,
            &mut random,
            &BTreeMap::new(),
            &mut effects,
        );
        state.safe_transfer_pickups = false;
        state.player.maximum_carry_weight_tenths = carried_weight_tenths(&context);
        state.dispatch_world_entity_interaction(&mut context, 0, &mut effects);
        state.handle_shop_input(
            &mut context,
            &FrameInput {
                shop_confirm: true,
                ..FrameInput::default()
            },
            &mut effects,
        );

        assert!(state.shop.is_none(), "retail consumes the refused item");
        assert!(!has_item(&context, item_id::FIELD_FIRST_AID_KIT));
    }

    /// Leaving the transfer screen without taking anything still spends the
    /// trigger — the pickup is one-shot either way.
    #[test]
    fn closing_the_transfer_screen_spends_the_trigger() {
        let map = map_with_interactive(101);
        let mut context = DialogueContext::default();
        let mut random = JavaRandom::new(1);
        let mut effects = FrameEffects::default();
        let mut state = GameplayState::new_game(
            &map,
            crate::CharacterRig::default(),
            0,
            &mut context,
            &mut random,
            &BTreeMap::new(),
            &mut effects,
        );
        state.dispatch_world_entity_interaction(&mut context, 0, &mut effects);
        let input = FrameInput {
            shop_close: true,
            ..FrameInput::default()
        };
        state.handle_shop_input(&mut context, &input, &mut effects);
        assert!(state.shop.is_none());
        assert!(!has_item(&context, ItemId(101)));
        assert_eq!(state.interactive_trigger_codes[0][0], trigger_code::NONE);
    }

    /// A money record applies synchronously — no screen, the trigger spent.
    #[test]
    fn a_money_trigger_applies_synchronously() {
        let map = map_with_interactive(147);
        let mut context = DialogueContext::default();
        let mut random = JavaRandom::new(1);
        let mut effects = FrameEffects::default();
        let mut state = GameplayState::new_game(
            &map,
            crate::CharacterRig::default(),
            0,
            &mut context,
            &mut random,
            &BTreeMap::new(),
            &mut effects,
        );
        state.dispatch_world_entity_interaction(&mut context, 0, &mut effects);
        assert!(state.shop.is_none());
        assert_eq!(context.money, 50);
        assert_eq!(state.interactive_trigger_codes[0][0], trigger_code::NONE);
    }

    /// `upgradeAttribute`: the level gates the point total and accuracy
    /// compounds by a tenth of itself. The recovered arithmetic, retained
    /// behind the cleared shipped balance — where it is also the recovered
    /// defect: the next `fireWeapon` overwrites the compounded stat with
    /// the weapon constant before any roll uses it.
    #[test]
    fn attribute_upgrades_follow_the_recovered_arithmetic() {
        let (mut state, mut context, _) = fresh();
        state.derived_accuracy_stats = false;
        context.attributes.insert("player-level".into(), 2);
        state.upgrade_attribute(&context, 0);
        assert_eq!(state.player.weapon_accuracy_percent, 55);
        state.upgrade_attribute(&context, 1);
        assert_eq!(state.player.maximum_health, 110);
        state.upgrade_attribute(&context, 2);
        assert_eq!(
            state.player.maximum_carry_weight_tenths, 350,
            "two points consumed the level-2 budget"
        );
        assert_eq!(state.player.attribute_upgrade_counts, [1, 1, 0]);
    }

    /// The shipped balance makes the accuracy point real: the roll and the
    /// panel both derive from the equipped weapon's base through the
    /// upgrade count and artifact deltas, at read time, so no shot and no
    /// construction order can undo them.
    #[test]
    fn shipped_accuracy_upgrades_survive_the_next_shot() {
        let (mut state, mut context, _) = fresh();
        context.attributes.insert("player-level".into(), 4);
        assert_eq!(
            state.displayed_weapon_accuracy(),
            45,
            "the panel derives the equipped pistol's base before any upgrade"
        );

        // Fort-12 base 45; one +10%-of-itself step lands on 49.
        state.upgrade_attribute(&context, 0);
        assert_eq!(state.player.attribute_upgrade_counts[0], 1);
        assert_eq!(state.displayed_weapon_accuracy(), 49);
        assert_eq!(state.effective_weapon_accuracy(weapon_slot::PISTOL), 49);
        assert_eq!(
            state.effective_weapon_accuracy(weapon_slot::AK_47),
            38,
            "the AK derives from its own 35 base"
        );

        // Switching weapons re-derives the panel without needing a shot.
        state.select_weapon_slot(weapon_slot::AK_47);
        assert_eq!(state.displayed_weapon_accuracy(), 38);
        state.select_weapon_slot(weapon_slot::PISTOL);
        assert_eq!(state.displayed_weapon_accuracy(), 49);

        // The stored stat keeps its recovered lifecycle: nothing above wrote
        // it, so no construction order can leak a derived value into the
        // recovered comparison.
        assert_eq!(state.player.weapon_accuracy_percent, 50);

        // The Moonlight artifact adds its flat 6 on top of the derivation,
        // and unequipping takes it back.
        state.add_inventory_item(
            &mut context,
            item_id::MOONLIGHT,
            &mut FrameEffects::default(),
        );
        state.activate_inventory_item(
            &mut context,
            item_id::MOONLIGHT,
            &mut FrameEffects::default(),
        );
        assert_eq!(state.player.artifact_accuracy_delta, 6);
        assert_eq!(state.displayed_weapon_accuracy(), 55);
        state.deactivate_inventory_item(
            &mut context,
            item_id::MOONLIGHT,
            &mut FrameEffects::default(),
        );
        assert_eq!(state.player.artifact_accuracy_delta, 0);
        assert_eq!(state.displayed_weapon_accuracy(), 49);

        // The derivation caps at the roll's own 100: the L85's 85 base
        // reaches 93 after one step and would pass 100 after two.
        state.upgrade_attribute(&context, 0);
        assert_eq!(
            state.effective_weapon_accuracy(weapon_slot::ENFIELD_L85S),
            100
        );
    }

    /// The map unlock grants the radio instead of the map in location 10.
    #[test]
    fn the_map_unlock_grants_the_radio_in_location_ten() {
        let (mut state, mut context, _) = fresh();
        let mut effects = FrameEffects::default();
        state.current_location = 10;
        state.add_inventory_item(&mut context, item_id::MAP_UNLOCK, &mut effects);
        assert!(!context.flags.contains("map-available"));
        assert!(context.flags.contains("radio-available"));
    }

    /// The right soft key's arm order: radio broadcast, then map, then the
    /// pistol/long-gun toggle.
    #[test]
    fn the_right_soft_key_prefers_radio_then_map_then_toggle() {
        let map = synthetic_map();
        let mut context = DialogueContext::default();
        let mut random = JavaRandom::new(1);
        let mut effects = FrameEffects::default();
        let mut state = GameplayState::new_game(
            &map,
            crate::CharacterRig::default(),
            0,
            &mut context,
            &mut random,
            &BTreeMap::new(),
            &mut effects,
        );
        let dismiss = FrameInput {
            dismiss_narrative: true,
            ..FrameInput::default()
        };
        state.handle_gameplay_input(
            &map,
            &mut context,
            &mut random,
            &dismiss,
            0,
            false,
            &mut effects,
        );
        let open = FrameInput {
            open_map: true,
            ..FrameInput::default()
        };
        // Neither radio nor map: the toggle runs; without a rifle nothing
        // changes.
        state.handle_gameplay_input(
            &map,
            &mut context,
            &mut random,
            &open,
            0,
            false,
            &mut effects,
        );
        assert_eq!(state.mode, PlayMode::Playing);
        assert_eq!(state.player.current_weapon_slot, weapon_slot::PISTOL);

        // With a rifle equipped the toggle switches to it and back.
        state.add_inventory_item(&mut context, item_id::AK_47, &mut effects);
        state.activate_inventory_item(&mut context, item_id::AK_47, &mut effects);
        state.activate_inventory_item(&mut context, item_id::FORT_12_PISTOL, &mut effects);
        state.player.reload_animation_active = false;
        state.handle_gameplay_input(
            &map,
            &mut context,
            &mut random,
            &open,
            0,
            false,
            &mut effects,
        );
        assert_eq!(state.player.current_weapon_slot, weapon_slot::AK_47);

        // The map outranks the toggle.
        context.flags.insert("map-available".into());
        state.handle_gameplay_input(
            &map,
            &mut context,
            &mut random,
            &open,
            0,
            false,
            &mut effects,
        );
        assert_eq!(state.mode, PlayMode::WorldMap);
        state.mode = PlayMode::Playing;

        // The radio outranks the map.
        context.flags.insert("radio-available".into());
        let mut effects = FrameEffects::default();
        state.handle_gameplay_input(
            &map,
            &mut context,
            &mut random,
            &open,
            0,
            false,
            &mut effects,
        );
        assert_eq!(state.mode, PlayMode::Dialogue);
        assert_eq!(effects.begin_dialogue_speaker, Some(21));
        assert_eq!(state.active_dialogue_interactive, Some(0));
    }

    /// The retail continue map: an unloaded world makes the confirm on the
    /// current location fall through to a zero-length journey that saves
    /// and reloads the whole location.
    #[test]
    fn the_continue_map_confirm_reloads_the_current_location() {
        let (saved, mut context, mut random) = fresh();
        let map = synthetic_map();
        let mut continued = GameplayState::continue_saved_game(
            &map,
            crate::CharacterRig::default(),
            &mut context,
            &saved,
        );
        assert_eq!(continued.mode, PlayMode::WorldMap);
        assert!(continued.world_unloaded);
        assert!(continued.player.switch_animation_active);

        let confirm = FrameInput {
            fire: true,
            ..FrameInput::default()
        };
        let mut effects = FrameEffects::default();
        continued.handle_map_travel_input(&mut context, &confirm, 5_000, &mut random, &mut effects);
        assert!(continued.travel.active, "the zero-length journey started");
        assert_eq!(continued.travel.start_location, 0);
        assert_eq!(continued.current_location, 0);

        // The map paint detects the zero-distance arrival immediately; the
        // next update saves and asks to load.
        let positions = [[10, 10]; crate::locations::LOCATION_COUNT];
        continued.detect_travel_completion(5_000, Some(&positions));
        assert!(continued.travel.complete_pending);
        let mut effects = FrameEffects::default();
        continued.frame(
            &map,
            &mut context,
            &mut random,
            &FrameInput::default(),
            5_100,
            false,
            Some(&positions),
            &mut effects,
        );
        assert!(effects
            .host
            .iter()
            .any(|command| matches!(command, crate::HostCommand::PersistSave)));
        assert_eq!(continued.mode, PlayMode::LoadLocation);
        let mut effects = FrameEffects::default();
        continued.frame(
            &map,
            &mut context,
            &mut random,
            &FrameInput::default(),
            5_200,
            false,
            Some(&positions),
            &mut effects,
        );
        assert_eq!(effects.load_location, Some(0), "the reload was requested");
    }

    /// A two-section map whose second viewpoint walks to section 1 over a
    /// recovered transition path: `duration_codes [3, 6]` yield the original
    /// `code * 1000 / 3` legs of 1000 ms and 2000 ms.
    fn map_with_transition() -> LevelMap {
        let mut map = synthetic_map();
        map.sections[0]
            .viewpoints
            .push(stalker_scene::LevelViewpoint {
                position: [4.0, 1.6, 5.0],
                destination_section_index: Some(1),
                destination_viewpoint_index: Some(0),
                yaw_limits_degrees: [54, 65],
                transition_kind: 0,
                transition_index: None,
            });
        map.sections[0]
            .transition_paths
            .push(stalker_scene::LevelTransitionPath {
                endpoint_codes: [1, 2],
                combined_endpoint_code: 3,
                position: [2.0, 0.0, 7.0],
                duration_codes: [3, 6],
            });
        let mut second = map.sections[0].clone();
        second.index = 1;
        map.sections.push(second);
        map
    }

    fn sounds(effects: &FrameEffects) -> Vec<(String, f32)> {
        effects
            .host
            .iter()
            .filter_map(|command| match command {
                crate::HostCommand::PlayAudio { asset, volume } => Some((asset.clone(), *volume)),
                _ => None,
            })
            .collect()
    }

    /// l0s1 has no non-combat route: its return connection becomes available
    /// only after both bandits are defeated. Once clear, the player may leave
    /// immediately; the turning-tutorial body and its loot are back in l0s0.
    #[test]
    fn l0s1_exit_requires_every_bandit_before_it_unlocks() {
        let mut map = map_with_transition();
        let bandit = stalker_scene::LevelEnemy {
            position: [0.0, 0.0, -4.0],
            alternate_positions: [[0.0, 0.0, -4.0]; 2],
            yaw_degrees: 0.0,
            viewpoint_index: Some(0),
            direction_flags: [1; 5],
            archetype: 0,
        };
        map.sections[0].enemies = vec![bandit.clone(), bandit];

        let mut context = DialogueContext::default();
        let mut random = JavaRandom::new(1);
        let mut effects = FrameEffects::default();
        let mut state = GameplayState::new_game(
            &map,
            crate::CharacterRig::default(),
            0,
            &mut context,
            &mut random,
            &BTreeMap::new(),
            &mut effects,
        );
        state.mode = PlayMode::Playing;
        state.aim.yaw_degrees = 0.0;
        state.aim.pitch_degrees = 0.0;
        state.connections.yaw_degrees[1] = 0.0;
        state.connections.min_pitch_degrees[1] = -10.0;
        state.connections.max_pitch_degrees[1] = 10.0;
        state.interactives.yaw_degrees[0] = 0.0;
        state.interactives.yaw_half_width_degrees[0] = 5.0;
        state.interactives.min_pitch_degrees[0] = -10.0;
        state.interactives.max_pitch_degrees[0] = 10.0;

        for defeated in 0..2 {
            state.enemies.visible_undefeated = (2 - defeated) as i32;
            state.update_sublevel_cleared(&map);
            state.update_nearby_connections(&map);
            assert!(!state.connections.inside_aim[1]);
            state.try_enter_sublevel_connection(&map, 1);
            assert_eq!(state.mode, PlayMode::Playing);
            assert_eq!(state.current_section, 0);
            state.defeated[0][defeated] = true;
        }

        state.enemies.visible_undefeated = 0;
        state.update_sublevel_cleared(&map);
        state.update_nearby_connections(&map);
        assert!(state.connections.inside_aim[1]);

        state.try_enter_sublevel_connection(&map, 1);
        assert_eq!(state.mode, PlayMode::SublevelConnection);
        assert_eq!(state.transition.next_section, 1);
    }

    /// `animateSublevelConnection`'s tail: the footstep pulses while
    /// `legMillis % 800 < 100`, leg 1 measured from the blend's end and leg 2
    /// restarting its own clock, and the finish stops the audio channel. A
    /// pulse window fires exactly once however many frames land inside it —
    /// the recovered per-frame refire was an artefact of the ~10 fps paint
    /// clock, not a design.
    #[test]
    fn transition_walk_emits_the_recovered_footstep_pulses_and_finish_stop() {
        let map = map_with_transition();
        let mut context = DialogueContext::default();
        let mut random = JavaRandom::new(1);
        let mut effects = FrameEffects::default();
        let mut state = GameplayState::new_game(
            &map,
            crate::CharacterRig::default(),
            0,
            &mut context,
            &mut random,
            &BTreeMap::new(),
            &mut effects,
        );
        state.try_enter_sublevel_connection(&map, 1);
        assert_eq!(state.mode, PlayMode::SublevelConnection);
        assert_eq!(state.transition.first_leg_duration_millis, 1_000);
        assert_eq!(state.transition.second_leg_duration_millis, 2_000);
        assert!(
            !state.third_person_transition_active,
            "location 0 is first-person"
        );
        // (elapsed since transition start, footstep expected)
        for (elapsed, expected) in [
            (400, false),  // still inside the 500 ms yaw blend
            (550, true),   // leg 1: 50 % 800 = 50
            (590, false),  // leg 1: 90 % 800 = 90 — same window, no refire
            (650, false),  // leg 1: 150 % 800 = 150
            (1_350, true), // leg 1: 850 % 800 = 50
            // leg 2 subtracts the first leg: 1050 % 800 = 250 would be
            // silent, but the per-leg clock reads 50.
            (1_550, true),
            (1_580, false), // leg 2: 80 — the same window stays spent
            (2_450, false), // leg 2: 950 % 800 = 150
        ] {
            state.simulation_time_millis = i64::from(elapsed);
            let mut effects = FrameEffects::default();
            state.advance_sublevel_connection(&map, &mut effects);
            assert_eq!(
                sounds(&effects),
                if expected {
                    vec![("footstep".to_owned(), SOUND_VOLUME_NORMAL)]
                } else {
                    Vec::new()
                },
                "elapsed {elapsed}"
            );
            assert_eq!(state.mode, PlayMode::SublevelConnection);
        }
        // 500 + 1000 + 2000: the walk is over; FINALIZE stops the channel.
        state.simulation_time_millis = 3_500;
        let mut effects = FrameEffects::default();
        state.advance_sublevel_connection(&map, &mut effects);
        assert_eq!(state.mode, PlayMode::FinalizeSublevelConnection);
        assert!(effects
            .host
            .iter()
            .any(|command| matches!(command, crate::HostCommand::StopAudio)));
        assert!(
            sounds(&effects).is_empty(),
            "no footstep on the finish frame"
        );
    }

    /// `setWorldMode(SUBLEVEL_CONNECTION)`'s camera bookkeeping against the
    /// hand-derived Java arithmetic on the synthetic path: the control point
    /// and endpoint code from the path scan, the walk-target viewpoint, the
    /// two signed `computeTransitionYaw` angles, and the camera snapshot.
    #[test]
    fn the_transition_entry_computes_the_recovered_camera_bookkeeping() {
        let map = map_with_transition();
        let mut context = DialogueContext::default();
        let mut random = JavaRandom::new(1);
        let mut effects = FrameEffects::default();
        let mut state = GameplayState::new_game(
            &map,
            crate::CharacterRig::default(),
            0,
            &mut context,
            &mut random,
            &BTreeMap::new(),
            &mut effects,
        );
        assert_eq!(state.camera_position, [0.0, 1.6, 5.0]);
        state.try_enter_sublevel_connection(&map, 1);
        let transition = &state.transition;
        assert_eq!(transition.endpoint_code, 2);
        assert_eq!(transition.control_point, [2.0, 7.0]);
        assert_eq!(transition.walk_target, [4.0, 5.0]);
        assert_eq!(transition.saved_camera_position, [0.0, 1.6, 5.0]);
        // computeTransitionYaw by hand: the first ray angle is the ideal
        // 135 degrees ((2,2) against (0,-10)) with a negative orientation
        // sign; the second is (180 - 90) with a positive sign. The recovered
        // sine table quantizes 135 to 134.71 in its coarse mid-range —
        // exactly what the original device computed — so the expectation
        // runs through the same recovered interpolation and the assertions
        // pin the signs and the ray bookkeeping.
        let table_135 = crate::trig::acos_degrees(-(0.5f32.sqrt())) as f32;
        assert!((table_135 - 135.0).abs() < 0.5, "the table sits near 135");
        assert!((transition.start_yaw_degrees - (-table_135)).abs() < 1e-4);
        assert!((transition.end_yaw_degrees - (90.0 - table_135)).abs() < 1e-4);
    }

    /// `thirdPersonTransitionByLocation` latches the flag on entry and the
    /// finish clears it; while it holds, the footstep is the one track the
    /// volume rule ducks without a damage window.
    #[test]
    fn third_person_locations_latch_the_flag_and_duck_the_footstep() {
        let map = map_with_transition();
        let mut context = DialogueContext::default();
        let mut random = JavaRandom::new(1);
        let mut effects = FrameEffects::default();
        let mut state = GameplayState::new_game(
            &map,
            crate::CharacterRig::default(),
            0,
            &mut context,
            &mut random,
            &BTreeMap::new(),
            &mut effects,
        );
        // Location 2 is one of the four third-person rows {2, 3, 10, 15}.
        state.current_location = 2;
        state.try_enter_sublevel_connection(&map, 1);
        assert!(state.third_person_transition_active);
        state.simulation_time_millis = 550;
        let mut effects = FrameEffects::default();
        state.advance_sublevel_connection(&map, &mut effects);
        assert_eq!(
            sounds(&effects),
            vec![("footstep".to_owned(), SOUND_VOLUME_DUCKED)]
        );
        state.simulation_time_millis = 3_500;
        let mut effects = FrameEffects::default();
        state.advance_sublevel_connection(&map, &mut effects);
        assert!(
            !state.third_person_transition_active,
            "finishSublevelConnection clears the flag"
        );
    }

    /// `AudioManager.play`'s recovered volume table: 80 normally, 50 for any
    /// track under the damage window and for the footstep during a
    /// third-person transition.
    #[test]
    fn sound_volume_follows_the_recovered_ducking_rule() {
        let (mut state, _, _) = fresh();
        let mut effects = FrameEffects::default();
        state.play_sound(&mut effects, "rifle-fire");
        state.play_sound(&mut effects, "footstep");
        state.third_person_transition_active = true;
        state.play_sound(&mut effects, "rifle-fire");
        state.play_sound(&mut effects, "footstep");
        state.enemies.damage_window_active = true;
        state.play_sound(&mut effects, "rifle-fire");
        assert_eq!(
            sounds(&effects),
            vec![
                ("rifle-fire".to_owned(), SOUND_VOLUME_NORMAL),
                ("footstep".to_owned(), SOUND_VOLUME_NORMAL),
                ("rifle-fire".to_owned(), SOUND_VOLUME_NORMAL),
                ("footstep".to_owned(), SOUND_VOLUME_DUCKED),
                ("rifle-fire".to_owned(), SOUND_VOLUME_DUCKED),
            ]
        );
    }

    /// `setWorldMode(LOAD_LOCATION)` stops the audio channel: the
    /// LOAD_REQUESTED routing frame carries the stop.
    #[test]
    fn the_load_request_routing_frame_stops_the_audio_channel() {
        let map = synthetic_map();
        let mut context = DialogueContext::default();
        let mut random = JavaRandom::new(1);
        let mut effects = FrameEffects::default();
        let mut state = GameplayState::new_game(
            &map,
            crate::CharacterRig::default(),
            0,
            &mut context,
            &mut random,
            &BTreeMap::new(),
            &mut effects,
        );
        state.mode = PlayMode::LoadRequested;
        let mut effects = FrameEffects::default();
        state.advance_world_mode(&map, &mut context, &mut random, &mut effects);
        assert_eq!(state.mode, PlayMode::LoadLocation);
        assert!(effects
            .host
            .iter()
            .any(|command| matches!(command, crate::HostCommand::StopAudio)));
    }

    /// The weapon-transition release lives in `drawWeaponAndMuzzleFlash`,
    /// which never paints during a third-person transition, so the switch
    /// stays active until a weapon paint actually runs.
    #[test]
    fn the_weapon_release_waits_for_a_weapon_paint() {
        let map = map_with_transition();
        let mut context = DialogueContext::default();
        let mut random = JavaRandom::new(1);
        let mut effects = FrameEffects::default();
        let mut state = GameplayState::new_game(
            &map,
            crate::CharacterRig::default(),
            0,
            &mut context,
            &mut random,
            &BTreeMap::new(),
            &mut effects,
        );
        // The new game's pistol switch is in flight (started at 0, 1000 ms).
        assert!(state.player.switch_animation_active);
        // Walk a third-person transition (location 2): 500 ms blend plus
        // 1000 + 2000 ms legs, all with the weapon layer hidden.
        state.current_location = 2;
        state.try_enter_sublevel_connection(&map, 1);
        assert!(state.third_person_transition_active);
        let mut now = 0;
        while state.mode == PlayMode::SublevelConnection {
            now += 250;
            let mut effects = FrameEffects::default();
            state.frame(
                &map,
                &mut context,
                &mut random,
                &FrameInput::default(),
                now,
                false,
                None,
                &mut effects,
            );
            if state.mode == PlayMode::SublevelConnection {
                assert!(
                    state.player.switch_animation_active,
                    "no weapon paint during a third-person walk, no release \
                     (simulation clock {})",
                    state.simulation_time_millis
                );
            }
            assert!(now < 10_000, "the transition must finish");
        }
        assert!(
            state.simulation_time_millis > 1_000,
            "the walk outlived the switch"
        );
        // FINALIZE loads the destination and returns to PLAYING; the first
        // weapon paint past the duration releases the switch.
        while state.mode != PlayMode::Playing {
            now += 250;
            let mut effects = FrameEffects::default();
            state.frame(
                &map,
                &mut context,
                &mut random,
                &FrameInput::default(),
                now,
                false,
                None,
                &mut effects,
            );
            assert!(now < 10_000, "the finalize frame must run");
        }
        assert!(
            !state.player.switch_animation_active,
            "the first weapon paint past the duration releases"
        );
    }
}
