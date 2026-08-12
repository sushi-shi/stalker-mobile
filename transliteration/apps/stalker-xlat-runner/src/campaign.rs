//! A composed, headless journey through the recovered N70 campaign.
//!
//! This is a production diagnostic, not a second game implementation. Quest
//! phases, rewards, map availability, inventory changes and ending state are
//! never assigned here. They arise from ordinary key delivery through the
//! translated runtime. The explicit affordances are one reproducible initial
//! seed for Java's shared RNG, user-controlled aim angles, and one reported
//! diagnostic position across location 14's proven retail-dead item gate.
//! Enemy promotion, hostile hits and player accuracy consume that one
//! production RNG continuously; it is never reset around a fight or shot.
//! Every other section change uses the authored graph through FIRE or digit 0,
//! including the translated turn/path/finalize/load state machine.

use crate::input::HostKey;
use crate::session::Session;
use stalker_game_xlat::dialogue::{self, speaker};
use stalker_game_xlat::inventory::item_id;
use stalker_game_xlat::inventory_screens::{ActivePanel, InventoryChild};
use stalker_game_xlat::level_limits::level_record;
use stalker_game_xlat::screens::ScreenRef;
use stalker_game_xlat::world_mode::WorldMode;
use std::collections::{HashMap, VecDeque};

#[derive(Debug)]
pub struct CampaignReport {
    pub checkpoints: Vec<String>,
}

fn fail(message: impl Into<String>) -> Result<(), String> {
    Err(message.into())
}

fn press(session: &mut Session, key: HostKey) {
    session.set_key(key, true);
    session.frame();
    session.set_key(key, false);
}

fn begin_fresh_game(session: &mut Session, report: &mut CampaignReport) -> Result<(), String> {
    if session.active_screen() != Some(ScreenRef::Loading) {
        return fail("fresh session did not begin on LoadingScreen");
    }
    session.frame();
    session.frame();
    session.advance_clock(stalker_game_xlat::loading_screen::MINIMUM_SPLASH_MILLIS + 1);
    session.frame();
    if session.active_screen() == Some(ScreenRef::ConfirmationDialog) {
        press(session, HostKey::Backspace);
    }
    if session.active_screen() != Some(ScreenRef::MainMenu) {
        return fail(format!(
            "splash route ended on {:?}, not MainMenu",
            session.active_screen()
        ));
    }

    press(session, HostKey::Enter);
    for _ in 0..2 {
        session.frame();
    }
    if session.world().world_mode != WorldMode::OpeningNarrative {
        return fail(format!(
            "NEW GAME reached {:?}, not the opening narrative",
            session.world().world_mode
        ));
    }
    press(session, HostKey::Escape);
    // New Game activates the pistol and starts its exact 1,000 ms switch
    // animation. A campaign's first real shot cannot occur until that retail
    // guard clears; the initial portal itself is still entered before combat.
    for _ in 0..12 {
        session.advance_clock(100);
        session.frame();
    }
    if session.world().world_mode != WorldMode::Playing
        || session.world().current_location_id != 0
        || session.world().current_sublevel_id != 0
    {
        return fail("opening narrative did not settle in location 0 section 0");
    }
    report.checkpoints.push("fresh game -> location 0".into());
    Ok(())
}

fn walk_initial_portal(session: &mut Session, report: &mut CampaignReport) -> Result<(), String> {
    let connection = first_connection_toward(session, 1)
        .ok_or_else(|| "fresh game has no authored route to section 1".to_string())?;
    let index = connection as usize;
    session.world_mut().aim_yaw_degrees = session.world().connection_yaw_degrees[index];
    session.world_mut().aim_pitch_degrees = (session.world().connection_min_pitch_degrees[index]
        + session.world().connection_max_pitch_degrees[index])
        / 2.0;
    session.frame();
    if !session.world().connection_inside_aim_bounds[index] {
        return fail("fresh-game aim did not reacquire the section-1 portal");
    }
    press(session, HostKey::Enter);
    for _ in 0..400 {
        session.advance_clock(50);
        session.frame();
        if session.world().world_mode == WorldMode::Playing
            && session.world().current_sublevel_id == 1
        {
            report
                .checkpoints
                .push("live portal -> location 0 section 1".into());
            return Ok(());
        }
    }
    fail("fresh-game portal never reached location 0 section 1")
}

fn heal_if_needed(session: &mut Session) -> Result<(), String> {
    let state = &session.runtime().game_state;
    if state.current_health > 60 {
        return Ok(());
    }
    let has_field =
        stalker_game_xlat::inventory::has_inventory_item_short(state, item_id::FIELD_FIRST_AID_KIT);
    let has_military = stalker_game_xlat::inventory::has_inventory_item_short(
        state,
        item_id::MILITARY_FIRST_AID_KIT,
    );
    if !has_field && !has_military {
        return Ok(());
    }
    let before = state.current_health;
    press(session, HostKey::Digit(3));
    if session.runtime().game_state.current_health <= before {
        return fail(format!(
            "first-aid key did not raise health from {before} despite inventory field={has_field} military={has_military}"
        ));
    }
    Ok(())
}

/// Opens the real pause-menu Equipment route and selects one existing item.
/// The caller then supplies FIRE and checks the item-specific result.
fn select_equipment_item(session: &mut Session, item: i16) -> Result<(), String> {
    if !stalker_game_xlat::inventory::has_inventory_item_short(&session.runtime().game_state, item)
    {
        return fail(format!("cannot equip absent inventory item {item}"));
    }
    press(session, HostKey::Backspace);
    if session.active_screen() != Some(ScreenRef::ListMenu) {
        return fail(format!(
            "left soft key opened {:?}, not the pause menu",
            session.active_screen()
        ));
    }
    // RETURN -> EXIT -> (blank row 2 is skipped) -> EQUIPMENT.
    press(session, HostKey::Down);
    press(session, HostKey::Down);
    if session.runtime().list_menu.list.selected_item_index != 3 {
        return fail(format!(
            "pause navigation selected row {}, not EQUIPMENT",
            session.runtime().list_menu.list.selected_item_index
        ));
    }
    press(session, HostKey::Enter);
    if session.active_screen() != Some(ScreenRef::InventoryController)
        || session.runtime().inventory.controller.active_child != Some(InventoryChild::Equipment)
    {
        return fail(format!(
            "EQUIPMENT route reached {:?}/{:?}",
            session.active_screen(),
            session.runtime().inventory.controller.active_child
        ));
    }

    let count = session
        .runtime()
        .game_state
        .fields
        .inventory_item_count
        .max(0) as usize;
    for _ in 0..count {
        let selected = session.runtime().inventory.carousel.player_selected_index;
        let selected_item = session
            .runtime()
            .game_state
            .fields
            .inventory_item_ids
            .get(selected as usize)
            .copied();
        if selected_item == Some(item) {
            break;
        }
        press(session, HostKey::Right);
    }
    let selected = session.runtime().inventory.carousel.player_selected_index;
    if session
        .runtime()
        .game_state
        .fields
        .inventory_item_ids
        .get(selected as usize)
        .copied()
        != Some(item)
    {
        return fail(format!("EquipmentScreen could not select item {item}"));
    }
    Ok(())
}

fn resume_from_equipment(session: &mut Session) -> Result<(), String> {
    press(session, HostKey::Escape);
    if session.active_screen() != Some(ScreenRef::ListMenu) {
        return fail("EquipmentScreen did not return to the pause menu");
    }
    for _ in 0..7 {
        if session.runtime().list_menu.list.selected_item_index == 0 {
            break;
        }
        press(session, HostKey::Down);
    }
    if session.runtime().list_menu.list.selected_item_index != 0 {
        return fail("pause menu could not return to its RETURN row");
    }
    press(session, HostKey::Enter);
    if session.active_screen() != Some(ScreenRef::Gameplay) || session.world().simulation_paused {
        return fail("RETURN did not resume gameplay after using EquipmentScreen");
    }
    Ok(())
}

/// Equips a quest reward through the same pause-menu and EquipmentScreen route
/// available to a player. The item and all derived defence values must already
/// have arisen from gameplay; this helper only sends keys and observes the
/// translated cursor, just as the combat helper only supplies user aim.
fn equip_inventory_item(
    session: &mut Session,
    item: i16,
    report: &mut CampaignReport,
) -> Result<(), String> {
    let defence_before = session.runtime().game_state.fields.bullet_defense_percent;
    select_equipment_item(session, item)?;
    press(session, HostKey::Enter);
    if !stalker_game_xlat::inventory::is_item_equipped(&session.runtime().game_state, item) {
        return fail(format!("EquipmentScreen did not equip item {item}"));
    }
    let defence_after = session.runtime().game_state.fields.bullet_defense_percent;
    if defence_after <= defence_before {
        return fail(format!(
            "equipping item {item} did not raise bullet defence ({defence_before} -> {defence_after})"
        ));
    }

    resume_from_equipment(session)?;
    report.checkpoints.push(format!(
        "pause menu -> EquipmentScreen -> equipped item {item} ({defence_after}% bullet defence)"
    ));
    Ok(())
}

/// Uses the authored anti-radiation pickup through EquipmentScreen before
/// lingering in a radioactive section. Item 103 is a consumable: FIRE removes
/// it from inventory and enables the exact 20-second GameState protection.
fn use_anti_radiation_if_needed(session: &mut Session) -> Result<(), String> {
    let state = &session.runtime().game_state;
    let section = session.world().current_sublevel_id as usize;
    if session.world().section_link_target_or_radiation_class[section] == -1
        || state.fields.anti_radiation_protection_active
        || !stalker_game_xlat::inventory::has_inventory_item_short(
            state,
            item_id::ANTI_RADIATION_COMPLEX,
        )
    {
        return Ok(());
    }
    select_equipment_item(session, item_id::ANTI_RADIATION_COMPLEX)?;
    press(session, HostKey::Enter);
    if !session
        .runtime()
        .game_state
        .fields
        .anti_radiation_protection_active
        || stalker_game_xlat::inventory::has_inventory_item_short(
            &session.runtime().game_state,
            item_id::ANTI_RADIATION_COMPLEX,
        )
    {
        return fail("EquipmentScreen did not consume item 103 and enable radiation protection");
    }
    resume_from_equipment(session)
}

