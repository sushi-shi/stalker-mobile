//! `World`'s camera, aim, and clock methods, transliterated.
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
//!
//! These sit directly on `stalker_me::m3g`, so the recovered
//! `setOrientation`/`postRotate` chains carry over unchanged -- which matters,
//! because the resulting orientation depends on the order.

use stalker_jvm::math::{f2i, i2b, ladd, lsub};
use stalker_jvm::{java_array_3d_ref, java_array_mut, java_array_ref, JavaError, JavaResult};
use stalker_me::m3g::NodeKind;

use crate::input_state::InputState;
use crate::level_limits::level_record;
use crate::main_menu::{LOGICAL_HEIGHT, LOGICAL_WIDTH};
use crate::platform_util;
use crate::world_mode::snapshot_camera_position;
use crate::world_state::World;
use crate::world_updates::{self, difference_2d, orientation_sign};

/// `Camera.setPerspective`'s recovered arguments.
pub const FIELD_OF_VIEW_DEGREES: f32 = 50.0;
pub const NEAR_CLIP: f32 = 0.1;
pub const FAR_CLIP: f32 = 10_000.0;

/// The shared implementation of Java's direct
/// `World.activeCamera.setPerspective(fov, logicalWidth / logicalHeight, 0.1, 10000)`
/// calls. The camera lookup and projection update remain synchronous so a null
/// camera or invalid projection aborts the surrounding Java method at the same
/// statement instead of becoming a delayed host event.
pub fn set_active_camera_perspective(world: &mut World, field_of_view: f32) -> JavaResult<()> {
    let camera = world.active_camera.ok_or(JavaError::NullPointer)?;
    let aspect = LOGICAL_WIDTH as f32 / LOGICAL_HEIGHT as f32;
    world
        .scene
        .set_perspective(camera, field_of_view, aspect, NEAR_CLIP, FAR_CLIP)
        .map_err(|error| JavaError::IllegalArgument(format!("{error:?}")))
}

/// `computeSectionFacingYaw(int)`.
///
/// This uses the recovered law-of-cosines path rather than `atan2`. The exact
/// `-1.0` case returns pi in radians while every other result is degrees, an
/// original unit defect preserved here.
pub fn compute_section_facing_yaw(world: &World, sublevel_id: i32) -> JavaResult<f32> {
    let camera_x = *java_array_ref(&world.camera_position, 0)?;
    let camera_z = *java_array_ref(&world.camera_position, 2)?;
    let section = java_array_ref(&world.section_headers, sublevel_id)?;
    let anchor_x = *java_array_ref(section, level_record::SECTION_ANCHOR_X as i32)?;
    let anchor_z = *java_array_ref(section, level_record::SECTION_ANCHOR_Z as i32)?;
    let north_z = camera_z - 1.0;
    let to_anchor = platform_util::distance_2d(camera_x, camera_z, anchor_x, anchor_z);
    let to_north = platform_util::distance_2d(camera_x, camera_z, camera_x, north_z);
    let across = platform_util::distance_2d(anchor_x, anchor_z, camera_x, north_z);
    let cosine = ((to_anchor * to_anchor) + (to_north * to_north) - (across * across))
        / ((2.0 * to_anchor) * to_north);
    if cosine == -1.0 {
        return Ok(std::f32::consts::PI);
    }
    // System.gc() -- a collection request has no Rust-observable game state.
    Ok(platform_util::acos_degrees(cosine) as f32)
}

/// `setCameraPosition(float, float, float)`.
pub fn set_camera_position(world: &mut World, x: f32, y: f32, z: f32) -> JavaResult<()> {
    let camera = world.active_camera.ok_or(JavaError::NullPointer)?;
    world.scene.set_translation(camera, x, y, z);
    Ok(())
}

