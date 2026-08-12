//! `World`'s per-frame gameplay updates, transliterated.
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
//!
//! These are the halves of `advanceWorldMode`'s `PLAYING` arm that work on
//! level *data* rather than 3D geometry: radiation, clear state, and the aim
//! tests for connections and interactives.

use stalker_jvm::math::{f2i, iadd, idiv, imul, irem, isub, lsub};
use stalker_jvm::{java_array_3d_ref, java_array_mut, java_array_ref, JavaResult};

use crate::game_state::GameState;
use crate::gameplay_input::GameplayInputEffect;
use crate::hud::HudState;
use crate::level_limits::{level_record, viewpoint_slot};
use crate::world_state::World;

/// `radiationTickDue()`.
///
/// **A query that mutates.** Asking whether a tick is due also *records* it,
/// so calling this twice in a frame would consume the tick. It is called from
/// exactly one place.
///
/// The comparison truncates the `long` clock to `int` before subtracting.
pub fn radiation_tick_due(world: &mut World) -> bool {
    if isub(
        world.simulation_time_millis as i32,
        world.last_radiation_tick_millis,
    ) < 1000
    {
        return false;
    }
    world.last_radiation_tick_millis = world.simulation_time_millis as i32;
    true
}

/// `applyRadiationDamageTick()`.
///
/// **The defence average is integer-divided before it is applied**, so an
/// anomaly/radiation pair of 51 and 50 averages to 50, not 50.5 -- half a point
/// of mitigation is dropped before the percentage is even taken. Then the
/// mitigation itself divides by 100, truncating again.
///
/// A hot section (class above zero) does 7 raw damage, any other radioactive
/// section 4.
pub fn apply_radiation_damage_tick(
    world: &mut World,
    state: &mut GameState,
    hud: &mut HudState,
    effects: &mut Vec<GameplayInputEffect>,
) -> JavaResult<()> {
    if state.fields.anti_radiation_protection_active {
        return Ok(());
    }
    let sublevel = world.current_sublevel_id as i32;
    let radiation_class = *java_array_ref(&world.section_link_target_or_radiation_class, sublevel)?;
    let raw_damage = if radiation_class > 0 { 7 } else { 4 };
    world.radiation_damage_active = true;
    let average_defense = idiv(
        iadd(
            state.fields.anomaly_defense_percent as i32,
            state.fields.radiation_defense_percent as i32,
        ),
        2,
    )
    .expect("constant divisor");
    let mitigated = idiv(imul(raw_damage, average_defense), 100).expect("constant divisor");
    crate::combat::apply_damage(state, world, hud, effects, isub(raw_damage, mitigated));
    Ok(())
}

/// `updateRadiationDamage()`.
///
/// Protection drains by the **frame delta**, so it is real time rather than
/// ticks; when it runs out it switches off and refills to 20000, ready for the
/// next anti-radiation item.
pub fn update_radiation_damage(
    world: &mut World,
    state: &mut GameState,
    hud: &mut HudState,
    effects: &mut Vec<GameplayInputEffect>,
) -> JavaResult<()> {
    if state.fields.anti_radiation_protection_active {
        state.fields.anti_radiation_protection_remaining = isub(
            state.fields.anti_radiation_protection_remaining,
            world.frame_delta_millis,
        );
        if state.fields.anti_radiation_protection_remaining <= 0 {
            state.fields.anti_radiation_protection_active = false;
            state.fields.anti_radiation_protection_remaining = 20_000;
        }
    }
    let sublevel = world.current_sublevel_id as i32;
    let radiation_class = *java_array_ref(&world.section_link_target_or_radiation_class, sublevel)?;
    if radiation_class == -1 {
        clear_radiation_damage(world);
    } else if radiation_tick_due(world) {
        apply_radiation_damage_tick(world, state, hud, effects)?;
    } else if lsub(
        world.simulation_time_millis,
        world.last_radiation_tick_millis as i64,
    ) >= 500
    {
        // Half a second after the last tick the damage flash clears, so the
        // overlay shows for 500 of every 1000 ms in a radioactive section.
        clear_radiation_damage(world);
    }
    Ok(())
}

/// `clearRadiationDamage()`.
pub fn clear_radiation_damage(world: &mut World) {
    world.radiation_damage_active = false;
}

/// `updateSublevelCleared()`.
///
/// The first assignment is **redundant**: when the enemy count is zero the
/// loop body never runs, the tally stays zero, and `0 == 0` recomputes the same
/// `true`. Kept because the original writes it.
pub fn update_sublevel_cleared(world: &mut World) {
    let sublevel = world.current_sublevel_id as usize;
    let location = world.current_location_id as usize;
    let enemy_count = world.enemy_count_by_sublevel[sublevel] as i32;
    if enemy_count == 0 {
        world.sublevel_cleared_by_location[location][sublevel] = true;
    }
    let mut defeated: i8 = 0;
    for reward_index in 0..enemy_count as usize {
        if world.enemy_defeated_by_sublevel[sublevel][reward_index] {
            defeated = defeated.wrapping_add(1);
        }
    }
    world.sublevel_cleared_by_location[location][sublevel] = defeated as i32 == enemy_count;
}

/// `updateNearbyConnections()`.
///
/// Both this and `updateNearbyInteractives` **return early while an undefeated
/// enemy is visible in an uncleared sublevel**, so you cannot walk out of a
/// fight or use anything mid-combat.
///
/// The yaw window is **+/-10 degrees**, and the comparison is against an `int`
/// cast of the stored yaw -- unlike interactives, which compare in `float`.
/// The loop bound is `viewpointCountBySublevel`, not a connection count.
///
/// `interactionLockVisible` is assigned inside the loop, so the **last**
/// matching connection wins rather than the first.
pub fn update_nearby_connections(world: &mut World, hud: &mut HudState) {
    hud.interaction_lock_visible = false;
    let location = world.current_location_id as usize;
    let sublevel = world.current_sublevel_id as usize;
    if !world.sublevel_cleared_by_location[location][sublevel]
        && world.visible_undefeated_enemy_count != 0
    {
        return;
    }
    let mut scan: i8 = 0;
    while scan < world.viewpoint_count_by_sublevel[sublevel] {
        let index = scan as usize;
        // `(int)` on a float truncates toward zero.
        let yaw = world.connection_yaw_degrees[index] as i32;
        if world.aim_yaw_degrees <= (yaw - 10) as f32
            || world.aim_yaw_degrees >= (yaw + 10) as f32
            || world.aim_pitch_degrees < world.connection_min_pitch_degrees[index]
            || world.aim_pitch_degrees > world.connection_max_pitch_degrees[index]
        {
            world.connection_inside_aim_bounds[index] = false;
        } else {
            world.connection_inside_aim_bounds[index] = true;
            hud.interaction_lock_visible = !world.connection_needs_no_item[index];
        }
        scan = scan.wrapping_add(1);
    }
}

/// `updateNearbyInteractives()`.
///
/// The same shape, with a **+/-5.0 float** window and no lock-icon side effect.
pub fn update_nearby_interactives(world: &mut World) {
    let location = world.current_location_id as usize;
    let sublevel = world.current_sublevel_id as usize;
    if !world.sublevel_cleared_by_location[location][sublevel]
        && world.visible_undefeated_enemy_count != 0
    {
        return;
    }
    let mut scan: i8 = 0;
    while scan < world.interactive_count_by_sublevel[sublevel] {
        let index = scan as usize;
        let yaw = world.interactive_yaw_degrees[index];
        world.interactive_inside_aim_bounds[index] = !(world.aim_yaw_degrees <= yaw - 5.0
            || world.aim_yaw_degrees >= yaw + 5.0
            || world.aim_pitch_degrees < world.interactive_min_pitch_degrees[index]
            || world.aim_pitch_degrees > world.interactive_max_pitch_degrees[index]);
        scan = scan.wrapping_add(1);
    }
}

/// `DialogueTriggerCode.NONE` -- the entity is inert.
pub const DIALOGUE_TRIGGER_NONE: i16 = 0;

/// `getDialogueTriggerCode(byte)`.
///
/// A `(short)` cast of a `float` column: Java narrows toward zero to `int` and
/// then truncates to sixteen bits, so a stored 65536.0 reads as 0. Written out
/// rather than shortened to `as i16`, which saturates instead.
pub fn get_dialogue_trigger_code(world: &World, interactive_index: i8) -> JavaResult<i16> {
    Ok(f2i(*java_array_3d_ref(
        &world.interactive_records,
        world.current_sublevel_id as i32,
        interactive_index as i32,
        level_record::INTERACTIVE_TRIGGER_CODE as i32,
    )?) as i16)
}

/// `setDialogueTriggerCode(byte, short)`.
///
/// Writes the trigger code back into the level's own `interactiveRecords` row,
/// so a spent interaction is spent for the rest of the section's life -- the
/// level table is the storage, not a parallel flag array. `DialogueTriggerCode.NONE`
/// is what every consumed pickup, merchant and dialogue writes here.
///
/// The array is `float[][][]`, so the `short` widens on the way in exactly as
/// [`get_dialogue_trigger_code`]'s `(short)` narrows on the way out.
pub fn set_dialogue_trigger_code(
    world: &mut World,
    interactive_index: i8,
    trigger_code: i16,
) -> JavaResult<()> {
    *stalker_jvm::java_array_3d_mut(
        &mut world.interactive_records,
        world.current_sublevel_id as i32,
        interactive_index as i32,
        level_record::INTERACTIVE_TRIGGER_CODE as i32,
    )? = trigger_code as f32;
    Ok(())
}