fn defeat_current_section(session: &mut Session) -> Result<(), String> {
    let section = session.world().current_sublevel_id as usize;
    let enemy_count = session.world().enemy_count_by_sublevel[section];
    for _attempt in 0..512 {
        if session.world().world_mode != WorldMode::Playing {
            return fail(format!(
                "section {section} combat entered {:?} with health {}; inventory {:?}; equipped {:?}; bullet defence {}; quest items {:?}",
                session.world().world_mode,
                session.runtime().game_state.current_health,
                session.runtime().game_state.fields.inventory_item_ids,
                session.runtime().game_state.fields.equipped_item_ids_by_slot,
                session.runtime().game_state.fields.bullet_defense_percent,
                session.runtime().game_state.fields.quest_item_ids,
            ));
        }
        let defeated = session.world().enemy_defeated_by_sublevel[section]
            .iter()
            .take(enemy_count.max(0) as usize)
            .filter(|defeated| **defeated)
            .count();
        // Enemies are authored per viewpoint. A section can contain additional
        // undefeated enemies that are deliberately invisible from the current
        // arrival; Java permits departure and interaction as soon as the
        // *visible* undefeated count reaches zero. A later visit from the far
        // viewpoint promotes and fights that other group.
        if defeated == enemy_count.max(0) as usize
            || session.world().visible_undefeated_enemy_count == 0
        {
            heal_if_needed(session)?;
            return Ok(());
        }
        heal_if_needed(session)?;

        // `updateEnemyRuntime` owns active-enemy selection. Wait until it has
        // promoted a live enemy visible from this authored viewpoint instead
        // of assigning active/visible state in the diagnostic.
        let active = session.world().active_enemy_index;
        if active < 0
            || active >= enemy_count
            || session.world().enemy_defeated_by_sublevel[section][active as usize]
            || !session.world().enemy_visible_at_current_viewpoint[active as usize]
        {
            session.advance_clock(100);
            session.frame();
            continue;
        }

        // A player changes these two angles with the direction keys. The next
        // world frame computes `enemyInsideAimBounds`; the following game-state
        // frame runs `acquireEnemyAim` and publishes the hostile target used by
        // FIRE one frame later.
        {
            let world = session.world_mut();
            world.aim_yaw_degrees = world.enemy_yaw_degrees[active as usize];
            world.aim_pitch_degrees = (world.enemy_min_pitch_degrees[active as usize]
                + world.enemy_max_pitch_degrees[active as usize])
                / 2.0;
        }
        session.frame();
        if session.world().active_enemy_index != active {
            continue;
        }
        session.frame();
        if !session
            .runtime()
            .game_state
            .fields
            .hostile_target_in_crosshair
            || session.world().aimed_enemy_index != active
        {
            session.advance_clock(100);
            session.frame();
            continue;
        }

        let defeated_before = defeated;
        // Do not reseed accuracy here. `updateEnemyRuntime`, hostile attacks,
        // and this shot all consume the session's one shared Java Random in
        // production order; a miss simply returns to the promotion/aim loop.
        press(session, HostKey::Enter);
        if session.world().world_mode != WorldMode::Playing {
            return fail(format!(
                "FIRE at enemy {active} entered {:?} instead of resolving combat",
                session.world().world_mode
            ));
        }
        let defeated_after = session.world().enemy_defeated_by_sublevel[section]
            .iter()
            .take(enemy_count.max(0) as usize)
            .filter(|defeated| **defeated)
            .count();
        if defeated_after > defeated_before {
            // Let the exact 500 ms death animation finish before waiting for
            // `updateEnemyRuntime` to promote the next authored enemy.
            session.advance_clock(600);
            session.frame();
        }
    }
    let defeated = session.world().enemy_defeated_by_sublevel[section]
        .iter()
        .take(enemy_count.max(0) as usize)
        .filter(|defeated| **defeated)
        .count();
    let fields = &session.runtime().game_state.fields;
    fail(format!(
        "section {section} stopped at {defeated}/{enemy_count} defeated: active={}, aimed={}, hostile={}, visible={}, health={}, switch={}, reload={}, ammo={}, accuracy={}, effects={:?}",
        session.world().active_enemy_index,
        session.world().aimed_enemy_index,
        fields.hostile_target_in_crosshair,
        session.world().visible_undefeated_enemy_count,
        session.runtime().game_state.current_health,
        fields.weapon_switch_animation_active,
        fields.weapon_reload_animation_active,
        fields.weapon_ammo_by_slot[0],
        fields.weapon_accuracy_percent,
        session.last_gameplay_effects(),
    ))
}

/// Returns the first authored connection on a usable route from the player's
/// exact `(section, arrival viewpoint)` to `target_section`.
///
/// A viewpoint is both an outgoing connection and the position the player is
/// standing on. FIRE excludes that current connection, while digit 0 invokes
/// `tryEnterAdjacentLevel(currentConnectionIndex)` directly as the dedicated
/// backtrack action. The search therefore tracks arrival viewpoint as part of
/// its state instead of pretending the level is a section-only graph. Forward
/// locked edges use the same quest-item rule as `findNearbyUsable...`; the
/// occupied return edge follows digit 0's exact direct-call behavior.
fn first_connection_toward(session: &Session, target_section: i8) -> Option<i8> {
    let world = session.world();
    let start = (world.current_sublevel_id, world.current_connection_index);
    if start.0 == target_section {
        return None;
    }

    let mut queue = VecDeque::from([start]);
    let mut predecessor: HashMap<(i8, i8), ((i8, i8), i8)> = HashMap::new();
    predecessor.insert(start, (start, -1));
    let mut found = None;

    while let Some((section, arrival)) = queue.pop_front() {
        let count = world.viewpoint_count_by_sublevel[section as usize];
        for connection in 0..count {
            let raw_destination =
                world.viewpoint_destinations[section as usize][connection as usize][0];
            let raw_viewpoint =
                world.viewpoint_destinations[section as usize][connection as usize][1];
            if raw_destination <= 0 || raw_viewpoint <= 0 {
                continue;
            }
            let needs_no_item = world.viewpoint_records[section as usize][connection as usize]
                [level_record::VIEWPOINT_REQUIRED_ITEM_FLAG]
                == 0.0;
            if connection != arrival
                && !needs_no_item
                && !stalker_game_xlat::inventory::contains_item_id(
                    world.viewpoint_required_item_ids[section as usize][connection as usize] as i32,
                    &session.runtime().game_state.fields.quest_item_ids,
                )
            {
                continue;
            }
            let next = (raw_destination - 1, raw_viewpoint - 1);
            if predecessor.contains_key(&next) {
                continue;
            }
            predecessor.insert(next, ((section, arrival), connection));
            if next.0 == target_section {
                found = Some(next);
                break;
            }
            queue.push_back(next);
        }
        if found.is_some() {
            break;
        }
    }

    let mut cursor = found?;
    let mut first = None;
    while cursor != start {
        let (parent, connection) = predecessor[&cursor];
        first = Some(connection);
        cursor = parent;
    }
    first
}

