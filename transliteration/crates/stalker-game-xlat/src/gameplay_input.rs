//! Transliterated from `java/src/main/java/defpackage/GameState.java`
//! (original `g.class` in `Stalker_ru_nokn70.jar`).
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
//!
//! `GameState.handleGameplayInput()` and the three weapon methods it calls.
//!
//! This is the **only** thing that reads the gameplay key flags. `InputState`
//! is polled here once per rendered frame, from `GameState.update()`, from
//! `GameplayScreen.updateAndRenderFrame`, from `GameCanvas.paint` -- so it runs
//! only while `GameplayScreen` is the canvas's active screen. Every other screen
//! is event-dispatched through `Screen.keyPressed` and never reaches these
//! flags at all, which is why `GameCanvas.keyPressed` does not even *set* them
//! unless gameplay is installed.
//!
//! Four callees still need state the port does not build: the merchant, pickup
//! and dialogue screens, the inventory UI image set, and the pause menu's
//! `Screen` router. Those become [`GameplayInputEffect`]s so the *decision*
//! stays exact and the host applies what it can.

use stalker_jvm::math::{iadd, lsub};
use stalker_jvm::{JavaError, JavaResult};
use stalker_platform::Clock;

use crate::audio_manager::sound_id;
use crate::combat;
use crate::enemy_runtime;
use crate::game_state::GameState;
use crate::hud::HudTimingState;
use crate::input_state::InputState;
use crate::inventory::{self, equipment_slot, item_id};
use crate::platform_util::{self, PlatformUtilState};
use crate::render_quality::MIN_FPS_FOR_WEAPON_RECOIL;
use crate::weapon_slot;
use crate::world_mode::{self, WorldMode};
use crate::world_state::World;
use crate::world_updates;

/// The hold time after which a direction key accelerates, in milliseconds.
pub const ACCELERATION_THRESHOLD_MILLIS: i64 = 200;

/// Something `handleGameplayInput` decided that needs state outside the game
/// layer.
///
/// Recorded in the order the original performs it, so a host can replay the
/// frame's decisions exactly.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GameplayInputEffect {
    /// `AudioManager.play(int)`.
    PlaySound(i32),
    /// `AudioManager.vibrate(int)`, from `applyDamage`.
    Vibrate(i32),
    /// `openPickupScreen()`'s screen half: show the inventory controller in
    /// `InventoryContext.ITEM_TRANSFER` and request a repaint.
    OpenPickupScreen,
    /// `openMerchantScreen()`'s screen half: `InventoryContext.TRADE`.
    OpenMerchantScreen,
    /// `beginDialogue`'s ordered tail: initialize the HUD text cache, reset its
    /// title scroll, then enter `WorldMode.DIALOGUE`. The mode transition must
    /// stay in this effect because either HUD call can fail before Java reaches
    /// `World.setWorldMode`.
    BeginDialogueHud,
    /// `Hud.initializeDialogueTextCache()` + `Hud.resetDialogueTitleScroll()`
    /// after an already-completed dialogue advance. Unlike the begin tail,
    /// this does not enter `DIALOGUE` again.
    InitializeDialogueHud,
    /// `Application.instance.playerCount = 0`, from the Ghost's final node.
    ResetPlayerCount,
    /// `ResourceManager.loadInventoryUiImages()`.
    LoadInventoryUiImages,
    /// `GameState.rebuildAvailableMapLocations()`.
    RebuildAvailableMapLocations,
    /// `UiLayout.inventoryController = new InventoryController()` followed by
    /// `showScreen(UiLayout.listMenuScreen, ListMenuContext.PAUSE_MENU)` and
    /// `requestRepaint()`.
    ShowPauseMenu,
    /// `GameState.enterMapTravelScreen()`.
    EnterMapTravelScreen,
    /// `ResourceManager.releaseUiImages()`.
    ///
    /// Reached from `handleGameplayInput`'s `OPENING_NARRATIVE` arm, which is
    /// the *only* place the narrative can be skipped by hand; the timed exit in
    /// `update()` does not release them.
    ReleaseUiImages,
    /// `ResourceManager.saveGame()`, from `update()`'s map-travel arm.
    ///
    /// The journey completing is the game's only autosave point: `Hud`'s travel
    /// marker sets `mapTravelCompletePending` when it arrives, and the very next
    /// `GameState.update` writes `qpmrsp` and asks for the new location.
    SaveGame,
}

/// `World.tryEnterSublevelConnection(byte)`.
///
/// **Mid-fight this does nothing at all.** The guard is "the section is cleared
/// *or* nothing undefeated is visible", so a live enemy at the current viewpoint
/// pins the player in place. A destination section index of zero decrements
/// below zero and is a dead connection, and the method returns having already
/// written `transitionStartViewpointIndex`.
pub fn try_enter_sublevel_connection(
    world: &mut World,
    connection_index: i8,
    current_weapon_slot: i8,
) {
    let sublevel = world.current_sublevel_id as usize;
    let location = world.current_location_id as usize;
    if !(world.sublevel_cleared_by_location[location][sublevel]
        || world.visible_undefeated_enemy_count == 0)
    {
        return;
    }
    world.transition_start_viewpoint_index = world.current_connection_index;
    let destination = &world.viewpoint_destinations[sublevel][connection_index as usize];
    world.next_sublevel_id = (destination[0] as i32 - 1) as i8;
    if world.next_sublevel_id < 0 {
        return;
    }
    let arrival = world.viewpoint_destinations[sublevel][connection_index as usize][1];
    world.current_connection_index = (arrival as i32 - 1) as i8;
    world.source_viewpoint_index = connection_index;
    world_mode::set_world_mode_with_weapon_slot(
        world,
        WorldMode::SublevelConnection,
        current_weapon_slot,
    );
}

/// `tryEnterAdjacentLevel(byte)` -- the death-animation guard plus the world's
/// own transition test.
pub fn try_enter_adjacent_level(world: &mut World, connection_index: i8, current_weapon_slot: i8) {
    if world.dying_enemy_index != -1 {
        return;
    }
    try_enter_sublevel_connection(world, connection_index, current_weapon_slot);
}