/// `findNearbyUsableSublevelConnection()`.
///
/// **A query that writes.** Accepting a connection records it in
/// `nearbySublevelConnectionIndex`, which is what `GameState`'s fire button
/// then acts on, so the scan is the selection as well as the test.
///
/// It returns the **first** connection that is not the one you are standing on,
/// is inside the aim window, and is either unlocked or unlocked *for you* --
/// `connectionNeedsNoItem` short-circuits before the quest-item search, so a
/// free connection never touches `questItemIds`.
///
/// The loop bound is `viewpointCountBySublevel`, and `connectionInsideAimBounds`
/// is whatever [`update_nearby_connections`] left this frame; calling this
/// without that having run reports every connection out of bounds.
pub fn find_nearby_usable_sublevel_connection(world: &mut World, game_state: &GameState) -> bool {
    let sublevel = world.current_sublevel_id as usize;
    let mut scan: i8 = 0;
    loop {
        let connection_index = scan;
        if connection_index >= world.viewpoint_count_by_sublevel[sublevel] {
            return false;
        }
        let index = connection_index as usize;
        if connection_index != world.current_connection_index
            && world.connection_inside_aim_bounds[index]
            && (world.connection_needs_no_item[index]
                || crate::inventory::contains_item_id(
                    world.viewpoint_required_item_ids[sublevel][index] as i32,
                    &game_state.fields.quest_item_ids,
                ))
        {
            world.nearby_sublevel_connection_index = connection_index;
            return true;
        }
        scan = (connection_index as i32 + 1) as i8;
    }
}

