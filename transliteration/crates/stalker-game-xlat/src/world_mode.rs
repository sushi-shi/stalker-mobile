//! `World`'s world-mode state machine, transliterated.
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
//!
//! This is the frame loop's dispatcher: `updateWorld` decides whether a frame
//! advances the clocks at all, and `advanceWorldMode` is the switch that drives
//! loading, play, transitions, and the ending. Verified against `ah.class`
//! method `B()` (tableswitch -2..13) rather than against CFR output alone.
//!
//! The state these operate on is the whole `World` class -- all 145 statics,
//! transliterated in [`crate::world_state`]. `WorldModeState` is kept as an
//! alias for it so that call sites which only care about the dispatcher read
//! the way they always did.

use stalker_jvm::math::{f2i, i2b, iadd, idiv, imul, irem, isub};
use stalker_jvm::{
    java_array_3d_ref, java_array_get, java_array_len, java_array_mut, java_array_ref, JavaError,
    JavaResult,
};

use crate::dialogue::{self, speaker};
use crate::game_state::GameState;
use crate::gameplay_input::GameplayInputEffect;
use crate::level_limits::{self as limits, level_record};
use crate::render_quality::MIN_FPS_FOR_WEAPON_RECOIL;
use crate::world_updates::{angle_between_2d_rays, difference_2d, orientation_sign};

pub use crate::world_state::{ObjectRef, World};

/// The state the dispatcher runs on: the whole recovered `World` class.
///
/// Java statics are one struct and Java methods are free functions over it, so
/// there is no separate "mode state" -- `setWorldMode`'s `SUBLEVEL_CONNECTION`
/// arm alone touches nine fields across the transition, camera and path
/// tables.
pub type WorldModeState = World;

/// The serialized code each mode carries. These are the literals the original
/// bytecode pushes into `ah.a:(S)V`, confirmed by disassembly:
/// `advanceWorldMode` pushes 0, 2 and 14, and elsewhere in `World` 1 and 13.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldMode {
    LoadRequested,
    LoadLocation,
    SublevelConnection,
    Playing,
    LegacyLoadAlias,
    Death,
    WorldMap,
    Dialogue,
    Ending,
    FinalizeSublevelConnection,
    OpeningNarrative,
}

impl WorldMode {
    pub fn serialized_code(self) -> i16 {
        match self {
            Self::LoadRequested => -2,
            Self::LoadLocation => 0,
            Self::SublevelConnection => 1,
            Self::Playing => 2,
            Self::LegacyLoadAlias => 3,
            Self::Death => 4,
            Self::WorldMap => 5,
            Self::Dialogue => 9,
            Self::Ending => 11,
            Self::FinalizeSublevelConnection => 13,
            Self::OpeningNarrative => 14,
        }
    }

    /// The Java constant name, which is what the oracle compares.
    pub fn name(self) -> &'static str {
        match self {
            Self::LoadRequested => "LOAD_REQUESTED",
            Self::LoadLocation => "LOAD_LOCATION",
            Self::SublevelConnection => "SUBLEVEL_CONNECTION",
            Self::Playing => "PLAYING",
            Self::LegacyLoadAlias => "LEGACY_LOAD_ALIAS",
            Self::Death => "DEATH",
            Self::WorldMap => "WORLD_MAP",
            Self::Dialogue => "DIALOGUE",
            Self::Ending => "ENDING",
            Self::FinalizeSublevelConnection => "FINALIZE_SUBLEVEL_CONNECTION",
            Self::OpeningNarrative => "OPENING_NARRATIVE",
        }
    }

    /// `WorldMode.fromSerializedCode`. Throws on an unknown code, so an
    /// out-of-domain value is a hard failure rather than a silent default --
    /// which is what makes the `WorldModeCode` mismatch below dangerous rather
    /// than merely untidy.
    pub fn from_serialized_code(code: i16) -> Result<Self, String> {
        Ok(match code {
            -2 => Self::LoadRequested,
            0 => Self::LoadLocation,
            1 => Self::SublevelConnection,
            2 => Self::Playing,
            3 => Self::LegacyLoadAlias,
            4 => Self::Death,
            5 => Self::WorldMap,
            9 => Self::Dialogue,
            11 => Self::Ending,
            13 => Self::FinalizeSublevelConnection,
            14 => Self::OpeningNarrative,
            other => return Err(format!("Unknown world mode: {other}")),
        })
    }
}

/// One side effect `advanceWorldMode` or `setWorldMode` performs across an
/// ownership boundary.
///
/// The heavyweight callees need a loaded level, LCDUI images or the audio
/// player, so they are recorded rather than executed. The *order and selection*
/// is the behaviour under test; what each one does to geometry is a separate
/// concern. The native session performs every currently emitted variant;
/// keeping the event boundary prevents a `GameState`, HUD, resource, or host
/// field from being mirrored onto `World` merely to make a direct call fit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    ReleaseUiImages,
    LoadInventoryUiImages,
    AudioStop,
    ResetLoadingStepCount,
    InitializeOpeningNarrative,
    LoadLocation(i32),
    UpdateSublevelCleared,
    UpdateEnemyVisibility,
    UpdateActiveEnemyAimBounds,
    UpdateNearbyConnections,
    UpdateNearbyInteractives,
    UpdateRadiationDamage,
    UpdateCameraAndEndingCutscene,
    InstantiateSublevelRuntime(i32),
    FinishTextureCachePass,
    LoadSublevelRuntime(i32),
    BeginEndingCutscene,
    LoadInitialUiImages,
    ShowMainMenuWithMusic,
    RequestRepaint,
    /// The weapon slot is captured at `GameState.currentWeaponSlot`'s Java
    /// read, not looked up when a recording host eventually drains the call.
    ConfigureThirdPersonPlayerEquipment(i8),
    /// `AudioManager.play(SoundId.FOOTSTEP)`, from the transition walk.
    PlayFootstep,
}

/// Cross-owner calls made by `advanceWorldMode`.
///
/// The dispatcher owns the one recovered switch and calls this interface at
/// the exact Java statement positions. The native runtime implements it by
/// executing each call before returning; oracle-only callers may record the
/// calls without giving the dispatcher a second copy of the switch.
pub trait SetWorldModeRuntime {
    fn release_ui_images(&mut self, world: &mut World) -> JavaResult<()>;
    fn reset_loading_step_count(&mut self, world: &mut World);
    fn stop_audio(&mut self, world: &mut World) -> JavaResult<()>;
    fn load_inventory_ui_images(&mut self, world: &mut World) -> JavaResult<()>;
    fn initialize_opening_narrative(&mut self, world: &mut World) -> JavaResult<()>;
    fn configure_third_person_player_equipment(&mut self, world: &mut World) -> JavaResult<()>;
}

pub trait AdvanceWorldModeRuntime: SetWorldModeRuntime {
    fn current_health(&self) -> i16;
    fn interaction_lock_visible(&mut self) -> &mut bool;
    fn load_location(&mut self, world: &mut World, location_id: i32) -> JavaResult<()>;
    fn update_sublevel_cleared(&mut self, world: &mut World) -> JavaResult<()>;
    fn update_enemy_visibility(&mut self, world: &mut World) -> JavaResult<()>;
    fn update_active_enemy_aim_bounds(&mut self, world: &mut World) -> JavaResult<()>;
    fn update_nearby_connections(&mut self, world: &mut World) -> JavaResult<()>;
    fn update_nearby_interactives(&mut self, world: &mut World) -> JavaResult<()>;
    fn update_radiation_damage(&mut self, world: &mut World) -> JavaResult<()>;
    fn update_camera_and_ending_cutscene(&mut self, world: &mut World) -> JavaResult<()>;
    fn instantiate_sublevel_runtime(
        &mut self,
        world: &mut World,
        sublevel_id: i32,
    ) -> JavaResult<()>;
    fn finish_texture_cache_pass(&mut self, world: &mut World) -> JavaResult<()>;
    fn load_sublevel_runtime(&mut self, world: &mut World, sublevel_id: i8) -> JavaResult<()>;
    fn begin_ending_cutscene(&mut self, world: &mut World) -> JavaResult<()>;
}

/// Oracle adapter for the single `advanceWorldMode` body.
///
/// This deliberately records calls; production uses a live implementation and
/// therefore cannot publish state past a failing callee.
pub struct RecordingAdvanceWorldModeRuntime<'a> {
    pub current_health: i16,
    pub current_weapon_slot: i8,
    pub interaction_lock_visible: &'a mut bool,
}