/// `fireWeapon(byte)`.
///
/// Nothing happens at all during a weapon switch or a reload. Otherwise the
/// muzzle flash and the recoil are armed **before** the ammunition is touched,
/// so a rifle with an empty magazine never reaches either -- but the pistol,
/// whose arm is guarded by `|| weaponSlot == 0`, always does.
///
/// The gunshot track defaults to `RIFLE_FIRE` and only the pistol's arm
/// replaces it, so all three rifles share one sound.
///
/// The hit roll is `randomInt(100) > weaponAccuracyPercent` -- a **strict**
/// comparison, so an accuracy of 60 hits on 0..=60, which is 61 of 100 rolls.
pub fn fire_weapon(
    state: &mut GameState,
    world: &mut World,
    hud: &mut HudTimingState,
    characters: &crate::character_model_factory::CharacterModelFactoryState,
    platform: &mut PlatformUtilState,
    weapon_slot: i8,
    effects: &mut Vec<GameplayInputEffect>,
) -> JavaResult<()> {
    if state.fields.weapon_switch_animation_active || state.fields.weapon_reload_animation_active {
        return Ok(());
    }
    if weapon_slot < 0 || weapon_slot as usize >= state.fields.weapon_ammo_by_slot.len() {
        return Err(JavaError::ArrayIndexOutOfBounds {
            index: weapon_slot as i32,
            length: state.fields.weapon_ammo_by_slot.len() as i32,
        });
    }
    let slot = weapon_slot as usize;
    if !(state.fields.weapon_ammo_by_slot[slot] > 0 || weapon_slot == weapon_slot::PISTOL) {
        return Ok(());
    }
    state.fields.muzzle_flash_pending = true;
    world.weapon_recoil_started_at_millis = world.simulation_time_millis as i32;
    world.weapon_recoil_active = true;
    let mut gunshot_sound_id = sound_id::RIFLE_FIRE;
    match weapon_slot {
        weapon_slot::PISTOL => {
            state.fields.weapon_accuracy_percent = 60;
            gunshot_sound_id = sound_id::PISTOL_FIRE;
            state.fields.weapon_ammo_by_slot[0] =
                (state.fields.weapon_ammo_by_slot[0] as i32 - 1) as i16;
            if state.fields.weapon_ammo_by_slot[0] < 1 {
                state.fields.weapon_ammo_by_slot[0] = 12;
            }
        }
        weapon_slot::AK_47 => {
            state.fields.weapon_accuracy_percent = 40;
            state.fields.weapon_ammo_by_slot[1] =
                (state.fields.weapon_ammo_by_slot[1] as i32 - 1) as i16;
        }
        weapon_slot::GROZA_OC_14 => {
            state.fields.weapon_accuracy_percent = 50;
            state.fields.weapon_ammo_by_slot[2] =
                (state.fields.weapon_ammo_by_slot[2] as i32 - 1) as i16;
        }
        weapon_slot::ENFIELD_L85S => {
            state.fields.weapon_accuracy_percent = 60;
            state.fields.weapon_ammo_by_slot[3] =
                (state.fields.weapon_ammo_by_slot[3] as i32 - 1) as i16;
        }
        _ => {}
    }
    effects.push(GameplayInputEffect::PlaySound(gunshot_sound_id));
    if !state.fields.hostile_target_in_crosshair
        || platform_util::random_int(platform, 100)? > state.fields.weapon_accuracy_percent as i32
    {
        return Ok(());
    }
    // This is a direct Java call, not a frame-deferred host action. It must
    // finish before `GameState.update` later calls `acquireEnemyAim`, which
    // starts by replacing `aimedEnemyIndex` with -100.
    crate::enemy_runtime::record_enemy_defeat(world, state, hud, characters)?;
    Ok(())
}

/// `reloadWeapon(byte)`.
///
/// **The pistol cannot be reloaded** -- slot 0 returns immediately, which is
/// the other half of the magazine that refills itself. A rifle without its
/// magazine item in the inventory also returns, *after* the zoom has already
/// been cleared, so a failed reload still drops the scope.
pub fn reload_weapon(
    state: &mut GameState,
    world: &mut World,
    hud: &mut HudTimingState,
    effects: &mut Vec<GameplayInputEffect>,
    weapon_slot: i8,
) -> JavaResult<()> {
    if weapon_slot == weapon_slot::PISTOL || state.fields.weapon_switch_animation_active {
        return Ok(());
    }
    state.fields.weapon_zoom_active = false;
    match weapon_slot {
        weapon_slot::AK_47 => {
            if !inventory::has_inventory_item_short(state, item_id::AKS_74U_MAGAZINE) {
                return Ok(());
            }
            inventory::activate_inventory_item(
                state,
                hud,
                world,
                effects,
                item_id::AKS_74U_MAGAZINE,
            )?;
        }
        weapon_slot::GROZA_OC_14 => {
            if !inventory::has_inventory_item_short(state, item_id::GROZA_OC_14_MAGAZINE) {
                return Ok(());
            }
            inventory::activate_inventory_item(
                state,
                hud,
                world,
                effects,
                item_id::GROZA_OC_14_MAGAZINE,
            )?;
        }
        weapon_slot::ENFIELD_L85S => {
            if !inventory::has_inventory_item_short(state, item_id::ENFIELD_L85S_MAGAZINE) {
                return Ok(());
            }
            inventory::activate_inventory_item(
                state,
                hud,
                world,
                effects,
                item_id::ENFIELD_L85S_MAGAZINE,
            )?;
        }
        _ => {}
    }
    state.fields.weapon_transition_sound_played = false;
    state.fields.weapon_reload_animation_active = true;
    state.fields.weapon_reload_started_at_world_millis = world.simulation_time_millis as i32;
    Ok(())
}

/// `togglePistolAndLongGun()`.
///
/// Activating the rifle slot's item when the pistol is out and the pistol when
/// anything else is. The equipped rifle slot may be empty, in which case
/// `activateInventoryItem(0)` is a no-op and the weapon does not change.
pub fn toggle_pistol_and_long_gun(
    state: &mut GameState,
    world: &mut World,
    hud: &mut HudTimingState,
    effects: &mut Vec<GameplayInputEffect>,
) -> JavaResult<()> {
    let item = if state.fields.current_weapon_slot == 0 {
        state.fields.equipped_item_ids_by_slot[equipment_slot::RIFLE]
    } else {
        item_id::FORT_12_PISTOL
    };
    inventory::activate_inventory_item(state, hud, world, effects, item)?;
    if state.fields.weapon_zoom_active {
        state.fields.weapon_zoom_active = false;
        crate::world_camera::set_active_camera_perspective(world, 50.0)?;
    }
    Ok(())
}

