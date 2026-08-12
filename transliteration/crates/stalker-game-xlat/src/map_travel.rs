//! The world map: availability, selection, and the journey animation's input.
//!
//! Transliterated from `java/src/main/java/defpackage/GameState.java`
//! (original `g.class` in `Stalker_ru_nokn70.jar`) --
//! `isMapLocationAvailable`, `unlockMapLocation`, `rebuildAvailableMapLocations`,
//! `commitMapTravelSelection`, `enterMapTravelScreen`, `hasAlternativeMapLocation`
//! and `handleMapTravelInput`.
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
//!
//! These are `GameState` statics in the original and are split out only to keep
//! `inventory.rs` and `gameplay_input.rs` readable. They straddle `World` and
//! `GameState` -- the three location tables live on `World`, the availability
//! rule and the reward table on `GameState` -- which is why every function here
//! takes both.

use stalker_jvm::math::{iadd, isub};
use stalker_jvm::{java_array_mut, java_array_ref, JavaResult};

use crate::game_state::{map_location_text_index, GameState};
use crate::hud::HudTimingState;
use crate::input_state::InputState;
use crate::level_limits as limits;
use crate::world_mode::{self, WorldMode};
use crate::world_state::World;

/// `isMapLocationAvailable(int)`.
///
/// **The current location is always available**, whatever the three tables say:
/// the final `|| World.currentLocationId == locationId` overrides a closed
/// entry. That is what lets `handleMapTravelInput`'s "already here" branch fire
/// on a location the map would otherwise refuse.
pub fn is_map_location_available(world: &World, location_id: i32) -> JavaResult<bool> {
    Ok((!(*java_array_ref(&world.location_closed, location_id)?)
        && (*java_array_ref(&world.location_repeatable, location_id)?
            || *java_array_ref(&world.location_unlocked, location_id)?))
        || world.current_location_id == location_id)
}

/// `unlockMapLocation(byte)` -- makes the map itself available as a side effect.
pub fn unlock_map_location(
    state: &mut GameState,
    world: &mut World,
    location_id: i8,
) -> JavaResult<()> {
    state.fields.map_available = true;
    *java_array_mut(&mut world.location_unlocked, location_id as i32)? = true;
    Ok(())
}

/// `rebuildAvailableMapLocations()`.
///
/// **Starts at location 1**, so location 0 -- the crash site -- never appears in
/// the pause menu's journal even though `isMapLocationAvailable(0)` is true for
/// a fresh game. A location absent from `mapLocationOrder` is also skipped,
/// because its text index is -1.
///
/// Both arrays are reallocated to **13** entries, `MapLocation.COUNT`, which is
/// exactly the length of `mapLocationOrder`; the counter is a `byte` and is
/// never bounds-checked against them.
pub fn rebuild_available_map_locations(state: &mut GameState, world: &World) -> JavaResult<()> {
    state.fields.available_map_location_text_ids = Some(vec![0; crate::map_location::COUNT]);
    state.fields.available_map_location_ids = Some(vec![0; crate::map_location::COUNT]);
    state.fields.available_map_location_count = 0;
    let mut scan2: i8 = 1;
    loop {
        let location_id = scan2;
        if location_id >= limits::MAX_LOCATIONS as i8 {
            return Ok(());
        }
        if is_map_location_available(world, location_id as i32)? {
            let order_index = map_location_text_index(state, location_id);
            if order_index != -1 {
                let slot = state.fields.available_map_location_count as usize;
                // `(short) (orderIndex + 354)` widened back into an `int[]`.
                state
                    .fields
                    .available_map_location_text_ids
                    .as_mut()
                    .expect("array was allocated at method entry")[slot] =
                    iadd(order_index as i32, crate::map_location::MISSION_TEXT_BASE) as i16 as i32;
                state
                    .fields
                    .available_map_location_ids
                    .as_mut()
                    .expect("array was allocated at method entry")[slot] = location_id;
                state.fields.available_map_location_count =
                    iadd(state.fields.available_map_location_count as i32, 1) as i8;
            }
        }
        scan2 = iadd(location_id as i32, 1) as i8;
    }
}