impl AdvanceWorldModeRuntime for RecordingAdvanceWorldModeRuntime<'_> {
    fn current_health(&self) -> i16 {
        self.current_health
    }

    fn interaction_lock_visible(&mut self) -> &mut bool {
        self.interaction_lock_visible
    }

    fn load_location(&mut self, world: &mut World, location_id: i32) -> JavaResult<()> {
        world.effects.push(Effect::LoadLocation(location_id));
        Ok(())
    }

    fn update_sublevel_cleared(&mut self, world: &mut World) -> JavaResult<()> {
        world.effects.push(Effect::UpdateSublevelCleared);
        Ok(())
    }

    fn update_enemy_visibility(&mut self, world: &mut World) -> JavaResult<()> {
        world.effects.push(Effect::UpdateEnemyVisibility);
        Ok(())
    }

    fn update_active_enemy_aim_bounds(&mut self, world: &mut World) -> JavaResult<()> {
        world.effects.push(Effect::UpdateActiveEnemyAimBounds);
        Ok(())
    }

    fn update_nearby_connections(&mut self, world: &mut World) -> JavaResult<()> {
        world.effects.push(Effect::UpdateNearbyConnections);
        Ok(())
    }

    fn update_nearby_interactives(&mut self, world: &mut World) -> JavaResult<()> {
        world.effects.push(Effect::UpdateNearbyInteractives);
        Ok(())
    }

    fn update_radiation_damage(&mut self, world: &mut World) -> JavaResult<()> {
        world.effects.push(Effect::UpdateRadiationDamage);
        Ok(())
    }

    fn update_camera_and_ending_cutscene(&mut self, world: &mut World) -> JavaResult<()> {
        world.effects.push(Effect::UpdateCameraAndEndingCutscene);
        Ok(())
    }

    fn instantiate_sublevel_runtime(
        &mut self,
        world: &mut World,
        sublevel_id: i32,
    ) -> JavaResult<()> {
        world
            .effects
            .push(Effect::InstantiateSublevelRuntime(sublevel_id));
        Ok(())
    }

    fn finish_texture_cache_pass(&mut self, world: &mut World) -> JavaResult<()> {
        world.effects.push(Effect::FinishTextureCachePass);
        Ok(())
    }

    fn load_sublevel_runtime(&mut self, world: &mut World, sublevel_id: i8) -> JavaResult<()> {
        world
            .effects
            .push(Effect::LoadSublevelRuntime(sublevel_id as i32));
        Ok(())
    }

    fn begin_ending_cutscene(&mut self, world: &mut World) -> JavaResult<()> {
        world.effects.push(Effect::BeginEndingCutscene);
        Ok(())
    }
}

impl SetWorldModeRuntime for RecordingAdvanceWorldModeRuntime<'_> {
    fn release_ui_images(&mut self, world: &mut World) -> JavaResult<()> {
        world.effects.push(Effect::ReleaseUiImages);
        Ok(())
    }

    fn reset_loading_step_count(&mut self, world: &mut World) {
        world.effects.push(Effect::ResetLoadingStepCount);
    }

    fn stop_audio(&mut self, world: &mut World) -> JavaResult<()> {
        world.effects.push(Effect::AudioStop);
        Ok(())
    }

    fn load_inventory_ui_images(&mut self, world: &mut World) -> JavaResult<()> {
        world.effects.push(Effect::LoadInventoryUiImages);
        Ok(())
    }

    fn initialize_opening_narrative(&mut self, world: &mut World) -> JavaResult<()> {
        world.effects.push(Effect::InitializeOpeningNarrative);
        Ok(())
    }

    fn configure_third_person_player_equipment(&mut self, world: &mut World) -> JavaResult<()> {
        world
            .effects
            .push(Effect::ConfigureThirdPersonPlayerEquipment(
                self.current_weapon_slot,
            ));
        Ok(())
    }
}

struct RecordingSetWorldModeRuntime {
    current_weapon_slot: i8,
}

impl SetWorldModeRuntime for RecordingSetWorldModeRuntime {
    fn release_ui_images(&mut self, world: &mut World) -> JavaResult<()> {
        world.effects.push(Effect::ReleaseUiImages);
        Ok(())
    }

    fn reset_loading_step_count(&mut self, world: &mut World) {
        world.effects.push(Effect::ResetLoadingStepCount);
    }

    fn stop_audio(&mut self, world: &mut World) -> JavaResult<()> {
        world.effects.push(Effect::AudioStop);
        Ok(())
    }

    fn load_inventory_ui_images(&mut self, world: &mut World) -> JavaResult<()> {
        world.effects.push(Effect::LoadInventoryUiImages);
        Ok(())
    }

    fn initialize_opening_narrative(&mut self, world: &mut World) -> JavaResult<()> {
        world.effects.push(Effect::InitializeOpeningNarrative);
        Ok(())
    }

    fn configure_third_person_player_equipment(&mut self, world: &mut World) -> JavaResult<()> {
        world
            .effects
            .push(Effect::ConfigureThirdPersonPlayerEquipment(
                self.current_weapon_slot,
            ));
        Ok(())
    }
}

/// Recording convenience for source-only diagnostics and oracle scenarios.
pub fn advance_world_mode_recording(
    world: &mut World,
    current_health: i16,
    current_weapon_slot: i8,
    interaction_lock_visible: &mut bool,
) -> JavaResult<()> {
    let mut runtime = RecordingAdvanceWorldModeRuntime {
        current_health,
        current_weapon_slot,
        interaction_lock_visible,
    };
    advance_world_mode(world, &mut runtime)
}

/// `snapshotCameraPosition()` -- `System.arraycopy` of the three-element
/// camera position into its saved copy.
pub fn snapshot_camera_position(world: &mut World) -> JavaResult<()> {
    let last = limits::VECTOR3_LENGTH as i32 - 1;
    java_array_ref(&world.camera_position, last)?;
    java_array_ref(&world.saved_camera_position, last)?;
    let source = [
        world.camera_position[0],
        world.camera_position[1],
        world.camera_position[2],
    ];
    world.saved_camera_position[..limits::VECTOR3_LENGTH].copy_from_slice(&source);
    Ok(())
}

/// `computeTransitionYaw(byte, boolean)`.
///
/// **A getter that writes.** Its second statement from the end assigns
/// `thirdPersonTransitionActive` from its own argument, so calling it to read a
/// yaw pair also decides whether the transition is third person.
fn compute_transition_yaw(
    world: &mut World,
    connection_index: i8,
    use_destination: bool,
) -> JavaResult<[f32; 2]> {
    let sublevel = world.current_sublevel_id as i32;
    let section = java_array_ref(&world.section_headers, sublevel)?;
    let eye_x = *java_array_ref(section, level_record::SECTION_ANCHOR_X as i32)?;
    let eye_z = *java_array_ref(section, level_record::SECTION_ANCHOR_Z as i32)?;
    let anchor_x = *java_array_ref(&world.camera_position, 0)?;
    let anchor_z = *java_array_ref(&world.camera_position, 2)?;
    let viewpoint_x = world.transition_control_x;
    let viewpoint_z = world.transition_control_z;
    let yaw = *java_array_3d_ref(
        &world.viewpoint_records,
        sublevel,
        connection_index as i32,
        level_record::VIEWPOINT_X as i32,
    )?;
    let value9 = *java_array_3d_ref(
        &world.viewpoint_records,
        sublevel,
        connection_index as i32,
        level_record::VIEWPOINT_Z as i32,
    )?;
    let endpoint = isub(world.transition_path_endpoint_code as i32, 1);
    let value10 = *java_array_3d_ref(
        &world.viewpoint_records,
        sublevel,
        endpoint,
        level_record::VIEWPOINT_X as i32,
    )?;
    let value11 = *java_array_3d_ref(
        &world.viewpoint_records,
        sublevel,
        endpoint,
        level_record::VIEWPOINT_Z as i32,
    )?;
    world.third_person_transition_active = use_destination;
    Ok([
        angle_between_2d_rays(anchor_x, anchor_z, viewpoint_x, viewpoint_z, eye_x, eye_z)
            * orientation_sign(
                difference_2d(anchor_x, anchor_z, eye_x, eye_z),
                difference_2d(anchor_x, anchor_z, viewpoint_x, viewpoint_z),
            ) as f32,
        (180.0 - angle_between_2d_rays(viewpoint_x, viewpoint_z, value10, value11, yaw, value9))
            * orientation_sign(
                difference_2d(viewpoint_x, viewpoint_z, value10, value11),
                difference_2d(viewpoint_x, viewpoint_z, yaw, value9),
            ) as f32,
    ])
}

/// `finishSublevelConnection()`.
///
/// Ends by setting mode 13, so the `SUBLEVEL_CONNECTION` arm of
/// `advanceWorldMode` *advances* rather than staying put -- confirmed by the
/// `world-mode` oracle, which reports `FINALIZE_SUBLEVEL_CONNECTION` there.
pub fn finish_sublevel_connection(
    world: &mut World,
    interaction_lock_visible: &mut bool,
) -> JavaResult<()> {
    release_current_sublevel_runtime(world);
    world.third_person_transition_active = false;
    world.current_sublevel_id = world.next_sublevel_id;
    reset_active_sublevel_state(world, interaction_lock_visible)?;
    set_world_mode_code(world, 13, 0).expect("13 is FINALIZE_SUBLEVEL_CONNECTION");
    Ok(())
}