/// `configureCameraAndAimBounds(byte, byte)`.
///
/// This is the seventh and final `loadSublevelRuntime` stage. It installs the
/// exact 176x208 camera projection, positions and orients it from the selected
/// viewpoint, snapshots that position, then computes connection, enemy, and
/// interactive aim windows in the original loop order.
pub fn configure_camera_and_aim_bounds(
    world: &mut World,
    sublevel_id: i8,
    viewpoint_index: i8,
) -> JavaResult<()> {
    let scene_world = world.scene_world.ok_or(JavaError::NullPointer)?;

    if let Some(previous) = world.active_camera {
        world.scene.remove_child(scene_world, previous);
    }
    world.active_camera = None;
    let camera = world.scene.create(NodeKind::Camera);
    world.active_camera = Some(camera);
    set_active_camera_perspective(world, FIELD_OF_VIEW_DEGREES)?;
    world.scene.add_child(scene_world, camera);
    world.scene.set_rendering_enable(camera, true);
    world.scene.set_active_camera(scene_world, Some(camera));

    let viewpoint_x = *java_array_3d_ref(
        &world.viewpoint_records,
        sublevel_id as i32,
        viewpoint_index as i32,
        level_record::VIEWPOINT_X as i32,
    )?;
    *java_array_mut(&mut world.camera_position, 0)? = viewpoint_x;
    let viewpoint_height = *java_array_3d_ref(
        &world.viewpoint_records,
        sublevel_id as i32,
        viewpoint_index as i32,
        level_record::VIEWPOINT_Y as i32,
    )?;
    *java_array_mut(&mut world.camera_position, 1)? = viewpoint_height;
    let viewpoint_z = *java_array_3d_ref(
        &world.viewpoint_records,
        sublevel_id as i32,
        viewpoint_index as i32,
        level_record::VIEWPOINT_Z as i32,
    )?;
    *java_array_mut(&mut world.camera_position, 2)? = viewpoint_z;

    let section = java_array_ref(&world.section_headers, sublevel_id as i32)?;
    let anchor_x = *java_array_ref(section, level_record::SECTION_ANCHOR_X as i32)?;
    let anchor_z = *java_array_ref(section, level_record::SECTION_ANCHOR_Z as i32)?;
    let sign = orientation_sign(
        difference_2d(viewpoint_x, viewpoint_z, viewpoint_x, viewpoint_z - 10.0),
        difference_2d(viewpoint_x, viewpoint_z, anchor_x, anchor_z),
    );
    world.base_camera_yaw_degrees =
        sign as i32 * f2i(compute_section_facing_yaw(world, sublevel_id as i32)?);
    let camera_x = *java_array_ref(&world.camera_position, 0)?;
    let camera_y = *java_array_ref(&world.camera_position, 1)?;
    let camera_z = *java_array_ref(&world.camera_position, 2)?;
    set_camera_position(world, camera_x, camera_y, camera_z)?;
    snapshot_camera_position(world)?;
    let camera = world.active_camera.ok_or(JavaError::NullPointer)?;
    world
        .scene
        .set_orientation(camera, world.base_camera_yaw_degrees as f32, 0.0, 1.0, 0.0);

    let mut scan: i8 = 0;
    while scan < *java_array_ref(&world.viewpoint_count_by_sublevel, sublevel_id as i32)? {
        world_updates::compute_connection_aim_bounds(world, scan, sublevel_id)?;
        scan = i2b(scan as i32 + 1);
    }

    let mut scan: i8 = 0;
    while scan < *java_array_ref(&world.enemy_count_by_sublevel, sublevel_id as i32)? {
        let stance = *java_array_ref(&world.enemy_movement_direction, scan as i32)?;
        world_updates::compute_enemy_aim_bounds(world, scan, sublevel_id, stance)?;
        scan = i2b(scan as i32 + 1);
    }

    let mut scan: i8 = 0;
    while scan < *java_array_ref(&world.interactive_count_by_sublevel, sublevel_id as i32)? {
        world_updates::compute_interactive_aim_bounds(world, scan, sublevel_id)?;
        scan = i2b(scan as i32 + 1);
    }
    Ok(())
}