/// `hasAlternativeMapLocation()` -- is there anywhere else to go?
///
/// Also starts at 1, so being at location 0 with nothing unlocked answers no
/// and the selection keys do nothing at all.
pub fn has_alternative_map_location(world: &World) -> JavaResult<bool> {
    let mut scan2: i8 = 1;
    loop {
        let location_id = scan2;
        if location_id >= limits::MAX_LOCATIONS as i8 {
            return Ok(false);
        }
        if location_id as i32 != world.current_location_id
            && is_map_location_available(world, location_id as i32)?
        {
            return Ok(true);
        }
        scan2 = iadd(location_id as i32, 1) as i8;
    }
}

/// `commitMapTravelSelection()`.
///
/// Runs on *arrival*, not on departure: `enterMapTravelScreen` calls it the
/// moment the map opens, with `currentLocationId` already moved to wherever the
/// last journey ended. So the mission rewards below are paid for the location
/// the player has just reached.
///
/// **The whole reward and closing half is gated on `mapAvailable`.** Before the
/// map is unlocked this only re-wraps the label and re-centres the cursor.
///
/// Closing is derived rather than stored: a location is repeatable exactly when
/// it is one of the three camps (1, 6, 12), and closed exactly when it is not --
/// so arriving anywhere else spends it.
pub fn commit_map_travel_selection(
    font: &crate::bitmap_font::BitmapFontState,
    state: &mut GameState,
    world: &mut World,
    label_lines: &mut Vec<crate::bitmap_font::WrappedLine>,
) -> JavaResult<()> {
    *label_lines = crate::bitmap_font::wrap_text(
        font,
        iadd(
            map_location_text_index(state, world.current_location_id as i8) as i32,
            crate::map_location::MISSION_TEXT_BASE,
        ),
        crate::hud::MAP_LABEL_WIDTH,
        0,
    )?;
    world.selected_map_location_id = world.current_location_id;
    if !state.fields.map_available {
        return Ok(());
    }
    *java_array_mut(&mut world.location_repeatable, world.current_location_id)? =
        world.current_location_id == 1
            || world.current_location_id == 6
            || world.current_location_id == 12;
    *java_array_mut(&mut world.location_closed, world.current_location_id)? =
        !*java_array_ref(&world.location_repeatable, world.current_location_id)?;

    if world.current_location_id == state.map_location_order[0] as i32 {
        state.fields.rusty_dialogue_phase = 3;
        state.fields.experience_points = iadd(
            state.fields.experience_points as i32,
            crate::quest_reward::MISSION_FOREST_ROAD_XP as i32,
        ) as i16;
    }
    if world.current_location_id == state.map_location_order[1] as i32 {
        state.fields.rusty_dialogue_phase = 5;
        state.fields.experience_points = iadd(
            state.fields.experience_points as i32,
            crate::quest_reward::MISSION_SEWERAGE_STALKER_XP as i32,
        ) as i16;
    }
    if world.current_location_id == state.map_location_order[2] as i32 {
        state.fields.galosh_dialogue_phase = 1;
        state.fields.experience_points = iadd(
            state.fields.experience_points as i32,
            crate::quest_reward::MISSION_BANDIT_BASE_XP as i32,
        ) as i16;
    }
    if world.current_location_id == state.map_location_order[3] as i32 {
        state.fields.experience_points = iadd(
            state.fields.experience_points as i32,
            crate::quest_reward::MISSION_BANDIT_DEN_XP as i32,
        ) as i16;
    }
    if world.current_location_id == state.map_location_order[5] as i32 {
        state.fields.muzzle_dialogue_phase = 2;
        state.fields.experience_points = iadd(
            state.fields.experience_points as i32,
            crate::quest_reward::MISSION_COPE_BANDITS_XP as i32,
        ) as i16;
    }
    if world.current_location_id == state.map_location_order[6] as i32 {
        state.fields.parent_dialogue_phase = 2;
        state.fields.experience_points = iadd(
            state.fields.experience_points as i32,
            crate::quest_reward::MISSION_BATTERY_XP as i32,
        ) as i16;
    }
    if world.current_location_id == state.map_location_order[7] as i32 {
        state.fields.experience_points = iadd(
            state.fields.experience_points as i32,
            crate::quest_reward::MISSION_LIQUIDATE_MANIKOVSKIY_XP as i32,
        ) as i16;
    }
    if world.current_location_id == state.map_location_order[9] as i32 {
        state.fields.parent_dialogue_phase = 4;
        state.fields.experience_points = iadd(
            state.fields.experience_points as i32,
            crate::quest_reward::MISSION_EXIT_POINT_XP as i32,
        ) as i16;
    }
    if world.current_location_id == state.map_location_order[10] as i32 {
        state.fields.belomor_dialogue_phase = 2;
        state.fields.experience_points = iadd(
            state.fields.experience_points as i32,
            crate::quest_reward::MISSION_BELOMOR_FRIENDS_XP as i32,
        ) as i16;
    }
    if world.current_location_id == state.map_location_order[11] as i32 {
        state.fields.hose_dialogue_phase = 2;
        state.fields.experience_points = iadd(
            state.fields.experience_points as i32,
            crate::quest_reward::MISSION_SEWERAGE_CD_XP as i32,
        ) as i16;
    }
    if world.current_location_id == state.map_location_order[12] as i32 {
        state.fields.experience_points = iadd(
            state.fields.experience_points as i32,
            crate::quest_reward::MISSION_SECOND_GROUP_SHELTER_XP as i32,
        ) as i16;
    }
    Ok(())
}