/// `releaseCurrentSublevelRuntime()`.
///
/// Guarded by `catch (Exception e) { e.printStackTrace(); }`, so the retained
/// mesh scan overrunning its 64-entry side table leaves whatever it managed
/// before the throw. The `System.gc()` calls interleave the ordered field
/// clears; `Drop` makes the frees deterministic in Rust, but the *clear order*
/// is kept because it decides the order children leave the scene graph.
///
/// The loops are indexed rather than iterator-based because their bounds are
/// the Java capacities, which are not always the array's own length: the
/// retained-mesh sweep walks `retainedSceneryIds` (64) while indexing
/// `sceneryMeshModels` (32) through it.
#[allow(clippy::needless_range_loop)]
pub fn release_current_sublevel_runtime(world: &mut World) {
    let mut retained_meshes: Vec<Option<stalker_me::m3g::NodeId>> =
        vec![None; limits::MAX_INSTANCES_PER_SECTION];
    let mut retained_scenery_ids: Vec<i8> = vec![0; limits::MAX_INSTANCES_PER_SECTION * 2];
    let mut retained_prop_ids: Vec<i8> = vec![0; limits::MAX_INSTANCES_PER_SECTION * 2];
    let mut scan2: i8 = 0;
    let mut index3: i8 = 0;
    // The initialising sweep is outside the try block in the original.
    loop {
        let scan4 = index3;
        if scan4 as usize >= retained_scenery_ids.len() {
            break;
        }
        retained_prop_ids[scan4 as usize] = -1;
        retained_scenery_ids[scan4 as usize] = -1;
        index3 = i2b(scan4 as i32 + 1);
    }

    let guarded = (|| -> JavaResult<()> {
        let next = world.next_sublevel_id as usize;
        let mut scenery_index: i8 = 0;
        while (scenery_index as usize) < limits::MAX_INSTANCES_PER_SECTION {
            let mut candidate_index: i8 = 0;
            while candidate_index < world.scenery_count_by_sublevel[next] {
                if candidate_index < 0
                    || candidate_index as usize >= world.scenery_instance_records[next].len()
                {
                    return Err(JavaError::ArrayIndexOutOfBounds {
                        index: candidate_index as i32,
                        length: world.scenery_instance_records[next].len() as i32,
                    });
                }
                // `byte == float`: the byte is promoted, not the float
                // truncated.
                if world.loaded_scenery_object_ids[scenery_index as usize] as f32
                    == world.scenery_instance_records[next][candidate_index as usize]
                        [level_record::SCENERY_OBJECT_ID]
                {
                    if scan2 < 0 || scan2 as usize >= retained_scenery_ids.len() {
                        return Err(JavaError::ArrayIndexOutOfBounds {
                            index: scan2 as i32,
                            length: retained_scenery_ids.len() as i32,
                        });
                    }
                    retained_scenery_ids[scan2 as usize] = scenery_index;
                    retained_prop_ids[scan2 as usize] = candidate_index;
                    scan2 = i2b(scan2 as i32 + 1);
                }
                candidate_index = i2b(candidate_index as i32 + 1);
            }
            scenery_index = i2b(scenery_index as i32 + 1);
        }

        let mut index8: i8 = 0;
        while (index8 as usize) < retained_scenery_ids.len() {
            let scenery = retained_scenery_ids[index8 as usize];
            let prop = retained_prop_ids[index8 as usize];
            if scenery != -1
                && world.scenery_mesh_models[scenery as usize].is_some()
                && retained_meshes[prop as usize].is_none()
            {
                // `Mesh.duplicate()` of a live mesh: a fresh, unparented node
                // sharing the original's vertex buffer and appearances.
                let source = world.scenery_mesh_models[scenery as usize].expect("checked");
                retained_meshes[prop as usize] = Some(world.scene.duplicate(source));
            }
            index8 = i2b(index8 as i32 + 1);
        }

        for prop_index in 0..limits::MAX_INSTANCES_PER_SECTION {
            remove_from_scene(world, world.scenery_mesh_models[prop_index])?;
            world.scenery_mesh_models[prop_index] = None;
            remove_from_scene(world, world.scenery_sprite_models[prop_index])?;
            world.scenery_sprite_models[prop_index] = None;
        }
        for light_index in 0..limits::MAX_INSTANCES_PER_SECTION {
            if let Some(retained) = retained_meshes[light_index] {
                world.scenery_mesh_models[light_index] = Some(world.scene.duplicate(retained));
            }
        }
        for slot in retained_meshes.iter_mut() {
            *slot = None;
        }
        // System.gc()
        // Enemy slot 0 is deliberately kept: `loadLocation` only allocates it
        // once, when `enemyModelGroups[0] == null`.
        for enemy_index in 1..MIN_FPS_FOR_WEAPON_RECOIL as usize {
            remove_from_scene(world, world.enemy_model_groups[enemy_index])?;
            world.enemy_model_groups[enemy_index] = None;
        }
        for sprite_index in 0..limits::MAX_INSTANCES_PER_SECTION {
            remove_from_scene(world, world.oriented_prop_models[sprite_index])?;
            world.oriented_prop_models[sprite_index] = None;
        }
        // System.gc()
        for interactive_index in 0..limits::MAX_INTERACTIVES_PER_SECTION {
            remove_from_scene(world, world.interactive_mesh_models[interactive_index])?;
            world.interactive_mesh_models[interactive_index] = None;
        }
        for index15 in 0..limits::MAX_INSTANCES_PER_SECTION {
            remove_from_scene(world, world.light_nodes[index15])?;
            world.light_nodes[index15] = None;
        }
        for index16 in 0..limits::MAX_INTERACTIVES_PER_SECTION {
            remove_from_scene(world, world.interactive_model_groups[index16])?;
            world.interactive_model_groups[index16] = None;
        }
        remove_from_scene(world, world.ambient_light)?;
        world.ambient_light = None;
        // System.gc()
        Ok(())
    })();
    if let Err(error) = guarded {
        eprintln!("World.releaseCurrentSublevelRuntime: {error}");
    }
}

/// `resetActiveSublevelState()`.
///
/// The two clearing sweeps run against the *old* arrays and the four
/// reallocations follow, so the sweeps are not redundant with the fresh
/// allocations: they matter when a previous section left a longer array in
/// place.
pub fn reset_active_sublevel_state(
    world: &mut World,
    interaction_lock_visible: &mut bool,
) -> JavaResult<()> {
    let mut scan2: i8 = 0;
    loop {
        let index3 = scan2;
        if index3 as i32 >= world.connection_inside_aim_bounds.len() as i32 {
            break;
        }
        *java_array_mut(&mut world.connection_inside_aim_bounds, index3 as i32)? = false;
        scan2 = i2b(index3 as i32 + 1);
    }
    let mut scan4: i8 = 0;
    loop {
        let enemy_index = scan4;
        if enemy_index as i32 >= MIN_FPS_FOR_WEAPON_RECOIL {
            break;
        }
        *java_array_mut(&mut world.enemy_inside_aim_bounds, enemy_index as i32)? = false;
        scan4 = i2b(enemy_index as i32 + 1);
    }
    world.aim_yaw_degrees = 0.0;
    world.aim_pitch_degrees = 0.0;
    world.animated_scenery_sprite_flags = vec![false; limits::MAX_INSTANCES_PER_SECTION];
    world.last_radiation_tick_millis = world.simulation_time_millis as i32;
    world.weapon_recoil_active = false;
    world.aim_snap_active = false;
    // Sized from the *parsed* viewpoint count, so a section with no viewpoints
    // leaves a zero-length array -- and every later loop over it is skipped.
    let viewpoints = *java_array_ref(
        &world.viewpoint_count_by_sublevel,
        world.current_sublevel_id as i32,
    )? as i32;
    world.connection_needs_no_item = vec![false; java_array_len(viewpoints)?];
    world.connection_inside_aim_bounds = vec![false; limits::MAX_VIEWPOINTS_PER_SECTION];
    world.interactive_inside_aim_bounds = vec![false; limits::MAX_INTERACTIVES_PER_SECTION];
    world.enemy_inside_aim_bounds = vec![false; MIN_FPS_FOR_WEAPON_RECOIL as usize];
    let mut scan6: i8 = 0;
    loop {
        let connection_index = scan6;
        if connection_index as i32 >= world.connection_needs_no_item.len() as i32 {
            world.dying_enemy_index = -1;
            crate::game_state::clear_interaction_indicator(interaction_lock_visible);
            return Ok(());
        }
        let needs_no_item = *java_array_3d_ref(
            &world.viewpoint_records,
            world.current_sublevel_id as i32,
            connection_index as i32,
            limits::VIEWPOINT_REQUIRED_ITEM_FLAG as i32,
        )? == 0.0;
        *java_array_mut(&mut world.connection_needs_no_item, connection_index as i32)? =
            needs_no_item;
        scan6 = i2b(connection_index as i32 + 1);
    }
}