/// A real FIRE-driven section transition. The diagnostic supplies only the aim
/// angles a player controls; the translated connection scan chooses the edge,
/// `tryEnterAdjacentLevel` starts it, and the complete turn/path/finalize/load
/// state machine advances on ordinary frames.
fn traverse_live_connection(session: &mut Session, connection: i8) -> Result<(), String> {
    let source = session.world().current_sublevel_id;
    let count = session.world().viewpoint_count_by_sublevel[source as usize];
    if connection < 0 || connection >= count {
        return fail(format!(
            "section {source} has no authored connection {connection}"
        ));
    }
    let backtracking = connection == session.world().current_connection_index;

    // FINALIZE constructs the destination and changes it to PLAYING, but the
    // already-selected FINALIZE arm does not also execute PLAYING's visibility
    // update. Give every arrival its first ordinary PLAYING frame before using
    // `visibleUndefeatedEnemyCount` to decide whether Java permits departure.
    session.frame();
    use_anti_radiation_if_needed(session)?;
    if !session.world().sublevel_cleared_by_location[session.world().current_location_id as usize]
        [source as usize]
        && session.world().visible_undefeated_enemy_count != 0
    {
        defeat_current_section(session)?;
    }

    // `GameState.tryEnterAdjacentLevel` has a separate death-animation guard:
    // even a cleared section cannot be left while `dyingEnemyIndex != -1`.
    // Enemy animation is interval-driven, so one frame 600 ms after the last
    // shot is not necessarily the frame which consumes the strict >500 ms
    // deadline. A real player simply remains in the room during this period.
    for _ in 0..50 {
        if session.world().dying_enemy_index == -1 {
            break;
        }
        session.advance_clock(100);
        session.frame();
    }
    if session.world().dying_enemy_index != -1 {
        return fail(format!(
            "section {source} death animation for enemy {} did not finish in 5000 ms",
            session.world().dying_enemy_index,
        ));
    }

    let index = connection as usize;
    if !backtracking {
        let yaw = session.world().connection_yaw_degrees[index];
        let pitch = (session.world().connection_min_pitch_degrees[index]
            + session.world().connection_max_pitch_degrees[index])
            / 2.0;
        session.world_mut().aim_yaw_degrees = yaw;
        session.world_mut().aim_pitch_degrees = pitch;
        session.frame();
        if !session.world().connection_inside_aim_bounds[index] {
            return fail(format!(
                "authored aim did not acquire section {source} connection {connection}"
            ));
        }
    }

    let mode_before_fire = session.world().world_mode;
    let nearby_before_fire = session.world().nearby_sublevel_connection_index;
    let ammo_before_fire = session.runtime().game_state.fields.weapon_ammo_by_slot[0];
    let map_pending_before_fire = session.runtime().hud.timing.map_travel_complete_pending;
    let portal_key = if backtracking {
        HostKey::Digit(0)
    } else {
        HostKey::Enter
    };
    press(session, portal_key);
    if !matches!(
        session.world().world_mode,
        WorldMode::SublevelConnection | WorldMode::FinalizeSublevelConnection
    ) || session.world().source_viewpoint_index != connection
    {
        let required = session.world().viewpoint_required_item_ids[source as usize][index];
        return fail(format!(
            "{} selected section {source} connection {} in mode {:?}, expected {connection}: beforeMode={mode_before_fire:?} nearby={nearby_before_fire}->{} ammo={ammo_before_fire}->{} mapPending={map_pending_before_fire}->{} arrival={} inside={} free={} required={} hasRequired={} cleared={} visible={} dying={} paused={} ending={} resumePending={} hidden={} hostile={} destination={:?} effects={:?}",
            if backtracking { "digit 0" } else { "FIRE" },
            session.world().source_viewpoint_index,
            session.world().world_mode,
            session.world().nearby_sublevel_connection_index,
            session.runtime().game_state.fields.weapon_ammo_by_slot[0],
            session.runtime().hud.timing.map_travel_complete_pending,
            session.world().current_connection_index,
            session.world().connection_inside_aim_bounds[index],
            session.world().connection_needs_no_item[index],
            required,
            stalker_game_xlat::inventory::contains_item_id(
                required as i32,
                &session.runtime().game_state.fields.quest_item_ids,
            ),
            session.world().sublevel_cleared_by_location
                [session.world().current_location_id as usize][source as usize],
            session.world().visible_undefeated_enemy_count,
            session.world().dying_enemy_index,
            session.world().simulation_paused,
            session.runtime().game_state.fields.ending_cutscene_active,
            session.runtime().canvas.resume_repaint_pending,
            session.runtime().canvas.hidden,
            session.runtime().game_state.fields.hostile_target_in_crosshair,
            session.world().viewpoint_destinations[source as usize][index],
            session.last_gameplay_effects(),
        ));
    }
    let destination = session.world().next_sublevel_id;
    for _ in 0..80 {
        session.advance_clock(250);
        session.frame();
        if session.world().current_sublevel_id == destination
            && !matches!(
                session.world().world_mode,
                WorldMode::SublevelConnection | WorldMode::FinalizeSublevelConnection
            )
        {
            return Ok(());
        }
    }
    fail(format!(
        "section {source} connection {connection} did not settle in 20000 ms"
    ))
}