/// `findNearbyDialogueTrigger()`.
///
/// The same shape, with no "not the one you are standing on" clause and no item
/// check: an interactive counts if it is inside the aim window and its stored
/// trigger code is not `DialogueTriggerCode.NONE`. Accepting one records it in
/// `nearbyDialogueTriggerIndex`, which `Hud.drawAimReticleAndTargetName` reads
/// back to name the speaker.
///
/// The scan reads the trigger column directly from `World.interactiveRecords`.
pub fn find_nearby_dialogue_trigger(world: &mut World) -> JavaResult<bool> {
    let mut scan: i8 = 0;
    loop {
        let interactive_index = scan;
        if interactive_index
            >= *java_array_ref(
                &world.interactive_count_by_sublevel,
                world.current_sublevel_id as i32,
            )?
        {
            return Ok(false);
        }
        if *java_array_ref(
            &world.interactive_inside_aim_bounds,
            interactive_index as i32,
        )? && get_dialogue_trigger_code(world, interactive_index)? != DIALOGUE_TRIGGER_NONE
        {
            world.nearby_dialogue_trigger_index = interactive_index;
            return Ok(true);
        }
        scan = (interactive_index as i32 + 1) as i8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> World {
        World {
            section_link_target_or_radiation_class: vec![-1i8, 0, 1, 5],
            enemy_count_by_sublevel: vec![0i8, 2, 3, 1],
            enemy_defeated_by_sublevel: vec![
                vec![],
                vec![false, false],
                vec![true, true, true],
                vec![false],
            ],
            viewpoint_count_by_sublevel: vec![0i8, 2, 2, 1],
            connection_yaw_degrees: vec![0.0, 45.0, -30.0],
            connection_min_pitch_degrees: vec![-20.0, -20.0, -20.0],
            connection_max_pitch_degrees: vec![20.0, 20.0, 20.0],
            connection_needs_no_item: vec![true, false, true],
            viewpoint_required_item_ids: vec![vec![0i16; 4]; 4],
            interactive_count_by_sublevel: vec![0i8, 1, 2, 0],
            interactive_yaw_degrees: vec![0.0, 60.0],
            interactive_min_pitch_degrees: vec![-15.0, -15.0],
            interactive_max_pitch_degrees: vec![15.0, 15.0],
            ..Default::default()
        }
    }

    fn state(sublevel: usize) -> World {
        let mut world = data();
        world.current_sublevel_id = sublevel as i8;
        world.sublevel_cleared_by_location = vec![vec![false; 4]];
        world.connection_inside_aim_bounds = vec![false; 4];
        world.interactive_inside_aim_bounds = vec![false; 4];
        world
    }

    fn update_connections(world: &mut World) -> HudState {
        let mut hud = HudState::default();
        update_nearby_connections(world, &mut hud);
        hud
    }

    fn radiation_world(sublevel: i8) -> World {
        World {
            current_sublevel_id: sublevel,
            section_link_target_or_radiation_class: data().section_link_target_or_radiation_class,
            ..Default::default()
        }
    }

    fn radiation_tick_damage(world: &mut World, player: &mut GameState) -> i32 {
        let health = player.current_health;
        apply_radiation_damage_tick(world, player, &mut HudState::default(), &mut Vec::new())
            .unwrap();
        health as i32 - player.current_health as i32
    }

    /// A tick is only due once per second, and asking consumes it.
    #[test]
    fn asking_whether_a_tick_is_due_consumes_it() {
        let mut world = radiation_world(1);
        world.simulation_time_millis = 1000;
        assert!(radiation_tick_due(&mut world));
        assert_eq!(world.last_radiation_tick_millis, 1000);
        assert!(!radiation_tick_due(&mut world), "already consumed");

        world.simulation_time_millis = 1999;
        assert!(!radiation_tick_due(&mut world));
        world.simulation_time_millis = 2000;
        assert!(radiation_tick_due(&mut world));
    }

    /// A section of -1 is inert; class 0 does 4 damage, above zero does 7.
    #[test]
    fn the_radiation_class_selects_the_raw_damage() {
        for (sublevel, expected) in [(1usize, 4i32), (2, 7), (3, 7)] {
            let mut world = radiation_world(sublevel as i8);
            let mut player = GameState::default();
            assert_eq!(
                radiation_tick_damage(&mut world, &mut player),
                expected,
                "sublevel {sublevel}"
            );
            assert!(world.radiation_damage_active);
        }
    }

    /// The defence average truncates before it is applied.
    #[test]
    fn the_defence_average_truncates_before_mitigating() {
        // 51 and 50 average to 50, not 50.5.
        let mut player = GameState::default();
        player.fields.anomaly_defense_percent = 51;
        player.fields.radiation_defense_percent = 50;
        let mut world = radiation_world(2);
        // 7 - (7 * 50) / 100 = 7 - 3 = 4.
        assert_eq!(radiation_tick_damage(&mut world, &mut player), 4);

        // And 100/100 still leaves nothing, because 7 - 7 = 0.
        let mut full = GameState::default();
        full.fields.anomaly_defense_percent = 100;
        full.fields.radiation_defense_percent = 100;
        let mut world = radiation_world(2);
        assert_eq!(radiation_tick_damage(&mut world, &mut full), 0);
    }

    /// Active protection blocks the tick entirely.
    #[test]
    fn protection_blocks_the_damage_tick() {
        let mut player = GameState::default();
        player.fields.anti_radiation_protection_active = true;
        let mut world = radiation_world(2);
        assert_eq!(radiation_tick_damage(&mut world, &mut player), 0);
        assert!(!world.radiation_damage_active);
    }

    /// Protection drains by real time and refills when it runs out.
    #[test]
    fn protection_drains_by_the_frame_delta_and_refills() {
        let mut player = GameState::default();
        player.fields.anti_radiation_protection_active = true;
        player.fields.anti_radiation_protection_remaining = 300;
        let mut world = radiation_world(0);
        world.frame_delta_millis = 100;

        update_radiation_damage(
            &mut world,
            &mut player,
            &mut HudState::default(),
            &mut Vec::new(),
        )
        .unwrap();
        assert_eq!(player.fields.anti_radiation_protection_remaining, 200);
        assert!(player.fields.anti_radiation_protection_active);

        world.frame_delta_millis = 250;
        update_radiation_damage(
            &mut world,
            &mut player,
            &mut HudState::default(),
            &mut Vec::new(),
        )
        .unwrap();
        assert!(!player.fields.anti_radiation_protection_active);
        assert_eq!(player.fields.anti_radiation_protection_remaining, 20_000);
    }

    /// A -1 section clears the damage flag outright.
    #[test]
    fn a_clean_section_clears_the_damage_flag() {
        let mut world = radiation_world(0);
        world.radiation_damage_active = true;
        let mut player = GameState::default();
        update_radiation_damage(
            &mut world,
            &mut player,
            &mut HudState::default(),
            &mut Vec::new(),
        )
        .unwrap();
        assert!(!world.radiation_damage_active);
    }

    /// The redundant first assignment agrees with the recomputation.
    #[test]
    fn an_empty_sublevel_is_cleared_either_way() {
        let mut world = state(0);
        update_sublevel_cleared(&mut world);
        assert!(world.sublevel_cleared_by_location[0][0]);

        // Fully defeated.
        let mut world = state(2);
        update_sublevel_cleared(&mut world);
        assert!(world.sublevel_cleared_by_location[0][2]);

        // Partly defeated is not cleared.
        let mut world = state(1);
        update_sublevel_cleared(&mut world);
        assert!(!world.sublevel_cleared_by_location[0][1]);
    }

    /// Combat blocks both aim scans.
    #[test]
    fn a_live_enemy_blocks_both_scans() {
        let mut world = state(1);
        world.visible_undefeated_enemy_count = 1;
        world.connection_inside_aim_bounds[0] = true;
        world.interactive_inside_aim_bounds[0] = true;

        let hud = update_connections(&mut world);
        assert!(!hud.interaction_lock_visible, "cleared before the guard");
        assert!(world.connection_inside_aim_bounds[0], "scan never ran");

        update_nearby_interactives(&mut world);
        assert!(world.interactive_inside_aim_bounds[0], "scan never ran");

        // A cleared sublevel scans even with an enemy visible.
        world.sublevel_cleared_by_location[0][1] = true;
        world.aim_yaw_degrees = 180.0;
        update_connections(&mut world);
        assert!(!world.connection_inside_aim_bounds[0], "scan ran");
    }

    /// The yaw window is ten degrees wide, exclusive at both edges.
    #[test]
    fn the_connection_window_is_ten_degrees_and_exclusive() {
        for (yaw, inside) in [
            (0.0f32, true),
            (9.9, true),
            (10.0, false),
            (-9.9, true),
            (-10.0, false),
        ] {
            let mut world = state(1);
            world.sublevel_cleared_by_location[0][1] = true;
            world.aim_yaw_degrees = yaw;
            update_connections(&mut world);
            assert_eq!(world.connection_inside_aim_bounds[0], inside, "yaw {yaw}");
        }
    }

    /// The last matching connection decides the lock icon.
    #[test]
    fn the_last_match_decides_the_lock_icon() {
        let mut world = state(1);
        world.sublevel_cleared_by_location[0][1] = true;
        // Connection 0 needs no item, connection 1 does; aim at 45 hits only 1.
        world.aim_yaw_degrees = 45.0;
        let hud = update_connections(&mut world);
        assert!(world.connection_inside_aim_bounds[1]);
        assert!(hud.interaction_lock_visible, "connection 1 needs an item");

        world.aim_yaw_degrees = 0.0;
        let hud = update_connections(&mut world);
        assert!(!hud.interaction_lock_visible, "connection 0 needs none");
    }

    /// Interactives use a five-degree float window.
    #[test]
    fn the_interactive_window_is_five_degrees() {
        for (yaw, inside) in [(0.0f32, true), (4.9, true), (5.0, false)] {
            let mut world = state(1);
            world.sublevel_cleared_by_location[0][1] = true;
            world.aim_yaw_degrees = yaw;
            update_nearby_interactives(&mut world);
            assert_eq!(world.interactive_inside_aim_bounds[0], inside, "yaw {yaw}");
        }
    }

    /// Pitch bounds are inclusive, unlike yaw.
    #[test]
    fn the_pitch_bounds_are_inclusive() {
        for (pitch, inside) in [
            (-20.0f32, true),
            (20.0, true),
            (-20.1, false),
            (20.1, false),
        ] {
            let mut world = state(1);
            world.sublevel_cleared_by_location[0][1] = true;
            world.aim_pitch_degrees = pitch;
            update_connections(&mut world);
            assert_eq!(
                world.connection_inside_aim_bounds[0], inside,
                "pitch {pitch}"
            );
        }
    }

    /// The connection scan skips the viewpoint you are standing on, takes the
    /// first other one inside the aim window, and records it.
    #[test]
    fn the_connection_scan_skips_the_one_underfoot() {
        let mut world = state(1);
        world.connection_needs_no_item = vec![true, true, true];
        world.connection_inside_aim_bounds = vec![true, true, false, false];
        world.nearby_sublevel_connection_index = -100;
        let game_state = GameState::default();

        world.current_connection_index = 0;
        assert!(find_nearby_usable_sublevel_connection(
            &mut world,
            &game_state
        ));
        assert_eq!(world.nearby_sublevel_connection_index, 1);

        // Standing on 1 leaves only 0, which is also in bounds.
        world.current_connection_index = 1;
        assert!(find_nearby_usable_sublevel_connection(
            &mut world,
            &game_state
        ));
        assert_eq!(world.nearby_sublevel_connection_index, 0);

        // With nothing in bounds there is no connection, and the recorded
        // index keeps its previous value rather than being cleared.
        world.connection_inside_aim_bounds = vec![false; 4];
        assert!(!find_nearby_usable_sublevel_connection(
            &mut world,
            &game_state
        ));
        assert_eq!(world.nearby_sublevel_connection_index, 0);
    }

    /// A locked connection needs the quest item its record names.
    #[test]
    fn a_locked_connection_needs_its_quest_item() {
        let fresh = || {
            let mut world = state(1);
            // Sublevel 1's viewpoint 1 is locked and wants item 130.
            world.connection_needs_no_item = vec![true, false, true];
            world.viewpoint_required_item_ids[1][1] = 130;
            world.current_connection_index = 0;
            world.connection_inside_aim_bounds = vec![false, true, false, false];
            world
        };

        let mut without = fresh();
        let mut without_state = GameState::default();
        without_state.fields.quest_item_ids = vec![-1, -1, -1, -1, -1];
        assert!(!find_nearby_usable_sublevel_connection(
            &mut without,
            &without_state
        ));

        let mut with = fresh();
        let mut with_state = GameState::default();
        with_state.fields.quest_item_ids = vec![-1, 130, -1, -1, -1];
        assert!(find_nearby_usable_sublevel_connection(
            &mut with,
            &with_state
        ));
        assert_eq!(with.nearby_sublevel_connection_index, 1);
    }

    /// The interactive scan needs both an aim hit and a non-zero trigger code.
    #[test]
    fn the_dialogue_scan_needs_a_trigger_code() {
        let records = |first: f32, second: f32| -> Vec<Vec<Vec<f32>>> {
            let mut row = vec![vec![0.0f32; level_record::INTERACTIVE_TRIGGER_CODE + 1]; 2];
            row[0][level_record::INTERACTIVE_TRIGGER_CODE] = first;
            row[1][level_record::INTERACTIVE_TRIGGER_CODE] = second;
            vec![vec![], vec![], row, vec![]]
        };
        // Sublevel 2 has two interactives.
        let fresh = || {
            let mut world = state(2);
            world.interactive_inside_aim_bounds = vec![true, true, false, false];
            world.nearby_dialogue_trigger_index = -100;
            world
        };

        // Both inert: no trigger.
        let mut world = fresh();
        world.interactive_records = records(0.0, 0.0);
        assert!(!find_nearby_dialogue_trigger(&mut world).unwrap());

        // The second carries a speaker code, so the scan walks past the first.
        let mut world = fresh();
        world.interactive_records = records(0.0, 12.0);
        assert!(find_nearby_dialogue_trigger(&mut world).unwrap());
        assert_eq!(world.nearby_dialogue_trigger_index, 1);

        // In the window but inert, out of the window but live: still nothing.
        let mut world = fresh();
        world.interactive_inside_aim_bounds = vec![true, false, false, false];
        world.interactive_records = records(0.0, 12.0);
        assert!(!find_nearby_dialogue_trigger(&mut world).unwrap());
    }

    /// The trigger code is a `(short)` narrowing of a float column, so it
    /// truncates toward zero and then wraps at sixteen bits rather than
    /// saturating.
    #[test]
    fn the_trigger_code_narrows_like_java() {
        let code = |value: f32| {
            let mut row = vec![vec![0.0f32; level_record::INTERACTIVE_TRIGGER_CODE + 1]];
            row[0][level_record::INTERACTIVE_TRIGGER_CODE] = value;
            let mut world = World::default();
            world.interactive_records = vec![row];
            get_dialogue_trigger_code(&world, 0).unwrap()
        };
        assert_eq!(code(12.0), 12);
        assert_eq!(code(12.9), 12);
        assert_eq!(code(-12.9), -12);
        // 65536 truncates to zero in sixteen bits; `as i16` on the float would
        // saturate to 32767.
        assert_eq!(code(65536.0), 0);
    }
}

/// `updateEnemyVisibility()`.
///
/// Two preserved defects:
///
/// - **The cleared-or-defeated override runs *after* the visibility decision
///   and re-enables rendering unconditionally.** Once a sublevel is cleared,
///   every enemy model becomes visible again regardless of which connection it
///   belongs to, so defeated bodies appear at viewpoints they were never placed
///   at. `enemyVisibleAtCurrentViewpoint` is *not* corrected to match, so the
///   flag and the rendering state disagree.
/// - The connection test is `record[CONNECTION_INDEX] - 1.0f != currentConnectionIndex`
///   -- a **float** subtraction compared against a byte, so a spawn record's
///   index N matches connection N-1.
///
/// During the ending cutscene everything renders and
/// `enemyVisibleAtCurrentViewpoint` is left **stale** from the previous frame.
pub fn update_enemy_visibility(world: &mut World, ending_cutscene_active: bool) {
    world.visible_undefeated_enemy_count = 0;
    let sublevel = world.current_sublevel_id as usize;
    let enemy_count = world.enemy_count_by_sublevel[sublevel] as i32;
    for enemy_index in 0..enemy_count as usize {
        let model = world.enemy_model_groups[enemy_index]
            .expect("java.lang.NullPointerException: enemyModelGroups[enemyIndex]");
        if ending_cutscene_active {
            world.scene.set_rendering_enable(model, true);
        } else {
            let spawn_connection = world.enemy_spawn_records[sublevel][enemy_index]
                [level_record::ENEMY_CONNECTION_INDEX];
            if spawn_connection - 1.0 != world.current_connection_index as f32 {
                world.scene.set_rendering_enable(model, false);
                world.enemy_visible_at_current_viewpoint[enemy_index] = false;
            } else {
                world.scene.set_rendering_enable(model, true);
                world.enemy_visible_at_current_viewpoint[enemy_index] = true;
                if !world.enemy_defeated_by_sublevel[sublevel][enemy_index] {
                    world.visible_undefeated_enemy_count =
                        world.visible_undefeated_enemy_count.wrapping_add(1);
                }
            }
            // Unconditional re-enable; see the note above.
            if world.sublevel_cleared_by_location[world.current_location_id as usize][sublevel]
                || world.enemy_defeated_by_sublevel[sublevel][enemy_index]
            {
                world.scene.set_rendering_enable(model, true);
            }
        }
    }
}

/// `updateActiveEnemyAimBounds()`.
///
/// A **wider** window than connections or interactives: +/-10 degrees of yaw as
/// with connections, but the pitch bounds are additionally padded by **5
/// degrees on each side**, so an enemy is easier to hit than a door is to open.
///
/// Even inside the window the result is gated on the enemy's movement
/// direction: a direction of **-1 means unhittable**, so an enemy in that state
/// cannot be aimed at however well the crosshair lines up.
///
/// A negative `activeEnemyIndex` returns immediately, leaving every flag as it
/// was.
pub fn update_active_enemy_aim_bounds(world: &mut World) {
    let active = world.active_enemy_index;
    if active < 0 {
        return;
    }
    let index = active as usize;
    if world.aim_yaw_degrees <= world.enemy_yaw_degrees[index] - 10.0
        || world.aim_yaw_degrees >= world.enemy_yaw_degrees[index] + 10.0
        || world.aim_pitch_degrees < world.enemy_min_pitch_degrees[index] - 5.0
        || world.aim_pitch_degrees > world.enemy_max_pitch_degrees[index] + 5.0
    {
        world.enemy_inside_aim_bounds[index] = false;
    } else {
        world.enemy_inside_aim_bounds[index] = world.enemy_movement_direction[index] != -1;
    }
}

#[cfg(test)]
mod enemy_tests {
    use super::*;

    fn enemy_spawn_records() -> Vec<Vec<Vec<f32>>> {
        // Three enemies on sublevel 1: connections 1, 2, 2 (so 0, 1, 1 after
        // the -1).
        let record = |connection: f32| {
            let mut columns = vec![0.0f32; 16];
            columns[level_record::ENEMY_CONNECTION_INDEX] = connection;
            columns
        };
        vec![
            vec![],
            vec![record(1.0), record(2.0), record(2.0)],
            vec![],
            vec![],
        ]
    }

    fn world(defeated: [bool; 3]) -> World {
        let mut world = World {
            current_sublevel_id: 1,
            current_location_id: 0,
            enemy_count_by_sublevel: vec![0i8, 3, 0, 0],
            enemy_defeated_by_sublevel: vec![vec![], defeated.to_vec(), vec![], vec![]],
            enemy_spawn_records: enemy_spawn_records(),
            enemy_yaw_degrees: vec![0.0, 45.0, -30.0],
            enemy_min_pitch_degrees: vec![-10.0, -10.0, -10.0],
            enemy_max_pitch_degrees: vec![10.0, 10.0, 10.0],
            enemy_movement_direction: vec![0, -1, 1],
            enemy_visible_at_current_viewpoint: vec![false; 3],
            enemy_inside_aim_bounds: vec![false; 3],
            sublevel_cleared_by_location: vec![vec![false; 8]; 17],
            active_enemy_index: -1,
            ..Default::default()
        };
        world.enemy_model_groups = (0..3)
            .map(|_| Some(world.scene.create(stalker_me::m3g::NodeKind::Group)))
            .collect();
        world
    }

    fn rendering(world: &World) -> Vec<bool> {
        world
            .enemy_model_groups
            .iter()
            .map(|node| world.scene.get(node.unwrap()).rendering_enabled)
            .collect()
    }

    fn set_rendering(world: &mut World, enabled: bool) {
        for node in world.enemy_model_groups.clone().into_iter().flatten() {
            world.scene.set_rendering_enable(node, enabled);
        }
    }

    fn aim_world(active_enemy_index: i8) -> World {
        let mut world = world([false; 3]);
        world.active_enemy_index = active_enemy_index;
        world
    }

    /// The connection test offsets the record by one.
    #[test]
    fn a_spawn_record_matches_the_connection_one_below_it() {
        let mut at_connection_zero = world([false; 3]);
        at_connection_zero.current_connection_index = 0;
        update_enemy_visibility(&mut at_connection_zero, false);
        // Record 1.0 - 1.0 == 0, so only enemy 0 is at connection 0.
        assert_eq!(
            at_connection_zero.enemy_visible_at_current_viewpoint,
            vec![true, false, false]
        );
        assert_eq!(at_connection_zero.visible_undefeated_enemy_count, 1);

        let mut world = world([false; 3]);
        world.current_connection_index = 1;
        update_enemy_visibility(&mut world, false);
        assert_eq!(
            world.enemy_visible_at_current_viewpoint,
            vec![false, true, true]
        );
        assert_eq!(world.visible_undefeated_enemy_count, 2);
    }

    /// Defeated enemies do not count toward the blocking tally.
    #[test]
    fn defeated_enemies_do_not_block() {
        let mut world = world([false, true, false]);
        world.current_connection_index = 1;
        update_enemy_visibility(&mut world, false);
        assert_eq!(world.visible_undefeated_enemy_count, 1);
    }

    /// A cleared sublevel re-enables **every** model, including ones at other
    /// connections -- and leaves the visibility flags disagreeing with it.
    #[test]
    fn clearing_a_sublevel_reveals_every_enemy_model() {
        let mut world = world([false; 3]);
        world.sublevel_cleared_by_location[0][1] = true;
        world.current_connection_index = 0;
        update_enemy_visibility(&mut world, false);
        assert_eq!(
            rendering(&world),
            vec![true, true, true],
            "all rendered once cleared"
        );
        assert_eq!(
            world.enemy_visible_at_current_viewpoint,
            vec![true, false, false],
            "but the flags still say otherwise"
        );
    }

    /// A defeated enemy's model is re-enabled even at another connection.
    #[test]
    fn a_defeated_enemy_renders_from_anywhere() {
        let mut world = world([false, true, false]);
        world.current_connection_index = 0;
        update_enemy_visibility(&mut world, false);
        assert!(rendering(&world)[1], "defeated, so re-enabled");
        assert!(!world.enemy_visible_at_current_viewpoint[1]);
    }

    /// The ending cutscene renders everything and leaves the flags stale.
    #[test]
    fn the_ending_cutscene_renders_everything() {
        let mut world = world([false; 3]);
        set_rendering(&mut world, false);
        world.enemy_visible_at_current_viewpoint = vec![true, true, true];
        update_enemy_visibility(&mut world, true);
        assert_eq!(rendering(&world), vec![true; 3]);
        assert_eq!(
            world.enemy_visible_at_current_viewpoint,
            vec![true; 3],
            "left stale"
        );
        assert_eq!(
            world.visible_undefeated_enemy_count, 0,
            "reset, never raised"
        );
    }

    /// No active enemy leaves every flag untouched.
    #[test]
    fn no_active_enemy_is_a_no_op() {
        let mut world = aim_world(-1);
        world.enemy_inside_aim_bounds = vec![true, true, true];
        update_active_enemy_aim_bounds(&mut world);
        assert_eq!(world.enemy_inside_aim_bounds, vec![true; 3]);
    }

    /// The pitch window is padded five degrees beyond the stored bounds.
    #[test]
    fn the_enemy_pitch_window_is_padded() {
        for (pitch, inside) in [
            (-15.0f32, true),
            (15.0, true),
            (-15.1, false),
            (15.1, false),
        ] {
            let mut world = aim_world(0);
            world.aim_pitch_degrees = pitch;
            update_active_enemy_aim_bounds(&mut world);
            assert_eq!(world.enemy_inside_aim_bounds[0], inside, "pitch {pitch}");
        }
    }

    /// A movement direction of -1 makes an enemy unhittable however well aimed.
    #[test]
    fn a_minus_one_direction_is_unhittable() {
        let mut world = aim_world(1);
        world.aim_yaw_degrees = 45.0;
        update_active_enemy_aim_bounds(&mut world);
        assert!(
            !world.enemy_inside_aim_bounds[1],
            "dead centre, still unhittable"
        );

        // Enemy 2 at the same relative aim is hittable.
        let mut world = aim_world(2);
        world.aim_yaw_degrees = -30.0;
        update_active_enemy_aim_bounds(&mut world);
        assert!(world.enemy_inside_aim_bounds[2]);
    }
}

/// `updateEnemyRuntime`'s final rendering loop.
///
/// **This is why `updateEnemyVisibility`'s decisions barely matter.** That
/// method spends its whole body working out which enemies belong to the current
/// connection, and then `updateEnemyRuntime` -- called from its last line --
/// runs this loop, which overwrites the rendering flag using an entirely
/// different rule: *active or defeated*, with no reference to connections at
/// all.
///
/// So the observable rendering state is:
///
/// - ending cutscene: **everything** renders;
/// - otherwise: an enemy renders only if it is the active one **or** defeated,
///   whatever `updateEnemyVisibility` concluded a moment earlier.
///
/// A defeated enemy also gets `animate(2000)`, which is what leaves bodies
/// posed on the ground.
pub fn apply_enemy_rendering_override(world: &mut World, ending_cutscene_active: bool) {
    let sublevel = world.current_sublevel_id as usize;
    let enemy_count = world.enemy_count_by_sublevel[sublevel] as i32;
    let mut scan: i8 = 0;
    while (scan as i32) < enemy_count {
        let index = scan as usize;
        let model = world.enemy_model_groups[index]
            .expect("java.lang.NullPointerException: enemyModelGroups[index8]");
        if ending_cutscene_active {
            world.scene.set_rendering_enable(model, true);
        } else {
            let defeated = world.enemy_defeated_by_sublevel[sublevel][index];
            if !defeated && index as i8 != world.active_enemy_index {
                world.scene.set_rendering_enable(model, false);
            }
            if defeated {
                world.scene.animate(model, 2000);
            }
        }
        scan = scan.wrapping_add(1);
    }
}

#[cfg(test)]
mod enemy_runtime_tests {
    use super::*;

    fn world(defeated: [bool; 3], active_enemy_index: i8) -> World {
        let record = |connection: f32| {
            let mut columns = vec![0.0f32; 16];
            columns[level_record::ENEMY_CONNECTION_INDEX] = connection;
            columns
        };
        let mut world = World {
            current_sublevel_id: 1,
            enemy_count_by_sublevel: vec![0i8, 3, 0, 0],
            enemy_defeated_by_sublevel: vec![vec![], defeated.to_vec(), vec![], vec![]],
            enemy_spawn_records: vec![
                vec![],
                vec![record(1.0), record(2.0), record(2.0)],
                vec![],
                vec![],
            ],
            enemy_visible_at_current_viewpoint: vec![false; 3],
            sublevel_cleared_by_location: vec![vec![false; 8]; 17],
            active_enemy_index,
            ..Default::default()
        };
        world.enemy_model_groups = (0..3)
            .map(|_| Some(world.scene.create(stalker_me::m3g::NodeKind::Group)))
            .collect();
        world
    }

    fn rendering(world: &World) -> Vec<bool> {
        world
            .enemy_model_groups
            .iter()
            .map(|node| world.scene.get(node.unwrap()).rendering_enabled)
            .collect()
    }

    fn set_rendering(world: &mut World, enabled: bool) {
        for node in world.enemy_model_groups.clone().into_iter().flatten() {
            world.scene.set_rendering_enable(node, enabled);
        }
    }

    /// Only the active enemy and defeated ones survive the override.
    #[test]
    fn only_the_active_and_the_defeated_render() {
        let mut world = world([false, false, true], 1);
        apply_enemy_rendering_override(&mut world, false);
        assert_eq!(
            rendering(&world),
            vec![false, true, true],
            "0 hidden, 1 active, 2 defeated"
        );
        let defeated = world.enemy_model_groups[2].unwrap();
        assert_eq!(
            world.scene.get(defeated).animate_time,
            2000,
            "the body is posed"
        );
    }

    /// With no active enemy and none defeated, nothing renders at all.
    #[test]
    fn no_active_enemy_hides_everything() {
        let mut world = world([false; 3], -1);
        apply_enemy_rendering_override(&mut world, false);
        assert_eq!(rendering(&world), vec![false; 3]);
    }

    /// The cutscene renders everything and animates nothing.
    #[test]
    fn the_cutscene_renders_everything() {
        let mut world = world([true, false, false], -1);
        set_rendering(&mut world, false);
        apply_enemy_rendering_override(&mut world, true);
        assert_eq!(rendering(&world), vec![true; 3]);
        for node in world.enemy_model_groups.iter().flatten() {
            assert_eq!(
                world.scene.get(*node).animate_time,
                0,
                "no posing during cutscene"
            );
        }
    }

    /// The override discards the per-connection decision entirely.
    #[test]
    fn the_override_discards_the_visibility_decision() {
        let mut world = world([false; 3], -1);
        world.current_connection_index = 0;
        update_enemy_visibility(&mut world, false);
        assert_eq!(
            rendering(&world),
            vec![true, false, false],
            "visibility put enemy 0 on screen"
        );

        apply_enemy_rendering_override(&mut world, false);
        assert_eq!(
            rendering(&world),
            vec![false, false, false],
            "and the runtime immediately took it away again"
        );
    }
}

/// Whether `updateEnemyRuntime` reaches something that needs a loaded world.
///
/// Two paths do, and both are derivable from the enemy tallies rather than
/// tabulated:
///
/// - **every enemy defeated** (`count - defeated == 0`) reaches
///   `muzzleFlashSprite.setRenderingEnable`, and the sprite only exists once a
///   sublevel runtime has been instantiated;
/// - **an active, undefeated enemy** reaches `animateEnemyMovement`, which
///   needs its model group's animation controller.
///
/// With neither, the runtime falls through to the rendering override alone,
/// which is pure state.
pub fn enemy_runtime_needs_world(world: &World) -> bool {
    let sublevel = world.current_sublevel_id as usize;
    let count = world.enemy_count_by_sublevel[sublevel] as i32;
    if count == 0 {
        return false;
    }
    let defeated = world.enemy_defeated_by_sublevel[sublevel]
        .iter()
        .take(count as usize)
        .filter(|flag| **flag)
        .count() as i32;
    if count - defeated == 0 {
        return true;
    }
    let active = world.active_enemy_index;
    active != -1 && !world.enemy_defeated_by_sublevel[sublevel][active as usize]
}

/// The sentinel `angleBetween2dRays` returns for a degenerate ray.
///
/// **Not an error path.** The caller multiplies it by the orientation sign, so
/// a degenerate enemy yaw becomes -500 or +500 degrees and is simply outside
/// every aim window rather than being detected.
pub const DEGENERATE_ANGLE: f32 = -500.0;

/// `difference2d(float, float, float, float)`.
pub fn difference_2d(from_x: f32, from_y: f32, to_x: f32, to_y: f32) -> [f32; 2] {
    [to_x - from_x, to_y - from_y]
}

/// `orientationSign(float[], float[])`.
///
/// The 2D cross product's sign, with **zero counting as negative** -- exactly
/// collinear rays get -1, not 0.
pub fn orientation_sign(first: [f32; 2], second: [f32; 2]) -> i8 {
    if (first[1] * second[0]) - (first[0] * second[1]) > 0.0 {
        1
    } else {
        -1
    }
}

/// `angleBetween2dRays(...)`.
///
/// The law of cosines in `float`, through the recovered `acosDegrees`. A
/// zero-length ray short-circuits to [`DEGENERATE_ANGLE`].
pub fn angle_between_2d_rays(
    origin_x: f32,
    origin_y: f32,
    first_x: f32,
    first_y: f32,
    second_x: f32,
    second_y: f32,
) -> f32 {
    let to_first = crate::platform_util::distance_2d(origin_x, origin_y, first_x, first_y);
    let to_second = crate::platform_util::distance_2d(origin_x, origin_y, second_x, second_y);
    let between = crate::platform_util::distance_2d(first_x, first_y, second_x, second_y);
    if to_first == 0.0 || to_second == 0.0 {
        return DEGENERATE_ANGLE;
    }
    crate::platform_util::acos_degrees(
        ((to_first * to_first) + (to_second * to_second) - (between * between))
            / ((2.0 * to_first) * to_second),
    ) as f32
}

/// `angleBetween3dRays(...)`.
///
/// The same law of cosines in three dimensions -- but **without the
/// zero-length guard** its 2D sibling has, so a degenerate ray divides by zero
/// and yields a NaN rather than the -500 sentinel.
#[allow(clippy::too_many_arguments)]
pub fn angle_between_3d_rays(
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
    let to_first =
        crate::platform_util::distance_3d(origin_x, origin_y, origin_z, first_x, first_y, first_z);
    let to_second = crate::platform_util::distance_3d(
        origin_x, origin_y, origin_z, second_x, second_y, second_z,
    );
    let between =
        crate::platform_util::distance_3d(first_x, first_y, first_z, second_x, second_y, second_z);
    crate::platform_util::acos_degrees(
        ((to_first * to_first) + (to_second * to_second) - (between * between))
            / ((2.0 * to_first) * to_second),
    ) as f32
}

/// `isEnemyMovementReady(byte)`.
///
/// **A lone survivor gets 2000 ms of extra recovery** before it may act again,
/// so the last enemy in a room attacks noticeably more slowly than the same
/// enemy did while it had company. Index -1 is always ready.
pub fn is_enemy_movement_ready(world: &World, enemy_index: i8) -> bool {
    if enemy_index == -1 {
        return true;
    }
    let deadline = world.enemy_movement_cycle_ends_at_millis[enemy_index as usize];
    let sublevel = world.current_sublevel_id as usize;
    let remaining =
        world.enemy_count_by_sublevel[sublevel] as i32 - world.defeated_enemy_count as i32;
    if remaining == 1 {
        return world.simulation_time_millis >= (deadline + 2000) as i64;
    }
    world.simulation_time_millis >= deadline as i64
}

/// `canEnemyAttack(byte)`.
///
/// **Preserved defect.** The readiness test uses **`activeEnemyIndex`**, not
/// the `enemyIndex` it was asked about, so whether an enemy may attack depends
/// on the cooldown of whichever enemy happens to be active. With no active
/// enemy (-1) readiness is unconditionally true, so the very first attack of a
/// room is never gated.
pub fn can_enemy_attack(world: &World, enemy_index: i8) -> bool {
    let sublevel = world.current_sublevel_id as usize;
    world.enemy_visible_at_current_viewpoint[enemy_index as usize]
        && !world.enemy_defeated_by_sublevel[sublevel][enemy_index as usize]
        && is_enemy_movement_ready(world, world.active_enemy_index)
}

#[cfg(test)]
mod enemy_geometry_tests {
    use super::*;

    fn world(
        now: i64,
        count: i8,
        defeated: Vec<bool>,
        defeated_enemy_count: i8,
        deadlines: Vec<i32>,
    ) -> World {
        World {
            current_sublevel_id: 1,
            simulation_time_millis: now,
            enemy_count_by_sublevel: vec![0i8, count, 0, 0],
            enemy_defeated_by_sublevel: vec![vec![], defeated, vec![], vec![]],
            defeated_enemy_count,
            enemy_movement_cycle_ends_at_millis: deadlines,
            sublevel_cleared_by_location: vec![vec![false; 8]; 17],
            ..Default::default()
        }
    }

    /// A degenerate ray yields the sentinel rather than an error.
    #[test]
    fn a_degenerate_ray_returns_the_sentinel() {
        assert_eq!(
            angle_between_2d_rays(0.0, 0.0, 0.0, 0.0, 1.0, 0.0),
            DEGENERATE_ANGLE
        );
        assert_eq!(
            angle_between_2d_rays(0.0, 0.0, 1.0, 0.0, 0.0, 0.0),
            DEGENERATE_ANGLE
        );
        // And the sign flip can turn it into +500: this ray pair has a
        // negative cross product, so the sentinel comes back positive.
        let flipped = DEGENERATE_ANGLE * orientation_sign([1.0, 0.0], [0.0, 1.0]) as f32;
        assert_eq!(flipped, 500.0);
    }

    /// A right angle measures 90 degrees.
    #[test]
    fn perpendicular_rays_measure_ninety_degrees() {
        let angle = angle_between_2d_rays(0.0, 0.0, 1.0, 0.0, 0.0, 1.0);
        assert!((angle - 90.0).abs() < 0.5, "got {angle}");
    }

    /// Collinear rays count as negative orientation, not zero.
    #[test]
    fn collinear_rays_take_the_negative_sign() {
        assert_eq!(orientation_sign([1.0, 0.0], [2.0, 0.0]), -1);
        assert_eq!(orientation_sign([0.0, 1.0], [1.0, 0.0]), 1);
        assert_eq!(orientation_sign([1.0, 0.0], [0.0, 1.0]), -1);
    }

    #[test]
    fn the_difference_runs_from_the_first_point_to_the_second() {
        assert_eq!(difference_2d(1.0, 2.0, 4.0, 6.0), [3.0, 4.0]);
    }

    /// The 3D form has no zero-length guard, so it yields NaN.
    #[test]
    fn the_three_dimensional_form_has_no_guard() {
        let angle = angle_between_3d_rays(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0);
        assert!(angle.is_nan(), "divide by zero, not a sentinel: {angle}");
    }

    /// A lone survivor waits two seconds longer.
    #[test]
    fn the_last_enemy_recovers_more_slowly() {
        let deadlines = [1000i32, 1000, 1000];

        // Three alive: ready at the deadline.
        let three_alive = world(1000, 3, vec![false; 3], 0, deadlines.to_vec());
        assert!(is_enemy_movement_ready(&three_alive, 0));

        // One alive: not until 3000.
        let before = world(2999, 3, vec![false, true, true], 2, deadlines.to_vec());
        assert!(!is_enemy_movement_ready(&before, 0));
        let at = world(3000, 3, vec![false, true, true], 2, deadlines.to_vec());
        assert!(is_enemy_movement_ready(&at, 0));
    }

    #[test]
    fn index_minus_one_is_always_ready() {
        let world = world(0, 3, vec![false; 3], 0, vec![0; 3]);
        assert!(is_enemy_movement_ready(&world, -1));
    }

    /// The readiness test consults the *active* enemy, not the one asked about.
    #[test]
    fn readiness_is_taken_from_the_active_enemy() {
        let deadlines = [0i32, 100_000, 0];
        let mut world = world(1000, 3, vec![false; 3], 0, deadlines.to_vec());
        world.enemy_visible_at_current_viewpoint = vec![true; 3];
        world.active_enemy_index = 1;

        // Enemy 0's own deadline has long passed, but enemy 1 is active and
        // still cooling down -- so enemy 0 cannot attack.
        assert!(!can_enemy_attack(&world, 0));

        // Make enemy 0 active and it can.
        world.active_enemy_index = 0;
        assert!(can_enemy_attack(&world, 0));

        // With no active enemy, readiness is unconditional.
        world.active_enemy_index = -1;
        world.simulation_time_millis = 0;
        assert!(can_enemy_attack(&world, 0));
    }

    /// An invisible or defeated enemy cannot attack whatever the cooldown.
    #[test]
    fn an_invisible_or_defeated_enemy_cannot_attack() {
        let deadlines = [0i32; 3];
        let mut world = world(0, 3, vec![false, false, true], 0, deadlines.to_vec());
        world.enemy_visible_at_current_viewpoint = vec![true, false, true];
        world.active_enemy_index = -1;
        assert!(can_enemy_attack(&world, 0));
        assert!(!can_enemy_attack(&world, 1), "invisible");
        assert!(!can_enemy_attack(&world, 2), "defeated");
        world.enemy_visible_at_current_viewpoint[0] = false;
        assert!(!can_enemy_attack(&world, 0));
    }
}

/// The per-viewpoint spawn column pairs.
///
/// Slots 0 and 1 read columns 2/3, slot 2 reads the enemy's own X/Z, and slots
/// 3 and 4 read columns 4/5 -- so the same enemy is placed differently
/// depending on which viewpoint you are standing at.
fn spawn_pair_for_slot(record: &[f32], viewpoint_index: i8) -> JavaResult<(f32, f32)> {
    Ok(match viewpoint_index {
        viewpoint_slot::SLOT_0 | viewpoint_slot::SLOT_1 => {
            (*java_array_ref(record, 2)?, *java_array_ref(record, 3)?)
        }
        viewpoint_slot::SLOT_2 => (
            *java_array_ref(record, level_record::ENEMY_X as i32)?,
            *java_array_ref(record, level_record::ENEMY_Z as i32)?,
        ),
        viewpoint_slot::SLOT_3 | viewpoint_slot::SLOT_4 => {
            (*java_array_ref(record, 4)?, *java_array_ref(record, 5)?)
        }
        _ => (0.0, 0.0),
    })
}

/// `computeEnemyAimBounds(byte, byte, byte)`.
///
/// **The locals are misnamed in the original**: `cameraX`/`cameraZ` hold the
/// *section anchor*, while `enemyX`/`enemyZ`/`deltaX` hold *camera* components.
/// Named here for what they hold. The fifth instance of that pattern.
///
/// Two target heights are measured, and which is which depends on the
/// viewpoint: slots 0 and 4 aim at a **crouched** target (ground to ground+1.1),
/// every other slot at a standing one (ground+0.9 to ground+1.8). The eye is
/// 1.6 below the camera's own height.
///
/// The pitch pair is **negated** when the high target is at or below the
/// camera's eye level, which is how looking down produces negative pitch.
///
pub fn compute_enemy_aim_bounds(
    world: &mut World,
    enemy_index: i8,
    sublevel_id: i8,
    viewpoint_index: i8,
) -> JavaResult<()> {
    let section = java_array_ref(&world.section_headers, sublevel_id as i32)?;
    let anchor_x = *java_array_ref(section, level_record::SECTION_ANCHOR_X as i32)?;
    let anchor_z = *java_array_ref(section, level_record::SECTION_ANCHOR_Z as i32)?;
    let camera_x = *java_array_ref(&world.camera_position, 0)?;
    let camera_height = *java_array_ref(&world.camera_position, 1)?;
    let camera_z = *java_array_ref(&world.camera_position, 2)?;
    let eye_height = *java_array_ref(&world.camera_position, 1)? - 1.6;

    world.enemy_aim_uses_low_target = viewpoint_index == 0 || viewpoint_index == 4;
    let high_target_y = *java_array_3d_ref(
        &world.enemy_spawn_records,
        sublevel_id as i32,
        enemy_index as i32,
        level_record::ENEMY_GROUND_Y as i32,
    )? + if world.enemy_aim_uses_low_target {
        1.0999999
    } else {
        1.8
    };
    let low_target_y = if world.enemy_aim_uses_low_target {
        *java_array_3d_ref(
            &world.enemy_spawn_records,
            sublevel_id as i32,
            enemy_index as i32,
            level_record::ENEMY_GROUND_Y as i32,
        )?
    } else {
        *java_array_3d_ref(
            &world.enemy_spawn_records,
            sublevel_id as i32,
            enemy_index as i32,
            level_record::ENEMY_GROUND_Y as i32,
        )? + 0.9
    };
    let enemy_record = java_array_ref(
        java_array_ref(&world.enemy_spawn_records, sublevel_id as i32)?,
        enemy_index as i32,
    )?;
    let (spawn_x, spawn_z) = spawn_pair_for_slot(enemy_record, viewpoint_index)?;

    let yaw = angle_between_2d_rays(camera_x, camera_z, spawn_x, spawn_z, anchor_x, anchor_z);
    *java_array_mut(&mut world.enemy_yaw_degrees, enemy_index as i32)? = yaw;
    let sign = orientation_sign(
        difference_2d(camera_x, camera_z, anchor_x, anchor_z),
        difference_2d(camera_x, camera_z, spawn_x, spawn_z),
    );
    let signed_yaw = *java_array_ref(&world.enemy_yaw_degrees, enemy_index as i32)? * sign as f32;
    *java_array_mut(&mut world.enemy_yaw_degrees, enemy_index as i32)? = signed_yaw;

    if high_target_y <= camera_height {
        let high = angle_between_3d_rays(
            camera_x,
            camera_height,
            camera_z,
            spawn_x,
            high_target_y,
            spawn_z,
            camera_x,
            eye_height,
            camera_z,
        );
        *java_array_mut(&mut world.enemy_max_pitch_degrees, enemy_index as i32)? = -(90.0 - high);
        let low = angle_between_3d_rays(
            camera_x,
            camera_height,
            camera_z,
            spawn_x,
            low_target_y,
            spawn_z,
            camera_x,
            eye_height,
            camera_z,
        );
        *java_array_mut(&mut world.enemy_min_pitch_degrees, enemy_index as i32)? = -(90.0 - low);
    } else {
        let high = angle_between_3d_rays(
            camera_x,
            camera_height,
            camera_z,
            spawn_x,
            high_target_y,
            spawn_z,
            camera_x,
            eye_height,
            camera_z,
        );
        *java_array_mut(&mut world.enemy_max_pitch_degrees, enemy_index as i32)? = high - 90.0;
        let low = angle_between_3d_rays(
            camera_x,
            camera_height,
            camera_z,
            spawn_x,
            low_target_y,
            spawn_z,
            camera_x,
            eye_height,
            camera_z,
        );
        *java_array_mut(&mut world.enemy_min_pitch_degrees, enemy_index as i32)? = low - 90.0;
    }
    Ok(())
}

/// `computeConnectionAimBounds(byte, byte)`.
///
/// **The locals are misnamed in the original** in the same way
/// [`compute_enemy_aim_bounds`]'s are: `cameraX`/`cameraZ` hold the *section
/// anchor* and `eyeX`/`eyeY`/`eyeZ` hold the camera. Named here for what they
/// hold.
///
/// The target is the destination viewpoint raised **0.4** with a low point two
/// metres under it, and the eye is 1.6 below the camera's own height. A
/// connection whose destination section decrements below zero -- a viewpoint
/// that goes nowhere -- has its yaw set to the [`DEGENERATE_ANGLE`] sentinel so
/// no aim can ever fall inside its window.
///
/// That sentinel test reads `viewpointDestinations[currentSublevelId]` while
/// everything around it reads `[sublevelId]`. The two agree at the only call
/// site, but the asymmetry is in the bytecode and is preserved rather than
/// tidied.
///
/// The pitch pair is negated when the high target is at or below the camera's
/// height -- the **opposite** sense from
/// [`compute_interactive_aim_bounds`], which negates when the camera is at or
/// below the target. Do not unify them.
pub fn compute_connection_aim_bounds(
    world: &mut World,
    connection_index: i8,
    sublevel_id: i8,
) -> JavaResult<()> {
    let section = java_array_ref(&world.section_headers, sublevel_id as i32)?;
    let anchor_x = *java_array_ref(section, level_record::SECTION_ANCHOR_X as i32)?;
    let anchor_z = *java_array_ref(section, level_record::SECTION_ANCHOR_Z as i32)?;
    let camera_x = *java_array_ref(&world.camera_position, 0)?;
    let camera_height = *java_array_ref(&world.camera_position, 1)?;
    let camera_z = *java_array_ref(&world.camera_position, 2)?;
    let viewpoint_x = *java_array_3d_ref(
        &world.viewpoint_records,
        sublevel_id as i32,
        connection_index as i32,
        level_record::VIEWPOINT_X as i32,
    )?;
    let high_target_y = *java_array_3d_ref(
        &world.viewpoint_records,
        sublevel_id as i32,
        connection_index as i32,
        level_record::VIEWPOINT_Y as i32,
    )? + 0.4;
    let low_target_y = high_target_y - 2.0;
    let viewpoint_z = *java_array_3d_ref(
        &world.viewpoint_records,
        sublevel_id as i32,
        connection_index as i32,
        level_record::VIEWPOINT_Z as i32,
    )?;
    let eye_height = *java_array_ref(&world.camera_position, 1)? - 1.6;

    let yaw = angle_between_2d_rays(
        camera_x,
        camera_z,
        viewpoint_x,
        viewpoint_z,
        anchor_x,
        anchor_z,
    );
    *java_array_mut(&mut world.connection_yaw_degrees, connection_index as i32)? = yaw;
    let turn_sign = orientation_sign(
        difference_2d(camera_x, camera_z, anchor_x, anchor_z),
        difference_2d(camera_x, camera_z, viewpoint_x, viewpoint_z),
    );
    let signed_yaw =
        *java_array_ref(&world.connection_yaw_degrees, connection_index as i32)? * turn_sign as f32;
    *java_array_mut(&mut world.connection_yaw_degrees, connection_index as i32)? = signed_yaw;
    if isub(
        *java_array_3d_ref(
            &world.viewpoint_destinations,
            world.current_sublevel_id as i32,
            connection_index as i32,
            0,
        )? as i32,
        1,
    ) < 0
    {
        *java_array_mut(&mut world.connection_yaw_degrees, connection_index as i32)? =
            DEGENERATE_ANGLE;
    }

    if high_target_y <= camera_height {
        let high = angle_between_3d_rays(
            camera_x,
            camera_height,
            camera_z,
            viewpoint_x,
            high_target_y,
            viewpoint_z,
            camera_x,
            eye_height,
            camera_z,
        );
        *java_array_mut(
            &mut world.connection_max_pitch_degrees,
            connection_index as i32,
        )? = -(90.0 - high);
        let low = angle_between_3d_rays(
            camera_x,
            camera_height,
            camera_z,
            viewpoint_x,
            low_target_y,
            viewpoint_z,
            camera_x,
            eye_height,
            camera_z,
        );
        *java_array_mut(
            &mut world.connection_min_pitch_degrees,
            connection_index as i32,
        )? = -(90.0 - low);
    } else {
        let high = angle_between_3d_rays(
            camera_x,
            camera_height,
            camera_z,
            viewpoint_x,
            high_target_y,
            viewpoint_z,
            camera_x,
            eye_height,
            camera_z,
        );
        *java_array_mut(
            &mut world.connection_max_pitch_degrees,
            connection_index as i32,
        )? = high - 90.0;
        let low = angle_between_3d_rays(
            camera_x,
            camera_height,
            camera_z,
            viewpoint_x,
            low_target_y,
            viewpoint_z,
            camera_x,
            eye_height,
            camera_z,
        );
        *java_array_mut(
            &mut world.connection_min_pitch_degrees,
            connection_index as i32,
        )? = low - 90.0;
    }
    Ok(())
}

/// `computeInteractiveAimBounds(byte, byte)`.
///
/// The interactive's own Y is the **low** target and Y+1.5 the high one, so the
/// window covers a standing figure rather than a point. The eye is again 1.6
/// below the camera's height.
///
/// The pitch negation test is `cameraHeight <= highTargetY`, which is the
/// reverse of the connection and enemy solvers. That is what the bytecode
/// compares; it is not a transcription slip.
pub fn compute_interactive_aim_bounds(
    world: &mut World,
    interactive_index: i8,
    sublevel_id: i8,
) -> JavaResult<()> {
    let section = java_array_ref(&world.section_headers, sublevel_id as i32)?;
    let anchor_x = *java_array_ref(section, level_record::SECTION_ANCHOR_X as i32)?;
    let anchor_z = *java_array_ref(section, level_record::SECTION_ANCHOR_Z as i32)?;
    let camera_x = *java_array_ref(&world.camera_position, 0)?;
    let camera_height = *java_array_ref(&world.camera_position, 1)?;
    let camera_z = *java_array_ref(&world.camera_position, 2)?;
    let interactive_x = *java_array_3d_ref(
        &world.interactive_records,
        sublevel_id as i32,
        interactive_index as i32,
        level_record::INTERACTIVE_X as i32,
    )?;
    let high_target_y = *java_array_3d_ref(
        &world.interactive_records,
        sublevel_id as i32,
        interactive_index as i32,
        level_record::INTERACTIVE_Y as i32,
    )? + 1.5;
    let low_target_y = high_target_y - 1.5;
    let interactive_z = *java_array_3d_ref(
        &world.interactive_records,
        sublevel_id as i32,
        interactive_index as i32,
        level_record::INTERACTIVE_Z as i32,
    )?;
    let eye_height = *java_array_ref(&world.camera_position, 1)? - 1.6;

    let yaw = angle_between_2d_rays(
        camera_x,
        camera_z,
        interactive_x,
        interactive_z,
        anchor_x,
        anchor_z,
    );
    *java_array_mut(&mut world.interactive_yaw_degrees, interactive_index as i32)? = yaw;
    let turn_sign = orientation_sign(
        difference_2d(camera_x, camera_z, anchor_x, anchor_z),
        difference_2d(camera_x, camera_z, interactive_x, interactive_z),
    );
    let signed_yaw = *java_array_ref(&world.interactive_yaw_degrees, interactive_index as i32)?
        * turn_sign as f32;
    *java_array_mut(&mut world.interactive_yaw_degrees, interactive_index as i32)? = signed_yaw;

    if camera_height <= high_target_y {
        let high = angle_between_3d_rays(
            camera_x,
            camera_height,
            camera_z,
            interactive_x,
            high_target_y,
            interactive_z,
            camera_x,
            eye_height,
            camera_z,
        );
        *java_array_mut(
            &mut world.interactive_max_pitch_degrees,
            interactive_index as i32,
        )? = -(90.0 - high);
        let low = angle_between_3d_rays(
            camera_x,
            camera_height,
            camera_z,
            interactive_x,
            low_target_y,
            interactive_z,
            camera_x,
            eye_height,
            camera_z,
        );
        *java_array_mut(
            &mut world.interactive_min_pitch_degrees,
            interactive_index as i32,
        )? = -(90.0 - low);
    } else {
        let high = angle_between_3d_rays(
            camera_x,
            camera_height,
            camera_z,
            interactive_x,
            high_target_y,
            interactive_z,
            camera_x,
            eye_height,
            camera_z,
        );
        *java_array_mut(
            &mut world.interactive_max_pitch_degrees,
            interactive_index as i32,
        )? = high - 90.0;
        let low = angle_between_3d_rays(
            camera_x,
            camera_height,
            camera_z,
            interactive_x,
            low_target_y,
            interactive_z,
            camera_x,
            eye_height,
            camera_z,
        );
        *java_array_mut(
            &mut world.interactive_min_pitch_degrees,
            interactive_index as i32,
        )? = low - 90.0;
    }
    Ok(())
}

#[cfg(test)]
mod aim_bounds_tests {
    use super::*;

    fn enemy_spawn_records() -> Vec<Vec<Vec<f32>>> {
        let mut record = vec![0.0f32; 16];
        record[level_record::ENEMY_X] = 3.0;
        record[level_record::ENEMY_Z] = 4.0;
        record[level_record::ENEMY_GROUND_Y] = 0.0;
        record[2] = 1.0;
        record[3] = 2.0;
        record[4] = -1.0;
        record[5] = 5.0;
        vec![vec![record]]
    }

    fn headers() -> Vec<Vec<f32>> {
        vec![vec![10.0, 0.0, 20.0]]
    }

    fn compute(viewpoint: i8) -> (f32, f32, f32, bool) {
        let mut world = World {
            enemy_spawn_records: enemy_spawn_records(),
            section_headers: headers(),
            camera_position: vec![0.0, 2.0, 0.0],
            enemy_yaw_degrees: vec![0.0],
            enemy_min_pitch_degrees: vec![0.0],
            enemy_max_pitch_degrees: vec![0.0],
            ..Default::default()
        };
        compute_enemy_aim_bounds(&mut world, 0, 0, viewpoint).unwrap();
        (
            world.enemy_yaw_degrees[0],
            world.enemy_min_pitch_degrees[0],
            world.enemy_max_pitch_degrees[0],
            world.enemy_aim_uses_low_target,
        )
    }

    /// Slots 0 and 4 aim at a crouched target; the rest at a standing one.
    #[test]
    fn two_slots_aim_low() {
        for slot in 0..5i8 {
            let (_, _, _, low) = compute(slot);
            assert_eq!(low, slot == 0 || slot == 4, "slot {slot}");
        }
    }

    /// Each slot group reads a different spawn column pair, so the same enemy
    /// sits somewhere different depending on where you stand.
    #[test]
    fn each_slot_group_reads_its_own_spawn_columns() {
        let record = &enemy_spawn_records()[0][0].clone();
        assert_eq!(spawn_pair_for_slot(record, 0).unwrap(), (1.0, 2.0));
        assert_eq!(spawn_pair_for_slot(record, 1).unwrap(), (1.0, 2.0));
        assert_eq!(spawn_pair_for_slot(record, 2).unwrap(), (3.0, 4.0));
        assert_eq!(spawn_pair_for_slot(record, 3).unwrap(), (-1.0, 5.0));
        assert_eq!(spawn_pair_for_slot(record, 4).unwrap(), (-1.0, 5.0));
        // Out of range yields the zero pair rather than throwing.
        assert_eq!(spawn_pair_for_slot(record, 7).unwrap(), (0.0, 0.0));
    }

    /// A high target above the camera gives positive pitch, below gives
    /// negative -- the sign flip is the branch under test.
    #[test]
    fn the_pitch_sign_follows_the_target_height() {
        let mut world = World {
            enemy_spawn_records: enemy_spawn_records(),
            section_headers: headers(),
            camera_position: vec![0.0, 0.0, 0.0],
            enemy_yaw_degrees: vec![0.0],
            enemy_min_pitch_degrees: vec![0.0],
            enemy_max_pitch_degrees: vec![0.0],
            ..Default::default()
        };

        // Camera at height 0: the standing target (1.8) is above it.
        compute_enemy_aim_bounds(&mut world, 0, 0, 2).unwrap();
        let above = world.enemy_max_pitch_degrees[0];

        // Camera at height 10: the same target is far below.
        world.camera_position[1] = 10.0;
        compute_enemy_aim_bounds(&mut world, 0, 0, 2).unwrap();
        let below = world.enemy_max_pitch_degrees[0];

        assert!(above > below, "{above} should exceed {below}");
        assert!(below < 0.0, "looking down is negative: {below}");
    }

    /// The yaw carries the orientation sign, so mirrored placements differ.
    #[test]
    fn the_yaw_carries_its_orientation_sign() {
        let (left, _, _, _) = compute(3);
        let (right, _, _, _) = compute(2);
        assert_ne!(left.signum(), right.signum(), "{left} vs {right}");
    }
}

/// `EnemyStance`.
pub mod enemy_stance {
    pub const NONE: i8 = -1;
    pub const STANCE_0: i8 = 0;
    pub const STANCE_1: i8 = 1;
    pub const STANCE_2: i8 = 2;
    pub const STANCE_3: i8 = 3;
    pub const STANCE_4: i8 = 4;
    pub const COUNT: usize = 5;
}

/// The animation window each stance plays.
pub fn stance_animation_window(stance: i8) -> (i32, i32) {
    match stance {
        enemy_stance::STANCE_0 => (300, 500),
        enemy_stance::STANCE_1 => (900, 1100),
        enemy_stance::STANCE_2 => (0, 200),
        enemy_stance::STANCE_3 => (1200, 1400),
        enemy_stance::STANCE_4 => (600, 800),
        _ => (0, 0),
    }
}

/// Whether `animateEnemyMovement` reaches the muzzle-flash light node.
///
/// The lit half of the strobe looks the node up through
/// `enemyModelGroups[activeEnemyIndex].find(MUZZLE_FLASH_LIGHT)` and reads its
/// transform, so it needs a real character model. Every other phase of the
/// cycle is pure arithmetic.
pub fn movement_needs_character_model(world: &World, enemy_index: usize) -> bool {
    let elapsed = isub(
        world.enemy_movement_cycle_millis,
        isub(
            world.enemy_movement_cycle_ends_at_millis[enemy_index],
            world.simulation_time_millis as i32,
        ),
    );
    let half = idiv(world.enemy_movement_cycle_millis, 2).expect("literal divisor 2 is non-zero");
    let in_damage_window = elapsed > isub(half, 750) && elapsed < iadd(half, 750);
    in_damage_window && irem(elapsed, 300).expect("literal divisor 300 is non-zero") <= 150
}

/// One step of `drawWorld`, recorded rather than pushed at LCDUI/M3G.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawWorldStep {
    RecordFrame,
    SetClip {
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    },
    SetColor(i32),
    FillRect {
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    },
    BindTarget,
    Render,
    ReleaseTarget,
}