/// `animateSublevelConnection(Node)` -- `World.java:2298`.
///
/// The walk between two viewpoints, in three phases:
///
/// 1. the first **500 ms** turn the camera only, from the current aim towards
///    `transitionStartYawDegrees`. `node` is not touched at all here -- the
///    method reaches `activeCamera` directly even when it was handed the
///    third-person group.
/// 2. two legs of translation, through the path's control point, each with its
///    own recovered duration.
/// 3. past their sum, `finishSublevelConnection()`, which is what actually
///    swaps the section.
///
/// The footstep track plays whenever `index4 % 800 < 100`. `index4` is the
/// *first* leg's clock in leg one and the *second* leg's in leg two, so the
/// cadence restarts at the control point rather than running continuously --
/// and in leg two the value tested is the one the `else` branch reassigned.
pub fn animate_sublevel_connection(
    world: &mut World,
    node: Option<stalker_me::m3g::NodeId>,
    interaction_lock_visible: &mut bool,
) -> JavaResult<()> {
    let elapsed_millis = isub(
        world.simulation_time_millis as i32,
        world.sublevel_transition_started_at_millis,
    );
    if elapsed_millis <= 500 {
        let camera = world.active_camera.ok_or(JavaError::NullPointer)?;
        // The original stores `aimYaw + delta` into a float local (`fstore_2`
        // in `ah.a(Node)V`) and only then adds the int base yaw, so the float
        // additions associate as `base + (aimYaw + delta)`. Summing
        // left-to-right instead differs in the last bit.
        let blended_aim_yaw_degrees = world.aim_yaw_degrees
            + (((world.transition_start_yaw_degrees - world.aim_yaw_degrees)
                * elapsed_millis as f32)
                / 500.0);
        world.scene.set_orientation(
            camera,
            world.base_camera_yaw_degrees as f32 + blended_aim_yaw_degrees,
            0.0,
            1.0,
            0.0,
        );
        return Ok(());
    }
    let index3 = isub(
        world.simulation_time_millis as i32,
        iadd(world.sublevel_transition_started_at_millis, 500),
    );
    let mut index4 = index3;
    if index3
        >= iadd(
            world.transition_first_leg_duration_millis,
            world.transition_second_leg_duration_millis,
        )
    {
        if world.third_person_transition_active {
            let group = world
                .third_person_player_group
                .ok_or(JavaError::NullPointer)?;
            world.scene.set_rendering_enable(group, false);
        }
        finish_sublevel_connection(world, interaction_lock_visible)?;
        return Ok(());
    }
    let node = node.ok_or(JavaError::NullPointer)?;
    if index4 <= world.transition_first_leg_duration_millis {
        let x = world.saved_camera_position[0]
            + (((world.transition_control_x - world.saved_camera_position[0]) * index4 as f32)
                / world.transition_first_leg_duration_millis as f32);
        let y = if !world.third_person_transition_active {
            world.camera_position[1]
        } else {
            0.0
        };
        let z = world.saved_camera_position[2]
            + (((world.transition_control_z - world.saved_camera_position[2]) * index4 as f32)
                / world.transition_first_leg_duration_millis as f32);
        world.scene.set_translation(node, x, y, z);
        let progress = world.transition_start_yaw_degrees
            + (((world.transition_end_yaw_degrees - world.transition_start_yaw_degrees)
                * index4 as f32)
                / world.transition_first_leg_duration_millis as f32);
        let angle = if world.third_person_transition_active {
            // `baseCameraYawDegrees + 180 + transitionStartYawDegrees`: the two
            // ints add first, then widen.
            iadd(world.base_camera_yaw_degrees, 180) as f32 + world.transition_start_yaw_degrees
        } else {
            world.base_camera_yaw_degrees as f32 + progress
        };
        world.scene.set_orientation(node, angle, 0.0, 1.0, 0.0);
    } else {
        index4 = isub(
            world.simulation_time_millis as i32,
            iadd(
                iadd(world.sublevel_transition_started_at_millis, 500),
                world.transition_first_leg_duration_millis,
            ),
        );
        let endpoint = isub(world.transition_path_endpoint_code as i32, 1) as usize;
        let sublevel = world.current_sublevel_id as usize;
        let destination_x = world.viewpoint_records[sublevel][endpoint][level_record::VIEWPOINT_X];
        let destination_z = world.viewpoint_records[sublevel][endpoint][level_record::VIEWPOINT_Z];
        let x = world.transition_control_x
            + (((destination_x - world.transition_control_x) * index4 as f32)
                / world.transition_second_leg_duration_millis as f32);
        let y = if !world.third_person_transition_active {
            world.camera_position[1]
        } else {
            0.0
        };
        let z = world.transition_control_z
            + (((destination_z - world.transition_control_z) * index4 as f32)
                / world.transition_second_leg_duration_millis as f32);
        world.scene.set_translation(node, x, y, z);
        let angle = if world.third_person_transition_active {
            iadd(world.base_camera_yaw_degrees, 180) as f32 + world.transition_end_yaw_degrees
        } else {
            world.base_camera_yaw_degrees as f32 + world.transition_end_yaw_degrees
        };
        world.scene.set_orientation(node, angle, 0.0, 1.0, 0.0);
    }
    if world.third_person_transition_active {
        // `2400 + ((390 * ((int) (simulationTimeMillis & 1000))) / 1000)` -- the
        // same `& 1000` mask the camera bob uses.
        let phase = (world.simulation_time_millis & 1000) as i32;
        let time = iadd(
            2400,
            idiv(imul(390, phase), 1000).expect("constant divisor"),
        );
        world.scene.animate(node, time);
    } else {
        crate::world_camera::apply_camera_bob(world)?;
    }
    if irem(index4, 800).expect("constant divisor") < 100 {
        world.effects.push(Effect::PlayFootstep);
    }
    Ok(())
}

/// `updateCameraAndEndingCutscene()`, `SUBLEVEL_CONNECTION` arm.
///
/// **Which node is animated depends on the transition kind**, and
/// `computeTransitionYaw` decided that when the mode was entered: a
/// third-person walk moves the player group and a first-person one moves the
/// camera. Both reach `activeCamera` for the opening 500 ms turn regardless.
///
/// The default arm is also kept here now: ordinary play applies aim and
/// recoil; the first ending phase fixes the camera/player tableau and advances
/// the player's animation; and the second moves the camera to the player before
/// opening Ghost's dialogue. The method's original `catch (Exception)` is
/// represented by a checked inner body whose error is consumed here.
pub fn update_camera_and_ending_cutscene(
    world: &mut World,
    game_state: &mut GameState,
    gameplay_effects: &mut Vec<GameplayInputEffect>,
    interaction_lock_visible: &mut bool,
    frames_per_second: i32,
) {
    if let Err(error) = update_camera_and_ending_cutscene_inner(
        world,
        game_state,
        gameplay_effects,
        interaction_lock_visible,
        frames_per_second,
    ) {
        eprintln!("World.updateCameraAndEndingCutscene: {error}");
    }
}

fn update_camera_and_ending_cutscene_inner(
    world: &mut World,
    game_state: &mut GameState,
    gameplay_effects: &mut Vec<GameplayInputEffect>,
    interaction_lock_visible: &mut bool,
    frames_per_second: i32,
) -> JavaResult<()> {
    if world.world_mode == WorldMode::SublevelConnection {
        let node = if !world.third_person_transition_active {
            world.active_camera
        } else {
            world.third_person_player_group
        };
        animate_sublevel_connection(world, node, interaction_lock_visible)?;
        return Ok(());
    }

    if game_state.fields.ending_cutscene_active && !world.ending_cutscene_second_phase {
        let elapsed_millis = isub(
            world.simulation_time_millis as i32,
            world.ending_cutscene_started_at_millis,
        );
        let camera = world.active_camera.ok_or(JavaError::NullPointer)?;
        world.scene.set_translation(camera, 61.5, 3.0, 134.0);
        let player = world
            .third_person_player_group
            .ok_or(JavaError::NullPointer)?;
        world.scene.set_translation(player, 75.2, 0.0, 130.0);
        world.scene.set_orientation(
            player,
            iadd(world.base_camera_yaw_degrees, 180) as f32,
            0.0,
            1.0,
            0.0,
        );
        if elapsed_millis > 6_000 {
            world.ending_second_phase_started_at_millis = world.simulation_time_millis as i32;
            world.ending_cutscene_second_phase = true;
        } else if elapsed_millis < 5_000 {
            world.scene.set_orientation(
                camera,
                iadd(world.base_camera_yaw_degrees, 65) as f32,
                0.0,
                1.0,
                0.0,
            );
            world.scene.post_rotate(camera, -10.0, 1.0, 0.0, 0.0);
            world.scene.animate(player, 200);
        } else {
            let phase_millis = isub(1_000, isub(6_000, elapsed_millis));
            let animation_time = iadd(
                1_700,
                idiv(imul(300, phase_millis), 1_000).expect("constant divisor"),
            );
            world.scene.animate(player, animation_time);
            let camera_turn = idiv(imul(23, phase_millis), 1_000).expect("constant divisor");
            world.scene.set_orientation(
                camera,
                iadd(iadd(world.base_camera_yaw_degrees, 65), camera_turn) as f32,
                0.0,
                1.0,
                0.0,
            );
            world.scene.post_rotate(camera, -10.0, 1.0, 0.0, 0.0);
        }
        return Ok(());
    }

    if !world.ending_cutscene_second_phase {
        crate::world_camera::apply_camera_orientation(world)?;
        let camera = world.active_camera.ok_or(JavaError::NullPointer)?;
        let camera_x = *java_array_ref(&world.camera_position, 0)?;
        let camera_y = *java_array_ref(&world.camera_position, 1)?;
        let camera_z = *java_array_ref(&world.camera_position, 2)?;
        world
            .scene
            .set_translation(camera, camera_x, camera_y, camera_z);
        crate::gameplay_input::update_weapon_recoil_camera(world, frames_per_second)?;
        return Ok(());
    }

    let elapsed_millis = isub(
        world.simulation_time_millis as i32,
        world.ending_second_phase_started_at_millis,
    );
    let ending_start_x = 61.5f32;
    let ending_end_x = 75.2f32;
    let ending_start_y = 3.0f32;
    let ending_start_z = 134.0f32;
    let ending_end_z = 130.0f32;
    if elapsed_millis > 3_750 {
        game_state.fields.ending_cutscene_active = false;
        dialogue::begin_dialogue(game_state, world, gameplay_effects, speaker::GHOST, 0);
        world.ending_cutscene_second_phase = false;
    } else {
        let camera = world.active_camera.ok_or(JavaError::NullPointer)?;
        let elapsed = elapsed_millis as f32;
        let ending_x = ending_start_x + (((ending_end_x - ending_start_x) * elapsed) / 5_000.0);
        let ending_y = ending_start_y + ((0.0 * elapsed) / 5_000.0);
        let ending_z = ending_start_z + (((ending_end_z - ending_start_z) * elapsed) / 5_000.0);
        world
            .scene
            .set_translation(camera, ending_x, ending_y, ending_z);
    }
    Ok(())
}

