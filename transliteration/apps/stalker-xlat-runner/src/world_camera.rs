//! Native-host bridges for the transliterated World camera and proximity path.
//!
//! Camera construction and all three load-time aim-bound loops now live in
//! `stalker_game_xlat::world_camera`; this module retains only host rendering
//! matrices and live-frame operations that need platform or HUD state.

use stalker_game_xlat::world_state::World;
use stalker_game_xlat::world_updates;
use stalker_me::m3g::{Graphics3D, Transform};

use stalker_game_xlat::level_limits::level_record;
pub use stalker_game_xlat::world_camera::{FAR_CLIP, NEAR_CLIP};

/// What the two per-frame proximity scans answered.
///
/// `Hud.render` dispatches on these: the interaction ring when either scan
/// found something, the lock icon when `interactionLockVisible`, and the combat
/// crosshair otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Proximity {
    pub nearby_dialogue_trigger: bool,
    pub nearby_usable_connection: bool,
    /// `Hud.interactionLockVisible`, which `updateNearbyConnections` writes.
    pub interaction_lock_visible: bool,
}

/// `advanceWorldMode`'s `PLAYING` arm, in its own order.
///
/// ```text
/// updateSublevelCleared();
/// updateEnemyVisibility();        // tail-calls updateEnemyRuntime
/// updateActiveEnemyAimBounds();
/// updateNearbyConnections();
/// updateNearbyInteractives();
/// ```
///
/// The order is load-bearing: `updateEnemyVisibility` is the only writer of
/// `visibleUndefeatedEnemyCount`, and **both** proximity updates return early
/// while it is non-zero in an uncleared section. That is the rule that you may
/// not use a connection or talk to anyone mid-fight; with the enemy half absent
/// the count stayed at zero and the port offered the interaction ring where the
/// device shows the crosshair.
pub fn update_proximity(
    world: &mut World,
    hud: &mut stalker_game_xlat::hud::HudRuntime,
    platform: &mut stalker_game_xlat::platform_util::PlatformUtilState,
    game_state: &mut stalker_game_xlat::game_state::GameState,
) -> stalker_jvm::JavaResult<Proximity> {
    world_updates::update_sublevel_cleared(world);
    // `updateEnemyVisibility` and the `updateEnemyRuntime` it tail-calls run
    // against the live scene graph, so they take `World` itself; their outputs
    // -- `visibleUndefeatedEnemyCount`, `enemyVisibleAtCurrentViewpoint` and
    // `activeEnemyIndex` -- are read by everything below.
    stalker_game_xlat::enemy_runtime::update_enemy_visibility(world, platform, game_state)?;
    world_updates::update_active_enemy_aim_bounds(world);
    world_updates::update_nearby_connections(world, &mut hud.state);
    world_updates::update_nearby_interactives(world);
    // `Hud.render`'s own order: the dialogue scan first, and `||` is lazy, so a
    // trigger in front of you means the connection scan never runs and
    // `nearbySublevelConnectionIndex` keeps its previous value.
    let nearby_dialogue_trigger = world_updates::find_nearby_dialogue_trigger(world)?;
    let nearby_usable_connection = !nearby_dialogue_trigger
        && world_updates::find_nearby_usable_sublevel_connection(world, game_state);

    Ok(Proximity {
        nearby_dialogue_trigger,
        nearby_usable_connection,
        interaction_lock_visible: hud.state.interaction_lock_visible,
    })
}

/// The aim limits the current viewpoint's record carries.
///
/// Applied asymmetrically by `clampAimYaw`: the upper limit is `+first` and the
/// lower is `-second`, so a viewpoint can look further one way than the other.
pub fn aim_bounds(world: &World, sublevel_id: i8, viewpoint_index: i8) -> Option<(f32, f32)> {
    let record = world
        .viewpoint_records
        .get(sublevel_id.max(0) as usize)?
        .get(viewpoint_index.max(0) as usize)?;
    Some((
        record[level_record::VIEWPOINT_YAW_BOUND_FIRST],
        record[level_record::VIEWPOINT_YAW_BOUND_SECOND],
    ))
}