/// `clampAimPitch(float)` -- a fixed +/-50 degree range.
pub fn clamp_aim_pitch(pitch_degrees: f32) -> f32 {
    if pitch_degrees >= 50.0 {
        return 50.0;
    }
    if pitch_degrees <= -50.0 {
        return -50.0;
    }
    pitch_degrees
}

/// `clampAimYaw(float)`.
///
/// The two bounds are **not** symmetric in how they are applied: the lower
/// limit is `-yawBoundSecond` and the upper is `+yawBoundFirst`, so a viewpoint
/// whose record carries different values can look further one way than the
/// other.
pub fn clamp_aim_yaw(world: &World, yaw_degrees: f32) -> JavaResult<f32> {
    let sublevel = java_array_ref(&world.viewpoint_records, world.current_sublevel_id as i32)?;
    let record = java_array_ref(sublevel, world.current_connection_index as i32)?;
    let min_yaw = *java_array_ref(record, level_record::VIEWPOINT_YAW_BOUND_FIRST as i32)?;
    let max_yaw = *java_array_ref(record, level_record::VIEWPOINT_YAW_BOUND_SECOND as i32)?;
    if yaw_degrees <= -max_yaw {
        return Ok(-max_yaw);
    }
    if yaw_degrees >= min_yaw {
        return Ok(min_yaw);
    }
    Ok(yaw_degrees)
}

/// `rotateAimLeft()`.
pub fn rotate_aim_left(world: &mut World, input: &InputState) -> JavaResult<()> {
    if world.aim_snap_active {
        return Ok(());
    }
    world.aim_yaw_degrees += if input.left_held_past_acceleration_threshold {
        8.0
    } else {
        2.0
    };
    world.aim_yaw_degrees = clamp_aim_yaw(world, world.aim_yaw_degrees)?;
    Ok(())
}

/// `rotateAimRight()`.
pub fn rotate_aim_right(world: &mut World, input: &InputState) -> JavaResult<()> {
    if world.aim_snap_active {
        return Ok(());
    }
    world.aim_yaw_degrees -= if input.right_held_past_acceleration_threshold {
        8.0
    } else {
        2.0
    };
    world.aim_yaw_degrees = clamp_aim_yaw(world, world.aim_yaw_degrees)?;
    Ok(())
}

/// `rotateAimUp()`.
pub fn rotate_aim_up(world: &mut World, input: &InputState) -> JavaResult<()> {
    if world.aim_snap_active {
        return Ok(());
    }
    world.aim_pitch_degrees += if input.up_held_past_acceleration_threshold {
        8.0
    } else {
        2.0
    };
    world.aim_pitch_degrees = clamp_aim_pitch(world.aim_pitch_degrees);
    Ok(())
}

/// `rotateAimDown()`.
///
/// **Asymmetric on purpose:** the accelerated step is `10.0`, where left,
/// right and up all use `8.0`. Looking down is faster than looking up.
pub fn rotate_aim_down(world: &mut World, input: &InputState) -> JavaResult<()> {
    if world.aim_snap_active {
        return Ok(());
    }
    world.aim_pitch_degrees -= if input.down_held_past_acceleration_threshold {
        10.0
    } else {
        2.0
    };
    world.aim_pitch_degrees = clamp_aim_pitch(world.aim_pitch_degrees);
    Ok(())
}

/// `applyCameraOrientation()`.
///
/// Sets the yaw outright and then *post*-rotates the pitch, so pitch is applied
/// in the camera's own frame after yawing.
pub fn apply_camera_orientation(world: &mut World) -> JavaResult<()> {
    let camera = world.active_camera.ok_or(JavaError::NullPointer)?;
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
    Ok(())
}