/// `setWorldMode(short)` -- the original short-ID boundary, retained for
/// traceability to bytecode.
pub fn set_world_mode_code(
    world: &mut World,
    serialized_mode: i16,
    current_weapon_slot: i8,
) -> Result<(), String> {
    set_world_mode_with_weapon_slot(
        world,
        WorldMode::from_serialized_code(serialized_mode)?,
        current_weapon_slot,
    );
    Ok(())
}

/// `setWorldMode(WorldMode)` for modes that do not read
/// `GameState.currentWeaponSlot`.
pub fn set_world_mode(world: &mut World, mode: WorldMode) {
    assert_ne!(
        mode,
        WorldMode::SublevelConnection,
        "SUBLEVEL_CONNECTION must capture GameState.currentWeaponSlot"
    );
    set_world_mode_with_weapon_slot(world, mode, 0);
}

/// `setWorldMode(WorldMode)` with Java's cross-owner weapon-slot read made
/// explicit.
///
/// `current_weapon_slot` is an explicit snapshot of Java's
/// `GameState.currentWeaponSlot` static. It is only consumed by the
/// `SUBLEVEL_CONNECTION` arm. The ordinary wrapper rejects that mode so a
/// recording adapter cannot reread a newer value after the translated call
/// returned.
pub fn set_world_mode_with_weapon_slot(
    world: &mut World,
    mode: WorldMode,
    current_weapon_slot: i8,
) {
    set_world_mode_with_runtime(
        world,
        mode,
        &mut RecordingSetWorldModeRuntime {
            current_weapon_slot,
        },
    )
    .expect("the recording setWorldMode runtime cannot fail");
}

fn set_world_mode_code_with_runtime<R: SetWorldModeRuntime>(
    world: &mut World,
    serialized_mode: i16,
    runtime: &mut R,
) -> JavaResult<()> {
    let mode =
        WorldMode::from_serialized_code(serialized_mode).map_err(JavaError::IllegalArgument)?;
    set_world_mode_with_runtime(world, mode, runtime)
}

/// The one `setWorldMode` switch, with its cross-owner calls executed by the
/// supplied runtime before this method returns.
pub fn set_world_mode_with_runtime<R: SetWorldModeRuntime>(
    world: &mut World,
    mode: WorldMode,
    runtime: &mut R,
) -> JavaResult<()> {
    world.previous_world_mode = world.world_mode;
    world.world_mode = mode;
    if world.world_mode == WorldMode::Playing && world.previous_world_mode == WorldMode::Dialogue {
        runtime.release_ui_images(world)?;
    }
    match world.world_mode {
        WorldMode::LoadLocation => {
            runtime.reset_loading_step_count(world);
            runtime.stop_audio(world)?;
            if !world.opening_narrative_pending {
                runtime.release_ui_images(world)?;
            }
        }
        WorldMode::SublevelConnection => {
            if world.source_viewpoint_index != world.transition_start_viewpoint_index {
                let scan2 = i2b(world.transition_start_viewpoint_index as i32 + 1);
                let mut index3: i8 = 0;
                while index3
                    < *java_array_ref(
                        &world.transition_path_count_by_sublevel,
                        world.current_sublevel_id as i32,
                    )?
                {
                    // `(byte) (float - byte)`: f2i then i2b, not a byte
                    // subtraction.
                    world.transition_path_endpoint_code = i2b(f2i(transition_path_record_value(
                        world, index3, 0,
                    )? - scan2 as f32));
                    if world.transition_path_endpoint_code as i32
                        == world.source_viewpoint_index as i32 + 1
                    {
                        world.transition_control_x =
                            transition_path_record_value(world, index3, 1)?;
                        world.transition_control_z =
                            transition_path_record_value(world, index3, 2)?;
                        if isub(world.transition_path_endpoint_code as i32, 1)
                            > world.transition_start_viewpoint_index as i32
                        {
                            let third = f2i(transition_path_record_value(world, index3, 3)?);
                            world.transition_first_leg_duration_millis =
                                idiv(imul(third, 1000), 3).expect("constant divisor");
                            let fourth = f2i(transition_path_record_value(world, index3, 4)?);
                            world.transition_second_leg_duration_millis =
                                idiv(imul(fourth, 1000), 3).expect("constant divisor");
                        } else {
                            let fourth = f2i(transition_path_record_value(world, index3, 4)?);
                            world.transition_first_leg_duration_millis =
                                idiv(imul(fourth, 1000), 3).expect("constant divisor");
                            let third = f2i(transition_path_record_value(world, index3, 3)?);
                            world.transition_second_leg_duration_millis =
                                idiv(imul(third, 1000), 3).expect("constant divisor");
                        }
                        break;
                    }
                    index3 = i2b(index3 as i32 + 1);
                }
                let start = world.transition_start_viewpoint_index;
                let third_person = *java_array_ref(
                    &world.third_person_transition_by_location,
                    world.current_location_id,
                )? == 1;
                let pair = compute_transition_yaw(world, start, third_person)?;
                // Exactly 180 degrees is treated as "no rotation", not as a
                // half turn.
                world.transition_start_yaw_degrees = if pair[0] != 180.0 { pair[0] } else { 0.0 };
                world.transition_end_yaw_degrees = world.transition_start_yaw_degrees + pair[1];
                world.sublevel_transition_started_at_millis = world.simulation_time_millis as i32;
                snapshot_camera_position(world)?;
                if world.third_person_transition_active {
                    runtime.configure_third_person_player_equipment(world)?;
                }
            }
        }
        WorldMode::Dialogue => runtime.load_inventory_ui_images(world)?,
        WorldMode::FinalizeSublevelConnection => {
            runtime.reset_loading_step_count(world);
            runtime.stop_audio(world)?;
        }
        WorldMode::OpeningNarrative => runtime.initialize_opening_narrative(world)?,
        _ => {}
    }
    Ok(())
}

/// One Java `transitionPathRecords[currentSublevelId][index][column]` read.
///
/// Keep this as a signed, checked read at every source expression. Loading a
/// whole row eagerly changes Java's partial-write behavior when a malformed
/// jagged row is missing a later column.
fn transition_path_record_value(world: &World, index: i8, column: i32) -> JavaResult<f32> {
    let section = java_array_ref(
        &world.transition_path_records,
        world.current_sublevel_id as i32,
    )?;
    let record = java_array_ref(section, index as i32)?;
    Ok(*java_array_ref(record, column)?)
}

/// `setTimedWorldMode(short, int)`.
pub fn set_timed_world_mode_code(
    world: &mut World,
    serialized_mode: i16,
    duration_millis: i32,
) -> Result<(), String> {
    set_timed_world_mode(
        world,
        WorldMode::from_serialized_code(serialized_mode)?,
        duration_millis,
    );
    Ok(())
}

/// `setTimedWorldMode(WorldMode, int)`.
///
/// **Deliberately not `setWorldMode`.** This assigns the mode field directly
/// and runs none of the switch above, so entering a mode on a timer skips its
/// entry effects -- no audio stop, no image load, no narrative setup.
pub fn set_timed_world_mode(world: &mut World, mode: WorldMode, duration_millis: i32) {
    world.timed_world_mode_deadline_millis =
        (world.simulation_time_millis as i32).wrapping_add(duration_millis);
    world.previous_world_mode = world.world_mode;
    world.world_mode = mode;
}

/// `expireTimedWorldMode()`.
///
/// Only `DEATH` and `ENDING` have cases, and there is no armed flag: the
/// deadline is compared every frame, so a mode whose deadline has already
/// passed fires its transition on *every* frame until the mode changes.
pub fn expire_timed_world_mode(world: &mut World) -> JavaResult<()> {
    if world.simulation_time_millis >= world.timed_world_mode_deadline_millis as i64 {
        match world.world_mode {
            WorldMode::Death | WorldMode::Ending => return_gameplay_to_menu(world)?,
            _ => {}
        }
    }
    Ok(())
}

/// `resetForNewGame()` -- `World.java:486`.
///
/// Twelve field assignments and then `GameState.resetForNewGame()`. The five
/// array assignments are `new boolean[..]` in the original, so they **replace**
/// the arrays rather than clearing them in place; the port reallocates for the
/// same reason, because a previous location may have left a longer one behind.
///
/// `locationRepeatable[1] = true` is what makes `/l1` the one place a fresh
/// game can already travel back to, and `currentLocationId = 0` is why the game
/// begins in `/l0`. `openingNarrativePending = true` is read twice afterwards:
/// `setWorldMode(LOAD_LOCATION)` skips `releaseUiImages` while it is set, and
/// `advanceWorldMode` routes to `OPENING_NARRATIVE` instead of `PLAYING`.
///
/// `GameState.resetForNewGame` is [`crate::inventory::reset_for_new_game`]; it
/// takes the `Hud` timing block because the pistol it activates reaches
/// `Hud.startMoneyNotification`'s siblings there.
pub fn reset_for_new_game(
    world: &mut World,
    state: &mut crate::game_state::GameState,
    hud: &mut crate::hud::HudTimingState,
) -> JavaResult<()> {
    world.enemy_movement_cycle_millis = 2000;
    world.current_location_id = 0;
    world.selected_map_location_id = 0;
    world.opening_narrative_pending = true;
    world.location_closed = vec![false; limits::MAX_LOCATIONS];
    world.location_unlocked = vec![false; limits::MAX_LOCATIONS];
    world.location_repeatable = vec![false; limits::MAX_LOCATIONS];
    world.location_repeatable[1] = true;
    world.connection_inside_aim_bounds = vec![false; limits::MAX_VIEWPOINTS_PER_SECTION];
    world.interactive_inside_aim_bounds = vec![false; limits::MAX_INTERACTIVES_PER_SECTION];
    world.enemy_inside_aim_bounds = vec![false; MIN_FPS_FOR_WEAPON_RECOIL as usize];
    crate::inventory::reset_for_new_game(state, hud, world)
}

