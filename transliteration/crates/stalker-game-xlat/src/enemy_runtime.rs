//! Transliterated from `java/src/main/java/defpackage/World.java`
//! (original `ah.class` in `Stalker_ru_nokn70.jar`).
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
//!
//! The enemy half of the `PLAYING` frame: `initializeEnemyRuntime` at section
//! load, `updateEnemyVisibility`, the `updateEnemyRuntime` it tail-calls,
//! `animateEnemyDeath`, `updateEnemyTargetMarker`, and `acquireEnemyAim`,
//! which `GameState.update` calls immediately afterwards.
//!
//! These operate on `&mut World` rather than on the decomposed views in
//! [`crate::world_updates`], because they drive the live JSR-184 scene graph --
//! `setRenderingEnable`, `setTranslation`, `find`/`getTransformTo` and
//! `animate` on the enemy model groups, the muzzle-flash sprite and the
//! target-marker sprite. The pure per-enemy arithmetic is *not* restated here:
//! it is called through `world_updates`, which is where it is already reviewed
//! and tested.

use stalker_jvm::math::{iadd, idiv, imul, irem, isub};
use stalker_jvm::{java_array_2d_mut, java_array_get, JavaError, JavaResult};

use crate::character_model_factory::{
    self, character_node_id, enemy_variant, CharacterModelFactoryState,
};
use crate::game_state::GameState;
use crate::hud::HudTimingState;
use crate::level_limits::{level_record, viewpoint_slot};
use crate::platform_util::{self, PlatformUtilState};
use crate::world_state::World;
use crate::world_updates;

/// `initializeEnemyRuntime(int)` -- `loadSublevelRuntime`'s fourth stage.
///
/// Every enemy in the section is reset for a fresh fight: cycle and death
/// deadlines pushed one cycle ahead, stance seeded to `STANCE_2` (the 0-200 ms
/// window), the model group turned to its authored spawn yaw and moved to its
/// spawn point. `activeEnemyIndex`/`defeatedEnemyCount` reset here and nowhere
/// else, which is what stops a fight from leaking across section loads.
///
/// The second `setTranslation` after `setEnemyPosition` is redundant -- the
/// callee already moved the node -- but the original makes it, so it stays.
///
/// An empty section awards its completion items synchronously before the tail
/// call into `updateEnemyVisibility` (and through it the first
/// `updateEnemyRuntime` roll), exactly as in the original.
pub fn initialize_enemy_runtime(
    world: &mut World,
    platform: &mut PlatformUtilState,
    game_state: &mut GameState,
    hud: &mut HudTimingState,
    sublevel_id: i32,
) -> stalker_jvm::JavaResult<()> {
    let sublevel = sublevel_id as usize;
    world.active_enemy_index = -1;
    world.defeated_enemy_count = 0;
    let mut scan: i8 = 0;
    while scan < world.enemy_count_by_sublevel[sublevel] {
        let index = scan as usize;
        world.enemy_movement_cycle_ends_at_millis[index] = iadd(
            world.simulation_time_millis as i32,
            world.enemy_movement_cycle_millis,
        );
        world.enemy_death_animation_ends_at_millis[index] =
            iadd(world.simulation_time_millis as i32, 500);
        world.enemy_movement_direction[index] = 2;
        let node = world.enemy_model_groups[index].ok_or(JavaError::NullPointer)?;
        let yaw = world.enemy_spawn_records[sublevel][index][level_record::ENEMY_YAW];
        world.scene.set_orientation(node, yaw, 0.0, 1.0, 0.0);
        let spawn_x = world.enemy_spawn_records[sublevel][index][level_record::ENEMY_X];
        let spawn_ground = world.enemy_spawn_records[sublevel][index][level_record::ENEMY_GROUND_Y];
        let spawn_z = world.enemy_spawn_records[sublevel][index][level_record::ENEMY_Z];
        set_enemy_position(world, scan, spawn_x, spawn_ground, spawn_z)?;
        let current = &world.enemy_current_positions[index];
        let (x, y, z) = (current[0], current[1], current[2]);
        world.scene.set_translation(node, x, y, z);
        scan = iadd(scan as i32, 1) as i8;
    }
    if world.enemy_count_by_sublevel[sublevel] == 0 {
        crate::gameplay_input::award_level_completion_items(game_state, world, hud)?;
    }
    update_enemy_visibility(world, platform, game_state)
}

/// `updateEnemyVisibility()`, against the live scene graph.
///
/// The body is [`world_updates::update_enemy_visibility`]; this drives it over
/// `World`'s own arrays and then runs the `updateEnemyRuntime` its last line
/// tail-calls. **`visibleUndefeatedEnemyCount` is written here and nowhere
/// else**, so a caller that skips this leaves both proximity scans reading a
/// permanent zero.
pub fn update_enemy_visibility(
    world: &mut World,
    platform: &mut PlatformUtilState,
    game_state: &mut GameState,
) -> stalker_jvm::JavaResult<()> {
    world_updates::update_enemy_visibility(world, game_state.fields.ending_cutscene_active);
    update_enemy_runtime(world, platform, game_state)
}