/// Whether `drawWorld` actually renders for a mode.
///
/// **A second, different gate from `GameplayScreen`'s.** That method calls
/// `drawWorld` for seven modes; this one then rejects four -- three of which
/// overlap -- so the world is really drawn for only **`PLAYING`,
/// `SUBLEVEL_CONNECTION`, `ENDING` and `DEATH`**.
///
/// `OPENING_NARRATIVE` appears in this reject list but `GameplayScreen` never
/// calls `drawWorld` for it, so that arm of the guard is redundant.
pub fn draw_world_renders(mode: crate::world_mode::WorldMode) -> bool {
    use crate::world_mode::WorldMode;
    !matches!(
        mode,
        WorldMode::LoadRequested
            | WorldMode::LoadLocation
            | WorldMode::FinalizeSublevelConnection
            | WorldMode::OpeningNarrative
    )
}

/// `fillWorldBackground(Graphics)`.
///
/// The clip and fill rectangles both use the live `World.viewportWidth` and
/// `World.viewportHeight`; they are not inferred from the host framebuffer.
/// This matters on the landscape variant and also keeps the three Java globals
/// under their sole owner rather than passing local copies beside one another.
pub fn fill_world_background(world: &World, steps: &mut Vec<DrawWorldStep>) {
    steps.push(DrawWorldStep::SetClip {
        x: 0,
        y: 0,
        width: world.viewport_width,
        height: world.viewport_height,
    });
    steps.push(DrawWorldStep::SetColor(world.background_color));
    steps.push(DrawWorldStep::FillRect {
        x: 0,
        y: 0,
        width: world.viewport_width,
        height: world.viewport_height,
    });
}