/// `handleGameplayInput()`, `PLAYING` arm.
///
/// The seven modes in the leading guard return before the switch, and the
/// switch's other arms -- death, the world map, dialogue and the opening
/// narrative -- belong to screens the port does not drive yet, so this covers
/// the arm the loaded world runs.
///
/// Order is load-bearing twice over:
///
/// - the four acceleration flags are recomputed **before** anything reads them,
///   so a key pressed this frame is not yet accelerated;
/// - FIRE tests the **connection** scan first and the dialogue scan second,
///   which is the opposite order from `Hud.render`'s reticle test. Both scans
///   record their index as a side effect, so the order decides which index is
///   left behind.
///
/// `fireKeyPressed` and every one-shot flag is cleared *before* the action
/// runs, so an action that throws still consumes its key.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::collapsible_match)]
pub fn handle_gameplay_input(
    state: &mut GameState,
    world: &mut World,
    input: &mut InputState,
    hud: &mut HudTimingState,
    characters: &crate::character_model_factory::CharacterModelFactoryState,
    platform: &mut PlatformUtilState,
    font: &crate::bitmap_font::BitmapFontState,
    map_location_label_lines: &mut Vec<crate::bitmap_font::WrappedLine>,
    clock: &dyn Clock,
    effects: &mut Vec<GameplayInputEffect>,
) -> JavaResult<()> {
    if world.world_mode == WorldMode::SublevelConnection
        || world.world_mode == WorldMode::Death
        || world.world_mode == WorldMode::Ending
        || state.fields.ending_cutscene_active
        || world.world_mode == WorldMode::FinalizeSublevelConnection
        || world.world_mode == WorldMode::LoadLocation
        || world.world_mode == WorldMode::LoadRequested
    {
        return Ok(());
    }
    if world.world_mode != WorldMode::Playing {
        match world.world_mode {
            // `case DEATH:` -- both soft keys are consumed and nothing else
            // happens. The transition out of DEATH is `expireTimedWorldMode`'s
            // three-second deadline, not a keypress, so this arm exists only to
            // stop the presses reaching the next mode.
            WorldMode::Death => {
                if input.left_soft_key_pressed {
                    input.left_soft_key_pressed = false;
                }
                if input.right_soft_key_pressed {
                    input.right_soft_key_pressed = false;
                }
            }
            // `case WORLD_MAP:` -> `handleMapTravelInput()`.
            WorldMode::WorldMap => {
                crate::map_travel::handle_map_travel_input(
                    font,
                    state,
                    world,
                    input,
                    hud,
                    map_location_label_lines,
                    clock,
                    effects,
                )?;
            }
            // `case DIALOGUE:` -> `handleDialogueInput()`.
            WorldMode::Dialogue => handle_dialogue_input(state, world, hud, input, effects)?,
            // `case OPENING_NARRATIVE:` -- the right soft key skips the scroll.
            //
            // It releases the UI atlases, enters `PLAYING`, and clears **both**
            // narrative flags. The order matters: `setWorldMode(2)` runs while
            // `openingNarrativePending` is still set, so the mode switch sees
            // the flag the same way the timed exit in `update()` does.
            WorldMode::OpeningNarrative => {
                if input.right_soft_key_pressed {
                    input.right_soft_key_pressed = false;
                    effects.push(GameplayInputEffect::ReleaseUiImages);
                    world_mode::set_world_mode(world, WorldMode::Playing);
                    world.opening_narrative_pending = false;
                    hud.opening_narrative_finished = false;
                }
            }
            _ => {}
        }
        return Ok(());
    }
    if world.simulation_paused {
        return Ok(());
    }

    // These are four distinct Java calls, in this exact order. A single
    // frame-wide timestamp is observably different for a live clock and also
    // reads the clock on modes and guards where Java never does.
    input.left_held_past_acceleration_threshold =
        lsub(clock.current_time_millis(), input.left_pressed_at_millis)
            >= ACCELERATION_THRESHOLD_MILLIS
            && input.left_pressed_at_millis != -1;
    input.right_held_past_acceleration_threshold =
        lsub(clock.current_time_millis(), input.right_pressed_at_millis)
            >= ACCELERATION_THRESHOLD_MILLIS
            && input.right_pressed_at_millis != -1;
    input.down_held_past_acceleration_threshold =
        lsub(clock.current_time_millis(), input.down_pressed_at_millis)
            >= ACCELERATION_THRESHOLD_MILLIS
            && input.down_pressed_at_millis != -1;
    input.up_held_past_acceleration_threshold =
        lsub(clock.current_time_millis(), input.up_pressed_at_millis)
            >= ACCELERATION_THRESHOLD_MILLIS
            && input.up_pressed_at_millis != -1;

    if input.fire_key_pressed || input.digit5_pressed {
        input.fire_key_pressed = false;
        input.digit5_pressed = false;
        if world_updates::find_nearby_usable_sublevel_connection(world, state) {
            let connection = world.nearby_sublevel_connection_index;
            try_enter_adjacent_level(world, connection, state.fields.current_weapon_slot);
        } else if world_updates::find_nearby_dialogue_trigger(world)? {
            let entity = world.nearby_dialogue_trigger_index;
            crate::dialogue::dispatch_world_entity_interaction(state, world, hud, effects, entity)?;
        } else {
            let slot = state.fields.current_weapon_slot;
            fire_weapon(state, world, hud, characters, platform, slot, effects)?;
        }
    }
    if input.left_key_pressed || input.digit4_pressed {
        crate::world_camera::rotate_aim_left(world, input)?;
    }
    if input.right_key_pressed || input.digit6_pressed {
        crate::world_camera::rotate_aim_right(world, input)?;
    }
    if input.up_key_pressed || input.digit2_pressed {
        crate::world_camera::rotate_aim_up(world, input)?;
    }
    if input.down_key_pressed || input.digit8_pressed {
        crate::world_camera::rotate_aim_down(world, input)?;
    }
    if input.digit1_pressed {
        let slot = state.fields.current_weapon_slot;
        reload_weapon(state, world, hud, effects, slot)?;
        input.digit1_pressed = false;
    }
    if input.pound_key_pressed {
        input.pound_key_pressed = false;
        if state.fields.current_weapon_slot == weapon_slot::ENFIELD_L85S {
            state.fields.weapon_zoom_active = !state.fields.weapon_zoom_active;
            let degrees = if state.fields.weapon_zoom_active {
                30.0
            } else {
                50.0
            };
            crate::world_camera::set_active_camera_perspective(world, degrees)?;
        }
    }
    if input.digit3_pressed {
        input.digit3_pressed = false;
        if inventory::has_inventory_item_short(state, item_id::FIELD_FIRST_AID_KIT) {
            inventory::activate_inventory_item(
                state,
                hud,
                world,
                effects,
                item_id::FIELD_FIRST_AID_KIT,
            )?;
        } else if inventory::has_inventory_item_short(state, item_id::MILITARY_FIRST_AID_KIT) {
            inventory::activate_inventory_item(
                state,
                hud,
                world,
                effects,
                item_id::MILITARY_FIRST_AID_KIT,
            )?;
        }
    }
    if input.digit0_pressed {
        input.digit0_pressed = false;
        let connection = world.current_connection_index;
        try_enter_adjacent_level(world, connection, state.fields.current_weapon_slot);
    }
    if input.right_soft_key_pressed {
        // The zoom flag is cleared **without** restoring the camera here,
        // unlike every other place that clears it, so leaving the scope this
        // way keeps the narrow field of view until something else resets it.
        if state.fields.weapon_zoom_active {
            state.fields.weapon_zoom_active = false;
        }
        input.right_soft_key_pressed = false;
        if state.fields.radio_available {
            inventory::activate_inventory_item(state, hud, world, effects, item_id::RADIO)?;
        } else if state.fields.map_available {
            effects.push(GameplayInputEffect::LoadInventoryUiImages);
            effects.push(GameplayInputEffect::EnterMapTravelScreen);
        } else {
            toggle_pistol_and_long_gun(state, world, hud, effects)?;
        }
    }
    if input.left_soft_key_pressed {
        input.left_soft_key_pressed = false;
        world.simulation_paused = true;
        effects.push(GameplayInputEffect::RebuildAvailableMapLocations);
        effects.push(GameplayInputEffect::LoadInventoryUiImages);
        effects.push(GameplayInputEffect::ShowPauseMenu);
    }
    if input.star_key_pressed {
        // The arm exists and only clears the flag.
        input.star_key_pressed = false;
    }
    Ok(())
}