/// `updateEnemyRuntime()`.
///
/// Picks a candidate at random, re-rolls once if it drew the active enemy, and
/// -- only if that candidate's stance column is non-zero, it may attack, and
/// nothing is dying -- promotes it to `activeEnemyIndex` with a fresh stance,
/// aim bounds, position and cooldown. Everything after that is per-frame
/// animation and the rendering override.
///
/// **The re-roll can draw the same index again**; it is one extra roll, not a
/// loop, so the active enemy is merely *less* likely to be chosen twice.
///
/// **`enemyIndex`'s ground-Y is read from the first draw and kept.** `deltaZ`
/// is sampled before the re-roll and before the lone-survivor override, so the
/// Y a promoted enemy is placed at can belong to a *different* enemy. That is
/// the original's read order and it is preserved.
pub fn update_enemy_runtime(
    world: &mut World,
    platform: &mut PlatformUtilState,
    game_state: &mut GameState,
) -> stalker_jvm::JavaResult<()> {
    let sublevel = world.current_sublevel_id as usize;
    let enemy_count = world.enemy_count_by_sublevel[sublevel];
    if enemy_count == 0 {
        return Ok(());
    }
    let mut delta_x = 0.0f32;
    let mut ground_y = 0.0f32;
    let mut enemy_index = platform_util::random_int(platform, enemy_count as i32)? as i8;
    let delta_z =
        world.enemy_spawn_records[sublevel][enemy_index as usize][level_record::ENEMY_GROUND_Y];
    if enemy_index == world.active_enemy_index {
        enemy_index = platform_util::random_int(platform, enemy_count as i32)? as i8;
    }
    if enemy_count as i32 - world.defeated_enemy_count as i32 == 0 {
        world.aim_snap_active = false;
        let sprite = world.muzzle_flash_sprite.ok_or(JavaError::NullPointer)?;
        world.scene.set_rendering_enable(sprite, false);
        if world.dying_enemy_index != -1 {
            let dying = world.dying_enemy_index;
            let stance = stalker_jvm::java_array_get(
                &world.enemy_movement_direction,
                world.active_enemy_index as i32,
            )?;
            animate_enemy_death(world, dying, stance)?;
            return Ok(());
        }
    }
    let stance = platform_util::random_int(platform, 4)? as i8;
    world.single_enemy_remaining = enemy_count as i32 - world.defeated_enemy_count as i32 == 1;
    if world.single_enemy_remaining {
        let mut scan: i8 = 0;
        while scan < enemy_count {
            if !world.enemy_defeated_by_sublevel[sublevel][scan as usize] {
                enemy_index = scan;
                break;
            }
            scan = (scan as i32 + 1) as i8;
        }
    }

    let stance_column =
        world.enemy_spawn_records[sublevel][enemy_index as usize][iadd(9, stance as i32) as usize];
    if stance_column != 0.0
        && world_updates::can_enemy_attack(world, enemy_index)
        && world.dying_enemy_index == -1
    {
        let record = &world.enemy_spawn_records[sublevel][enemy_index as usize];
        match stance {
            viewpoint_slot::SLOT_0 | viewpoint_slot::SLOT_1 => {
                delta_x = record[2];
                ground_y = record[3];
            }
            viewpoint_slot::SLOT_2 => {
                delta_x = record[level_record::ENEMY_X];
                ground_y = record[level_record::ENEMY_Z];
            }
            viewpoint_slot::SLOT_3 | viewpoint_slot::SLOT_4 => {
                delta_x = record[4];
                ground_y = record[5];
            }
            _ => {}
        }
        game_state.fields.damage_applied_for_current_enemy_action = false;
        world.enemy_movement_direction[enemy_index as usize] = stance;
        world_updates::compute_enemy_aim_bounds(
            world,
            enemy_index,
            world.current_sublevel_id,
            stance,
        )?;
        world.active_enemy_index = enemy_index;
        set_enemy_position(world, enemy_index, delta_x, delta_z, ground_y)?;
        let record = &world.enemy_spawn_records[sublevel][enemy_index as usize];
        let (spawn_x, spawn_ground, spawn_z) = (
            record[level_record::ENEMY_X],
            record[level_record::ENEMY_GROUND_Y],
            record[level_record::ENEMY_Z],
        );
        world.enemy_motion_start_positions[enemy_index as usize][0] = spawn_x;
        world.enemy_motion_start_positions[enemy_index as usize][1] = spawn_ground;
        world.enemy_motion_start_positions[enemy_index as usize][2] = spawn_z;
        world.enemy_movement_cycle_ends_at_millis[enemy_index as usize] = iadd(
            world.simulation_time_millis as i32,
            world.enemy_movement_cycle_millis,
        );
    }

    if world.active_enemy_index != -1
        && !world.enemy_defeated_by_sublevel[sublevel][world.active_enemy_index as usize]
    {
        let active = world.active_enemy_index;
        let stance = if game_state.fields.ending_cutscene_active {
            2i8
        } else {
            world.enemy_movement_direction[active as usize]
        };
        animate_enemy_movement(world, active, stance)?;
    }

    if game_state.fields.ending_cutscene_active {
        // Original bytecode 462..541 is a terminating byte loop: the
        // `if_icmpge 544` exit precedes the body and `goto 465` repeats it.
        // JADX lost that exit while reconstructing the named Java source and
        // produced an infinite `while (true)`; the immutable CFR snapshot and
        // `javap -c ah.I` both retain the actual control flow.
        let mut index: i8 = 0;
        while index < enemy_count {
            let record = &world.enemy_spawn_records[sublevel][index as usize];
            let (x, y, z) = (
                record[level_record::ENEMY_X],
                record[level_record::ENEMY_GROUND_Y],
                record[level_record::ENEMY_Z],
            );
            set_enemy_position(world, index, x, y, z)?;
            let node = world.enemy_model_groups[index as usize].ok_or(JavaError::NullPointer)?;
            world.scene.animate(node, 200);
            index = (index as i32 + 1) as i8;
        }
    }

    if world.dying_enemy_index != -1 && world.active_enemy_index != -1 {
        let sprite = world.muzzle_flash_sprite.ok_or(JavaError::NullPointer)?;
        world.scene.set_rendering_enable(sprite, false);
        let dying = world.dying_enemy_index;
        let stance = world.enemy_movement_direction[world.active_enemy_index as usize];
        animate_enemy_death(world, dying, stance)?;
        return Ok(());
    }

    world_updates::apply_enemy_rendering_override(world, game_state.fields.ending_cutscene_active);
    Ok(())
}