/// `drawWorld(Graphics)`.
///
/// **`recordFrame` runs before the early return**, so the frame-rate counter
/// ticks on loading frames that draw nothing at all -- the measured rate
/// includes frames with no content.
///
/// The whole body sits in a `try`/`catch` that only prints, so a render failure
/// leaves the previous frame on screen rather than crashing.
pub fn draw_world(world: &World, steps: &mut Vec<DrawWorldStep>) {
    // Before the guard, not after.
    steps.push(DrawWorldStep::RecordFrame);
    if !draw_world_renders(world.world_mode) {
        return;
    }
    fill_world_background(world, steps);
    steps.push(DrawWorldStep::BindTarget);
    steps.push(DrawWorldStep::Render);
    steps.push(DrawWorldStep::ReleaseTarget);
}

#[cfg(test)]
mod draw_world_tests {
    use super::*;
    use crate::world_mode::WorldMode;

    const ALL_MODES: [WorldMode; 11] = [
        WorldMode::LoadRequested,
        WorldMode::LoadLocation,
        WorldMode::SublevelConnection,
        WorldMode::Playing,
        WorldMode::LegacyLoadAlias,
        WorldMode::Death,
        WorldMode::WorldMap,
        WorldMode::Dialogue,
        WorldMode::Ending,
        WorldMode::FinalizeSublevelConnection,
        WorldMode::OpeningNarrative,
    ];