/// `World.updateWeaponRecoilCamera()`.
///
/// A 200 ms kick: the camera rises 6 degrees over the first 100 ms and falls
/// back over the second 100, and the whole thing is **skipped below 10 fps** --
/// the flag stays set and the camera is simply not moved, so a slow device gets
/// the recoil's duration without its motion.
///
/// **It is also what ends the recoil.** Past 200 ms the orientation is restored
/// from the aim, `weaponRecoilActive` is cleared and the enemy target marker is
/// hidden. Without this running, `Hud.drawWeaponAndMuzzleFlash` -- which draws
/// the flash whenever recoil is active *or* a flash is pending -- paints a
/// muzzle flash on every frame for the rest of the session.
pub fn update_weapon_recoil_camera(world: &mut World, frames_per_second: i32) -> JavaResult<()> {
    if !world.weapon_recoil_active {
        return Ok(());
    }
    let camera = world.active_camera.ok_or(JavaError::NullPointer)?;
    let low_frame_rate = frames_per_second < MIN_FPS_FOR_WEAPON_RECOIL;
    let elapsed_millis =
        world.simulation_time_millis as i32 - world.weapon_recoil_started_at_millis;
    if elapsed_millis > 200 {
        world.scene.set_orientation(
            camera,
            world.base_camera_yaw_degrees as f32 + world.aim_yaw_degrees,
            0.0,
            1.0,
            0.0,
        );
        world
            .scene
            .post_rotate(camera, world.aim_pitch_degrees, 1.0, 0.0, 0.0);
        world.weapon_recoil_active = false;
        let marker = world
            .enemy_target_marker_sprite
            .ok_or(JavaError::NullPointer)?;
        world.scene.set_rendering_enable(marker, false);
        return Ok(());
    }
    if low_frame_rate {
        return Ok(());
    }
    // Note the parenthesisation: `(6.0f * elapsed) / 200.0f`, not
    // `6.0f * (elapsed / 200.0f)`.
    let (pitch, yaw) = if elapsed_millis <= 100 {
        (
            world.aim_pitch_degrees + ((6.0 * elapsed_millis as f32) / 200.0),
            (world.base_camera_yaw_degrees as f32 + world.aim_yaw_degrees)
                - ((6.0 * elapsed_millis as f32) / 200.0),
        )
    } else {
        (
            world.aim_pitch_degrees + ((6.0 * (200 - elapsed_millis) as f32) / 200.0),
            (world.base_camera_yaw_degrees as f32 + world.aim_yaw_degrees)
                - ((6.0 * (200 - elapsed_millis) as f32) / 200.0),
        )
    };
    // An all-zero axis-angle, which JSR-184 takes as the identity orientation.
    world.scene.set_orientation(camera, 0.0, 0.0, 0.0, 0.0);
    world.scene.pre_rotate(camera, pitch, 1.0, 0.0, 0.0);
    world.scene.pre_rotate(camera, yaw, 0.0, 1.0, 0.0);
    Ok(())
}