/// `Graphics3D.render(World)`'s view-projection, for the active camera.
///
/// The view matrix is the inverse of the camera's world transform and the
/// projection is the one `setPerspective` stored, so this is the same chain
/// `Graphics3D::render` builds -- taken as a matrix because the world walk
/// multiplies it by each node's own transform itself.
pub fn view_projection(world: &World) -> Option<Transform> {
    let scene_world = world.scene_world?;
    let camera = world.active_camera?;
    let projection = world.scene.get(camera).projection?;
    let camera_world = world.scene.transform_to(camera, scene_world).ok()?;
    let view = camera_world.invert()?;
    Some(Graphics3D::projection_matrix(&projection).multiply(&view))
}

/// `updateCameraAndEndingCutscene`'s gameplay arm: yaw outright, then pitch.
///
/// `setOrientation` replaces the orientation and `postRotate` composes onto it,
/// so pitch is applied in the camera's own frame *after* yawing. Swapping them
/// tilts the world instead of the head.
pub fn apply_aim(world: &mut World) -> stalker_jvm::JavaResult<()> {
    stalker_game_xlat::world_camera::apply_camera_orientation(world)
}

#[cfg(test)]
mod tests {
    use super::*;
    use stalker_game_xlat::level_limits as limits;

    /// A world with one section, one viewpoint, and a scene world to hang the
    /// camera off.
    fn world_at(position: [f32; 3], anchor: (f32, f32)) -> World {
        let mut world = World::default();
        world.section_headers[0][level_record::SECTION_ANCHOR_X] = anchor.0;
        world.section_headers[0][level_record::SECTION_ANCHOR_Z] = anchor.1;
        world.viewpoint_records[0][0][level_record::VIEWPOINT_X] = position[0];
        world.viewpoint_records[0][0][level_record::VIEWPOINT_Y] = position[1];
        world.viewpoint_records[0][0][level_record::VIEWPOINT_Z] = position[2];
        world.viewpoint_records[0][0][level_record::VIEWPOINT_YAW_BOUND_FIRST] = 30.0;
        world.viewpoint_records[0][0][level_record::VIEWPOINT_YAW_BOUND_SECOND] = 60.0;
        world.viewpoint_count_by_sublevel[0] = 1;
        world
    }

    fn configure_camera(
        world: &mut World,
        _canvas_width: u32,
        _canvas_height: u32,
        sublevel_id: i8,
        viewpoint_index: i8,
    ) -> Option<stalker_me::m3g::NodeId> {
        stalker_game_xlat::world_camera::configure_camera_and_aim_bounds(
            world,
            sublevel_id,
            viewpoint_index,
        )
        .ok()?;
        world.active_camera
    }