/// `returnGameplayToMenu()` -> `GameplayScreen.unloadGameplayAndReturnToMenu()`.
///
/// The first of its four steps is `World.unloadWorld()`, which is
/// transliterated below; the other three need LCDUI images, the screen stack
/// and the repaint queue, so they are recorded.
pub fn return_gameplay_to_menu(world: &mut World) -> JavaResult<()> {
    unload_world(world)?;
    world.effects.push(Effect::LoadInitialUiImages);
    world.effects.push(Effect::ShowMainMenuWithMusic);
    world.effects.push(Effect::RequestRepaint);
    Ok(())
}

/// `unloadWorld()`.
///
/// `animatedLightIndex = -1` is its very first statement, before anything that
/// can fail, which is what makes it a reliable probe for whether the teardown
/// was entered at all.
///
/// Every loop bound is the declared length of the array it clears; only the
/// *loop variable names* are wrong, because JADX named them from the surviving
/// slot numbering rather than from the array. `lightIndex` clears
/// `interactiveMeshModels`, `enemyIndex` clears `lightNodes` and `spriteIndex`
/// clears `interactiveModelGroups`. The names are kept as recovered so the
/// Rust and the canonical Java read the same way; do not "correct" them
/// without re-deriving them from bytecode.
pub fn unload_world(world: &mut World) -> JavaResult<()> {
    world.animated_light_index = -1;
    for scenery_index in 0..limits::MAX_INSTANCES_PER_SECTION {
        remove_from_scene(world, world.scenery_mesh_models[scenery_index])?;
        world.scenery_mesh_models[scenery_index] = None;
        remove_from_scene(world, world.scenery_sprite_models[scenery_index])?;
        world.scenery_sprite_models[scenery_index] = None;
    }
    // System.gc()
    for interactive_index in 0..MIN_FPS_FOR_WEAPON_RECOIL as usize {
        remove_from_scene(world, world.enemy_model_groups[interactive_index])?;
        world.enemy_model_groups[interactive_index] = None;
    }
    // System.gc()
    for prop_index in 0..limits::MAX_INSTANCES_PER_SECTION {
        remove_from_scene(world, world.oriented_prop_models[prop_index])?;
        world.oriented_prop_models[prop_index] = None;
    }
    // System.gc()
    for light_index in 0..limits::MAX_INTERACTIVES_PER_SECTION {
        remove_from_scene(world, world.interactive_mesh_models[light_index])?;
        world.interactive_mesh_models[light_index] = None;
    }
    // System.gc()
    for enemy_index in 0..limits::MAX_INSTANCES_PER_SECTION {
        remove_from_scene(world, world.light_nodes[enemy_index])?;
        world.light_nodes[enemy_index] = None;
    }
    // System.gc()
    for sprite_index in 0..limits::MAX_INTERACTIVES_PER_SECTION {
        remove_from_scene(world, world.interactive_model_groups[sprite_index])?;
        world.interactive_model_groups[sprite_index] = None;
    }
    // System.gc()
    remove_from_scene(world, world.third_person_player_group)?;
    world.third_person_player_group = None;
    // System.gc()
    remove_from_scene(world, world.ambient_light)?;
    world.ambient_light = None;
    // System.gc()
    world.world_unloaded = true;
    Ok(())
}

/// `sceneWorld.removeChild(node)`.
///
/// `Group.removeChild(null)` is a documented no-op in JSR-184, which is why the
/// recovered code never null-checks before a removal.
fn remove_from_scene(world: &mut World, node: Option<stalker_me::m3g::NodeId>) -> JavaResult<()> {
    let scene_world = world.scene_world.ok_or(JavaError::NullPointer)?;
    if let Some(node) = node {
        world.scene.remove_child(scene_world, node);
    }
    Ok(())
}

/// `updateM3gAnimations()`.
pub fn update_m3g_animations(world: &mut World) -> JavaResult<()> {
    animate_active_light(world)?;
    crate::world_runtime::update_animated_scenery(world)
}

/// `animateActiveLight()`.
///
/// `& 1000` is the original's bitwise AND, not a modulo -- the light's clock
/// visits only the bit patterns 1000 masks in, exactly as shipped.
fn animate_active_light(world: &mut World) -> JavaResult<()> {
    if world.animated_light_index != -1 {
        let node = java_array_get(&world.light_nodes, world.animated_light_index as i32)?
            .ok_or(JavaError::NullPointer)?;
        let time = (world.simulation_time_millis as i32) & 1000;
        world.scene.animate(node, time);
    }
    Ok(())
}

/// `advanceWorldMode()` -- `ah.class` method `B()`, tableswitch -2 to 13.
///
/// Cases 4 (`DEATH`) and 5 (`WORLD_MAP`) are bare `return`s in the bytecode, so
/// they are genuinely inert here; the death timeout is handled by
/// `expireTimedWorldMode`, not by this switch.
pub fn advance_world_mode<R: AdvanceWorldModeRuntime>(
    world: &mut World,
    runtime: &mut R,
) -> JavaResult<()> {
    match world.world_mode {
        WorldMode::LoadRequested | WorldMode::LegacyLoadAlias => {
            set_world_mode_code_with_runtime(world, 0, runtime)?;
        }
        WorldMode::LoadLocation => {
            runtime.load_location(world, world.current_location_id)?;
            if !world.opening_narrative_pending {
                set_world_mode_code_with_runtime(world, 2, runtime)?;
            } else {
                set_world_mode_with_runtime(world, WorldMode::OpeningNarrative, runtime)?;
            }
        }
        WorldMode::SublevelConnection => {
            if world.source_viewpoint_index != world.transition_start_viewpoint_index {
                runtime.update_camera_and_ending_cutscene(world)?;
            } else {
                runtime.reset_loading_step_count(world);
                finish_sublevel_connection(world, runtime.interaction_lock_visible())?;
            }
        }
        WorldMode::Playing => {
            runtime.update_sublevel_cleared(world)?;
            runtime.update_enemy_visibility(world)?;
            runtime.update_active_enemy_aim_bounds(world)?;
            runtime.update_nearby_connections(world)?;
            runtime.update_nearby_interactives(world)?;
            runtime.update_radiation_damage(world)?;
            // `getstatic g.c:S; ifgt` -- strictly greater, so exactly zero dies.
            if runtime.current_health() <= 0 {
                set_timed_world_mode(world, WorldMode::Death, 3000);
            }
            runtime.update_camera_and_ending_cutscene(world)?;
        }
        WorldMode::FinalizeSublevelConnection => {
            let sublevel = world.current_sublevel_id as i32;
            runtime.instantiate_sublevel_runtime(world, sublevel)?;
            runtime.finish_texture_cache_pass(world)?;
            runtime.load_sublevel_runtime(world, world.current_sublevel_id)?;
            set_world_mode_code_with_runtime(world, 2, runtime)?;
            if world.current_location_id == limits::MAX_LOCATIONS as i32 - 1
                && world.current_sublevel_id == 6
                && world.current_connection_index == 0
            {
                runtime.begin_ending_cutscene(world)?;
            }
        }
        // Cases 4 and 5 are bare `return`s in the tableswitch; 9, 11 and 14
        // fall outside its -2..13 range and hit `default: return`.
        WorldMode::Death
        | WorldMode::WorldMap
        | WorldMode::Dialogue
        | WorldMode::Ending
        | WorldMode::OpeningNarrative => {}
    }
    Ok(())
}