/// `setEnemyPosition(byte, float, float, float)`.
pub fn set_enemy_position(
    world: &mut World,
    enemy_index: i8,
    x: f32,
    y: f32,
    z: f32,
) -> JavaResult<()> {
    let slot = enemy_index as usize;
    world.enemy_current_positions[slot][0] = x;
    world.enemy_current_positions[slot][1] = y;
    world.enemy_current_positions[slot][2] = z;
    let node = world.enemy_model_groups[slot].ok_or(JavaError::NullPointer)?;
    world.scene.set_translation(node, x, y, z);
    Ok(())
}

/// `animateEnemyMovement(byte, byte)`.
pub fn animate_enemy_movement(world: &mut World, enemy_index: i8, stance: i8) -> JavaResult<()> {
    let slot = enemy_index as usize;
    let (animation_start, animation_end) = world_updates::stance_animation_window(stance);
    let elapsed = isub(
        world.enemy_movement_cycle_millis,
        isub(
            world.enemy_movement_cycle_ends_at_millis[slot],
            world.simulation_time_millis as i32,
        ),
    );
    let cycle_millis = world.enemy_movement_cycle_millis;
    let muzzle = world.muzzle_flash_sprite.ok_or(JavaError::NullPointer)?;
    world.scene.set_rendering_enable(muzzle, false);

    let half = idiv(cycle_millis, 2).expect("literal divisor 2 is non-zero");
    if elapsed > isub(half, 750) && elapsed < iadd(half, 750) {
        world.enemy_damage_window_active = true;
        let node = world.enemy_model_groups[slot].ok_or(JavaError::NullPointer)?;
        world.scene.animate(node, animation_end);
        if irem(elapsed, 300).expect("literal divisor 300 is non-zero") > 150 {
            world.scene.set_rendering_enable(muzzle, false);
            return Ok(());
        }

        let active = world.active_enemy_index;
        let group = world.enemy_model_groups[active as usize].ok_or(JavaError::NullPointer)?;
        world.scratch_light = world
            .scene
            .find(group, character_node_id::MUZZLE_FLASH_LIGHT as u32);
        let light = world.scratch_light.ok_or(JavaError::NullPointer)?;
        let scene_world = world.scene_world.ok_or(JavaError::NullPointer)?;
        // Node.getTransformTo returns false for disconnected graphs and leaves
        // its Transform argument unchanged. Java ignores that boolean, then
        // copies the persistent scratch Transform into the persistent float
        // array either way.
        let scratch_transform = world
            .scratch_transform
            .as_mut()
            .ok_or(JavaError::NullPointer)?;
        if let Ok(transform) = world.scene.transform_to(light, scene_world) {
            *scratch_transform = transform;
        }
        world
            .scratch_transform_matrix
            .copy_from_slice(&scratch_transform.get());
        world.scene.set_translation(
            muzzle,
            world.scratch_transform_matrix[3],
            world.scratch_transform_matrix[7],
            world.scratch_transform_matrix[11],
        );
        world.scratch_light = None;
        world.scene.set_rendering_enable(muzzle, true);
        return Ok(());
    }

    world.enemy_damage_window_active = false;
    let travelled_x =
        world.enemy_current_positions[slot][0] - world.enemy_motion_start_positions[slot][0];
    let travelled_z =
        world.enemy_current_positions[slot][2] - world.enemy_motion_start_positions[slot][2];
    let mut progress = 0.0f32;
    let ground_y = world.enemy_spawn_records[world.current_sublevel_id as usize][slot]
        [level_record::ENEMY_GROUND_Y];
    let mut step_scale = 0.0f32;
    if elapsed > cycle_millis {
        world.enemy_movement_direction[slot] = -1;
        return Ok(());
    }

    let span = isub(half, 750);
    if elapsed <= span {
        progress = world.enemy_motion_start_positions[slot][0]
            + ((travelled_x * elapsed as f32) / span as f32);
        step_scale = world.enemy_motion_start_positions[slot][2]
            + ((travelled_z * elapsed as f32) / span as f32);
        let animation_time = iadd(
            animation_start,
            idiv(imul(isub(animation_end, animation_start), elapsed), span)?,
        );
        let node = world.enemy_model_groups[slot].ok_or(JavaError::NullPointer)?;
        world.scene.animate(node, animation_time);
    }
    if elapsed >= iadd(half, 750) {
        let remaining = isub(cycle_millis, elapsed);
        progress = world.enemy_motion_start_positions[slot][0]
            + ((travelled_x * remaining as f32) / span as f32);
        step_scale = world.enemy_motion_start_positions[slot][2]
            + ((travelled_z * remaining as f32) / span as f32);
        let animation_time = iadd(
            animation_start,
            idiv(imul(isub(animation_end, animation_start), remaining), span)?,
        );
        let node = world.enemy_model_groups[slot].ok_or(JavaError::NullPointer)?;
        world.scene.animate(node, animation_time);
    }
    let node = world.enemy_model_groups[slot].ok_or(JavaError::NullPointer)?;
    world
        .scene
        .set_translation(node, progress, ground_y, step_scale);
    Ok(())
}