/// `GameState.update()`, for a frame with a loaded world.
///
/// The three tail statements run only in `PLAYING`: the level-up check,
/// `World.acquireEnemyAim()` -- whose return value **is**
/// `hostileTargetInCrosshair` -- and `resolveHostileAttack()`. The attack roll
/// consumes the *previous* frame's `enemyDamageWindowActive` and
/// `activeEnemyIndex`, because `GameState.update` runs before
/// `World.updateWorld` in `GameplayScreen.updateAndRenderFrame`.
///
/// `handleGameplayInput` runs first and unconditionally, before the mode test,
/// which is why a paused simulation still consumes its keys.
#[allow(clippy::too_many_arguments)]
pub fn update(
    state: &mut GameState,
    world: &mut World,
    input: &mut InputState,
    hud: &mut HudTimingState,
    hud_state: &mut crate::hud::HudState,
    platform: &mut PlatformUtilState,
    font: &crate::bitmap_font::BitmapFontState,
    map_location_label_lines: &mut Vec<crate::bitmap_font::WrappedLine>,
    clock: &dyn Clock,
    characters: &crate::character_model_factory::CharacterModelFactoryState,
    effects: &mut Vec<GameplayInputEffect>,
) -> JavaResult<()> {
    handle_gameplay_input(
        state,
        world,
        input,
        hud,
        characters,
        platform,
        font,
        map_location_label_lines,
        clock,
        effects,
    )?;
    // `if (Hud.mapTravelCompletePending)` -- the marker reached the destination
    // on the previous paint. `WorldModeCode.UNINITIALIZED` is -2, which is
    // `WorldMode.LOAD_REQUESTED`: the save is written and the world is then
    // asked to load `currentLocationId`, which `handleMapTravelInput` has
    // already moved to the chosen location.
    if hud.map_travel_complete_pending {
        hud.map_travel_complete_pending = false;
        effects.push(GameplayInputEffect::SaveGame);
        world_mode::set_world_mode(world, WorldMode::LoadRequested);
    }
    // `if (World.openingNarrativePending && Hud.openingNarrativeFinished)` --
    // the scroll ran to its end. Unlike the soft-key skip above this does
    // **not** release the UI atlases.
    if world.opening_narrative_pending && hud.opening_narrative_finished {
        hud.opening_narrative_finished = false;
        world.opening_narrative_pending = false;
        world_mode::set_world_mode(world, WorldMode::Playing);
    }
    // The two weapon-transition sounds fire at the halfway point of their
    // animation and share one `weaponTransitionSoundPlayed` latch, so an
    // overlapping reload and switch produce exactly one sound and the reload
    // wins. `combat::update_frame` holds the same two arms for the oracle's
    // world-free frame trace.
    if state.fields.weapon_reload_animation_active
        && lsub(
            world.simulation_time_millis,
            state.fields.weapon_reload_started_at_world_millis as i64,
        ) >= (state.fields.weapon_reload_duration_millis / 2) as i64
        && !state.fields.weapon_transition_sound_played
    {
        effects.push(GameplayInputEffect::PlaySound(sound_id::WEAPON_RELOAD));
        state.fields.weapon_transition_sound_played = true;
    }
    if state.fields.weapon_switch_animation_active
        && lsub(
            world.simulation_time_millis,
            state.fields.weapon_switch_started_at_world_millis as i64,
        ) >= (state.fields.weapon_switch_duration_millis / 2) as i64
        && !state.fields.weapon_transition_sound_played
    {
        effects.push(GameplayInputEffect::PlaySound(sound_id::WEAPON_SWITCH));
        state.fields.weapon_transition_sound_played = true;
    }
    if world.world_mode != WorldMode::Playing {
        return Ok(());
    }
    crate::game_state::update_player_level_from_experience(state);
    state.fields.hostile_target_in_crosshair =
        enemy_runtime::acquire_enemy_aim(world, state.fields.ending_cutscene_active);
    combat::resolve_hostile_attack(state, world, hud_state, characters, platform, effects)?;
    Ok(())
}

/// `handleDialogueInput()`.
///
/// LEFT/UP move the selection toward zero and RIGHT/DOWN toward the current
/// node's choice count, each press clearing both of its keys. FIRE or the
/// right soft key either leaves the conversation -- when the terminal flag is
/// set, by restoring the previous world mode -- or advances the dialogue and
/// rebuilds the HUD's wrapped-text cache and title scroll.
fn handle_dialogue_input(
    state: &mut GameState,
    world: &mut World,
    hud: &mut HudTimingState,
    input: &mut InputState,
    effects: &mut Vec<GameplayInputEffect>,
) -> JavaResult<()> {
    let layout = state
        .fields
        .dialogue_choice_layout
        .clone()
        .ok_or(JavaError::NullPointer)?;
    if !layout.is_empty() {
        let node = state.fields.dialogue_node_index as i32;
        state.fields.current_dialogue_choice_count =
            *layout
                .get(node as usize)
                .ok_or(JavaError::ArrayIndexOutOfBounds {
                    index: node,
                    length: layout.len() as i32,
                })?;
        if input.left_key_pressed || input.up_key_pressed {
            input.up_key_pressed = false;
            input.left_key_pressed = false;
            state.fields.selected_dialogue_choice =
                (state.fields.selected_dialogue_choice - 1).max(0);
        }
        if input.right_key_pressed || input.down_key_pressed {
            input.down_key_pressed = false;
            input.right_key_pressed = false;
            state.fields.selected_dialogue_choice = (state.fields.selected_dialogue_choice + 1)
                .min(state.fields.current_dialogue_choice_count - 1);
        }
    }
    if input.right_soft_key_pressed || input.fire_key_pressed {
        input.right_soft_key_pressed = false;
        input.fire_key_pressed = false;
        if state.fields.dialogue_terminal_state {
            let previous = world.previous_world_mode;
            world_mode::set_world_mode(world, previous);
            return Ok(());
        }
        crate::dialogue::advance_dialogue(state, world, hud, effects)?;
        effects.push(GameplayInputEffect::InitializeDialogueHud);
    }
    Ok(())
}