/// `enterMapTravelScreen()`.
pub fn enter_map_travel_screen(
    font: &crate::bitmap_font::BitmapFontState,
    state: &mut GameState,
    world: &mut World,
    label_lines: &mut Vec<crate::bitmap_font::WrappedLine>,
) -> JavaResult<()> {
    world_mode::set_world_mode(world, WorldMode::WorldMap);
    commit_map_travel_selection(font, state, world, label_lines)
}

/// `handleMapTravelInput()`.
///
/// Three arms, all reached in order in the same call:
///
/// * confirm -- **ignored entirely while the marker is moving**, which is what
///   stops a second press restarting the journey. Confirming on the location
///   you are already standing on returns to `previousWorldMode` instead of
///   travelling, but only while a world is loaded; after `unloadWorld` it falls
///   through to the journey and reloads the level.
/// * left/up -- the next available location, wrapping past 16 to **1**. The
///   inner `else if` resets to 0 at 16 rather than breaking, so the scan can
///   reach location 0 from the top even though the forward wrap never starts
///   there.
/// * right/down -- the previous available location. Its floor depends on where
///   the player is: 0 when standing at the crash site, 1 everywhere else, and
///   the `do/while` at the crash site breaks on reaching 0 whether or not it is
///   available.
///
/// Both selection arms re-wrap the label afterwards, unconditionally -- even
/// when `hasAlternativeMapLocation` refused and the selection did not move.
#[allow(clippy::too_many_arguments)]
pub fn handle_map_travel_input(
    font: &crate::bitmap_font::BitmapFontState,
    state: &mut GameState,
    world: &mut World,
    input: &mut InputState,
    hud: &mut HudTimingState,
    label_lines: &mut Vec<crate::bitmap_font::WrappedLine>,
    clock: &dyn stalker_platform::Clock,
    effects: &mut Vec<crate::gameplay_input::GameplayInputEffect>,
) -> JavaResult<()> {
    if input.right_soft_key_pressed || input.fire_key_pressed || input.digit5_pressed {
        input.digit5_pressed = false;
        input.fire_key_pressed = false;
        input.right_soft_key_pressed = false;
        if hud.map_travel_active {
            return Ok(());
        }
        if world.selected_map_location_id == world.current_location_id && !world.world_unloaded {
            let previous = world.previous_world_mode;
            world_mode::set_world_mode(world, previous);
            effects.push(crate::gameplay_input::GameplayInputEffect::ReleaseUiImages);
            world.simulation_paused = false;
            return Ok(());
        }
        if !is_map_location_available(world, world.selected_map_location_id)? {
            return Ok(());
        }
        crate::hud::start_map_travel_animation(hud, world, clock);
        world.map_travel_origin_sublevel_id = world.current_sublevel_id;
        world.current_location_id = world.selected_map_location_id;
    }

    if input.left_key_pressed
        || input.up_key_pressed
        || input.digit2_pressed
        || input.digit4_pressed
    {
        input.digit4_pressed = false;
        input.digit2_pressed = false;
        input.up_key_pressed = false;
        input.left_key_pressed = false;
        if has_alternative_map_location(world)? {
            loop {
                world.selected_map_location_id = iadd(world.selected_map_location_id, 1);
                if world.selected_map_location_id > limits::MAX_LOCATIONS as i32 - 1 {
                    world.selected_map_location_id = 1;
                }
                if is_map_location_available(world, world.selected_map_location_id)? {
                    break;
                } else if world.selected_map_location_id == limits::MAX_LOCATIONS as i32 - 1 {
                    world.selected_map_location_id = 0;
                }
            }
        }
        *label_lines = crate::bitmap_font::wrap_text(
            font,
            iadd(
                map_location_text_index(state, world.selected_map_location_id as i8) as i32,
                crate::map_location::MISSION_TEXT_BASE,
            ),
            crate::hud::MAP_LABEL_WIDTH,
            0,
        )?;
    }

    if input.right_key_pressed
        || input.down_key_pressed
        || input.digit8_pressed
        || input.digit6_pressed
    {
        input.digit6_pressed = false;
        input.digit8_pressed = false;
        input.down_key_pressed = false;
        input.right_key_pressed = false;
        let at_start_location = world.current_location_id == 0;
        if has_alternative_map_location(world)? {
            loop {
                world.selected_map_location_id = isub(world.selected_map_location_id, 1);
                if world.selected_map_location_id
                    < (if at_start_location { 0_i8 } else { 1_i8 }) as i32
                {
                    world.selected_map_location_id = limits::MAX_LOCATIONS as i32 - 1;
                }
                if at_start_location && world.selected_map_location_id == 0 {
                    break;
                }
                if is_map_location_available(world, world.selected_map_location_id)? {
                    break;
                }
            }
        }
        *label_lines = crate::bitmap_font::wrap_text(
            font,
            iadd(
                map_location_text_index(state, world.selected_map_location_id as i8) as i32,
                crate::map_location::MISSION_TEXT_BASE,
            ),
            crate::hud::MAP_LABEL_WIDTH,
            0,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use stalker_platform::VirtualClock;

    fn world_with(unlocked: &[usize], closed: &[usize], repeatable: &[usize]) -> World {
        let mut world = World::default();
        for slot in unlocked {
            world.location_unlocked[*slot] = true;
        }
        for slot in closed {
            world.location_closed[*slot] = true;
        }
        for slot in repeatable {
            world.location_repeatable[*slot] = true;
        }
        world
    }

    /// A closed location is unavailable -- unless you are standing on it.
    #[test]
    fn the_current_location_overrides_a_closed_entry() {
        let mut world = world_with(&[5], &[5], &[]);
        assert!(!is_map_location_available(&world, 5).unwrap());
        world.current_location_id = 5;
        assert!(is_map_location_available(&world, 5).unwrap());
    }

    /// A fresh game after `World.resetForNewGame`: only location 1 is
    /// repeatable, and location 0 is where the player stands.
    #[test]
    fn a_fresh_game_offers_exactly_one_destination() {
        let mut world = World::default();
        let mut state = GameState::new();
        let mut hud = crate::hud::HudTimingState::default();
        world_mode::reset_for_new_game(&mut world, &mut state, &mut hud).unwrap();
        let available: Vec<i32> = (0..17)
            .filter(|id| is_map_location_available(&world, *id).unwrap())
            .collect();
        assert_eq!(available, vec![0, 1], "the crash site and the first camp");
        assert!(has_alternative_map_location(&world).unwrap());
    }

    /// The journal starts at location 1, so the crash site is never listed even
    /// though it is available.
    #[test]
    fn the_journal_never_lists_the_crash_site() {
        let mut world = World::default();
        let mut state = GameState::new();
        let mut hud = crate::hud::HudTimingState::default();
        world_mode::reset_for_new_game(&mut world, &mut state, &mut hud).unwrap();
        rebuild_available_map_locations(&mut state, &world).unwrap();
        // Location 1 is repeatable but absent from `mapLocationOrder`, so its
        // text index is -1 and it is skipped as well.
        assert_eq!(state.fields.available_map_location_count, 0);
        assert_eq!(
            state
                .fields
                .available_map_location_ids
                .as_ref()
                .map(Vec::len),
            Some(13)
        );
    }

    /// Confirming while the marker is moving is ignored, and the key is still
    /// consumed.
    #[test]
    fn a_second_confirm_during_the_journey_is_ignored() {
        let font = crate::bitmap_font::BitmapFontState::synthetic();
        let mut state = GameState::new();
        let mut world = World::default();
        let mut hud = crate::hud::HudTimingState {
            map_travel_active: true,
            ..Default::default()
        };
        let mut input = InputState::new();
        input.fire_key_pressed = true;
        let mut lines = Vec::new();
        let mut effects = Vec::new();
        world.current_location_id = 3;
        world.selected_map_location_id = 5;
        handle_map_travel_input(
            &font,
            &mut state,
            &mut world,
            &mut input,
            &mut hud,
            &mut lines,
            &VirtualClock::new(0),
            &mut effects,
        )
        .unwrap();
        assert!(!input.fire_key_pressed, "the key is consumed first");
        assert_eq!(world.current_location_id, 3, "the journey did not restart");
        assert!(effects.is_empty());
    }

    /// Confirming on the location you are standing on returns to the previous
    /// mode and releases the atlases, instead of travelling.
    #[test]
    fn confirming_where_you_stand_returns_to_the_world() {
        let font = crate::bitmap_font::BitmapFontState::synthetic();
        let mut state = GameState::new();
        let mut world = World::default();
        world_mode::set_world_mode(&mut world, WorldMode::Playing);
        world_mode::set_world_mode(&mut world, WorldMode::WorldMap);
        world.effects.clear();
        world.current_location_id = 4;
        world.selected_map_location_id = 4;
        // `instantiateSublevelRuntime` clears this; the class initialiser sets
        // it, so a default `World` has never had a level built.
        world.world_unloaded = false;
        let mut hud = crate::hud::HudTimingState::default();
        let mut input = InputState::new();
        input.right_soft_key_pressed = true;
        let mut lines = Vec::new();
        let mut effects = Vec::new();
        handle_map_travel_input(
            &font,
            &mut state,
            &mut world,
            &mut input,
            &mut hud,
            &mut lines,
            &VirtualClock::new(0),
            &mut effects,
        )
        .unwrap();
        assert_eq!(world.world_mode, WorldMode::Playing);
        assert_eq!(
            effects,
            vec![crate::gameplay_input::GameplayInputEffect::ReleaseUiImages]
        );
        assert!(!world.simulation_paused);
        assert!(!hud.map_travel_active, "no journey was started");
    }

    /// Confirming on a reachable destination starts the animation and moves
    /// `currentLocationId` immediately; the marker only catches up later.
    #[test]
    fn confirming_a_destination_moves_the_location_at_once() {
        let font = crate::bitmap_font::BitmapFontState::synthetic();
        let mut state = GameState::new();
        let mut world = World::default();
        world.location_repeatable[1] = true;
        world.current_sublevel_id = 2;
        world.selected_map_location_id = 1;
        let mut hud = crate::hud::HudTimingState::default();
        let mut input = InputState::new();
        input.digit5_pressed = true;
        let mut lines = Vec::new();
        let mut effects = Vec::new();
        handle_map_travel_input(
            &font,
            &mut state,
            &mut world,
            &mut input,
            &mut hud,
            &mut lines,
            &VirtualClock::new(7_000),
            &mut effects,
        )
        .unwrap();
        assert!(hud.map_travel_active);
        assert_eq!(hud.map_travel_started_at, 7_000);
        assert_eq!(hud.map_travel_start_location, 0, "departed from location 0");
        assert_eq!(world.map_travel_origin_sublevel_id, 2);
        assert_eq!(world.current_location_id, 1);
    }

    /// `commitMapTravelSelection` pays the arrival reward only once the map is
    /// available, and closes a non-camp location behind the player.
    #[test]
    fn arriving_pays_the_mission_reward_and_closes_the_location() {
        let font = crate::bitmap_font::BitmapFontState::synthetic();
        let mut state = GameState::new();
        let mut world = World::default();
        let mut lines = Vec::new();

        // Location 3 is `mapLocationOrder[0]`, worth 20 experience.
        world.current_location_id = 3;
        commit_map_travel_selection(&font, &mut state, &mut world, &mut lines).unwrap();
        assert_eq!(
            state.fields.experience_points, 0,
            "nothing is paid before the map is unlocked"
        );
        assert!(!world.location_closed[3]);

        state.fields.map_available = true;
        commit_map_travel_selection(&font, &mut state, &mut world, &mut lines).unwrap();
        assert_eq!(state.fields.experience_points, 20);
        assert_eq!(state.fields.rusty_dialogue_phase, 3);
        assert!(world.location_closed[3], "not a camp, so it is spent");
        assert!(!world.location_repeatable[3]);

        // Location 6 is a camp: repeatable, never closed.
        world.current_location_id = 6;
        commit_map_travel_selection(&font, &mut state, &mut world, &mut lines).unwrap();
        assert!(world.location_repeatable[6]);
        assert!(!world.location_closed[6]);
    }
}