/// `updateWorld()`.
///
/// The three loading modes return before `updateClocks`, so a frame spent
/// loading advances neither the simulation clock nor any animation. That is
/// what keeps a long load from being replayed as elapsed game time.
pub fn update_world(
    world: &mut World,
    runtime: &mut impl AdvanceWorldModeRuntime,
    clock: &dyn stalker_platform::Clock,
) -> JavaResult<()> {
    if matches!(
        world.world_mode,
        WorldMode::LoadLocation | WorldMode::FinalizeSublevelConnection | WorldMode::LoadRequested
    ) {
        advance_world_mode(world, runtime)?;
        return Ok(());
    }
    crate::world_camera::update_clocks(world, clock);
    update_m3g_animations(world)?;
    advance_world_mode(world, runtime)?;
    expire_timed_world_mode(world)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct CountingClock {
        millis: i64,
        reads: Cell<usize>,
    }

    impl stalker_platform::Clock for CountingClock {
        fn current_time_millis(&self) -> i64 {
            self.reads.set(self.reads.get() + 1);
            self.millis
        }
    }

    fn fired(world: &World) -> usize {
        world
            .effects
            .iter()
            .filter(|effect| **effect == Effect::ShowMainMenuWithMusic)
            .count()
    }

    /// The bytecode's `<clinit>` stores -2, and the tableswitch spans -2..13.
    #[test]
    fn the_serialized_codes_match_the_bytecode_literals() {
        for (mode, code) in [
            (WorldMode::LoadRequested, -2i16),
            (WorldMode::LoadLocation, 0),
            (WorldMode::SublevelConnection, 1),
            (WorldMode::Playing, 2),
            (WorldMode::LegacyLoadAlias, 3),
            (WorldMode::Death, 4),
            (WorldMode::WorldMap, 5),
            (WorldMode::Dialogue, 9),
            (WorldMode::Ending, 11),
            (WorldMode::FinalizeSublevelConnection, 13),
            (WorldMode::OpeningNarrative, 14),
        ] {
            assert_eq!(mode.serialized_code(), code);
            assert_eq!(WorldMode::from_serialized_code(code), Ok(mode));
        }
    }

    #[test]
    fn an_unknown_code_is_rejected_rather_than_defaulted() {
        for code in [6i16, 7, 8, 10, 12, 15, -1, -3] {
            assert!(
                WorldMode::from_serialized_code(code).is_err(),
                "code {code} must not resolve"
            );
        }
    }

    /// A load request becomes a location load, which becomes play.
    #[test]
    fn the_boot_sequence_reaches_play_in_two_steps() {
        let mut world = World::default();
        advance_world_mode_recording(&mut world, 100, 0, &mut false).unwrap();
        assert_eq!(world.world_mode, WorldMode::LoadLocation);

        world.effects.clear();
        advance_world_mode_recording(&mut world, 100, 0, &mut false).unwrap();
        assert_eq!(world.world_mode, WorldMode::Playing);
        assert_eq!(world.effects[0], Effect::LoadLocation(0));
    }

    /// With a narrative pending the same step lands on the narrative instead,
    /// and the location load skips its image release.
    #[test]
    fn a_pending_narrative_diverts_the_load_and_keeps_the_ui_images() {
        let mut world = World {
            world_mode: WorldMode::LoadLocation,
            opening_narrative_pending: true,
            ..Default::default()
        };
        advance_world_mode_recording(&mut world, 100, 0, &mut false).unwrap();
        assert_eq!(world.world_mode, WorldMode::OpeningNarrative);
        assert!(world.effects.contains(&Effect::InitializeOpeningNarrative));
        assert!(!world.effects.contains(&Effect::ReleaseUiImages));

        let mut without = World {
            world_mode: WorldMode::LoadRequested,
            ..Default::default()
        };
        advance_world_mode_recording(&mut without, 100, 0, &mut false).unwrap();
        assert!(without.effects.contains(&Effect::ReleaseUiImages));
    }

    /// The six play-frame updates run in a fixed order, and the camera update
    /// runs last -- after the death check, so a fatal frame still updates it.
    #[test]
    fn a_play_frame_runs_its_updates_in_order() {
        let mut world = World {
            world_mode: WorldMode::Playing,
            ..Default::default()
        };
        advance_world_mode_recording(&mut world, 100, 0, &mut false).unwrap();
        assert_eq!(
            world.effects,
            vec![
                Effect::UpdateSublevelCleared,
                Effect::UpdateEnemyVisibility,
                Effect::UpdateActiveEnemyAimBounds,
                Effect::UpdateNearbyConnections,
                Effect::UpdateNearbyInteractives,
                Effect::UpdateRadiationDamage,
                Effect::UpdateCameraAndEndingCutscene,
            ]
        );
        assert_eq!(world.world_mode, WorldMode::Playing);
    }

    #[test]
    fn the_ending_camera_uses_the_recovered_strict_phase_boundaries() {
        let mut world = World {
            world_mode: WorldMode::Playing,
            base_camera_yaw_degrees: 10,
            ending_cutscene_started_at_millis: 1_000,
            ..Default::default()
        };
        let camera = world.scene.create(stalker_me::m3g::NodeKind::Camera);
        let player = world.scene.create(stalker_me::m3g::NodeKind::Group);
        world.active_camera = Some(camera);
        world.third_person_player_group = Some(player);
        let mut state = GameState::new();
        state.fields.ending_cutscene_active = true;
        let mut effects = Vec::new();

        world.simulation_time_millis = 5_999;
        update_camera_and_ending_cutscene(&mut world, &mut state, &mut effects, &mut false, 20);
        assert_eq!(world.scene.get(camera).translation, [61.5, 3.0, 134.0]);
        assert_eq!(world.scene.get(player).translation, [75.2, 0.0, 130.0]);
        assert_eq!(world.scene.get(player).animate_time, 200);

        // Exactly 5000 enters the one-second interpolation arm.
        world.simulation_time_millis = 6_000;
        update_camera_and_ending_cutscene(&mut world, &mut state, &mut effects, &mut false, 20);
        assert_eq!(world.scene.get(player).animate_time, 1_700);

        // Exactly 6000 is still in that arm; only >6000 starts phase two.
        world.simulation_time_millis = 7_000;
        update_camera_and_ending_cutscene(&mut world, &mut state, &mut effects, &mut false, 20);
        assert_eq!(world.scene.get(player).animate_time, 2_000);
        assert!(!world.ending_cutscene_second_phase);

        world.simulation_time_millis = 7_001;
        update_camera_and_ending_cutscene(&mut world, &mut state, &mut effects, &mut false, 20);
        assert!(world.ending_cutscene_second_phase);
        assert_eq!(world.ending_second_phase_started_at_millis, 7_001);

        // Exactly 3750 ms is one more camera position; >3750 opens Ghost.
        world.simulation_time_millis = 10_751;
        update_camera_and_ending_cutscene(&mut world, &mut state, &mut effects, &mut false, 20);
        let position = world.scene.get(camera).translation;
        assert!((position[0] - 71.775).abs() < 0.0001);
        assert_eq!(position[1], 3.0);
        assert_eq!(position[2], 131.0);
        assert!(state.fields.ending_cutscene_active);

        world.simulation_time_millis = 10_752;
        update_camera_and_ending_cutscene(&mut world, &mut state, &mut effects, &mut false, 20);
        assert!(!state.fields.ending_cutscene_active);
        assert!(!world.ending_cutscene_second_phase);
        assert_eq!(state.fields.dialogue_speaker_id, speaker::GHOST);
        assert!(effects.contains(&GameplayInputEffect::BeginDialogueHud));
        // The live ownership adapter consumes BeginDialogueHud by performing
        // the two Hud calls and then the original setWorldMode tail.
        set_world_mode(&mut world, WorldMode::Dialogue);
        assert_eq!(world.world_mode, WorldMode::Dialogue);
        assert!(world.effects.contains(&Effect::LoadInventoryUiImages));
    }

    /// The first 500 ms of a sublevel transition blend the aim yaw toward the
    /// transition's start yaw. The original stores that blend into a float
    /// local (`fstore_2` in `ah.a(Node)V`) before adding the int base yaw, so
    /// the float additions associate as `base + (aimYaw + delta)`; summed
    /// left-to-right instead, the result is one ulp away. Pinned by raw bits:
    /// 0x423c51ec, not 0x423c51eb. The Java twin is
    /// `CanonicalBehaviorTest.testSublevelTransitionYawGrouping`.
    #[test]
    fn the_transition_yaw_blend_keeps_the_bytecode_float_grouping() {
        let mut world = World {
            base_camera_yaw_degrees: 45,
            aim_yaw_degrees: 0.1,
            transition_start_yaw_degrees: 10.0,
            sublevel_transition_started_at_millis: 0,
            simulation_time_millis: 100,
            ..Default::default()
        };
        let camera = world.scene.create(stalker_me::m3g::NodeKind::Camera);
        world.active_camera = Some(camera);

        animate_sublevel_connection(&mut world, None, &mut false).unwrap();

        let ops = &world.scene.get(camera).orientation_ops;
        assert_eq!(ops.len(), 1, "one orientation call in the first leg");
        assert_eq!(
            ops[0].angle_degrees.to_bits(),
            0x423c51ec,
            "the blended yaw must associate as base + (aimYaw + delta)"
        );
    }

    /// `ifgt` -- health of exactly zero is fatal.
    #[test]
    fn zero_health_is_fatal_and_arms_a_three_second_timer() {
        for (health, dies) in [(1i16, false), (0, true), (-1, true)] {
            let mut world = World {
                world_mode: WorldMode::Playing,
                simulation_time_millis: 10_000,
                ..Default::default()
            };
            advance_world_mode_recording(&mut world, health, 0, &mut false).unwrap();
            if dies {
                assert_eq!(world.world_mode, WorldMode::Death, "health {health}");
                assert_eq!(world.timed_world_mode_deadline_millis, 13_000);
            } else {
                assert_eq!(world.world_mode, WorldMode::Playing, "health {health}");
            }
        }
    }

    /// The timed setter bypasses the entry switch entirely.
    #[test]
    fn a_timed_mode_change_skips_the_entry_effects() {
        let mut timed = World::default();
        set_timed_world_mode(&mut timed, WorldMode::LoadLocation, 1000);
        assert!(timed.effects.is_empty(), "no audio stop, no image release");

        let mut direct = World::default();
        set_world_mode(&mut direct, WorldMode::LoadLocation);
        assert_eq!(
            direct.effects,
            vec![
                Effect::ResetLoadingStepCount,
                Effect::AudioStop,
                Effect::ReleaseUiImages
            ]
        );
    }

    /// There is no armed flag, so an expired deadline fires every frame.
    #[test]
    fn an_expired_deadline_fires_repeatedly() {
        let mut world = World {
            world_mode: WorldMode::Death,
            simulation_time_millis: 5_000,
            timed_world_mode_deadline_millis: 1_000,
            ..Default::default()
        };
        for _ in 0..3 {
            expire_timed_world_mode(&mut world).unwrap();
        }
        assert_eq!(fired(&world), 3, "once per frame, not once");
    }

    /// Only DEATH and ENDING have cases; every other mode ignores its deadline.
    #[test]
    fn only_two_modes_react_to_the_deadline() {
        for mode in [
            WorldMode::Playing,
            WorldMode::Dialogue,
            WorldMode::WorldMap,
            WorldMode::LoadLocation,
        ] {
            let mut world = World {
                world_mode: mode,
                simulation_time_millis: 5_000,
                timed_world_mode_deadline_millis: 0,
                ..Default::default()
            };
            expire_timed_world_mode(&mut world).unwrap();
            assert!(
                world.effects.is_empty(),
                "{mode:?} must ignore the deadline"
            );
        }
    }

    /// `unloadWorld` sets its probe first and its flag last, and clears every
    /// model array in between.
    #[test]
    fn unloading_clears_the_models_and_marks_the_world_unloaded() {
        let mut world = World {
            animated_light_index: 7,
            world_unloaded: false,
            ..Default::default()
        };
        let mesh = world.scene.create(stalker_me::m3g::NodeKind::Mesh);
        let light = world.scene.create(stalker_me::m3g::NodeKind::Light);
        let group = world.scene.create(stalker_me::m3g::NodeKind::Group);
        let player = world.scene.create(stalker_me::m3g::NodeKind::Group);
        let ambient = world.scene.create(stalker_me::m3g::NodeKind::Light);
        world.scenery_mesh_models[3] = Some(mesh);
        world.light_nodes[9] = Some(light);
        world.enemy_model_groups[0] = Some(group);
        world.third_person_player_group = Some(player);
        world.ambient_light = Some(ambient);

        unload_world(&mut world).unwrap();

        assert_eq!(world.animated_light_index, -1);
        assert!(world.world_unloaded);
        assert!(world.scenery_mesh_models.iter().all(Option::is_none));
        assert!(world.light_nodes.iter().all(Option::is_none));
        assert!(world.enemy_model_groups.iter().all(Option::is_none));
        assert_eq!(world.third_person_player_group, None);
        assert_eq!(world.ambient_light, None);
    }

    /// `releaseCurrentSublevelRuntime` keeps enemy slot 0, unlike `unloadWorld`.
    #[test]
    fn releasing_a_sublevel_keeps_the_first_enemy_group() {
        let mut world = World::default();
        for index in 0..world.enemy_model_groups.len() {
            let group = world.scene.create(stalker_me::m3g::NodeKind::Group);
            world.enemy_model_groups[index] = Some(group);
        }
        let first = world.enemy_model_groups[0];
        release_current_sublevel_runtime(&mut world);
        assert_eq!(world.enemy_model_groups[0], first);
        assert!(world.enemy_model_groups[1..].iter().all(Option::is_none));
    }

    /// A section with no viewpoints leaves a zero-length `connectionNeedsNoItem`,
    /// which is what the world-mode oracle observes after one transition.
    #[test]
    fn resetting_a_sublevel_sizes_the_connection_table_from_the_parsed_count() {
        let mut world = World {
            simulation_time_millis: 50_000,
            ..Default::default()
        };
        reset_active_sublevel_state(&mut world, &mut false).unwrap();
        assert_eq!(world.connection_needs_no_item.len(), 0);
        assert_eq!(world.last_radiation_tick_millis, 50_000);
        assert_eq!(world.dying_enemy_index, -1);

        world.viewpoint_count_by_sublevel[0] = 3;
        world.viewpoint_records[0][1][limits::VIEWPOINT_REQUIRED_ITEM_FLAG] = 1.0;
        reset_active_sublevel_state(&mut world, &mut false).unwrap();
        assert_eq!(
            world.connection_needs_no_item,
            vec![true, false, true],
            "the flag is inverted: zero means no item is needed"
        );
    }

    /// A loading frame advances no clock, which is what stops a slow load from
    /// being replayed as elapsed game time.
    #[test]
    fn loading_frames_do_not_advance_the_simulation_clock() {
        // Observe `animateActiveLight` through the animated light's clock: a
        // frame that reaches `updateM3gAnimations` writes `animate_time`.
        let with_animated_light = |mode: WorldMode| {
            let mut world = World {
                world_mode: mode,
                ..Default::default()
            };
            let light = world.scene.create(stalker_me::m3g::NodeKind::Light);
            world.light_nodes[0] = Some(light);
            world.animated_light_index = 0;
            (world, light)
        };
        for mode in [
            WorldMode::LoadLocation,
            WorldMode::FinalizeSublevelConnection,
            WorldMode::LoadRequested,
        ] {
            let clock = CountingClock {
                millis: 10_000,
                reads: Cell::new(0),
            };
            let (mut world, light) = with_animated_light(mode);
            let mut interaction_lock_visible = false;
            let mut runtime = RecordingAdvanceWorldModeRuntime {
                current_health: 100,
                current_weapon_slot: 0,
                interaction_lock_visible: &mut interaction_lock_visible,
            };
            update_world(&mut world, &mut runtime, &clock).unwrap();
            assert_eq!(clock.reads.get(), 0, "Java does not read time in {mode:?}");
            assert_eq!(world.simulation_time_millis, 0, "{mode:?}");
            assert_eq!(
                world.last_wall_clock_millis, 0,
                "updateClocks never ran for {mode:?}"
            );
            assert_eq!(
                world.scene.get(light).animate_time,
                0,
                "no animation on a loading frame for {mode:?}"
            );
        }

        // A playing frame does advance it, clamped to 250.
        let (mut playing, light) = with_animated_light(WorldMode::Playing);
        let clock = CountingClock {
            millis: 10_000,
            reads: Cell::new(0),
        };
        let mut interaction_lock_visible = false;
        let mut runtime = RecordingAdvanceWorldModeRuntime {
            current_health: 100,
            current_weapon_slot: 0,
            interaction_lock_visible: &mut interaction_lock_visible,
        };
        update_world(&mut playing, &mut runtime, &clock).unwrap();
        assert_eq!(clock.reads.get(), 1);
        assert_eq!(playing.frame_delta_millis, 250);
        assert_eq!(playing.simulation_time_millis, 250);
        // `250 & 1000` is 232: the original's bitwise AND, not a modulo.
        assert_eq!(playing.scene.get(light).animate_time, 250 & 1000);
    }

    /// The ending only triggers at the last location, sublevel 6, connection 0.
    #[test]
    fn the_ending_needs_all_three_coordinates() {
        for (location, sublevel, connection, ends) in [
            (limits::MAX_LOCATIONS as i32 - 1, 6i8, 0i8, true),
            (limits::MAX_LOCATIONS as i32 - 1, 6, 1, false),
            (limits::MAX_LOCATIONS as i32 - 1, 5, 0, false),
            (0, 6, 0, false),
        ] {
            let mut world = World {
                world_mode: WorldMode::FinalizeSublevelConnection,
                current_location_id: location,
                current_sublevel_id: sublevel,
                current_connection_index: connection,
                ..Default::default()
            };
            advance_world_mode_recording(&mut world, 100, 0, &mut false).unwrap();
            assert_eq!(
                world.effects.contains(&Effect::BeginEndingCutscene),
                ends,
                "{location}/{sublevel}/{connection}"
            );
            assert_eq!(world.world_mode, WorldMode::Playing);
        }
    }

    /// Leaving a dialogue for play releases the UI images the dialogue loaded.
    #[test]
    fn returning_from_dialogue_releases_the_inventory_images() {
        let mut world = World::default();
        set_world_mode(&mut world, WorldMode::Dialogue);
        assert_eq!(world.effects, vec![Effect::LoadInventoryUiImages]);

        world.effects.clear();
        set_world_mode(&mut world, WorldMode::Playing);
        assert_eq!(world.effects, vec![Effect::ReleaseUiImages]);

        // From any other mode it does not.
        let mut other = World::default();
        set_world_mode(&mut other, WorldMode::WorldMap);
        other.effects.clear();
        set_world_mode(&mut other, WorldMode::Playing);
        assert!(other.effects.is_empty());
    }

    /// The transition arm only runs when the two viewpoint indices differ, and
    /// it picks its leg durations from the path record's fourth and fifth
    /// columns, swapped by travel direction.
    #[test]
    fn a_sublevel_transition_reads_its_path_record() {
        let mut world = World {
            source_viewpoint_index: 2,
            transition_start_viewpoint_index: 0,
            simulation_time_millis: 1_234,
            ..Default::default()
        };
        world.transition_path_count_by_sublevel[0] = 1;
        // Column 0 is the endpoint pair sum; minus (start + 1) it must equal
        // source + 1 == 3 for the record to match.
        world.transition_path_records[0][0] = vec![4.0, 5.0, 6.0, 9.0, 3.0];
        world.viewpoint_count_by_sublevel[0] = 5;
        world.third_person_transition_by_location[0] = 1;
        set_world_mode_with_weapon_slot(&mut world, WorldMode::SublevelConnection, 3);

        assert_eq!(world.transition_path_endpoint_code, 3);
        assert_eq!(world.transition_control_x, 5.0);
        assert_eq!(world.transition_control_z, 6.0);
        // endpoint - 1 == 2 > start == 0, so the third column leads.
        assert_eq!(world.transition_first_leg_duration_millis, 3000);
        assert_eq!(world.transition_second_leg_duration_millis, 1000);
        assert_eq!(world.sublevel_transition_started_at_millis, 1_234);
        assert!(world
            .effects
            .contains(&Effect::ConfigureThirdPersonPlayerEquipment(3)));

        // Equal indices skip the whole arm.
        let mut equal = World {
            source_viewpoint_index: 1,
            transition_start_viewpoint_index: 1,
            ..Default::default()
        };
        set_world_mode_with_weapon_slot(&mut equal, WorldMode::SublevelConnection, 0);
        assert_eq!(equal.transition_path_endpoint_code, 0);
        assert!(equal.effects.is_empty());
    }
}