/// `animateEnemyDeath(byte, byte)`.
///
/// A 500 ms interpolation into the shared character animation's collapse: the
/// low stances fall from the 1500 ms frame, the high ones from 1700 ms, both
/// ending at the 2000 ms lying-flat frame. Past the deadline the dying slot is
/// released, the target-lock icon returns, and the marker sprite is hidden.
///
/// This is the **only** per-frame clearer of `dyingEnemyIndex`; without it a
/// defeat latches the index and `updateEnemyRuntime` never promotes again.
pub fn animate_enemy_death(world: &mut World, enemy_index: i8, stance: i8) -> JavaResult<()> {
    let slot = enemy_index as usize;
    let elapsed = isub(
        500,
        isub(
            world.enemy_death_animation_ends_at_millis[slot],
            world.simulation_time_millis as i32,
        ),
    );
    let (start_frame, end_frame) = match stance {
        0 | 4 => (1500, 2000),
        1..=3 => (1700, 2000),
        _ => (0, 0),
    };
    if elapsed <= 500 {
        let node = world.enemy_model_groups[slot].ok_or(JavaError::NullPointer)?;
        let frame = iadd(
            start_frame,
            idiv(imul(isub(end_frame, start_frame), elapsed), 500)
                .expect("literal divisor 500 is non-zero"),
        );
        world.scene.animate(node, frame);
        world.target_lock_icon_visible = false;
    } else {
        world.dying_enemy_index = -1;
        world.target_lock_icon_visible = true;
        let sprite = world
            .enemy_target_marker_sprite
            .ok_or(JavaError::NullPointer)?;
        world.scene.set_rendering_enable(sprite, false);
    }
    Ok(())
}

/// `updateEnemyTargetMarker()`.
///
/// Moves the blood-marker sprite onto the aimed enemy's target anchor -- the
/// low anchor for stances 0/4, the high one for 1/2/3, read out of the
/// anchor's world transform -- and enables it. The enable is outside the
/// switch, so an unmatched stance still shows the marker where it last was.
///
/// The original indexes `enemyMovementDirection[aimedEnemyIndex]` unguarded.
/// The -100 sentinel is unreachable here by construction (the only caller is
/// `recordEnemyDefeat`, which its caller gates on `hostileTargetInCrosshair`).
/// Keep that contract strict: a broken caller or missing scene object must not
/// turn the marker update into a silent no-op.
pub fn update_enemy_target_marker(world: &mut World) -> JavaResult<()> {
    let slot = world.aimed_enemy_index as usize;
    let anchor = match world.enemy_movement_direction[slot] {
        0 | 4 => Some(character_node_id::TARGET_ANCHOR_FIRST),
        1..=3 => Some(character_node_id::TARGET_ANCHOR_SECOND),
        _ => None,
    };
    if let Some(anchor) = anchor {
        let group = world.enemy_model_groups[slot].ok_or(JavaError::NullPointer)?;
        world.scratch_mesh = world.scene.find(group, anchor as u32);
        let mesh = world.scratch_mesh.ok_or(JavaError::NullPointer)?;
        let scene_world = world.scene_world.ok_or(JavaError::NullPointer)?;
        let scratch_transform = world
            .scratch_transform
            .as_mut()
            .ok_or(JavaError::NullPointer)?;
        if let Ok(transform) = world.scene.transform_to(mesh, scene_world) {
            *scratch_transform = transform;
        }
        world
            .scratch_transform_matrix
            .copy_from_slice(&scratch_transform.get());
        let sprite = world
            .enemy_target_marker_sprite
            .ok_or(JavaError::NullPointer)?;
        world.scene.set_translation(
            sprite,
            world.scratch_transform_matrix[3],
            world.scratch_transform_matrix[7],
            world.scratch_transform_matrix[11],
        );
        world.scratch_mesh = None;
    }
    let sprite = world
        .enemy_target_marker_sprite
        .ok_or(JavaError::NullPointer)?;
    world.scene.set_rendering_enable(sprite, true);
    Ok(())
}