/// `awardLevelCompletionItems()`.
///
/// Every non-zero reward is added and then **cleared from the table**, so the
/// items are handed out exactly once per section.
pub fn award_level_completion_items(
    state: &mut GameState,
    world: &mut World,
    hud: &mut HudTimingState,
) -> JavaResult<()> {
    let mut scan: i8 = 0;
    while scan < world.clear_reward_count_by_sublevel[world.current_sublevel_id as usize] {
        let index = scan as usize;
        let item = world.sublevel_clear_reward_item_ids[world.current_sublevel_id as usize][index];
        if item != 0 {
            inventory::add_inventory_item_at_location(state, hud, world, item)?;
            world.sublevel_clear_reward_item_ids[world.current_sublevel_id as usize][index] = 0;
        }
        scan = iadd(scan as i32, 1) as i8;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use stalker_platform::VirtualClock;

    fn parts() -> (
        GameState,
        World,
        InputState,
        HudTimingState,
        PlatformUtilState,
    ) {
        let mut state = GameState::new();
        let mut hud = HudTimingState::default();
        let mut world = World::default();
        inventory::reset_for_new_game(&mut state, &mut hud, &mut world).unwrap();
        // `resetForNewGame` ends in `activateInventoryItem(FORT_12_PISTOL)`, so
        // a fresh game really does start with a weapon switch in flight.
        // `Hud.drawWeaponAndMuzzleFlash` clears it on the first frame past
        // `weaponSwitchDurationMillis`; these fixtures start after that frame.
        assert!(state.fields.weapon_switch_animation_active);
        state.fields.weapon_switch_animation_active = false;
        world.world_mode = WorldMode::Playing;
        world.current_sublevel_id = 0;
        world.current_location_id = 0;
        // One viewpoint with the /l0 boot record's asymmetric bounds.
        world.viewpoint_count_by_sublevel[0] = 1;
        world.viewpoint_records[0][0]
            [crate::level_limits::level_record::VIEWPOINT_YAW_BOUND_FIRST] = 54.0;
        world.viewpoint_records[0][0]
            [crate::level_limits::level_record::VIEWPOINT_YAW_BOUND_SECOND] = 65.0;
        let platform = PlatformUtilState::new(&VirtualClock::new(0));
        (state, world, InputState::new(), hud, platform)
    }

    /// FIRE with nothing in front of the player fires the weapon, and the
    /// pistol's magazine counts down.
    #[test]
    fn fire_empties_the_pistol_magazine_one_round_at_a_time() {
        let (mut state, mut world, mut input, mut hud, mut platform) = parts();
        assert_eq!(state.fields.weapon_ammo_by_slot[0], 12);
        let mut effects = Vec::new();

        for expected in [11i16, 10, 9] {
            input.fire_key_pressed = true;
            handle_gameplay_input(
                &mut state,
                &mut world,
                &mut input,
                &mut hud,
                &crate::character_model_factory::CharacterModelFactoryState::default(),
                &mut platform,
                &crate::bitmap_font::BitmapFontState::synthetic(),
                &mut Vec::new(),
                &VirtualClock::new(0),
                &mut effects,
            )
            .unwrap();
            assert_eq!(state.fields.weapon_ammo_by_slot[0], expected);
            assert!(!input.fire_key_pressed, "the keypress was consumed");
        }
        assert!(state.fields.muzzle_flash_pending);
        assert!(world.weapon_recoil_active);
        assert!(effects.contains(&GameplayInputEffect::PlaySound(sound_id::PISTOL_FIRE)));
    }

    /// The pistol refills rather than emptying: twelve shots return it to 12.
    #[test]
    fn the_pistol_magazine_refills_itself() {
        let (mut state, mut world, _input, _hud, mut platform) = parts();
        let mut effects = Vec::new();
        for _ in 0..11 {
            fire_weapon(
                &mut state,
                &mut world,
                &mut HudTimingState::default(),
                &crate::character_model_factory::CharacterModelFactoryState::default(),
                &mut platform,
                0,
                &mut effects,
            )
            .unwrap();
        }
        assert_eq!(state.fields.weapon_ammo_by_slot[0], 1);
        fire_weapon(
            &mut state,
            &mut world,
            &mut HudTimingState::default(),
            &crate::character_model_factory::CharacterModelFactoryState::default(),
            &mut platform,
            0,
            &mut effects,
        )
        .unwrap();
        assert_eq!(state.fields.weapon_ammo_by_slot[0], 12, "it never runs dry");
    }

    /// A rifle with an empty magazine does not fire at all -- no flash, no
    /// recoil, no sound -- while the pistol always does.
    #[test]
    fn an_empty_rifle_does_not_fire_but_the_pistol_does() {
        let (mut state, mut world, _input, _hud, mut platform) = parts();
        let mut effects = Vec::new();
        state.fields.weapon_ammo_by_slot[1] = 0;
        fire_weapon(
            &mut state,
            &mut world,
            &mut HudTimingState::default(),
            &crate::character_model_factory::CharacterModelFactoryState::default(),
            &mut platform,
            1,
            &mut effects,
        )
        .unwrap();
        assert!(!state.fields.muzzle_flash_pending);
        assert!(effects.is_empty());

        state.fields.weapon_ammo_by_slot[0] = 0;
        fire_weapon(
            &mut state,
            &mut world,
            &mut HudTimingState::default(),
            &crate::character_model_factory::CharacterModelFactoryState::default(),
            &mut platform,
            0,
            &mut effects,
        )
        .unwrap();
        assert!(state.fields.muzzle_flash_pending, "slot 0 is exempt");
        assert_eq!(state.fields.weapon_ammo_by_slot[0], 12);
    }

    /// A reload or a switch in flight blocks firing entirely.
    #[test]
    fn a_transition_blocks_firing() {
        for (reloading, switching) in [(true, false), (false, true)] {
            let (mut state, mut world, _input, _hud, mut platform) = parts();
            state.fields.weapon_reload_animation_active = reloading;
            state.fields.weapon_switch_animation_active = switching;
            let mut effects = Vec::new();
            fire_weapon(
                &mut state,
                &mut world,
                &mut HudTimingState::default(),
                &crate::character_model_factory::CharacterModelFactoryState::default(),
                &mut platform,
                0,
                &mut effects,
            )
            .unwrap();
            assert_eq!(state.fields.weapon_ammo_by_slot[0], 12);
            assert!(effects.is_empty());
        }
    }

    /// The left soft key opens the pause menu and pauses the simulation; it
    /// does not move the aim.
    #[test]
    fn the_left_soft_key_opens_the_pause_menu() {
        let (mut state, mut world, mut input, mut hud, mut platform) = parts();
        let mut effects = Vec::new();
        input.left_soft_key_pressed = true;
        handle_gameplay_input(
            &mut state,
            &mut world,
            &mut input,
            &mut hud,
            &crate::character_model_factory::CharacterModelFactoryState::default(),
            &mut platform,
            &crate::bitmap_font::BitmapFontState::synthetic(),
            &mut Vec::new(),
            &VirtualClock::new(0),
            &mut effects,
        )
        .unwrap();
        assert!(world.simulation_paused, "the world stops behind the menu");
        assert!(!input.left_soft_key_pressed, "the keypress was consumed");
        assert_eq!(
            effects,
            vec![
                GameplayInputEffect::RebuildAvailableMapLocations,
                GameplayInputEffect::LoadInventoryUiImages,
                GameplayInputEffect::ShowPauseMenu,
            ]
        );
    }

    /// Once paused, the arm never runs again: the flags are not even read.
    #[test]
    fn a_paused_simulation_consumes_nothing() {
        let (mut state, mut world, mut input, mut hud, mut platform) = parts();
        let mut effects = Vec::new();
        world.simulation_paused = true;
        input.fire_key_pressed = true;
        input.left_key_pressed = true;
        handle_gameplay_input(
            &mut state,
            &mut world,
            &mut input,
            &mut hud,
            &crate::character_model_factory::CharacterModelFactoryState::default(),
            &mut platform,
            &crate::bitmap_font::BitmapFontState::synthetic(),
            &mut Vec::new(),
            &VirtualClock::new(0),
            &mut effects,
        )
        .unwrap();
        assert!(input.fire_key_pressed, "still pending");
        assert_eq!(world.aim_yaw_degrees, 0.0);
        assert_eq!(state.fields.weapon_ammo_by_slot[0], 12);
    }

    /// Held direction keys turn the aim, accelerate past 200 ms, and saturate
    /// at the viewpoint's asymmetric bounds.
    #[test]
    fn held_direction_keys_turn_and_accelerate() {
        let (mut state, mut world, mut input, mut hud, mut platform) = parts();
        let mut effects = Vec::new();
        let mut step =
            |world: &mut World, input: &mut InputState, state: &mut GameState, now: i64| {
                handle_gameplay_input(
                    state,
                    world,
                    input,
                    &mut hud,
                    &crate::character_model_factory::CharacterModelFactoryState::default(),
                    &mut platform,
                    &crate::bitmap_font::BitmapFontState::synthetic(),
                    &mut Vec::new(),
                    &VirtualClock::new(now),
                    &mut effects,
                )
                .unwrap();
            };

        input.left_key_pressed = true;
        input.left_pressed_at_millis = 0;
        step(&mut world, &mut input, &mut state, 0);
        assert_eq!(world.aim_yaw_degrees, 2.0, "the first step is slow");
        step(&mut world, &mut input, &mut state, 300);
        assert_eq!(world.aim_yaw_degrees, 10.0, "then it accelerates");

        for tick in 0..40 {
            step(&mut world, &mut input, &mut state, 300 + tick);
        }
        assert_eq!(world.aim_yaw_degrees, 54.0, "the left bound");

        input.left_key_pressed = false;
        input.right_key_pressed = true;
        input.right_pressed_at_millis = 0;
        for tick in 0..80 {
            step(&mut world, &mut input, &mut state, 400 + tick);
        }
        assert_eq!(world.aim_yaw_degrees, -65.0, "the right bound differs");
    }

    /// An active aim snap freezes all four rotations.
    #[test]
    fn an_aim_snap_freezes_the_rotations() {
        let (mut state, mut world, mut input, mut hud, mut platform) = parts();
        let mut effects = Vec::new();
        world.aim_snap_active = true;
        input.left_key_pressed = true;
        input.up_key_pressed = true;
        handle_gameplay_input(
            &mut state,
            &mut world,
            &mut input,
            &mut hud,
            &crate::character_model_factory::CharacterModelFactoryState::default(),
            &mut platform,
            &crate::bitmap_font::BitmapFontState::synthetic(),
            &mut Vec::new(),
            &VirtualClock::new(0),
            &mut effects,
        )
        .unwrap();
        assert_eq!(world.aim_yaw_degrees, 0.0);
        assert_eq!(world.aim_pitch_degrees, 0.0);
    }

    /// NUM1 reloads only a rifle whose magazine is in the inventory; the pistol
    /// is refused outright.
    #[test]
    fn reload_needs_a_rifle_and_a_magazine() {
        let (mut state, mut world, _input, mut hud, _platform) = parts();
        let mut effects = Vec::new();
        let mut state_pistol = state.clone();
        reload_weapon(&mut state_pistol, &mut world, &mut hud, &mut effects, 0).unwrap();
        assert!(!state_pistol.fields.weapon_reload_animation_active);

        state.fields.current_weapon_slot = 1;
        reload_weapon(&mut state, &mut world, &mut hud, &mut effects, 1).unwrap();
        assert!(
            !state.fields.weapon_reload_animation_active,
            "and no animation started"
        );

        inventory::add_inventory_item(&mut state, &mut hud, &mut world, item_id::AKS_74U_MAGAZINE)
            .unwrap();
        reload_weapon(&mut state, &mut world, &mut hud, &mut effects, 1).unwrap();
        assert!(state.fields.weapon_reload_animation_active);
        assert!(!state.fields.weapon_transition_sound_played);
    }

    /// A mode outside `PLAYING` never reaches the weapon.
    ///
    /// Seven of the nine leave FIRE pending as well. The two that consume it are
    /// the two with their own arm: `WORLD_MAP` -- where FIRE is the travel
    /// confirm -- and `DEATH`, which clears both soft keys but not FIRE, so it
    /// is not in the consuming set either. Only the world map is.
    #[test]
    fn only_the_playing_mode_polls_the_keys() {
        // `DIALOGUE` is not in this list: its own arm consumes FIRE as the
        // advance/confirm key, exactly like the world map's below, and still
        // never reaches the weapon.
        for mode in [
            WorldMode::SublevelConnection,
            WorldMode::Death,
            WorldMode::Ending,
            WorldMode::FinalizeSublevelConnection,
            WorldMode::LoadLocation,
            WorldMode::LoadRequested,
            WorldMode::OpeningNarrative,
        ] {
            let (mut state, mut world, mut input, mut hud, mut platform) = parts();
            world.world_mode = mode;
            input.fire_key_pressed = true;
            let mut effects = Vec::new();
            handle_gameplay_input(
                &mut state,
                &mut world,
                &mut input,
                &mut hud,
                &crate::character_model_factory::CharacterModelFactoryState::default(),
                &mut platform,
                &crate::bitmap_font::BitmapFontState::synthetic(),
                &mut Vec::new(),
                &VirtualClock::new(0),
                &mut effects,
            )
            .unwrap();
            assert!(input.fire_key_pressed, "{mode:?} left the key pending");
            assert_eq!(state.fields.weapon_ammo_by_slot[0], 12, "{mode:?}");
        }

        // The world map's own arm consumes FIRE as its confirm, and still
        // never reaches the weapon.
        let (mut state, mut world, mut input, mut hud, mut platform) = parts();
        // Through `setWorldMode`, so `previousWorldMode` is a real mode: the
        // confirm branch reads it, and the original would throw on null too.
        world_mode::set_world_mode(&mut world, WorldMode::Playing);
        world_mode::set_world_mode(&mut world, WorldMode::WorldMap);
        world.effects.clear();
        world.world_unloaded = false;
        input.fire_key_pressed = true;
        let mut effects = Vec::new();
        handle_gameplay_input(
            &mut state,
            &mut world,
            &mut input,
            &mut hud,
            &crate::character_model_factory::CharacterModelFactoryState::default(),
            &mut platform,
            &crate::bitmap_font::BitmapFontState::synthetic(),
            &mut Vec::new(),
            &VirtualClock::new(0),
            &mut effects,
        )
        .unwrap();
        assert!(!input.fire_key_pressed, "the travel confirm consumed it");
        assert_eq!(state.fields.weapon_ammo_by_slot[0], 12);
    }

    /// FIRE over a usable connection enters it instead of shooting, and the
    /// magazine is untouched. This is the `/l0` boot pose.
    #[test]
    fn fire_over_a_connection_travels_rather_than_shoots() {
        let (mut state, mut world, mut input, mut hud, mut platform) = parts();
        // Two viewpoints: 0 underfoot, 1 in the aim window and unlocked.
        world.viewpoint_count_by_sublevel[0] = 2;
        world.current_connection_index = 0;
        world.connection_inside_aim_bounds[1] = true;
        world.connection_needs_no_item[1] = true;
        world.viewpoint_destinations[0][1][0] = 2;
        world.viewpoint_destinations[0][1][1] = 1;
        world.sublevel_cleared_by_location[0][0] = true;
        // `setWorldMode(SUBLEVEL_CONNECTION)` walks the section's transition
        // paths for the one whose endpoint code matches the viewpoint being
        // left; without a matching record it indexes `viewpointRecords[-1]` and
        // throws, exactly as the original does.
        world.transition_path_count_by_sublevel[0] = 1;
        world.transition_path_records[0][0][0] = 3.0;

        let mut effects = Vec::new();
        input.fire_key_pressed = true;
        handle_gameplay_input(
            &mut state,
            &mut world,
            &mut input,
            &mut hud,
            &crate::character_model_factory::CharacterModelFactoryState::default(),
            &mut platform,
            &crate::bitmap_font::BitmapFontState::synthetic(),
            &mut Vec::new(),
            &VirtualClock::new(0),
            &mut effects,
        )
        .unwrap();
        assert_eq!(
            state.fields.weapon_ammo_by_slot[0], 12,
            "the weapon never fired"
        );
        assert_eq!(world.world_mode, WorldMode::SublevelConnection);
        assert_eq!(world.next_sublevel_id, 1);
    }

    /// A live enemy at the viewpoint pins the player: the connection is
    /// offered, taking it does nothing, and the mode stays `PLAYING`.
    #[test]
    fn a_live_enemy_blocks_the_connection() {
        let (mut state, mut world, mut input, mut hud, mut platform) = parts();
        world.viewpoint_count_by_sublevel[0] = 2;
        world.connection_inside_aim_bounds[1] = true;
        world.connection_needs_no_item[1] = true;
        world.viewpoint_destinations[0][1][0] = 2;
        world.viewpoint_destinations[0][1][1] = 1;
        world.transition_path_count_by_sublevel[0] = 1;
        world.transition_path_records[0][0][0] = 3.0;
        world.sublevel_cleared_by_location[0][0] = false;
        world.visible_undefeated_enemy_count = 1;

        let mut effects = Vec::new();
        input.fire_key_pressed = true;
        handle_gameplay_input(
            &mut state,
            &mut world,
            &mut input,
            &mut hud,
            &crate::character_model_factory::CharacterModelFactoryState::default(),
            &mut platform,
            &crate::bitmap_font::BitmapFontState::synthetic(),
            &mut Vec::new(),
            &VirtualClock::new(0),
            &mut effects,
        )
        .unwrap();
        assert_eq!(world.world_mode, WorldMode::Playing, "still pinned");
        assert_eq!(
            state.fields.weapon_ammo_by_slot[0], 12,
            "and FIRE still went to the connection, not the gun"
        );
    }

    /// The right soft key toggles between the pistol and the equipped rifle.
    #[test]
    fn the_right_soft_key_toggles_the_long_gun() {
        let (mut state, mut world, mut input, mut hud, mut platform) = parts();
        let mut effects = Vec::new();
        inventory::add_inventory_item(&mut state, &mut hud, &mut world, item_id::AK_47).unwrap();
        inventory::activate_inventory_item(
            &mut state,
            &mut hud,
            &mut world,
            &mut effects,
            item_id::AK_47,
        )
        .unwrap();
        assert_eq!(
            state.fields.equipped_item_ids_by_slot[equipment_slot::RIFLE],
            item_id::AK_47
        );
        inventory::activate_inventory_item(
            &mut state,
            &mut hud,
            &mut world,
            &mut effects,
            item_id::FORT_12_PISTOL,
        )
        .unwrap();
        assert_eq!(state.fields.current_weapon_slot, 0);
        // Two `selectWeaponSlot` calls left a switch in flight; the Hud clears
        // it once the animation is over.
        state.fields.weapon_switch_animation_active = false;

        effects.clear();
        input.right_soft_key_pressed = true;
        handle_gameplay_input(
            &mut state,
            &mut world,
            &mut input,
            &mut hud,
            &crate::character_model_factory::CharacterModelFactoryState::default(),
            &mut platform,
            &crate::bitmap_font::BitmapFontState::synthetic(),
            &mut Vec::new(),
            &VirtualClock::new(0),
            &mut effects,
        )
        .unwrap();
        assert_eq!(state.fields.current_weapon_slot, 1, "the rifle is out");
        assert!(!input.right_soft_key_pressed);
    }

    /// The star key's arm exists and does exactly one thing: clear its flag.
    #[test]
    fn the_star_key_only_clears_itself() {
        let (mut state, mut world, mut input, mut hud, mut platform) = parts();
        let mut effects = Vec::new();
        input.star_key_pressed = true;
        handle_gameplay_input(
            &mut state,
            &mut world,
            &mut input,
            &mut hud,
            &crate::character_model_factory::CharacterModelFactoryState::default(),
            &mut platform,
            &crate::bitmap_font::BitmapFontState::synthetic(),
            &mut Vec::new(),
            &VirtualClock::new(0),
            &mut effects,
        )
        .unwrap();
        assert!(!input.star_key_pressed);
        assert!(effects.is_empty());
    }
}