/// `applyCameraBob()`.
///
/// **Preserved defect.** The phase is `simulationTimeMillis & 1000`, not
/// `% 1000`. 1000 is `0b1111101000`, so the mask yields a sparse set of values
/// and never exceeds 1000 -- which makes the `> 1000` branch dead.
pub fn apply_camera_bob(world: &mut World) -> JavaResult<()> {
    let camera = world.active_camera.ok_or(JavaError::NullPointer)?;
    let bob_phase_millis = (world.simulation_time_millis as i32) & 1000;
    if bob_phase_millis > 1000 {
        // Dead: `x & 1000` can never exceed 1000.
        world
            .scene
            .post_rotate(camera, world.aim_pitch_degrees, 1.0, 0.0, 0.0);
    } else if bob_phase_millis <= 500 {
        world.scene.post_rotate(
            camera,
            world.aim_pitch_degrees + ((2.0 * bob_phase_millis as f32) / 1000.0),
            1.0,
            0.0,
            0.0,
        );
    } else {
        world.scene.post_rotate(
            camera,
            world.aim_pitch_degrees + ((2.0 * (1000 - bob_phase_millis) as f32) / 1000.0),
            1.0,
            0.0,
            0.0,
        );
    }
    Ok(())
}

/// `updateClocks()`.
///
/// The frame delta is clamped to 250 ms and floored at zero, so a long stall or
/// a clock that goes backwards cannot make the simulation jump. Real time
/// always advances; simulation time stops while paused.
pub fn update_clocks(world: &mut World, clock: &dyn stalker_platform::Clock) {
    // This read belongs inside Java's `updateClocks`, after `updateWorld` has
    // returned early for its three loading modes. Keeping it here preserves
    // both the owning method and the conditional platform-call count.
    let now_millis = clock.current_time_millis();
    world.frame_delta_millis = 250.min(lsub(now_millis, world.last_wall_clock_millis) as i32);
    if world.frame_delta_millis < 0 {
        world.frame_delta_millis = 0;
    }
    world.elapsed_real_time_millis = ladd(
        world.elapsed_real_time_millis,
        world.frame_delta_millis as i64,
    );
    world.last_wall_clock_millis = now_millis;
    if world.simulation_paused {
        return;
    }
    world.simulation_time_millis = ladd(
        world.simulation_time_millis,
        world.frame_delta_millis as i64,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use stalker_me::m3g::NodeKind;
    use stalker_platform::VirtualClock;

    fn world_with_bounds(first: f32, second: f32) -> World {
        let mut world = World::default();
        world.viewpoint_records[0][0][level_record::VIEWPOINT_YAW_BOUND_FIRST] = first;
        world.viewpoint_records[0][0][level_record::VIEWPOINT_YAW_BOUND_SECOND] = second;
        world
    }

    #[test]
    fn configuring_the_camera_runs_every_aim_bound_loop() {
        let mut world = World::default();
        let scene_world = world.scene_world.expect("World.<clinit> scene");
        let previous = world.scene.create(NodeKind::Camera);
        world.scene.add_child(scene_world, previous);
        world.scene.set_active_camera(scene_world, Some(previous));
        world.active_camera = Some(previous);

        world.current_sublevel_id = 0;
        world.current_connection_index = 0;
        world.section_headers[0][level_record::SECTION_ANCHOR_X] = 10.0;
        world.section_headers[0][level_record::SECTION_ANCHOR_Z] = 20.0;
        world.viewpoint_count_by_sublevel[0] = 2;
        world.viewpoint_records[0][0][level_record::VIEWPOINT_X] = 0.0;
        world.viewpoint_records[0][0][level_record::VIEWPOINT_Y] = 1.6;
        world.viewpoint_records[0][0][level_record::VIEWPOINT_Z] = 0.0;
        world.viewpoint_records[0][1][level_record::VIEWPOINT_X] = 3.0;
        world.viewpoint_records[0][1][level_record::VIEWPOINT_Y] = 2.0;
        world.viewpoint_records[0][1][level_record::VIEWPOINT_Z] = 4.0;
        world.viewpoint_destinations[0][1][0] = 1;

        world.enemy_count_by_sublevel[0] = 1;
        world.enemy_movement_direction[0] = 2;
        world.enemy_spawn_records[0][0][level_record::ENEMY_X] = 6.0;
        world.enemy_spawn_records[0][0][level_record::ENEMY_GROUND_Y] = 0.0;
        world.enemy_spawn_records[0][0][level_record::ENEMY_Z] = 8.0;

        world.interactive_count_by_sublevel[0] = 1;
        world.interactive_records[0][0][level_record::INTERACTIVE_X] = -3.0;
        world.interactive_records[0][0][level_record::INTERACTIVE_Y] = 0.0;
        world.interactive_records[0][0][level_record::INTERACTIVE_Z] = 7.0;

        const UNTOUCHED: f32 = 12_345.0;
        world.connection_yaw_degrees.fill(UNTOUCHED);
        world.enemy_yaw_degrees.fill(UNTOUCHED);
        world.interactive_yaw_degrees.fill(UNTOUCHED);

        configure_camera_and_aim_bounds(&mut world, 0, 0).expect("camera");
        let camera = world.active_camera.expect("published camera");

        assert_ne!(camera, previous);
        assert_eq!(world.scene.get(previous).parent, None);
        assert_eq!(world.scene.get(scene_world).active_camera, Some(camera));
        assert_eq!(world.camera_position, vec![0.0, 1.6, 0.0]);
        assert_eq!(world.saved_camera_position, world.camera_position);
        let node = world.scene.get(camera);
        assert_eq!(node.parent, Some(scene_world));
        assert_eq!(node.translation, [0.0, 1.6, 0.0]);
        assert_eq!(node.orientation_ops.len(), 1);
        let projection = node.projection.expect("setPerspective");
        assert_eq!(projection.field_of_view, FIELD_OF_VIEW_DEGREES);
        assert_eq!(projection.aspect_ratio, 176.0 / 208.0);
        assert_eq!(projection.near, NEAR_CLIP);
        assert_eq!(projection.far, FAR_CLIP);

        assert_ne!(world.connection_yaw_degrees[1], UNTOUCHED);
        assert_ne!(world.enemy_yaw_degrees[0], UNTOUCHED);
        assert_ne!(world.interactive_yaw_degrees[0], UNTOUCHED);
        assert!(world.connection_yaw_degrees[1].is_finite());
        assert!(world.enemy_yaw_degrees[0].is_finite());
        assert!(world.interactive_yaw_degrees[0].is_finite());
        assert!(!world.enemy_aim_uses_low_target, "viewpoint slot 2 stands");
    }

    #[test]
    fn pitch_clamps_at_fifty_degrees_either_way() {
        assert_eq!(clamp_aim_pitch(90.0), 50.0);
        assert_eq!(clamp_aim_pitch(-90.0), -50.0);
        assert_eq!(clamp_aim_pitch(12.5), 12.5);
    }

    #[test]
    fn yaw_bounds_are_applied_asymmetrically() {
        let state = world_with_bounds(30.0, 60.0);
        // Upper limit is +first, lower is -second.
        assert_eq!(clamp_aim_yaw(&state, 100.0).unwrap(), 30.0);
        assert_eq!(clamp_aim_yaw(&state, -100.0).unwrap(), -60.0);
    }

    #[test]
    fn looking_down_accelerates_faster_than_looking_up() {
        let mut input = InputState::new();
        input.up_held_past_acceleration_threshold = true;
        input.down_held_past_acceleration_threshold = true;

        let mut up = World::default();
        rotate_aim_up(&mut up, &input).unwrap();
        assert_eq!(up.aim_pitch_degrees, 8.0);

        let mut down = World::default();
        rotate_aim_down(&mut down, &input).unwrap();
        assert_eq!(down.aim_pitch_degrees, -10.0, "down uses 10, not 8");
    }

    #[test]
    fn an_active_aim_snap_blocks_every_rotation() {
        let input = InputState::new();
        let mut state = World {
            aim_snap_active: true,
            ..Default::default()
        };
        rotate_aim_left(&mut state, &input).unwrap();
        rotate_aim_right(&mut state, &input).unwrap();
        rotate_aim_up(&mut state, &input).unwrap();
        rotate_aim_down(&mut state, &input).unwrap();
        assert_eq!(state.aim_yaw_degrees, 0.0);
        assert_eq!(state.aim_pitch_degrees, 0.0);
    }

    #[test]
    fn the_frame_delta_is_clamped_and_floored() {
        let mut state = World::default();
        let clock = VirtualClock::new(16);

        update_clocks(&mut state, &clock);
        assert_eq!(state.frame_delta_millis, 16);
        assert_eq!(state.simulation_time_millis, 16);

        // A long stall clamps to 250.
        clock.set(16 + 5_000);
        update_clocks(&mut state, &clock);
        assert_eq!(state.frame_delta_millis, 250);
        assert_eq!(state.simulation_time_millis, 266);

        // A clock that goes backwards floors at zero.
        clock.set(0);
        update_clocks(&mut state, &clock);
        assert_eq!(state.frame_delta_millis, 0);
        assert_eq!(state.simulation_time_millis, 266);
    }

    #[test]
    fn pausing_stops_simulation_time_but_not_real_time() {
        let mut state = World {
            simulation_paused: true,
            ..Default::default()
        };
        update_clocks(&mut state, &VirtualClock::new(100));
        assert_eq!(state.elapsed_real_time_millis, 100);
        assert_eq!(state.simulation_time_millis, 0);
    }

    /// The `& 1000` mask, pinned. `x & 1000` never exceeds 1000, so the first
    /// branch of `applyCameraBob` is unreachable.
    #[test]
    fn the_camera_bob_mask_makes_its_first_branch_dead() {
        // The `> 1000` branch is statically unreachable, and clippy agrees:
        // asserting `time & 1000 <= 1000` trips `incompatible_bit_mask`,
        // because a mask can never exceed its operand.
        // And it is nothing like a modulo. 1000 is 0b011_1110_1000, so the
        // mask keeps only those bits of the input:
        //   1500 = 0b101_1101_1100  ->  1500 & 1000 == 456, while 1500 % 1000 == 500
        //   2000 = 0b111_1101_0000  ->  2000 & 1000 == 976, while 2000 % 1000 == 0
        assert_eq!(1500 & 1000, 456);
        assert_eq!(1500 % 1000, 500);
        assert_eq!(2000 & 1000, 960);
        assert_eq!(2000 % 1000, 0);

        // The masked phase takes only 64 distinct values -- one per subset of
        // the six set bits of 1000 -- so the bob is a coarse, non-monotonic
        // staircase rather than the smooth ramp a modulo would give.
        let distinct: std::collections::BTreeSet<i32> = (0..4000).map(|time| time & 1000).collect();
        assert_eq!(distinct.len(), 64);
        assert_eq!(*distinct.iter().next_back().unwrap(), 1000);
    }

    #[test]
    fn camera_orientation_applies_yaw_then_pitch() {
        let mut state = World {
            base_camera_yaw_degrees: 90,
            aim_yaw_degrees: 10.0,
            aim_pitch_degrees: 20.0,
            ..Default::default()
        };
        let camera = state.scene.create(NodeKind::Camera);
        state
            .scene
            .add_child(crate::world_state::SCENE_WORLD_NODE, camera);
        state.active_camera = Some(camera);
        apply_camera_orientation(&mut state).unwrap();
        let with_pitch = state.scene.get(camera).orientation;

        // Without the pitch post-rotation the orientation differs, so the
        // second call is observable.
        state.scene.set_orientation(camera, 100.0, 0.0, 1.0, 0.0);
        assert_ne!(state.scene.get(camera).orientation, with_pitch);
    }
}