/// `beginEnemyDeathAnimation(byte)`.
pub fn begin_enemy_death_animation(world: &mut World, enemy_index: i8) {
    world.dying_enemy_index = enemy_index;
    world.enemy_death_animation_ends_at_millis[enemy_index as usize] =
        iadd(world.simulation_time_millis as i32, 500);
}

/// `acquireEnemyAim()`.
///
/// Returns whether the crosshair is on a live enemy, and -- for the 300 ms
/// after it first is -- **drives the aim onto that enemy itself**, which is why
/// `rotateAim*` all return early while `aimSnapActive` holds. The lock releases
/// only when the enemy stops qualifying: out of the aim window, defeated, not
/// visible from this viewpoint, or the whole section cleared.
///
/// The pitch target is not the enemy's centre: it is `maxPitch` minus a
/// **quarter** of the window for a crouched target and a **half** for a
/// standing one, so the shot lands high on a standing figure.
///
/// `aimedEnemyIndex` is set to Java's exact -100 sentinel before any decision, so a
/// frame that refuses leaves no stale target behind.
pub fn acquire_enemy_aim(world: &mut World, ending_cutscene_active: bool) -> bool {
    let scan = world.active_enemy_index;
    world.aimed_enemy_index = -100;
    if scan < 0 {
        return false;
    }
    let index = scan as usize;
    let sublevel = world.current_sublevel_id as usize;
    let location = world.current_location_id as usize;
    if !world.enemy_inside_aim_bounds[index]
        || world.enemy_defeated_by_sublevel[sublevel][index]
        || !world.enemy_visible_at_current_viewpoint[index]
        || world.sublevel_cleared_by_location[location][sublevel]
    {
        world.aim_snap_active = false;
        return false;
    }
    world.aimed_enemy_index = scan;
    if !ending_cutscene_active {
        if world.aim_snap_started_at_millis == -1 {
            world.aim_snap_started_at_millis = world.simulation_time_millis as i32;
            world.aim_snap_start_yaw_degrees = world.aim_yaw_degrees;
            world.aim_snap_start_pitch_degrees = world.aim_pitch_degrees;
        }
        let elapsed = world.simulation_time_millis - world.aim_snap_started_at_millis as i64;
        if elapsed < 300 {
            // `float * long` widens the long to float before the divide; the
            // parenthesisation is the original's.
            world.aim_yaw_degrees = world.aim_snap_start_yaw_degrees
                + (((world.enemy_yaw_degrees[index] - world.aim_snap_start_yaw_degrees)
                    * elapsed as f32)
                    / 300.0);
            let divisor = if world.enemy_aim_uses_low_target {
                4
            } else {
                2
            };
            let target_pitch = world.enemy_max_pitch_degrees[index]
                - ((world.enemy_max_pitch_degrees[index] - world.enemy_min_pitch_degrees[index])
                    / divisor as f32);
            world.aim_pitch_degrees = world.aim_snap_start_pitch_degrees
                + (((target_pitch - world.aim_snap_start_pitch_degrees) * elapsed as f32) / 300.0);
        } else {
            world.aim_snap_started_at_millis = -1;
        }
    }
    world.aim_snap_active = true;
    true
}

/// `recordEnemyDefeat()`.
///
/// The defeat bookkeeping, the death animation, the marker refresh and the
/// experience award are exact.
///
/// The experience table is keyed on `CharacterModelFactory.getEnemyVariantId`:
/// three of the thirteen variants award **zero**. The lookup deliberately
/// happens after the marker update, at the original call position.
///
/// The original indexes `enemyDefeatedBySublevel[...][aimedEnemyIndex]`
/// unguarded. That is safe on the live path because `fireWeapon` reaches this
/// only behind `hostileTargetInCrosshair`, which is `acquireEnemyAim`'s return
/// value and is true only after it writes a real index. Do not clamp a broken
/// sentinel to enemy zero or silently discard the call.
pub fn record_enemy_defeat(
    world: &mut World,
    game_state: &mut GameState,
    hud: &mut HudTimingState,
    characters: &CharacterModelFactoryState,
) -> stalker_jvm::JavaResult<()> {
    let aimed = world.aimed_enemy_index;
    *java_array_2d_mut(
        &mut world.enemy_defeated_by_sublevel,
        world.current_sublevel_id as i32,
        aimed as i32,
    )? = true;
    world.defeated_enemy_count = (world.defeated_enemy_count as i32 + 1) as i8;
    begin_enemy_death_animation(world, aimed);
    update_enemy_target_marker(world)?;
    let enemy_variant_id = character_model_factory::get_enemy_variant_id(characters, aimed)?;
    if let Some(experience) = kill_experience(enemy_variant_id) {
        game_state.fields.experience_points =
            (game_state.fields.experience_points as i32 + experience as i32) as i16;
    }
    if java_array_get(
        &world.enemy_count_by_sublevel,
        world.current_sublevel_id as i32,
    )? as i32
        - world.defeated_enemy_count as i32
        == 0
    {
        crate::gameplay_input::award_level_completion_items(game_state, world, hud)?;
    }
    Ok(())
}