    /// The enemy runtime runs inside the frame's `PLAYING` arm, and its output
    /// is what pins the player during a fight.
    ///
    /// `updateEnemyVisibility` is the only writer of
    /// `visibleUndefeatedEnemyCount`, and **both** proximity scans return early
    /// while it is non-zero in an uncleared section. Skipping the enemy half --
    /// which this host used to do -- leaves the count at zero forever, so a
    /// section full of live enemies still offers the interaction ring and still
    /// lets `tryEnterSublevelConnection` walk out of the fight.
    #[test]
    fn the_enemy_runtime_runs_and_pins_the_player_during_a_fight() {
        /// A section with a usable connection dead ahead and `enemies` live
        /// enemies standing at the player's own viewpoint.
        fn section(enemies: i8) -> World {
            let mut world = world_at([0.0, 1.6, 0.0], (0.0, -10.0));
            world.viewpoint_count_by_sublevel[0] = 2;
            world.connection_needs_no_item[1] = true;
            world.connection_yaw_degrees[1] = 0.0;
            world.connection_min_pitch_degrees[1] = -10.0;
            world.connection_max_pitch_degrees[1] = 10.0;
            // The aim is inside the window, and the flag starts *false*: only
            // `updateNearbyConnections` can set it, and only if it runs.
            world.connection_inside_aim_bounds[1] = false;
            world.enemy_count_by_sublevel[0] = enemies;
            world.muzzle_flash_sprite =
                Some(world.scene.create(stalker_me::m3g::NodeKind::Sprite3D));
            for index in 0..enemies as usize {
                // A parsed enemy is initialized with a concrete character
                // group before the PLAYING dispatcher reaches visibility.
                let group = world.scene.create(stalker_me::m3g::NodeKind::Group);
                world.enemy_model_groups[index] = Some(group);
                world.enemy_spawn_records[0][index][level_record::ENEMY_CONNECTION_INDEX] = 1.0;
                // Every stance column non-zero, so whichever the roll picks may
                // act.
                for column in 9..13 {
                    world.enemy_spawn_records[0][index][column] = 1.0;
                }
            }
            world.enemy_movement_cycle_millis = 2_000;
            world.current_connection_index = 0;
            world
        }
        let run = |world: &mut World| {
            let mut hud = stalker_game_xlat::hud::HudRuntime::default();
            let mut platform = stalker_game_xlat::platform_util::PlatformUtilState::new(
                &stalker_platform::VirtualClock::new(0),
            );
            let mut game_state = stalker_game_xlat::game_state::GameState::new();
            game_state.fields.damage_applied_for_current_enemy_action = true;
            update_proximity(world, &mut hud, &mut platform, &mut game_state).unwrap()
        };

        // Control: an empty section clears itself, so the connection is offered.
        let mut empty = section(0);
        let proximity = run(&mut empty);
        assert_eq!(empty.visible_undefeated_enemy_count, 0);
        assert!(
            proximity.nearby_usable_connection,
            "an empty section must offer the connection"
        );
        assert!(empty.connection_inside_aim_bounds[1]);

        // One live enemy: the runtime promotes it, the count is one, and both
        // proximity updates return before touching their flags.
        let mut fight = section(1);
        let proximity = run(&mut fight);
        assert_eq!(
            fight.visible_undefeated_enemy_count, 1,
            "updateEnemyVisibility did not run"
        );
        assert_eq!(fight.active_enemy_index, 0, "and nothing was promoted");
        assert!(
            !fight.connection_inside_aim_bounds[1],
            "updateNearbyConnections ran during a fight"
        );
        assert!(
            !proximity.nearby_usable_connection,
            "the connection is offered mid-fight"
        );
    }

    /// The camera lands at the viewpoint's recorded position, is the world's
    /// active camera, and carries a usable projection.
    #[test]
    fn the_camera_lands_on_the_viewpoint() {
        let mut world = world_at([12.0, 1.6, -34.0], (0.0, 0.0));
        let camera = configure_camera(&mut world, 176, 208, 0, 0).expect("it installs");

        assert_eq!(world.active_camera, Some(camera));
        assert_eq!(
            world.scene.get(world.scene_world.unwrap()).active_camera,
            Some(camera)
        );
        assert_eq!(world.scene.get(camera).translation, [12.0, 1.6, -34.0]);
        assert_eq!(world.camera_position, vec![12.0, 1.6, -34.0]);
        assert_eq!(
            world.saved_camera_position, world.camera_position,
            "the snapshot ran"
        );

        let projection = world.scene.get(camera).projection.expect("a projection");
        assert_eq!(projection.field_of_view, 50.0);
        assert_eq!(projection.near, 0.1);
        assert_eq!(projection.far, 10000.0);
        // 176/208 in float. An int/int aspect would be 0 and `setPerspective`
        // would have rejected the whole call.
        assert!((projection.aspect_ratio - 176.0 / 208.0).abs() < 1e-6);
        assert!(projection.aspect_ratio > 0.0);
    }

    /// Reconfiguring unlinks the previous camera rather than leaving two in
    /// the graph, which is what `removeChild` before the `new Camera()` does.
    #[test]
    fn reconfiguring_replaces_the_camera() {
        let mut world = world_at([0.0, 1.6, 0.0], (5.0, 5.0));
        let first = configure_camera(&mut world, 176, 208, 0, 0).expect("installs");
        let second = configure_camera(&mut world, 176, 208, 0, 0).expect("installs again");
        assert_ne!(first, second);
        let children = world.scene.get(world.scene_world.unwrap()).children.clone();
        assert!(children.contains(&second));
        assert!(!children.contains(&first), "the old camera was unlinked");
    }