    fn world(mode: WorldMode, background_color: i32) -> World {
        World {
            world_mode: mode,
            background_color,
            ..World::default()
        }
    }

    /// The frame counter ticks even when nothing is drawn.
    #[test]
    fn the_frame_counter_ticks_on_empty_frames() {
        for mode in ALL_MODES {
            let mut steps = Vec::new();
            draw_world(&world(mode, 0), &mut steps);
            assert_eq!(steps[0], DrawWorldStep::RecordFrame, "{mode:?}");
        }
    }

    /// Four modes are rejected here, on top of `GameplayScreen`'s own gate.
    #[test]
    fn four_modes_are_rejected_by_the_second_gate() {
        let rejected: Vec<WorldMode> = ALL_MODES
            .into_iter()
            .filter(|mode| !draw_world_renders(*mode))
            .collect();
        assert_eq!(
            rejected,
            vec![
                WorldMode::LoadRequested,
                WorldMode::LoadLocation,
                WorldMode::FinalizeSublevelConnection,
                WorldMode::OpeningNarrative,
            ]
        );
    }

    /// Composing both gates, the world is really drawn for four modes.
    #[test]
    fn the_two_gates_compose_to_four_drawing_modes() {
        let drawing: Vec<WorldMode> = ALL_MODES
            .into_iter()
            .filter(|mode| {
                crate::gameplay_screen::world_is_drawn(*mode) && draw_world_renders(*mode)
            })
            .collect();
        assert_eq!(
            drawing,
            vec![
                WorldMode::SublevelConnection,
                WorldMode::Playing,
                WorldMode::Death,
                WorldMode::Ending,
            ]
        );
    }