/// `QuestReward`'s kill awards, in `recordEnemyDefeat`'s switch order.
///
/// Bandit tiers 2 and 3 and soldier tier 1 award **nothing**
/// (`QuestReward.KILL_NO_REWARD_XP`), which is a recovered table value rather
/// than a missing arm. Killer tier 3 and stalker tier 2 share
/// `KILL_TIER_10_XP`; a variant outside 0..12 has no arm at all and awards
/// nothing.
pub fn kill_experience(enemy_variant_id: i8) -> Option<i16> {
    Some(match enemy_variant_id {
        // BANDIT_TIER_0..BANDIT_TIER_3
        enemy_variant::BANDIT_TIER_0 => crate::quest_reward::KILL_BANDIT_TIER_0_XP,
        enemy_variant::BANDIT_TIER_1 => crate::quest_reward::KILL_BANDIT_TIER_1_XP,
        enemy_variant::BANDIT_TIER_2 => crate::quest_reward::KILL_NO_REWARD_XP,
        enemy_variant::BANDIT_TIER_3 => crate::quest_reward::KILL_NO_REWARD_XP,
        // KILLER_TIER_1..KILLER_TIER_3
        enemy_variant::KILLER_TIER_1 => crate::quest_reward::KILL_KILLER_TIER_1_XP,
        enemy_variant::KILLER_TIER_2 => crate::quest_reward::KILL_KILLER_TIER_2_XP,
        enemy_variant::KILLER_TIER_3 => crate::quest_reward::KILL_TIER_10_XP,
        // STALKER_TIER_1..STALKER_TIER_3
        enemy_variant::STALKER_TIER_1 => crate::quest_reward::KILL_STALKER_TIER_1_XP,
        enemy_variant::STALKER_TIER_2 => crate::quest_reward::KILL_TIER_10_XP,
        enemy_variant::STALKER_TIER_3 => crate::quest_reward::KILL_STALKER_TIER_3_XP,
        // SOLDIER_TIER_1..SOLDIER_TIER_3
        enemy_variant::SOLDIER_TIER_1 => crate::quest_reward::KILL_NO_REWARD_XP,
        enemy_variant::SOLDIER_TIER_2 => crate::quest_reward::KILL_SOLDIER_TIER_2_XP,
        enemy_variant::SOLDIER_TIER_3 => crate::quest_reward::KILL_SOLDIER_TIER_3_XP,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level_limits as limits;

    /// A world with `count` enemies on section 0, all live and visible.
    fn world_with_enemies(count: i8) -> World {
        let mut world = World {
            current_sublevel_id: 0,
            current_location_id: 0,
            ..Default::default()
        };
        let scene_world = world.scene.create(stalker_me::m3g::NodeKind::World);
        world.scene_world = Some(scene_world);
        let marker = world.scene.create(stalker_me::m3g::NodeKind::Sprite3D);
        world.scene.add_child(scene_world, marker);
        world.enemy_target_marker_sprite = Some(marker);
        world.enemy_count_by_sublevel[0] = count;
        for index in 0..count as usize {
            world.enemy_visible_at_current_viewpoint[index] = true;
            world.enemy_inside_aim_bounds[index] = true;
            world.enemy_defeated_by_sublevel[0][index] = false;
            world.enemy_yaw_degrees[index] = 30.0;
            world.enemy_min_pitch_degrees[index] = -10.0;
            world.enemy_max_pitch_degrees[index] = 10.0;
            world.enemy_movement_direction[index] = 2;
            let group = world.scene.create(stalker_me::m3g::NodeKind::Group);
            world.scene.add_child(scene_world, group);
            for user_id in [
                character_node_id::TARGET_ANCHOR_FIRST,
                character_node_id::TARGET_ANCHOR_SECOND,
            ] {
                let anchor = world.scene.create(stalker_me::m3g::NodeKind::Mesh);
                world.scene.get_mut(anchor).user_id = user_id as u32;
                world.scene.add_child(group, anchor);
            }
            world.enemy_model_groups[index] = Some(group);
        }
        world.muzzle_flash_sprite = Some(world.scene.create(stalker_me::m3g::NodeKind::Group));
        world
    }

    /// With no active enemy there is nothing to acquire, and the snap flag is
    /// left alone rather than cleared -- the method returns before the arm that
    /// clears it.
    #[test]
    fn no_active_enemy_acquires_nothing() {
        let mut world = world_with_enemies(2);
        world.active_enemy_index = -1;
        world.aim_snap_active = true;
        assert!(!acquire_enemy_aim(&mut world, false));
        assert_eq!(world.aimed_enemy_index, -100);
        assert!(world.aim_snap_active, "the early return skips the clear");
    }

    /// An active, visible, in-window enemy locks the aim and drives it toward
    /// the enemy's own yaw.
    #[test]
    fn an_acquired_enemy_locks_and_drives_the_aim() {
        let mut world = world_with_enemies(2);
        world.active_enemy_index = 1;
        world.aim_yaw_degrees = 0.0;
        world.aim_pitch_degrees = 0.0;
        world.simulation_time_millis = 1_000;

        assert!(acquire_enemy_aim(&mut world, false));
        assert!(world.aim_snap_active);
        assert_eq!(world.aimed_enemy_index, 1);
        // The first frame starts the interpolation: elapsed is zero, so the aim
        // has not moved yet but the start pose is recorded.
        assert_eq!(world.aim_snap_started_at_millis, 1_000);
        assert_eq!(world.aim_yaw_degrees, 0.0);

        // Half way through the 300 ms window the yaw is half of the enemy's.
        world.simulation_time_millis = 1_150;
        assert!(acquire_enemy_aim(&mut world, false));
        assert!((world.aim_yaw_degrees - 15.0).abs() < 1e-4);
        // Standing target: max - (max - min) / 2 == 0.
        assert!((world.aim_pitch_degrees - 0.0).abs() < 1e-4);

        // Past the window the timestamp is released and the aim stops moving.
        world.simulation_time_millis = 1_400;
        let held = world.aim_yaw_degrees;
        assert!(acquire_enemy_aim(&mut world, false));
        assert_eq!(world.aim_snap_started_at_millis, -1);
        assert_eq!(world.aim_yaw_degrees, held);
        assert!(world.aim_snap_active);
    }

    /// A crouched target is aimed at a quarter down its pitch window, a
    /// standing one at half -- so the two land on different pitches.
    #[test]
    fn the_crouched_target_is_aimed_higher_than_the_standing_one() {
        let pitch_after = |low_target: bool| {
            let mut world = world_with_enemies(1);
            world.active_enemy_index = 0;
            world.enemy_min_pitch_degrees[0] = -20.0;
            world.enemy_max_pitch_degrees[0] = 20.0;
            world.enemy_aim_uses_low_target = low_target;
            world.simulation_time_millis = 0;
            acquire_enemy_aim(&mut world, false);
            world.simulation_time_millis = 299;
            acquire_enemy_aim(&mut world, false);
            world.aim_pitch_degrees
        };
        // Crouched: 20 - 40/4 == 10. Standing: 20 - 40/2 == 0.
        assert!(pitch_after(true) > pitch_after(false));
        assert!((pitch_after(true) - 10.0 * 299.0 / 300.0).abs() < 1e-3);
    }

    /// Each disqualifier releases the lock on its own.
    #[test]
    fn every_disqualifier_releases_the_lock() {
        type Disqualifier = (&'static str, fn(&mut World));
        let cases: [Disqualifier; 4] = [
            ("outside the aim window", |world| {
                world.enemy_inside_aim_bounds[0] = false
            }),
            ("defeated", |world| {
                world.enemy_defeated_by_sublevel[0][0] = true
            }),
            ("not visible here", |world| {
                world.enemy_visible_at_current_viewpoint[0] = false
            }),
            ("section cleared", |world| {
                world.sublevel_cleared_by_location[0][0] = true
            }),
        ];
        for (name, break_it) in cases {
            let mut world = world_with_enemies(1);
            world.active_enemy_index = 0;
            assert!(acquire_enemy_aim(&mut world, false), "{name}: locks first");
            break_it(&mut world);
            assert!(!acquire_enemy_aim(&mut world, false), "{name}");
            assert!(!world.aim_snap_active, "{name}: the lock released");
            assert_eq!(world.aimed_enemy_index, -100, "{name}");
        }
    }

    /// A section with no enemies leaves the runtime untouched: no active enemy,
    /// no visible count, no lock.
    ///
    /// This is `/l0` section 0, where the player starts: `records_g` is empty,
    /// so auto-aim is unreachable there however long a direction key is held.
    #[test]
    fn a_section_without_enemies_never_acquires() {
        let mut world = world_with_enemies(0);
        let mut platform = PlatformUtilState::new(&stalker_platform::VirtualClock::new(0));
        let mut game_state = GameState::new();
        update_enemy_visibility(&mut world, &mut platform, &mut game_state).unwrap();
        assert_eq!(world.visible_undefeated_enemy_count, 0);
        assert_eq!(world.active_enemy_index, -1);
        assert!(!acquire_enemy_aim(&mut world, false));
        assert!(!world.aim_snap_active);
    }

    /// The runtime promotes an attacker: with one live enemy whose stance
    /// columns are set, `activeEnemyIndex` stops being -1 and the visible count
    /// is one.
    #[test]
    fn the_runtime_promotes_an_attacker() {
        let mut world = world_with_enemies(1);
        world.enemy_movement_cycle_millis = 2_000;
        // Every stance column non-zero, so whichever the roll picks attacks.
        for column in 9..13 {
            world.enemy_spawn_records[0][0][column] = 1.0;
        }
        // Spawn record connection index 1 matches connection 0.
        world.enemy_spawn_records[0][0][level_record::ENEMY_CONNECTION_INDEX] = 1.0;
        world.current_connection_index = 0;
        let mut platform = PlatformUtilState::new(&stalker_platform::VirtualClock::new(0));
        let mut game_state = GameState::new();
        game_state.fields.damage_applied_for_current_enemy_action = true;
        update_enemy_visibility(&mut world, &mut platform, &mut game_state).unwrap();

        assert_eq!(world.visible_undefeated_enemy_count, 1);
        assert_eq!(world.active_enemy_index, 0, "promoted");
        assert!(
            !game_state.fields.damage_applied_for_current_enemy_action,
            "a new action clears the damage latch"
        );
        assert!(world.enemy_movement_cycle_ends_at_millis[0] > 0);
    }

    /// Java's `&&` must stop at the zero stance column. In particular,
    /// `canEnemyAttack` must not touch its arrays when that first operand is
    /// false; evaluating it eagerly changes a valid no-attack frame into an
    /// array-bounds failure.
    #[test]
    fn a_zero_stance_column_short_circuits_the_attack_predicate() {
        let mut world = world_with_enemies(1);
        world.enemy_visible_at_current_viewpoint.clear();
        let mut platform = PlatformUtilState::new(&stalker_platform::VirtualClock::new(0));
        let mut game_state = GameState::new();

        update_enemy_runtime(&mut world, &mut platform, &mut game_state).unwrap();

        assert_eq!(world.active_enemy_index, -1);
    }

    /// Every intermediate in the Java death-frame expression is an `int` and
    /// therefore wraps. This synthetic deadline makes `elapsed` wrap to
    /// `Integer.MIN_VALUE`; debug Rust arithmetic used to panic here.
    #[test]
    fn death_animation_arithmetic_wraps_like_java_int() {
        let mut world = world_with_enemies(1);
        world.enemy_death_animation_ends_at_millis[0] = i32::MIN.wrapping_add(500);
        world.simulation_time_millis = 0;

        animate_enemy_death(&mut world, 0, 0).unwrap();

        let model = world.enemy_model_groups[0].unwrap();
        assert_eq!(world.scene.get(model).animate_time, 1500);
        assert!(!world.target_lock_icon_visible);
    }

    #[test]
    fn disconnected_target_anchor_reuses_the_persistent_scratch_transform() {
        let mut world = world_with_enemies(1);
        world.aimed_enemy_index = 0;
        world.enemy_movement_direction[0] = 2;
        let scene_world = world.scene_world.unwrap();
        let group = world.enemy_model_groups[0].unwrap();
        world.scene.remove_child(scene_world, group);
        world.scratch_transform = Some(stalker_me::m3g::Transform::translation(7.0, 8.0, 9.0));

        // JSR-184 getTransformTo returns false here. The retail method ignores
        // it, reads the unchanged Transform, and still enables/moves the marker.
        update_enemy_target_marker(&mut world).unwrap();

        let marker = world.enemy_target_marker_sprite.unwrap();
        assert_eq!(world.scene.get(marker).translation, [7.0, 8.0, 9.0]);
        assert_eq!(
            [
                world.scratch_transform_matrix[3],
                world.scratch_transform_matrix[7],
                world.scratch_transform_matrix[11],
            ],
            [7.0, 8.0, 9.0]
        );
        assert!(world.scene.get(marker).rendering_enabled);
    }

    /// The defeat award uses the variant table, and three variants award zero.
    #[test]
    fn the_kill_award_comes_from_the_variant_table() {
        let mut world = world_with_enemies(2);
        world.aimed_enemy_index = 1;
        let mut game_state = GameState::new();
        let mut hud = HudTimingState::default();
        let mut characters = CharacterModelFactoryState::default();
        characters.enemy_variant_id_by_slot[1] = 5;
        game_state.fields.experience_points = 100;
        // Killer tier 2 awards `QuestReward.KILL_KILLER_TIER_2_XP`, which is 7.
        record_enemy_defeat(&mut world, &mut game_state, &mut hud, &characters).unwrap();
        assert_eq!(game_state.fields.experience_points, 107);
        assert!(world.enemy_defeated_by_sublevel[0][1]);
        assert_eq!(world.defeated_enemy_count, 1);
        assert_eq!(world.dying_enemy_index, 1);
        assert_eq!(
            world.enemy_count_by_sublevel[0] - world.defeated_enemy_count,
            1
        );

        assert_eq!(kill_experience(2), Some(0), "bandit tier 2 awards nothing");
        assert_eq!(
            kill_experience(10),
            Some(0),
            "soldier tier 1 awards nothing"
        );
        assert_eq!(kill_experience(-1), None, "the Java switch has no default");
    }

    /// The level limits the fixtures rest on have not moved.
    #[test]
    fn the_enemy_arrays_are_the_recovered_size() {
        let world = World::default();
        assert_eq!(
            world.enemy_movement_direction.len(),
            limits::MAX_ENEMIES_PER_SECTION
        );
    }
}