    /// The base yaw takes its sign from which side of the section anchor the
    /// viewpoint faces, and the two sides differ.
    #[test]
    fn the_base_yaw_turns_toward_the_section_anchor() {
        let mut left = world_at([0.0, 1.6, 0.0], (-10.0, -10.0));
        configure_camera(&mut left, 176, 208, 0, 0).expect("installs");
        let mut right = world_at([0.0, 1.6, 0.0], (10.0, -10.0));
        configure_camera(&mut right, 176, 208, 0, 0).expect("installs");

        assert_eq!(
            left.base_camera_yaw_degrees, -right.base_camera_yaw_degrees,
            "mirrored anchors give mirrored yaw"
        );
        assert_ne!(left.base_camera_yaw_degrees, 0);
        // And the camera's orientation actually took it.
        let camera = left.active_camera.unwrap();
        assert_ne!(left.scene.get(camera).orientation, [0.0, 0.0, 0.0, 1.0]);
    }

    /// The facing yaw is truncated to a whole number of degrees before the
    /// sign multiplies it, so the base yaw is an integer.
    #[test]
    fn the_facing_yaw_is_truncated_before_the_sign() {
        let mut world = world_at([0.0, 1.6, 0.0], (3.0, -7.0));
        let raw = stalker_game_xlat::world_camera::compute_section_facing_yaw(&world, 0)
            .expect("section yaw");
        assert!(
            raw.fract() != 0.0,
            "the fixture must have a fraction: {raw}"
        );
        configure_camera(&mut world, 176, 208, 0, 0).expect("installs");
        assert_eq!(
            world.base_camera_yaw_degrees.unsigned_abs() as i32,
            raw as i32
        );
    }

    /// A camera looking down -Z puts a point in front of it on the far side of
    /// the near plane with a positive `w`, and one behind it with a negative
    /// one. Without this the whole level projects inside out.
    #[test]
    fn the_view_projection_faces_the_camera_forward() {
        let mut world = world_at([0.0, 0.0, 0.0], (0.0, -10.0));
        // Anchor straight ahead along -Z, so the base yaw is zero and the
        // camera looks down -Z unrotated.
        configure_camera(&mut world, 176, 208, 0, 0).expect("installs");
        assert_eq!(world.base_camera_yaw_degrees, 0);

        let matrix = view_projection(&world).expect("a view projection");
        let ahead = matrix.transform_point([0.0, 0.0, -10.0, 1.0]);
        let behind = matrix.transform_point([0.0, 0.0, 10.0, 1.0]);
        assert!(ahead[3] > 0.0, "a point ahead is in front of the eye");
        assert!(behind[3] < 0.0, "and one behind is behind it");
        // It projects near the middle of the screen rather than off to a side.
        assert!((ahead[0] / ahead[3]).abs() < 1e-5);
        assert!((ahead[1] / ahead[3]).abs() < 1e-5);
    }

    /// Aim yaw and pitch reach the camera, and the two are distinguishable.
    #[test]
    fn the_aim_reaches_the_camera() {
        let mut world = world_at([0.0, 1.6, 0.0], (0.0, -10.0));
        configure_camera(&mut world, 176, 208, 0, 0).expect("installs");
        let camera = world.active_camera.unwrap();
        let resting = world.scene.get(camera).orientation;

        world.aim_yaw_degrees = 20.0;
        apply_aim(&mut world).unwrap();
        let yawed = world.scene.get(camera).orientation;
        assert_ne!(yawed, resting);

        world.aim_pitch_degrees = -15.0;
        apply_aim(&mut world).unwrap();
        assert_ne!(world.scene.get(camera).orientation, yawed, "pitch composed");
    }

    /// The aim bounds come off the viewpoint record, asymmetrically.
    #[test]
    fn the_aim_bounds_come_from_the_viewpoint_record() {
        let world = world_at([0.0, 1.6, 0.0], (0.0, -10.0));
        assert_eq!(aim_bounds(&world, 0, 0), Some((30.0, 60.0)));
        assert_eq!(
            aim_bounds(&world, 0, limits::MAX_VIEWPOINTS_PER_SECTION as i8),
            None
        );
    }
}