    /// `OPENING_NARRATIVE` is rejected here but never reaches this method, so
    /// that arm of the guard cannot fire.
    #[test]
    fn the_narrative_guard_is_unreachable() {
        assert!(!draw_world_renders(WorldMode::OpeningNarrative));
        assert!(
            !crate::gameplay_screen::world_is_drawn(WorldMode::OpeningNarrative),
            "GameplayScreen never calls drawWorld for it"
        );
    }

    /// A drawing frame runs its seven steps in order.
    #[test]
    fn a_drawing_frame_runs_every_step_in_order() {
        let mut steps = Vec::new();
        let world = world(WorldMode::Playing, 0x336699);
        draw_world(&world, &mut steps);
        assert_eq!(
            steps,
            vec![
                DrawWorldStep::RecordFrame,
                DrawWorldStep::SetClip {
                    x: 0,
                    y: 0,
                    width: world.viewport_width,
                    height: world.viewport_height,
                },
                DrawWorldStep::SetColor(0x336699),
                DrawWorldStep::FillRect {
                    x: 0,
                    y: 0,
                    width: world.viewport_width,
                    height: world.viewport_height,
                },
                DrawWorldStep::BindTarget,
                DrawWorldStep::Render,
                DrawWorldStep::ReleaseTarget,
            ]
        );
    }

    /// A rejected frame records the tick and stops.
    #[test]
    fn a_rejected_frame_stops_after_the_tick() {
        let mut steps = Vec::new();
        draw_world(&world(WorldMode::LoadLocation, 0), &mut steps);
        assert_eq!(steps, vec![DrawWorldStep::RecordFrame]);
    }
}