fn enter_section(session: &mut Session, section: i8) -> Result<(), String> {
    for _ in 0..64 {
        if session.world().current_sublevel_id == section {
            return Ok(());
        }
        let connection = first_connection_toward(session, section).ok_or_else(|| {
            let world = session.world();
            let graph = (0..world.sublevel_count.max(0) as usize)
                .map(|source| {
                    let edges = (0..world.viewpoint_count_by_sublevel[source].max(0) as usize)
                        .map(|edge| {
                            format!(
                                "{edge}->{:?}/item{}",
                                world.viewpoint_destinations[source][edge],
                                world.viewpoint_required_item_ids[source][edge]
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(",");
                    format!("{source}[{edges}]")
                })
                .collect::<Vec<_>>()
                .join(" ");
            format!(
                "no usable authored route from section {} viewpoint {} to section {section}; quest items {:?}; graph {graph}",
                session.world().current_sublevel_id,
                session.world().current_connection_index,
                session.runtime().game_state.fields.quest_item_ids,
            )
        })?;
        traverse_live_connection(session, connection)?;
    }
    fail(format!(
        "authored navigation did not reach section {section} within 64 transitions"
    ))
}

/// Location 14's retail entrance graph is unsatisfiable. `loadLocation` clears
/// every quest-item slot, but section 1's only forward edge requires item 127;
/// the first 127 award is in section 6 behind that edge. The identical `l14`
/// blob ships in all twenty M3G archives. Preserve that retail defect rather
/// than granting the key, and make the one diagnostic position explicit in the
/// campaign report so this journey never claims a continuous player route.
fn enter_location_14_dead_gate(
    session: &mut Session,
    target: i8,
    report: &mut CampaignReport,
) -> Result<(), String> {
    if session.world().current_location_id != 14
        || session.world().current_sublevel_id != 0
        || session.world().current_connection_index != 0
        || target != 7
        || session
            .runtime()
            .game_state
            .fields
            .quest_item_ids
            .iter()
            .any(|item| *item != -1)
        || first_connection_toward(session, target).is_some()
    {
        return fail("location-14 retail dead-gate preconditions changed");
    }
    session
        .enter_sublevel_for_diagnostic(target)
        .map_err(|error| error.to_string())?;
    // Direct positioning performs the load/finalize transaction but, like a
    // real FINALIZE frame, does not also execute PLAYING's visibility arm.
    // The next ordinary frame is what publishes the enemies guarding trigger
    // 58; eligibility must not be decided from the stale zero.
    session.frame();
    report
        .checkpoints
        .push("retail l14 dead gate -> diagnostic section 7 position".into());
    Ok(())
}

fn earn_map_from_section(
    session: &mut Session,
    section: i8,
    report: &mut CampaignReport,
) -> Result<(), String> {
    enter_section(session, section)?;
    defeat_current_section(session)?;
    if !session.runtime().game_state.fields.map_available {
        return fail(format!(
            "location {} section {section} clear did not award the map",
            session.world().current_location_id
        ));
    }
    report.checkpoints.push(format!(
        "cleared location {} section {section} -> earned map",
        session.world().current_location_id
    ));
    Ok(())
}

fn activate_map_trigger(
    session: &mut Session,
    section: i8,
    entity: i8,
    expected_trigger: i16,
    report: &mut CampaignReport,
) -> Result<(), String> {
    enter_section(session, section)?;
    if !session.world().sublevel_cleared_by_location[session.world().current_location_id as usize]
        [section as usize]
        && session.world().visible_undefeated_enemy_count != 0
    {
        defeat_current_section(session)?;
    }
    let actual =
        stalker_game_xlat::world_updates::get_dialogue_trigger_code(session.world(), entity)
            .map_err(|error| error.to_string())?;
    if actual != expected_trigger {
        return fail(format!(
            "location {} section {section} entity {entity} has trigger {actual}, expected {expected_trigger}",
            session.world().current_location_id
        ));
    }
    session
        .aim_at_interactive_for_diagnostic(entity)
        .map_err(|error| error.to_string())?;
    press(session, HostKey::Enter);
    if !session.runtime().game_state.fields.map_available {
        return fail(format!("trigger {expected_trigger} did not enable the map"));
    }
    report.checkpoints.push(format!(
        "used map trigger {expected_trigger} at location {} section {section}",
        session.world().current_location_id
    ));
    Ok(())
}

fn inventory_occurrences(session: &Session, item: i16) -> usize {
    let fields = &session.runtime().game_state.fields;
    fields.inventory_item_ids[..fields.inventory_item_count.max(0) as usize]
        .iter()
        .filter(|candidate| **candidate == item)
        .count()
}

fn connection_is_usable_at_current_aim(session: &Session, index: usize) -> bool {
    let world = session.world();
    if index == world.current_connection_index as usize
        || !world.connection_inside_aim_bounds[index]
    {
        return false;
    }
    world.connection_needs_no_item[index]
        || stalker_game_xlat::inventory::contains_item_id(
            world.viewpoint_required_item_ids[world.current_sublevel_id as usize][index] as i32,
            &session.runtime().game_state.fields.quest_item_ids,
        )
}

/// Finds a point in an interactive's authored aim rectangle which does not
/// also select a usable portal. FIRE checks portals first, so an interactive
/// fully covered by a usable connection rectangle is retail-unreachable.
fn aim_at_interactive_away_from_portals(
    session: &mut Session,
    interactive: i8,
) -> Result<bool, String> {
    let index = interactive as usize;
    let center_yaw = session.world().interactive_yaw_degrees[index];
    let min_pitch = session.world().interactive_min_pitch_degrees[index];
    let max_pitch = session.world().interactive_max_pitch_degrees[index];
    let center_pitch = (min_pitch + max_pitch) / 2.0;
    let pitches = [
        center_pitch,
        min_pitch,
        max_pitch,
        min_pitch + (max_pitch - min_pitch) * 0.25,
        min_pitch + (max_pitch - min_pitch) * 0.75,
    ];
    let mut yaw_offsets = vec![0.0f32];
    for step in 0..20 {
        yaw_offsets.push(-4.75 + step as f32 * 0.5);
    }

    for yaw_offset in yaw_offsets {
        for pitch in pitches {
            session.world_mut().aim_yaw_degrees = center_yaw + yaw_offset;
            session.world_mut().aim_pitch_degrees = pitch;
            session.frame();
            if !session.world().interactive_inside_aim_bounds[index] {
                continue;
            }
            let connection_count = session.world().viewpoint_count_by_sublevel
                [session.world().current_sublevel_id as usize]
                .max(0) as usize;
            if !(0..connection_count)
                .any(|connection| connection_is_usable_at_current_aim(session, connection))
            {
                return Ok(true);
            }
        }
    }

    let interactive_yaw_min = center_yaw - 5.0;
    let interactive_yaw_max = center_yaw + 5.0;
    let world = session.world();
    let section = world.current_sublevel_id as usize;
    let connection_count = world.viewpoint_count_by_sublevel[section].max(0) as usize;
    let covering = (0..connection_count).find(|connection| {
        if !connection_is_usable_at_current_aim(session, *connection) {
            // Re-evaluate eligibility independently of the final sampled aim;
            // only the inside-bounds flag is sample-dependent.
            if *connection == world.current_connection_index as usize {
                return false;
            }
            let eligible = world.connection_needs_no_item[*connection]
                || stalker_game_xlat::inventory::contains_item_id(
                    world.viewpoint_required_item_ids[section][*connection] as i32,
                    &session.runtime().game_state.fields.quest_item_ids,
                );
            if !eligible {
                return false;
            }
        }
        let connection_yaw = world.connection_yaw_degrees[*connection] as i32 as f32;
        connection_yaw - 10.0 <= interactive_yaw_min
            && connection_yaw + 10.0 >= interactive_yaw_max
            && world.connection_min_pitch_degrees[*connection] <= min_pitch
            && world.connection_max_pitch_degrees[*connection] >= max_pitch
    });
    if covering.is_some() {
        return Ok(false);
    }
    Err(format!(
        "interactive {interactive} had no sampled portal-free aim, but no single usable connection geometrically covers its full rectangle"
    ))
}

/// Exercises one authored interaction whose trigger is itself an `ItemId`.
///
/// N70 has two paths in this content class. IDs 101..=126 open a one-item
/// ItemTransferScreen; IDs above 126 (and MAP_UNLOCK 100) apply synchronously.
/// The transfer removes and clears the world record even when carry capacity
/// rejects the item. Expected retention is derived from Java's checked weight
/// mutation, including Enfield's recursive magazine addition.
fn take_authored_item_interaction(
    session: &mut Session,
    section: i8,
    entity: i8,
    expected_item: i16,
    report: &mut CampaignReport,
) -> Result<(), String> {
    enter_section(session, section)?;
    if !session.world().sublevel_cleared_by_location[session.world().current_location_id as usize]
        [section as usize]
        && session.world().visible_undefeated_enemy_count != 0
    {
        defeat_current_section(session)?;
    }

    let location = session.world().current_location_id;
    let actual =
        stalker_game_xlat::world_updates::get_dialogue_trigger_code(session.world(), entity)
            .map_err(|error| error.to_string())?;
    if actual != expected_item {
        return fail(format!(
            "location {location} section {section} entity {entity} has trigger {actual}, expected item {expected_item}"
        ));
    }

    let count_before = session.runtime().game_state.fields.inventory_item_count;
    let weight_before = session
        .runtime()
        .game_state
        .fields
        .current_carry_weight_tenths;
    let maximum_weight = session
        .runtime()
        .game_state
        .fields
        .maximum_carry_weight_tenths;
    let money_before = session.runtime().game_state.fields.money_balance;
    let map_before = session.runtime().game_state.fields.map_available;
    let item_before = inventory_occurrences(session, expected_item);
    let magazine =
        (expected_item == item_id::ENFIELD_L85S).then_some(item_id::ENFIELD_L85S_MAGAZINE);
    let magazine_before = magazine.map_or(0, |item| inventory_occurrences(session, item));

    let item_weight = stalker_game_xlat::game_state::item_weight_tenths_raw(expected_item);
    let item_fits = i32::from(weight_before) + i32::from(item_weight) <= i32::from(maximum_weight);
    let weight_after_item = if item_fits {
        weight_before.wrapping_add(item_weight)
    } else {
        weight_before
    };
    let magazine_weight = magazine
        .map(stalker_game_xlat::game_state::item_weight_tenths_raw)
        .unwrap_or(0);
    let magazine_fits = magazine.is_some()
        && item_fits
        && i32::from(weight_after_item) + i32::from(magazine_weight) <= i32::from(maximum_weight);
    let expected_weight = if magazine_fits {
        weight_after_item.wrapping_add(magazine_weight)
    } else {
        weight_after_item
    };

    if !aim_at_interactive_away_from_portals(session, entity)? {
        report.checkpoints.push(format!(
            "location {location} section {section} entity {entity} item {expected_item} is retail-unreachable behind portal precedence"
        ));
        return Ok(());
    }
    press(session, HostKey::Enter);

    let opens_transfer = expected_item <= dialogue::trigger_code::DIRECT_ITEM_GRANT_ABOVE
        && expected_item != item_id::MAP_UNLOCK;
    if opens_transfer {
        if session.active_screen() != Some(ScreenRef::InventoryController)
            || session.runtime().inventory.controller.active_child
                != Some(InventoryChild::ItemTransfer)
            || session
                .runtime()
                .game_state
                .fields
                .pickup_item_ids
                .as_deref()
                != Some(&[expected_item][..])
        {
            return fail(format!(
                "location {location} section {section} item {expected_item} did not open its one-item transfer"
            ));
        }
        press(session, HostKey::Up);
        press(session, HostKey::Enter);
    }

    let trigger_after =
        stalker_game_xlat::world_updates::get_dialogue_trigger_code(session.world(), entity)
            .map_err(|error| error.to_string())?;
    if session.active_screen() != Some(ScreenRef::Gameplay) || trigger_after != 0 {
        return fail(format!(
            "location {location} section {section} item {expected_item} ended at {:?} with trigger {trigger_after}",
            session.active_screen()
        ));
    }

    let money_amount = match expected_item {
        item_id::MONEY_100 => Some(stalker_game_xlat::quest_reward::PICKUP_MONEY_100),
        item_id::MONEY_25 => Some(stalker_game_xlat::quest_reward::PICKUP_MONEY_25),
        item_id::MONEY_50 => Some(stalker_game_xlat::quest_reward::PICKUP_MONEY_50),
        _ => None,
    };
    if let Some(amount) = money_amount {
        let fields = &session.runtime().game_state.fields;
        if fields.money_balance != money_before.wrapping_add(amount)
            || fields.money_notification_amount != i32::from(amount)
            || fields.inventory_item_count != count_before
            || fields.current_carry_weight_tenths != weight_before
            || fields.map_available != map_before
        {
            return fail(format!(
                "location {location} section {section} money item {expected_item} applied the wrong synchronous mutation: money={money_before}->{}, notice={}, count={count_before}->{}, weight={weight_before}->{}, map={map_before}->{}",
                fields.money_balance,
                fields.money_notification_amount,
                fields.inventory_item_count,
                fields.current_carry_weight_tenths,
                fields.map_available,
            ));
        }
        report.checkpoints.push(format!(
            "location {location} section {section} entity {entity} -> collected money item {expected_item}"
        ));
        return Ok(());
    }

    let item_after = inventory_occurrences(session, expected_item);
    let magazine_after = magazine.map_or(0, |item| inventory_occurrences(session, item));
    let expected_count = count_before + i16::from(item_fits) + i16::from(magazine_fits);
    let fields = &session.runtime().game_state.fields;
    if fields.inventory_item_count != expected_count
        || fields.current_carry_weight_tenths != expected_weight
        || item_after != item_before + usize::from(item_fits)
        || magazine_after != magazine_before + usize::from(magazine_fits)
        || fields.money_balance != money_before
        || fields.map_available != map_before
    {
        return fail(format!(
            "location {location} section {section} item {expected_item} disagreed with Java capacity ordering: fits={item_fits} magazineFits={magazine_fits}, count={count_before}->{}/expected{expected_count}, weight={weight_before}->{}/expected{expected_weight}, occurrences={item_before}->{item_after}, magazine={magazine_before}->{magazine_after}, money={money_before}->{}, map={map_before}->{}",
            fields.inventory_item_count,
            fields.current_carry_weight_tenths,
            fields.money_balance,
            fields.map_available,
        ));
    }
    report.checkpoints.push(format!(
        "location {location} section {section} entity {entity} -> item {expected_item} {}",
        if item_fits {
            "retained"
        } else {
            "rejected at carry limit"
        }
    ));
    Ok(())
}

fn take_authored_item_interactions(
    session: &mut Session,
    records: &[(i8, i8, i16)],
    report: &mut CampaignReport,
) -> Result<(), String> {
    for &(section, entity, item) in records {
        take_authored_item_interaction(session, section, entity, item, report)?;
    }
    Ok(())
}

/// Records an authored item entity which the shipped level graph cannot reach.
/// The trigger is read from the parsed retail record, while the production
/// route search must remain closed from the campaign's current viewpoint.
fn classify_item_behind_unsatisfied_gate(
    session: &Session,
    section: i8,
    entity: i8,
    expected_item: i16,
    required_item: i16,
    report: &mut CampaignReport,
) -> Result<(), String> {
    if first_connection_toward(session, section).is_some()
        || stalker_game_xlat::inventory::contains_item_id(
            i32::from(required_item),
            &session.runtime().game_state.fields.quest_item_ids,
        )
    {
        return fail(format!(
            "location {} section {section} unexpectedly became reachable with gate item {required_item}",
            session.world().current_location_id
        ));
    }
    let actual = session.world().interactive_records[section as usize][entity as usize]
        [level_record::INTERACTIVE_TRIGGER_CODE] as i16;
    if actual != expected_item {
        return fail(format!(
            "unreachable location {} section {section} entity {entity} has item {actual}, expected {expected_item}",
            session.world().current_location_id
        ));
    }
    report.checkpoints.push(format!(
        "location {} section {section} entity {entity} item {expected_item} is retail-unreachable behind absent quest item {required_item}",
        session.world().current_location_id
    ));
    Ok(())
}

fn desired_choice(speaker_id: i16, phase: i8, node: i8) -> i8 {
    match (speaker_id, phase, node) {
        // Fence's second answer declines his radio deal without changing XP;
        // Gutalin's declines the 600-credit level purchase. They let the live
        // campaign cover both NPC screens without selecting a different quest
        // or economy branch.
        (speaker::FENCE, 0, 2) => 1,
        (speaker::GUTALIN, 0, 0) => 1,
        // Galosh's fourth answer opens the optional bandit-base mission.
        (speaker::GALOSH, 0, 0) => 3,
        // With no medkit, Whistler's second answer grants Moonlight; Rusty's
        // corresponding phase then takes that artifact for the radio.
        (speaker::WHISTLER, 0, 1) => 1,
        (speaker::RUSTY, 5, 0) => 1,
        _ => 0,
    }
}

fn drive_dialogue(session: &mut Session, expected_speaker: i16) -> Result<(), String> {
    for _ in 0..80 {
        if session.world().world_mode != WorldMode::Dialogue {
            return Ok(());
        }
        let fields = &session.runtime().game_state.fields;
        if fields.dialogue_speaker_id != expected_speaker {
            return fail(format!(
                "expected speaker {expected_speaker}, got {}",
                fields.dialogue_speaker_id
            ));
        }
        let phase = dialogue::phase_for_speaker(&session.runtime().game_state, expected_speaker);
        let node = fields.dialogue_node_index;
        let desired = desired_choice(expected_speaker, phase, node);
        let layout = fields
            .dialogue_choice_layout
            .as_deref()
            .ok_or_else(|| format!("speaker {expected_speaker} has no choice layout"))?;
        let choice_count = layout.get(node as usize).copied().unwrap_or(0);
        if choice_count > 0 && desired >= choice_count {
            return fail(format!(
                "speaker {expected_speaker} phase {phase} node {node} has {choice_count} choices, not {desired}"
            ));
        }
        while session.runtime().game_state.fields.selected_dialogue_choice < desired {
            press(session, HostKey::Down);
        }
        while session.runtime().game_state.fields.selected_dialogue_choice > desired {
            press(session, HostKey::Up);
        }
        press(session, HostKey::Enter);
        session.advance_clock(50);
    }
    fail(format!(
        "speaker {expected_speaker} dialogue did not terminate"
    ))
}

fn visit_merchant(
    session: &mut Session,
    section: i8,
    entity: i8,
    expected_trigger: i16,
    expected_stock: &[i16],
    report: &mut CampaignReport,
) -> Result<(), String> {
    enter_section(session, section)?;
    if !session.world().sublevel_cleared_by_location[session.world().current_location_id as usize]
        [section as usize]
        && session.world().visible_undefeated_enemy_count != 0
    {
        defeat_current_section(session)?;
    }
    let actual =
        stalker_game_xlat::world_updates::get_dialogue_trigger_code(session.world(), entity)
            .map_err(|error| error.to_string())?;
    if actual != expected_trigger {
        return fail(format!(
            "location {} section {section} entity {entity} has merchant trigger {actual}, expected {expected_trigger}",
            session.world().current_location_id,
        ));
    }

    session
        .aim_at_interactive_for_diagnostic(entity)
        .map_err(|error| error.to_string())?;
    press(session, HostKey::Enter);
    if session.active_screen() != Some(ScreenRef::InventoryController)
        || session.runtime().inventory.controller.active_child != Some(InventoryChild::Trade)
        || session
            .runtime()
            .game_state
            .fields
            .merchant_item_ids
            .as_deref()
            != Some(expected_stock)
    {
        return fail(format!(
            "merchant {expected_trigger} did not open TradeScreen with its authored stock"
        ));
    }
    press(session, HostKey::Escape);
    if session.active_screen() != Some(ScreenRef::Gameplay)
        || stalker_game_xlat::world_updates::get_dialogue_trigger_code(session.world(), entity)
            .map_err(|error| error.to_string())?
            != expected_trigger
    {
        return fail(format!(
            "merchant {expected_trigger} exit did not resume gameplay with reusable trigger"
        ));
    }

    report.checkpoints.push(format!(
        "visited merchant tier {expected_trigger} at location {} section {section}",
        session.world().current_location_id,
    ));
    Ok(())
}

/// Uses the real standard merchant's player carousel to make room for later
/// authored pickups. Quest-critical armour, healing and radiation supplies are
/// retained; ordinary duplicate magazines, artifacts and superseded armour
/// are sold one selected row at a time.
fn sell_surplus_to_standard_merchant(
    session: &mut Session,
    target_weight_tenths: i16,
    report: &mut CampaignReport,
) -> Result<(), String> {
    let section = 0i8;
    let entity = 3i8;
    enter_section(session, section)?;
    let trigger =
        stalker_game_xlat::world_updates::get_dialogue_trigger_code(session.world(), entity)
            .map_err(|error| error.to_string())?;
    if trigger != dialogue::trigger_code::MERCHANT_STANDARD {
        return fail(format!(
            "standard merchant changed from trigger 2 to {trigger} before sell-down"
        ));
    }
    session
        .aim_at_interactive_for_diagnostic(entity)
        .map_err(|error| error.to_string())?;
    press(session, HostKey::Enter);
    if session.active_screen() != Some(ScreenRef::InventoryController)
        || session.runtime().inventory.controller.active_child != Some(InventoryChild::Trade)
        || session.runtime().inventory.trade.active_panel != ActivePanel::PlayerCarousel
    {
        return fail("standard merchant did not reopen on the player carousel");
    }

    let weight_before = session
        .runtime()
        .game_state
        .fields
        .current_carry_weight_tenths;
    let count_before = session.runtime().game_state.fields.inventory_item_count;
    while session
        .runtime()
        .game_state
        .fields
        .current_carry_weight_tenths
        > target_weight_tenths
    {
        let fields = &session.runtime().game_state.fields;
        let count = fields.inventory_item_count.max(0) as usize;
        let field_kits = fields.inventory_item_ids[..count]
            .iter()
            .filter(|item| **item == item_id::FIELD_FIRST_AID_KIT)
            .count();
        let military_kits = fields.inventory_item_ids[..count]
            .iter()
            .filter(|item| **item == item_id::MILITARY_FIRST_AID_KIT)
            .count();
        let sell_index = fields.inventory_item_ids[..count]
            .iter()
            .position(|item| match *item {
                item_id::FORT_12_PISTOL
                | item_id::MERCENARY_OVERALLS
                | item_id::ANTI_RADIATION_COMPLEX => false,
                item_id::FIELD_FIRST_AID_KIT => field_kits > 1,
                item_id::MILITARY_FIRST_AID_KIT => military_kits > 1,
                _ => true,
            })
            .ok_or_else(|| {
                format!(
                    "merchant sell-down stopped at weight {} with only retained supplies {:?}",
                    fields.current_carry_weight_tenths,
                    &fields.inventory_item_ids[..count],
                )
            })?;

        for _ in 0..count {
            if session.runtime().inventory.carousel.player_selected_index as usize == sell_index {
                break;
            }
            press(session, HostKey::Right);
        }
        if session.runtime().inventory.carousel.player_selected_index as usize != sell_index {
            return fail(format!(
                "merchant carousel could not select inventory row {sell_index}"
            ));
        }
        let sold_item = session.runtime().game_state.fields.inventory_item_ids[sell_index];
        let item_count_before = session.runtime().game_state.fields.inventory_item_count;
        press(session, HostKey::Enter);
        if session.runtime().game_state.fields.inventory_item_count != item_count_before - 1 {
            return fail(format!(
                "merchant did not remove sold item {sold_item} at row {sell_index}"
            ));
        }
    }

    let weight_after = session
        .runtime()
        .game_state
        .fields
        .current_carry_weight_tenths;
    let count_after = session.runtime().game_state.fields.inventory_item_count;
    press(session, HostKey::Escape);
    if session.active_screen() != Some(ScreenRef::Gameplay)
        || stalker_game_xlat::world_updates::get_dialogue_trigger_code(session.world(), entity)
            .map_err(|error| error.to_string())?
            != dialogue::trigger_code::MERCHANT_STANDARD
    {
        return fail("merchant sell-down did not resume with the reusable trigger intact");
    }
    report.checkpoints.push(format!(
        "standard merchant sold surplus inventory: count {count_before}->{count_after}, weight {weight_before}->{weight_after}"
    ));
    Ok(())
}

fn talk(
    session: &mut Session,
    section: i8,
    entity: i8,
    expected_speaker: i16,
    report: &mut CampaignReport,
) -> Result<(), String> {
    enter_section(session, section)?;
    // Java suppresses the interactive scan while a live enemy is visible in
    // an uncleared section. Some quest NPCs (notably Manikovskiy) share their
    // section with an authored fight, so win it before attempting FIRE.
    if !session.world().sublevel_cleared_by_location[session.world().current_location_id as usize]
        [section as usize]
        && session.world().visible_undefeated_enemy_count != 0
    {
        defeat_current_section(session)?;
    }
    let actual =
        stalker_game_xlat::world_updates::get_dialogue_trigger_code(session.world(), entity)
            .map_err(|error| error.to_string())?;
    if actual != expected_speaker {
        return fail(format!(
            "location {} section {section} entity {entity} has trigger {actual}, expected speaker {expected_speaker}",
            session.world().current_location_id
        ));
    }
    session
        .aim_at_interactive_for_diagnostic(entity)
        .map_err(|error| error.to_string())?;
    press(session, HostKey::Enter);
    if session.world().world_mode != WorldMode::Dialogue {
        return fail(format!("speaker {expected_speaker} did not open dialogue"));
    }
    drive_dialogue(session, expected_speaker)?;
    report.checkpoints.push(format!(
        "talked to speaker {expected_speaker} at location {} section {section}",
        session.world().current_location_id
    ));
    Ok(())
}

fn travel(
    session: &mut Session,
    destination: i32,
    report: &mut CampaignReport,
) -> Result<(), String> {
    let origin = session.world().current_location_id;
    press(session, HostKey::Escape);
    if session.world().world_mode != WorldMode::WorldMap {
        return fail(format!(
            "location {origin}: right soft key reached {:?}, not the map",
            session.world().world_mode
        ));
    }
    let mut selections = Vec::new();
    for _ in 0..64 {
        selections.push(session.world().selected_map_location_id);
        if session.world().selected_map_location_id == destination {
            break;
        }
        press(session, HostKey::Right);
    }
    if session.world().selected_map_location_id != destination {
        return fail(format!(
            "location {origin}: map could not select destination {destination}; selections={selections:?}, unlocked={}, closed={}, repeatable={}",
            session.world().location_unlocked[destination as usize],
            session.world().location_closed[destination as usize],
            session.world().location_repeatable[destination as usize],
        ));
    }
    press(session, HostKey::Enter);
    let mut crossed_save_reload_boundary = false;
    for _ in 0..400 {
        session.advance_clock(100);
        session.frame();
        if session.runtime().hud.timing.map_travel_complete_pending
            || matches!(
                session.world().world_mode,
                WorldMode::LoadRequested | WorldMode::LoadLocation
            )
        {
            crossed_save_reload_boundary = true;
        }
        if session.world().current_location_id == destination
            && session.world().world_mode == WorldMode::Playing
            && !session.runtime().hud.timing.map_travel_active
            && !session.runtime().hud.timing.map_travel_complete_pending
            && crossed_save_reload_boundary
        {
            report
                .checkpoints
                .push(format!("map travel {origin} -> {destination}"));
            return Ok(());
        }
    }
    fail(format!(
        "map travel {origin} -> {destination} never settled"
    ))
}

fn take_battery_pickup(session: &mut Session, report: &mut CampaignReport) -> Result<(), String> {
    enter_section(session, 8)?;
    // This section has three authored enemies. `updateNearbyInteractives`
    // intentionally returns while any undefeated enemy is visible in an
    // uncleared section, so the Battery cannot be targeted until the fight is
    // won. Do not bypass that guard with a diagnostic aim flag.
    defeat_current_section(session)?;
    let entity = 0;
    let actual =
        stalker_game_xlat::world_updates::get_dialogue_trigger_code(session.world(), entity)
            .map_err(|error| error.to_string())?;
    if actual != dialogue::trigger_code::UNLOCK_MAP_AND_PICKUP_BATTERY {
        return fail(format!("battery entity has trigger {actual}, expected 56"));
    }
    session
        .aim_at_interactive_for_diagnostic(entity)
        .map_err(|error| error.to_string())?;
    press(session, HostKey::Enter);
    if session.active_screen() != Some(ScreenRef::InventoryController) {
        return fail("battery interaction did not open ItemTransferScreen");
    }
    press(session, HostKey::Up);
    press(session, HostKey::Enter);
    press(session, HostKey::Enter);
    if session.active_screen() != Some(ScreenRef::Gameplay)
        || !stalker_game_xlat::inventory::has_inventory_item_short(
            &session.runtime().game_state,
            item_id::BATTERY,
        )
    {
        return fail("taking the scripted pickup did not return with the Battery");
    }
    report
        .checkpoints
        .push("picked up Battery through transfer UI".into());
    Ok(())
}

/// Takes one authored scripted pickup through the concrete transfer screen.
///
/// A weapon has an additional observable recursive mutation: Java adds and
/// activates its matching magazine before appending the weapon itself.
#[allow(clippy::too_many_arguments)]
fn take_single_scripted_pickup(
    session: &mut Session,
    section: i8,
    entity: i8,
    expected_trigger: i16,
    expected_item: i16,
    expected_companion: Option<i16>,
    expect_retained: bool,
    label: &str,
    report: &mut CampaignReport,
) -> Result<(), String> {
    enter_section(session, section)?;
    if !session.world().sublevel_cleared_by_location[session.world().current_location_id as usize]
        [section as usize]
        && session.world().visible_undefeated_enemy_count != 0
    {
        defeat_current_section(session)?;
    }
    let actual =
        stalker_game_xlat::world_updates::get_dialogue_trigger_code(session.world(), entity)
            .map_err(|error| error.to_string())?;
    if actual != expected_trigger {
        return fail(format!(
            "location {} section {section} entity {entity} has trigger {actual}, expected {expected_trigger}",
            session.world().current_location_id,
        ));
    }

    let count_before = session.runtime().game_state.fields.inventory_item_count;
    session
        .aim_at_interactive_for_diagnostic(entity)
        .map_err(|error| error.to_string())?;
    press(session, HostKey::Enter);
    if session.active_screen() != Some(ScreenRef::InventoryController)
        || session.runtime().inventory.controller.active_child != Some(InventoryChild::ItemTransfer)
        || session
            .runtime()
            .game_state
            .fields
            .pickup_item_ids
            .as_deref()
            != Some(&[expected_item][..])
    {
        return fail(format!("{label} did not open its one-item transfer"));
    }

    press(session, HostKey::Up);
    press(session, HostKey::Enter);
    let expected_count = count_before + 1 + i16::from(expected_companion.is_some());
    let retained = stalker_game_xlat::inventory::has_inventory_item_short(
        &session.runtime().game_state,
        expected_item,
    );
    let companion_present = expected_companion.is_none_or(|item| {
        stalker_game_xlat::inventory::has_inventory_item_short(&session.runtime().game_state, item)
    });
    let inventory_outcome_matches = if expect_retained {
        session.runtime().game_state.fields.inventory_item_count == expected_count
            && retained
            && companion_present
    } else {
        session.runtime().game_state.fields.inventory_item_count == count_before && !retained
    };
    if session.active_screen() != Some(ScreenRef::Gameplay)
        || !inventory_outcome_matches
        || stalker_game_xlat::world_updates::get_dialogue_trigger_code(session.world(), entity)
            .map_err(|error| error.to_string())?
            != dialogue::trigger_code::NONE
    {
        let trigger_after =
            stalker_game_xlat::world_updates::get_dialogue_trigger_code(session.world(), entity)
                .map_err(|error| error.to_string())?;
        return fail(format!(
            "taking {label} did not apply its inventory mutations, clear the trigger and resume: screen={:?} count={}->{} expected={} weight={}/{} hasItem={} companion={:?}/{} trigger={} inventory={:?}",
            session.active_screen(),
            count_before,
            session.runtime().game_state.fields.inventory_item_count,
            expected_count,
            session.runtime().game_state.fields.current_carry_weight_tenths,
            session.runtime().game_state.fields.maximum_carry_weight_tenths,
            retained,
            expected_companion,
            companion_present,
            trigger_after,
            session.runtime().game_state.fields.inventory_item_ids,
        ));
    }

    report.checkpoints.push(if expect_retained {
        format!(
            "location {} section {section} -> took {label} through transfer UI",
            session.world().current_location_id,
        )
    } else {
        format!(
            "location {} section {section} -> {label} rejected at carry limit and corpse consumed",
            session.world().current_location_id,
        )
    });
    Ok(())
}

/// Takes location 5 section 2's authored trigger 51 through ordinary aim/FIRE.
///
/// This is the local key for section 11: Java grants MONEY_100 and quest item
/// 128 synchronously, clears the entity, and stays in gameplay. Reaching the
/// Hollow through section 6's clear reward also supplies item 128, but would
/// leave this distinct no-screen dispatcher branch unexercised.
fn collect_hollow_gate_key(
    session: &mut Session,
    report: &mut CampaignReport,
) -> Result<(), String> {
    // Section 2 itself is behind item 127. Its local authored source is the
    // section-3 clear reward, so win that fight first rather than inserting a
    // quest key into the diagnostic state.
    enter_section(session, 3)?;
    defeat_current_section(session)?;
    if !stalker_game_xlat::inventory::contains_item_id(
        item_id::QUEST_ITEM_127 as i32,
        &session.runtime().game_state.fields.quest_item_ids,
    ) {
        return fail("location 5 section 3 did not award trigger-51's gate key 127");
    }
    enter_section(session, 2)?;
    if !session.world().sublevel_cleared_by_location[session.world().current_location_id as usize]
        [2]
        && session.world().visible_undefeated_enemy_count != 0
    {
        defeat_current_section(session)?;
    }

    let entity = 0i8;
    let trigger =
        stalker_game_xlat::world_updates::get_dialogue_trigger_code(session.world(), entity)
            .map_err(|error| error.to_string())?;
    if trigger != dialogue::trigger_code::AWARD_QUEST_ITEMS_140_128 {
        return fail(format!(
            "location 5 section 2 entity 0 has trigger {trigger}, expected {}",
            dialogue::trigger_code::AWARD_QUEST_ITEMS_140_128,
        ));
    }

    let money_before = session.runtime().game_state.fields.money_balance;
    session
        .aim_at_interactive_for_diagnostic(entity)
        .map_err(|error| error.to_string())?;
    press(session, HostKey::Enter);
    if session.active_screen() != Some(ScreenRef::Gameplay)
        || session.runtime().game_state.fields.money_balance != money_before + 100
        || !stalker_game_xlat::inventory::contains_item_id(
            item_id::QUEST_ITEM_128 as i32,
            &session.runtime().game_state.fields.quest_item_ids,
        )
        || stalker_game_xlat::world_updates::get_dialogue_trigger_code(session.world(), entity)
            .map_err(|error| error.to_string())?
            != dialogue::trigger_code::NONE
    {
        return fail("trigger 51 did not award MONEY_100 plus quest item 128 and clear itself");
    }

    report
        .checkpoints
        .push("location 5 section 2 -> trigger 51 awarded money and Hollow gate key".into());
    Ok(())
}

/// Takes location 5 section 11's authored trigger-25 corpse through the real
/// two-item `ItemTransferScreen` sequence.
///
/// This is deliberately separate from the single-item Battery and Flash
/// routes: the first confirmation must leave the screen open and retain the
/// trigger, while the second must clear the trigger and resume gameplay.
fn take_hollow_pickup(session: &mut Session, report: &mut CampaignReport) -> Result<(), String> {
    // Section 11's sole incoming edge requires quest item 128. The preceding
    // trigger-51 interaction earned that local key through ordinary input.
    if !stalker_game_xlat::inventory::contains_item_id(
        item_id::QUEST_ITEM_128 as i32,
        &session.runtime().game_state.fields.quest_item_ids,
    ) {
        return fail("location 5 section 6 did not award quest item 128");
    }
    enter_section(session, 11)?;
    if !session.world().sublevel_cleared_by_location[session.world().current_location_id as usize]
        [11]
        && session.world().visible_undefeated_enemy_count != 0
    {
        defeat_current_section(session)?;
    }

    let entity = 0i8;
    let trigger =
        stalker_game_xlat::world_updates::get_dialogue_trigger_code(session.world(), entity)
            .map_err(|error| error.to_string())?;
    if trigger != dialogue::trigger_code::PICKUP_HOLLOW_AND_MAGAZINE {
        return fail(format!(
            "location 5 section 11 entity 0 has trigger {trigger}, expected {}",
            dialogue::trigger_code::PICKUP_HOLLOW_AND_MAGAZINE,
        ));
    }

    let count_before = session.runtime().game_state.fields.inventory_item_count;
    session
        .aim_at_interactive_for_diagnostic(entity)
        .map_err(|error| error.to_string())?;
    press(session, HostKey::Enter);
    if session.active_screen() != Some(ScreenRef::InventoryController)
        || session.runtime().inventory.controller.active_child != Some(InventoryChild::ItemTransfer)
        || session
            .runtime()
            .game_state
            .fields
            .pickup_item_ids
            .as_deref()
            != Some(&[item_id::HOLLOW, item_id::AKS_74U_MAGAZINE][..])
    {
        return fail("authored Hollow corpse did not open its two-item transfer");
    }

    press(session, HostKey::Up);
    if session.runtime().inventory.item_transfer.active_panel != ActivePanel::CounterpartyCarousel {
        return fail("Hollow transfer did not focus the counterparty carousel");
    }
    press(session, HostKey::Enter);
    if session.active_screen() != Some(ScreenRef::InventoryController)
        || session.runtime().game_state.fields.inventory_item_count != count_before + 1
        || session
            .runtime()
            .game_state
            .fields
            .pickup_item_ids
            .as_deref()
            != Some(&[item_id::AKS_74U_MAGAZINE][..])
        || stalker_game_xlat::world_updates::get_dialogue_trigger_code(session.world(), entity)
            .map_err(|error| error.to_string())?
            != dialogue::trigger_code::PICKUP_HOLLOW_AND_MAGAZINE
    {
        return fail("first Hollow-corpse take did not retain the screen and trigger");
    }

    press(session, HostKey::Enter);
    if session.active_screen() != Some(ScreenRef::Gameplay)
        || session.runtime().game_state.fields.inventory_item_count != count_before + 2
        || session
            .runtime()
            .game_state
            .fields
            .pickup_item_ids
            .as_deref()
            != Some(&[][..])
        || stalker_game_xlat::world_updates::get_dialogue_trigger_code(session.world(), entity)
            .map_err(|error| error.to_string())?
            != dialogue::trigger_code::NONE
        || !stalker_game_xlat::inventory::has_inventory_item_short(
            &session.runtime().game_state,
            item_id::HOLLOW,
        )
        || !stalker_game_xlat::inventory::has_inventory_item_short(
            &session.runtime().game_state,
            item_id::AKS_74U_MAGAZINE,
        )
    {
        return fail("second Hollow-corpse take did not consume the trigger and resume gameplay");
    }

    report
        .checkpoints
        .push("location 5 section 11 -> took Hollow and magazine in two steps".into());
    Ok(())
}

/// Follows location 4's authored key loop: section 9 awards quest item 127 and
/// offers the Flash, and that quest item unlocks section 7's edge to Whistler
/// in section 8. Direct section positioning used to skip this prerequisite.
fn collect_whistler_gate_key(
    session: &mut Session,
    report: &mut CampaignReport,
) -> Result<(), String> {
    enter_section(session, 9)?;
    defeat_current_section(session)?;
    let entity = 0;
    let actual =
        stalker_game_xlat::world_updates::get_dialogue_trigger_code(session.world(), entity)
            .map_err(|error| error.to_string())?;
    if actual != dialogue::trigger_code::AWARD_127_AND_PICKUP_FLASH {
        return fail(format!(
            "Whistler gate-key entity has trigger {actual}, expected {}",
            dialogue::trigger_code::AWARD_127_AND_PICKUP_FLASH,
        ));
    }
    session
        .aim_at_interactive_for_diagnostic(entity)
        .map_err(|error| error.to_string())?;
    press(session, HostKey::Enter);
    if session.active_screen() != Some(ScreenRef::InventoryController)
        || !stalker_game_xlat::inventory::contains_item_id(
            item_id::QUEST_ITEM_127 as i32,
            &session.runtime().game_state.fields.quest_item_ids,
        )
    {
        return fail(
            "section-9 interaction did not award quest item 127 and open ItemTransferScreen",
        );
    }
    // The transfer opens on the player carousel. UP selects the one-item
    // counterparty carousel; FIRE takes Flash and the now-empty pile returns to
    // gameplay through ItemTransferScreen's production route.
    press(session, HostKey::Up);
    press(session, HostKey::Enter);
    if session.active_screen() != Some(ScreenRef::Gameplay)
        || !stalker_game_xlat::inventory::has_inventory_item_short(
            &session.runtime().game_state,
            item_id::FLASH,
        )
    {
        return fail("taking Flash did not close ItemTransferScreen with the gate key retained");
    }
    report
        .checkpoints
        .push("section 9 -> quest item 127 -> unlocked Whistler route".into());
    Ok(())
}

fn activate_radio(session: &mut Session, report: &mut CampaignReport) -> Result<(), String> {
    if !session.runtime().game_state.fields.radio_available {
        return fail("campaign expected an available radio");
    }
    let phase = session.runtime().game_state.fields.radio_dialogue_phase;
    press(session, HostKey::Escape);
    if session.world().world_mode != WorldMode::Dialogue {
        return fail("right soft key did not activate the radio dialogue");
    }
    drive_dialogue(session, speaker::RADIO)?;
    report
        .checkpoints
        .push(format!("completed radio phase {phase}"));
    Ok(())
}

fn spend_at_mole_for_battery_branch(
    session: &mut Session,
    report: &mut CampaignReport,
) -> Result<(), String> {
    let before = session.runtime().game_state.fields.money_balance;
    for _ in 0..100 {
        if session.runtime().game_state.fields.money_balance < 500 {
            report.checkpoints.push(format!(
                "Mole consultations reduced money {before} -> {} for Parent's battery branch",
                session.runtime().game_state.fields.money_balance
            ));
            return Ok(());
        }
        talk(session, 0, 2, speaker::MOLE, report)?;
    }
    fail("Mole dialogue did not reduce money below Parent's 500-credit shortcut")
}

/// Runs a fresh N70 campaign through its longest compatible quest branch.
pub fn run(session: &mut Session) -> Result<CampaignReport, String> {
    let mut report = CampaignReport {
        checkpoints: Vec::new(),
    };
    begin_fresh_game(session, &mut report)?;
    take_authored_item_interactions(
        session,
        &[
            (0, 0, item_id::MONEY_50),
            (0, 1, item_id::MONEY_25),
            (0, 2, item_id::FIELD_FIRST_AID_KIT),
        ],
        &mut report,
    )?;
    walk_initial_portal(session, &mut report)?;
    defeat_current_section(session)?;
    if !session.runtime().game_state.fields.map_available {
        return Err("section-1 clear rewards did not auto-activate the map".into());
    }
    report
        .checkpoints
        .push("defeated section-1 enemies -> earned map".into());

    travel(session, 1, &mut report)?;
    talk(session, 0, 0, speaker::GALOSH, &mut report)?;
    talk(session, 0, 1, speaker::FENCE, &mut report)?;
    talk(session, 0, 4, speaker::WONK, &mut report)?;

    // Optional bandit-base mission first. Returning to the hub clears the
    // transient map flag, so Rusty's still-unspent phase zero then opens the
    // required forest-road job.
    travel(session, 2, &mut report)?;
    take_authored_item_interactions(session, &[(1, 0, item_id::JELLYFISH)], &mut report)?;
    earn_map_from_section(session, 2, &mut report)?;
    travel(session, 1, &mut report)?;
    talk(session, 0, 0, speaker::GALOSH, &mut report)?;
    talk(session, 0, 2, speaker::RUSTY, &mut report)?;
    travel(session, 3, &mut report)?;
    earn_map_from_section(session, 0, &mut report)?;
    travel(session, 1, &mut report)?;
    talk(session, 0, 2, speaker::RUSTY, &mut report)?;

    travel(session, 4, &mut report)?;
    collect_whistler_gate_key(session, &mut report)?;
    talk(session, 8, 0, speaker::WHISTLER, &mut report)?;
    take_authored_item_interactions(
        session,
        &[
            (0, 0, item_id::MONEY_25),
            (4, 0, item_id::AKS_74U_MAGAZINE),
            (7, 0, item_id::MONEY_25),
        ],
        &mut report,
    )?;
    travel(session, 1, &mut report)?;
    talk(session, 0, 2, speaker::RUSTY, &mut report)?;
    activate_radio(session, &mut report)?;

    travel(session, 5, &mut report)?;
    collect_hollow_gate_key(session, &mut report)?;
    take_hollow_pickup(session, &mut report)?;
    talk(session, 10, 3, speaker::COWARD, &mut report)?;
    take_authored_item_interactions(
        session,
        &[
            (0, 0, item_id::MILITARY_FIRST_AID_KIT),
            (0, 1, item_id::AKS_74U_MAGAZINE),
            (3, 0, item_id::MONEY_50),
            (5, 0, item_id::MONEY_25),
            (7, 0, item_id::MONEY_50),
            (7, 1, item_id::MILITARY_FIRST_AID_KIT),
            (10, 0, item_id::FIELD_FIRST_AID_KIT),
            (10, 1, item_id::FLASH),
            (10, 2, item_id::MONEY_100),
        ],
        &mut report,
    )?;
    travel(session, 6, &mut report)?;
    talk(session, 0, 1, speaker::MUZZLE, &mut report)?;
    visit_merchant(
        session,
        0,
        3,
        dialogue::trigger_code::MERCHANT_STANDARD,
        &[
            item_id::FIELD_FIRST_AID_KIT,
            item_id::MILITARY_FIRST_AID_KIT,
            item_id::ANTI_RADIATION_COMPLEX,
            item_id::AKS_74U_MAGAZINE,
            item_id::AK_47,
            item_id::LEATHER_JACKET,
            item_id::CHAIN_ARMOR_JACKET,
            item_id::MERCENARY_OVERALLS,
            item_id::GROZA_OC_14,
            item_id::GROZA_OC_14_MAGAZINE,
        ],
        &mut report,
    )?;

    // Complete Muzzle's optional bandit job before accepting Parent's battery
    // job; Parent's fresh phase then restores the hub's transient map flag.
    travel(session, 8, &mut report)?;
    earn_map_from_section(session, 0, &mut report)?;
    travel(session, 6, &mut report)?;
    talk(session, 0, 1, speaker::MUZZLE, &mut report)?;
    equip_inventory_item(session, item_id::MERCENARY_OVERALLS, &mut report)?;
    sell_surplus_to_standard_merchant(session, 200, &mut report)?;
    spend_at_mole_for_battery_branch(session, &mut report)?;
    talk(session, 0, 0, speaker::PARENT, &mut report)?;

    travel(session, 7, &mut report)?;
    take_single_scripted_pickup(
        session,
        4,
        0,
        dialogue::trigger_code::PICKUP_FIELD_FIRST_AID_KIT,
        item_id::FIELD_FIRST_AID_KIT,
        None,
        true,
        "field first-aid kit",
        &mut report,
    )?;
    take_single_scripted_pickup(
        session,
        7,
        0,
        dialogue::trigger_code::PICKUP_AK_47,
        item_id::AK_47,
        Some(item_id::AKS_74U_MAGAZINE),
        true,
        "AK-47 and its magazine",
        &mut report,
    )?;
    take_battery_pickup(session, &mut report)?;
    take_authored_item_interactions(
        session,
        &[
            (2, 0, item_id::MILITARY_FIRST_AID_KIT),
            (5, 0, item_id::FIELD_FIRST_AID_KIT),
        ],
        &mut report,
    )?;
    travel(session, 6, &mut report)?;
    talk(session, 0, 0, speaker::PARENT, &mut report)?;
    sell_surplus_to_standard_merchant(session, 200, &mut report)?;

    travel(session, 9, &mut report)?;
    take_single_scripted_pickup(
        session,
        0,
        0,
        dialogue::trigger_code::PICKUP_MILITARY_FIRST_AID_KIT,
        item_id::MILITARY_FIRST_AID_KIT,
        None,
        true,
        "military first-aid kit",
        &mut report,
    )?;
    take_single_scripted_pickup(
        session,
        9,
        0,
        dialogue::trigger_code::PICKUP_GROZA_OC_14,
        item_id::GROZA_OC_14,
        Some(item_id::GROZA_OC_14_MAGAZINE),
        true,
        "Groza and its magazine",
        &mut report,
    )?;
    talk(session, 9, 1, speaker::CAP, &mut report)?;
    take_authored_item_interactions(
        session,
        &[
            (2, 0, item_id::MILITARY_FIRST_AID_KIT),
            (3, 0, item_id::AKS_74U_MAGAZINE),
            (4, 0, item_id::ANTI_RADIATION_COMPLEX),
            (6, 0, item_id::CRYSTAL),
            (7, 0, item_id::CHAIN_ARMOR_JACKET),
            (7, 1, item_id::CHAIN_ARMOR_JACKET),
        ],
        &mut report,
    )?;
    classify_item_behind_unsatisfied_gate(
        session,
        8,
        0,
        item_id::HOLLOW,
        item_id::QUEST_ITEM_127,
        &mut report,
    )?;
    classify_item_behind_unsatisfied_gate(
        session,
        8,
        1,
        item_id::FLASH,
        item_id::QUEST_ITEM_127,
        &mut report,
    )?;
    travel(session, 10, &mut report)?;
    talk(session, 6, 0, speaker::MANIKOVSKIY, &mut report)?;
    activate_radio(session, &mut report)?;

    travel(session, 11, &mut report)?;
    earn_map_from_section(session, 0, &mut report)?;
    travel(session, 6, &mut report)?;
    talk(session, 0, 0, speaker::PARENT, &mut report)?;

    travel(session, 12, &mut report)?;
    visit_merchant(
        session,
        0,
        3,
        dialogue::trigger_code::MERCHANT_FULL,
        &[
            item_id::FIELD_FIRST_AID_KIT,
            item_id::MILITARY_FIRST_AID_KIT,
            item_id::ANTI_RADIATION_COMPLEX,
            item_id::AKS_74U_MAGAZINE,
            item_id::AK_47,
            item_id::LEATHER_JACKET,
            item_id::CHAIN_ARMOR_JACKET,
            item_id::MERCENARY_OVERALLS,
            item_id::STALKER_OVERALLS,
            item_id::GROZA_OC_14,
            item_id::GROZA_OC_14_MAGAZINE,
            item_id::ENFIELD_L85S,
            item_id::ENFIELD_L85S_MAGAZINE,
        ],
        &mut report,
    )?;
    talk(session, 0, 1, speaker::GUTALIN, &mut report)?;
    talk(session, 0, 2, speaker::BELOMOR, &mut report)?;
    talk(session, 0, 0, speaker::HOSE, &mut report)?;
    travel(session, 13, &mut report)?;
    earn_map_from_section(session, 0, &mut report)?;
    travel(session, 12, &mut report)?;
    talk(session, 0, 2, speaker::BELOMOR, &mut report)?;
    talk(session, 0, 4, speaker::KAINAZOVSKIY, &mut report)?;
    travel(session, 14, &mut report)?;
    take_authored_item_interactions(
        session,
        &[(0, 0, item_id::MILITARY_FIRST_AID_KIT)],
        &mut report,
    )?;
    take_authored_item_interactions(session, &[(2, 0, item_id::MONEY_100)], &mut report)?;
    if first_connection_toward(session, 0).is_some()
        || session.runtime().game_state.fields.map_available
    {
        return Err(
            "location-14 section-2 pickup no longer ends in its authored one-way trap".into(),
        );
    }
    report
        .checkpoints
        .push("location 14 section 2 is a retail one-way trap with no map escape".into());
    session
        .enter_sublevel_viewpoint_for_diagnostic(0, 0)
        .map_err(|error| error.to_string())?;
    session.frame();
    report
        .checkpoints
        .push("retail l14 section-2 trap -> diagnostic entrance reset".into());
    classify_item_behind_unsatisfied_gate(
        session,
        8,
        0,
        item_id::ENFIELD_L85S,
        item_id::QUEST_ITEM_127,
        &mut report,
    )?;
    enter_location_14_dead_gate(session, 7, &mut report)?;
    activate_map_trigger(
        session,
        7,
        0,
        dialogue::trigger_code::UNLOCK_MAP_ONLY,
        &mut report,
    )?;
    take_authored_item_interactions(session, &[(8, 0, item_id::ENFIELD_L85S)], &mut report)?;
    travel(session, 12, &mut report)?;
    talk(session, 0, 0, speaker::HOSE, &mut report)?;
    talk(session, 0, 4, speaker::KAINAZOVSKIY, &mut report)?;

    travel(session, 15, &mut report)?;
    take_authored_item_interactions(session, &[(3, 0, item_id::SEVA_FLAK_JACKET)], &mut report)?;
    talk(session, 8, 0, speaker::KOBOLD, &mut report)?;
    for _ in 0..20 {
        if session.world().current_location_id == 16
            && session.world().world_mode == WorldMode::Playing
        {
            break;
        }
        session.advance_clock(100);
        session.frame();
    }
    if session.world().current_location_id != 16 {
        return Err("Kobold phase 1 did not load location 16".into());
    }
    talk(session, 0, 3, speaker::KOBOLD, &mut report)?;
    talk(session, 10, 0, speaker::KAINAZOVSKIY, &mut report)?;

    if session.world().current_sublevel_id != 10 {
        return Err("Kainazovskiy dialogue did not leave the player in section 10".into());
    }
    traverse_live_connection(session, 1)?;
    if session.world().world_mode != WorldMode::Dialogue {
        return Err("ending portal did not begin Kobold phase 2".into());
    }
    drive_dialogue(session, speaker::KOBOLD)?;

    for _ in 0..80 {
        // `endingCutsceneActive` deliberately suppresses every gameplay key,
        // including first aid. Survive this authored six-second hostile phase
        // with equipment acquired and equipped before entering the portal.
        session.advance_clock(250);
        session.frame();
        if session.world().world_mode == WorldMode::Dialogue
            && session.runtime().game_state.fields.dialogue_speaker_id == speaker::GHOST
        {
            break;
        }
    }
    if session.runtime().game_state.fields.dialogue_speaker_id != speaker::GHOST
        || session.world().world_mode != WorldMode::Dialogue
    {
        return Err(format!(
            "ending camera never opened Ghost dialogue: mode={:?} health={} armour={} defence={} ending={} second={}",
            session.world().world_mode,
            session.runtime().game_state.current_health,
            session.runtime().game_state.fields.equipped_item_ids_by_slot[2],
            session.runtime().game_state.fields.bullet_defense_percent,
            session.runtime().game_state.fields.ending_cutscene_active,
            session.world().ending_cutscene_second_phase,
        ));
    }
    drive_dialogue(session, speaker::GHOST)?;
    for _ in 0..40 {
        session.advance_clock(250);
        session.frame();
        if session.active_screen() == Some(ScreenRef::MainMenu) {
            report
                .checkpoints
                .push("Ghost -> timed ending -> MainMenu".into());
            return Ok(report);
        }
    }
    Err("timed ending never returned to MainMenu".into())
}
