//! Campaign-length acceptance runs: complete playthroughs from the retail
//!
//! **Retired comparisons.** Two of the four retired campaign/inventory scenarios
//! live in this file (the other two in `n70_gameplay_oracle.rs`); all are
//! `#[ignore]`d: the shipped game deliberately no longer reproduces the
//! recovered inventory, equipment and armour rules, so holding it to the
//! transliteration frame-for-frame in those areas compares two intended
//! behaviours and fails by design. The recovered rules themselves remain
//! documented in `docs/BEHAVIORAL_DIFFERENCES.md` and executable in the
//! transliteration; the divergences are:
//!
//!   * removing a carried item also clears its equipped slot, where the
//!     recovered `removeInventoryItem` leaves the slot naming the item that
//!     is no longer carried; and
//!   * equipping a suit replaces the previous suit's protection, where the
//!     recovered `assignEquippedItemSlot` only overwrites the slot ID and
//!     never subtracts the old contribution, so recovered protection stacks
//!     with every armour ever worn.
//!
//! Everything else in this file still runs and still compares exactly.
//! new-game boot to the recovered ending, frame-differential on the live
//! reference and candidate sessions.
//!
//! The campaign topology these runs walk was recovered from the dialogue
//! graphs, `GameState.commitMapTravelSelection`, and the level tables:
//!
//! * There is exactly **one ending** — Ghost's finale (`trigger_ending`,
//!   the timed ENDING mode with the continue profile erased) — plus the
//!   timed DEATH failure mode covered by the per-subsystem scenarios.
//! * The mandatory spine is: crash site `/l0` (fight to the map) → village
//!   `/l1` (Rusty's forest-road job, location 3) → Rusty phase 3 (the
//!   sewerage job *or* the radio deal) → radio broadcast 1 (bandits' den,
//!   location 5) → Coward in `/l5` (stalkers' camp, location 6) → Parent
//!   (location 9 by battery quest or payment) → Cap in `/l9` (location 10)
//!   → Manikovskiy in `/l10` — the campaign's one true branch:
//!   - **spare** unlocks Kainazovskiy's camp (location 12) directly;
//!   - **kill** re-raises the radio, broadcast 2 unlocks the exit point
//!     (location 11), whose arrival advances Parent to phase 4, who then
//!     unlocks location 12 — the only route that ever reaches `/l11`.
//! * From location 12: Kainazovskiy unlocks the shelter (location 15),
//!   Kobold's phase-1 jump travels to the closed location 16, and the
//!   quest-item-gated gauntlet ends at the section-6 arrival that begins
//!   the ending cutscene and Ghost's finale.
//! * Optional branches: Galosh's artifact job (location 2), Muzzle's
//!   cope-with-bandits (8), Belomor's friends (13), Hose's CD (14),
//!   Gutalin's training, Fence's deal, Mole's paid hints, Wonk, Whistler
//!   (helped vs refused), and the three merchant tiers.
//!
//! `campaign_coverage.toml` is the machine-checked ledger binding these
//! scenarios to that topology.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use stalker_engine::{GameEvent, GameSession, InputCommand, SaveGame};
use stalker_game_xlat::inventory as reference_inventory;
use stalker_game_xlat::screens::ScreenRef;
use stalker_gameplay_oracle::{content, jar_path, oracle_config, AudioTrace, Pair, N70_CANVAS};
use stalker_linux::input::HostKey;
use stalker_linux::session::Session;

/// A larger lockstep delta for journey rides and quiet frames: the original
/// clamps a frame to 250 ms, so both sides stay inside retail timing while
/// the wall-clock journey animation finishes in fewer compared frames.
const RIDE_DELTA_MILLIS: u64 = 250;

/// Steps compared frames until the world plays again after a journey or a
/// location load.
fn ride(pair: &mut Pair) {
    for _ in 0..900 {
        if pair.candidate_trace().0.mode == "playing" {
            return;
        }
        pair.idle(1, RIDE_DELTA_MILLIS);
    }
    panic!("the journey never arrived");
}

/// One conversation press choosing `index`: the reference moves its persisted
/// selection cursor with UP/DOWN first (compared frames), then both sides
/// take the same advancing press. A terminal line ignores the selection on
/// both sides, so the dismissal press skips the cursor movement.
fn press_choice(pair: &mut Pair, index: usize) {
    let terminal = pair
        .reference
        .runtime()
        .game_state
        .fields
        .dialogue_terminal_state;
    if !terminal {
        for _ in 0..8 {
            let current = pair
                .reference
                .runtime()
                .game_state
                .fields
                .selected_dialogue_choice as usize;
            if current == index {
                break;
            }
            let key = if current < index {
                HostKey::Down
            } else {
                HostKey::Up
            };
            pair.step(&[key], Vec::new(), 100);
        }
        assert_eq!(
            pair.reference
                .runtime()
                .game_state
                .fields
                .selected_dialogue_choice as usize,
            index,
            "the reference selection reached choice {index}"
        );
    }
    pair.step(
        &[HostKey::Enter],
        vec![InputCommand::DialogueChoice { index }],
        100,
    );
}

/// Opens the conversation behind the interactive `code` in the current
/// section and takes the given choice sequence, expecting `exit_mode` when
/// the last press lands.
fn talk_into(pair: &mut Pair, code: i16, choices: &[usize], exit_mode: &str) {
    let index = pair.interactive_with_code(code);
    pair.fire_at_interactive(index);
    assert_eq!(
        pair.candidate_trace().0.mode,
        "dialogue",
        "speaker {code} opened"
    );
    for choice in choices {
        press_choice(pair, *choice);
    }
    assert_eq!(
        pair.candidate_trace().0.mode,
        exit_mode,
        "the conversation with speaker {code} closed into {exit_mode}"
    );
}

/// [`talk_into`] for the common case of a conversation closing into play.
fn talk(pair: &mut Pair, code: i16, choices: &[usize]) {
    talk_into(pair, code, choices, "playing");
}

/// The breadth-first hop plan from the current section to `target` over the
/// ungated sublevel connections.
fn plan_route(pair: &Pair, target: usize) -> Vec<(usize, usize)> {
    let gameplay = pair.candidate.gameplay().unwrap();
    let level = pair.candidate.level_world().unwrap();
    let sections = &level.map().sections;
    let start = gameplay.current_section;
    let mut previous: Vec<Option<(usize, usize)>> = vec![None; sections.len()];
    let mut queue = std::collections::VecDeque::from([start]);
    let mut seen = vec![false; sections.len()];
    seen[start] = true;
    while let Some(section) = queue.pop_front() {
        if section == target {
            break;
        }
        for (viewpoint, connection) in sections[section].viewpoints.iter().enumerate() {
            if connection.transition_kind != 0 {
                continue;
            }
            let Some(destination) = connection.destination_section_index else {
                continue;
            };
            if !seen[destination] {
                seen[destination] = true;
                previous[destination] = Some((section, viewpoint));
                queue.push_back(destination);
            }
        }
    }
    let mut hops = Vec::new();
    let mut cursor = target;
    while cursor != start {
        let (section, viewpoint) =
            previous[cursor].unwrap_or_else(|| panic!("no ungated route to section {target}"));
        hops.push((section, viewpoint));
        cursor = section;
    }
    hops.reverse();
    hops
}

/// Whether a section carries a radiation class.
fn section_is_hot(pair: &Pair, section: usize) -> bool {
    let level = pair.candidate.level_world().unwrap();
    level.map().sections[section]
        .link
        .as_ref()
        .is_some_and(|link| link.section_index.is_some())
}

/// Fights and walks to `target` section: at every hop the visible enemies
/// are cleared through the compared combat loop with first-aid discipline,
/// an anti-radiation complex is activated before a hot section when one is
/// carried, and the connection is entered through the live aim/FIRE path.
fn goto_section(pair: &mut Pair, target: usize) {
    let mut hops_taken = 0u32;
    loop {
        assert!(
            hops_taken < 64,
            "goto_section({target}) exceeded its hop budget at section {} of location {}",
            pair.candidate.gameplay().unwrap().current_section,
            pair.candidate_trace().0.location,
        );
        hops_taken += 1;
        let current = pair.candidate.gameplay().unwrap().current_section;
        if section_is_hot(pair, current)
            && !pair.candidate_trace().0.anti_radiation
            && total_carried(pair, stalker_engine::items::ItemId(103)) > 0
        {
            pair.activate(103);
        }
        pair.clear_visible_enemies_keeping_health(70);
        heal_up(pair);
        if current == target {
            return;
        }
        let hops = plan_route(pair, target);
        let (section, viewpoint) = hops[0];
        assert_eq!(section, current);
        let standing = pair.candidate.gameplay().unwrap().current_connection;
        if standing.max(0) as usize == viewpoint {
            // The connection the player stands on: its aim window is
            // degenerate (the camera is inside it), so the recovered
            // digit-0 arm is the only way through — exactly how the
            // original walks back out of a dead-end room.
            pair.step(
                &[HostKey::Digit(0)],
                vec![InputCommand::EnterCurrentConnection],
                100,
            );
        } else {
            // Press the moment no undefeated enemy is visible: an enemy
            // stepping visible pins the player
            // (`tryEnterSublevelConnection`'s guard, identical on both
            // sides), and the enemy walk cycle can flip visibility during
            // a long steering run.
            for _ in 0..64 {
                if pair.candidate_trace().0.visible_undefeated > 0 {
                    pair.clear_visible_enemies_keeping_health(70);
                }
                pair.fire_at_connection(viewpoint);
                if pair.candidate_trace().0.mode != "playing" {
                    break;
                }
            }
        }
        // A cross-room walk animates through SUBLEVEL_CONNECTION; the
        // standing connection's zero-length walk finalizes immediately.
        if pair.candidate_trace().0.mode == "playing" {
            continue;
        }
        pair.wait_for_playing();
    }
}

/// Field-kit healing through the live 3-key path while a kit is carried and
/// at least one full kit of health is missing.
fn heal_up(pair: &mut Pair) {
    for _ in 0..24 {
        let trace = pair.candidate_trace().0;
        let kits = carried(pair, "field-first-aid-kit") + carried(pair, "military-first-aid-kit");
        if kits == 0 || trace.health + 25 > trace.maximum_health {
            return;
        }
        pair.step(&[HostKey::Digit(3)], vec![InputCommand::UseFirstAid], 100);
    }
}

fn carried(pair: &Pair, item: &str) -> u32 {
    let raw = stalker_engine::items::item_raw_id(item).expect("a known item name");
    total_carried(pair, raw)
}

/// Opens the world map (paying the current location's arrival commit),
/// selects `location` with the forward scan, confirms, and rides to the
/// arrival load.
fn travel_to(pair: &mut Pair, location: i32) {
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "playing", "travel starts from play");
    assert!(trace.map_available, "the map is available for the journey");
    pair.press_map_key();
    assert_eq!(pair.candidate_trace().0.mode, "world-map");
    for _ in 0..20 {
        if pair.candidate_trace().0.selected == location {
            break;
        }
        pair.press_map_next();
    }
    assert_eq!(
        pair.candidate_trace().0.selected,
        location,
        "the selection scan reached location {location}"
    );
    pair.press_map_key();
    ride(pair);
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.location, location, "the journey arrived");
    pair.compare_items("after arriving at location");
}

/// Buys `raw` from the open merchant screen through the live carousel.
fn buy(pair: &mut Pair, raw: stalker_engine::items::ItemId) {
    let shop = pair
        .candidate
        .gameplay()
        .unwrap()
        .shop
        .clone()
        .expect("a merchant screen is open");
    if shop.player_panel_active {
        pair.press_shop_switch();
    }
    let stock = pair
        .candidate
        .gameplay()
        .unwrap()
        .shop
        .clone()
        .unwrap()
        .counterparty_items;
    let target = stock
        .iter()
        .position(|item| *item == raw)
        .unwrap_or_else(|| panic!("the merchant stocks item {raw:?}"));
    for _ in 0..stock.len() {
        let selected = pair
            .candidate
            .gameplay()
            .unwrap()
            .shop
            .clone()
            .unwrap()
            .counterparty_selected as usize;
        if selected == target {
            break;
        }
        pair.press_shop_next();
    }
    let money_before = pair.candidate_trace().0.money;
    let count_before = total_carried(pair, raw);
    pair.press_shop_confirm();
    assert_eq!(
        total_carried(pair, raw),
        count_before + 1,
        "the buy of item {raw:?} landed"
    );
    assert!(
        pair.candidate_trace().0.money < money_before,
        "the buy of item {raw:?} charged the balance"
    );
}

/// Sells one `raw` from the player panel of the open merchant screen.
fn sell(pair: &mut Pair, raw: stalker_engine::items::ItemId) {
    let shop = pair
        .candidate
        .gameplay()
        .unwrap()
        .shop
        .clone()
        .expect("a merchant screen is open");
    if !shop.player_panel_active {
        pair.press_shop_switch();
    }
    let order = pair.candidate.campaign().inventory.clone();
    let target = order
        .iter()
        .position(|item| *item == raw)
        .unwrap_or_else(|| panic!("item {raw:?} is carried"));
    for _ in 0..order.len() {
        let selected = pair
            .reference
            .runtime()
            .inventory
            .carousel
            .player_selected_index as usize;
        if selected == target {
            break;
        }
        pair.press_shop_next();
    }
    let count_before = total_carried(pair, raw);
    pair.press_shop_confirm();
    assert_eq!(
        total_carried(pair, raw),
        count_before.saturating_sub(1),
        "the sale of item {raw:?} landed"
    );
}

fn total_carried(pair: &Pair, raw: stalker_engine::items::ItemId) -> u32 {
    pair.candidate.campaign().held_count(raw)
}

/// Opens the merchant behind `code` in the current section.
fn open_merchant(pair: &mut Pair, code: i16) {
    let merchant = pair.interactive_with_code(code);
    pair.fire_at_interactive(merchant);
    pair.compare_shop("merchant open");
    assert!(
        pair.candidate.gameplay().unwrap().shop.is_some(),
        "the merchant screen opened"
    );
}

/// One compared attribute upgrade on both sides.
fn upgrade(pair: &mut Pair, attribute: usize) {
    {
        let (state, _world, _hud) = pair.reference.interaction_parts();
        reference_inventory::upgrade_attribute(state, attribute as i8).unwrap();
    }
    pair.candidate.upgrade_attribute(attribute).unwrap();
    pair.compare("attribute upgrade");
}

/// Rides an in-flight journey to the frame the reference writes its travel
/// record and returns the candidate's campaign save captured on that exact
/// frame, then keeps riding into play.
fn ride_capturing_save(pair: &mut Pair) -> SaveGame {
    let mut save = None;
    for _ in 0..900 {
        pair.idle(1, RIDE_DELTA_MILLIS);
        let mode = pair.candidate_trace().0.mode;
        if save.is_none() && mode != "world-map" {
            save = Some(pair.candidate.save());
        }
        if mode == "playing" {
            break;
        }
    }
    assert_eq!(pair.candidate_trace().0.mode, "playing");
    save.expect("the checkpoint journey completed")
}

/// Starts a checkpoint journey to `location`, captures the save at the
/// record-write frame, and returns it after the arrival.
fn travel_capturing_save(pair: &mut Pair, location: i32) -> SaveGame {
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "playing");
    assert!(trace.map_available);
    pair.press_map_key();
    for _ in 0..20 {
        if pair.candidate_trace().0.selected == location {
            break;
        }
        pair.press_map_next();
    }
    assert_eq!(pair.candidate_trace().0.selected, location);
    pair.press_map_key();
    let save = ride_capturing_save(pair);
    assert_eq!(pair.candidate_trace().0.location, location);
    pair.compare_items("after the checkpoint arrival");
    save
}

/// The retail continue boot: reopens the persisted profile through the real
/// menu LOADING entry on the reference and `open_continue_map` on the
/// candidate, then confirms the current location to reload the level (the
/// recovered confirm-reloads-level quirk).
fn continue_boot(directory: &Path, save: &SaveGame, seed: i64) -> Pair {
    let mut reference = Session::open_with_storage(&jar_path(), N70_CANVAS, directory)
        .expect("the archive reopens");
    reference.use_virtual_clock(0);
    reference.frame();
    reference.frame();
    reference.advance_clock(stalker_game_xlat::loading_screen::MINIMUM_SPLASH_MILLIS + 1);
    reference.frame();
    assert_eq!(
        reference.active_screen(),
        Some(ScreenRef::ConfirmationDialog)
    );
    reference.set_key(HostKey::Escape, true);
    reference.set_key(HostKey::Escape, false);
    assert_eq!(reference.active_screen(), Some(ScreenRef::MainMenu));
    reference.set_key(HostKey::Right, true);
    reference.set_key(HostKey::Right, false);
    reference.set_key(HostKey::Enter, true);
    reference.set_key(HostKey::Enter, false);
    assert_eq!(reference.active_screen(), Some(ScreenRef::Loading));
    reference.frame();
    assert_eq!(reference.active_screen(), Some(ScreenRef::Gameplay));
    reference.seed_game_random(seed);

    let content = content();
    let mut candidate = GameSession::new(Arc::clone(&content), oracle_config()).unwrap();
    candidate.seed_random(seed);
    candidate.open_continue_map(save).unwrap();
    let now = stalker_game_xlat::loading_screen::MINIMUM_SPLASH_MILLIS as u64 + 1;
    candidate.advance(now, []).unwrap();
    let audio = AudioTrace::at_boot(&reference);
    let mut pair = Pair {
        reference,
        candidate,
        now,
        frame: 0,
        events: Vec::new(),
        audio,
    };
    pair.compare("continue map open");
    pair.compare_items("continue map open");
    assert_eq!(pair.candidate_trace().0.mode, "world-map");

    // Confirm the saved location: the unloaded world falls through to the
    // zero-length journey and reloads the level, writing a fresh save.
    pair.press_map_key();
    ride(&mut pair);
    assert_eq!(pair.candidate_trace().0.mode, "playing");
    pair.compare_items("after the continue reload");
    pair
}

/// Splits the run at a completed checkpoint journey: destroys the reference
/// application (persisting the RMS profile) and boots the retail continue
/// route into a fresh lockstep pair.
fn checkpoint_restart(pair: Pair, directory: &Path, save: &SaveGame, seed: i64) -> Pair {
    let mut pair = pair;
    assert!(pair.reference.has_save(), "the journey wrote the record");
    pair.reference.destroy_application();
    drop(pair);
    continue_boot(directory, save, seed)
}

/// Buys enough supplies from the open merchant to keep the next gauntlet
/// funded: `kits` field first-aid kits and `complexes` anti-radiation
/// complexes, as far as the balance allows.
fn stock_up(pair: &mut Pair, kits: u32, complexes: u32) {
    for _ in 0..kits {
        if pair.candidate_trace().0.money < 100 {
            break;
        }
        buy(pair, stalker_engine::items::ItemId(101));
    }
    for _ in 0..complexes {
        if pair.candidate_trace().0.money < 250 {
            break;
        }
        buy(pair, stalker_engine::items::ItemId(103));
    }
}

/// Sells every carried copy of the listed loot items to the open merchant.
fn sell_loot(pair: &mut Pair, items: &[stalker_engine::items::ItemId]) {
    for item in items {
        while total_carried(pair, *item) > 0 {
            sell(pair, *item);
        }
    }
}

/// Walks the shared `/l16` finale from the arrival section to the ending:
/// Kobold's handover, the two quest-item gates, Kainazovskiy, the ending
/// cutscene, Ghost, and the timed ENDING expiry with the profile erased.
fn finale_l16_to_ending(pair: &mut Pair) {
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.location, 16);
    assert!(trace.closed[16], "the finale location closed at departure");
    // The finale jump writes no save: whatever record the campaign's last
    // travel left is exactly what survives the whole finale.
    let record_before_finale = pair.reference.has_save();

    // Kobold phase 0: the quest-item handover arms Kainazovskiy's phase 2.
    talk(pair, 19, &[0, 0]);
    let trace = pair.candidate_trace().0;
    assert_eq!(
        trace
            .phases
            .iter()
            .find(|(name, _)| *name == "kainazovskiy"),
        Some(&("kainazovskiy", 2))
    );
    assert_eq!(
        trace.phases.iter().find(|(name, _)| *name == "kobold"),
        Some(&("kobold", 0)),
        "the finale jump left Kobold at phase 0"
    );
    pair.compare_items("after the quest-item handover");

    // Through the item-127 gate, then the live gauntlet to Kainazovskiy.
    pair.fire_at_connection(1);
    assert_eq!(pair.candidate_trace().0.mode, "sublevel-connection");
    pair.wait_for_playing();
    goto_section(pair, 10);
    talk(pair, 14, &[0]);
    pair.compare_items("after the second quest item");

    // Through the item-128 gate into the section-6 arrival: the recovered
    // ending trigger opens Kobold's finale line.
    pair.fire_at_connection(1);
    assert_eq!(pair.candidate_trace().0.mode, "sublevel-connection");
    for _ in 0..256 {
        if pair.candidate_trace().0.mode == "dialogue" {
            break;
        }
        pair.idle(1, 100);
    }
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "dialogue", "the arrival began the ending");
    assert_eq!(trace.section, 6);
    press_choice(pair, 0);
    assert_eq!(pair.candidate_trace().0.mode, "playing");

    // The timed cutscene hands off to Ghost; five presses fire the ending.
    for _ in 0..256 {
        if pair.candidate_trace().0.mode == "dialogue" {
            break;
        }
        pair.idle(1, 100);
    }
    assert_eq!(pair.candidate_trace().0.mode, "dialogue");
    assert!(
        pair.events.iter().any(|event| matches!(
            event,
            GameEvent::DialogueStarted { dialogue } if dialogue.as_str() == "ghost"
        )),
        "the candidate opened Ghost's conversation"
    );
    for _ in 0..5 {
        press_choice(pair, 0);
    }
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "ending");
    assert!(pair.candidate.campaign().ending_triggered);
    assert!(
        pair.events
            .iter()
            .any(|event| matches!(event, GameEvent::EndingTriggered)),
        "the candidate reported the ending trigger"
    );
    assert_eq!(
        pair.reference.runtime().app.player_count,
        0,
        "the reference erased the continue profile"
    );

    // The 5000 ms ENDING deadline returns the reference to the menu while
    // the candidate reports the campaign completion; no save was written.
    let deadline = pair
        .candidate
        .gameplay()
        .unwrap()
        .timed_mode_deadline_millis;
    loop {
        let trace = pair.candidate_trace().0;
        assert_eq!(trace.mode, "ending");
        if trace.simulation_time_millis + 100 >= i64::from(deadline) {
            break;
        }
        pair.idle(1, 100);
    }
    pair.step_unchecked(100);
    assert_ne!(
        pair.reference.active_screen(),
        Some(ScreenRef::Gameplay),
        "the reference's ENDING deadline returned it to the menu"
    );
    assert!(
        pair.events
            .iter()
            .any(|event| matches!(event, GameEvent::CampaignCompleted)),
        "the candidate reported the campaign completion"
    );
    assert_eq!(
        pair.reference.has_save(),
        record_before_finale,
        "the finale and the ending write no save"
    );
}

/// The maximal spare-route campaign: a fresh retail profile through every
/// optional job, the sewerage route, the helped Whistler, the battery
/// handover, the spared Manikovskiy, all three merchant tiers, attribute
/// upgrades — split across three retail save/continue sessions — down to
/// Ghost's ending.
#[ignore = "retired: the modern game deliberately diverges from the recovered inventory/equipment/armor rules; see docs/BEHAVIORAL_DIFFERENCES.md"]
#[test]
fn campaign_spare_route_completes_the_ending_across_three_sessions() {
    let Some((mut pair, cleanup)) = Pair::boot("campaign-spare", 0x5EED_C001) else {
        eprintln!("corpus absent; skipping the campaign oracle");
        return;
    };
    let directory: PathBuf = cleanup.0.clone();

    // --- Crash site `/l0`: the authored pickups, then the two bandits
    // guarding the map unlock. ---
    let kit = pair.interactive_with_code(101);
    pair.fire_at_interactive(kit);
    pair.press_shop_switch();
    pair.press_shop_confirm();
    for code in [147i16, 146, 26] {
        let index = pair.interactive_with_code(code);
        pair.fire_at_interactive(index);
    }
    assert_eq!(pair.candidate_trace().0.money, 175);
    goto_section(&mut pair, 1);
    let trace = pair.candidate_trace().0;
    assert!(trace.cleared, "the bandit section cleared");
    assert!(trace.map_available, "the clear reward granted the map");

    // --- Village `/l1`: Wonk, Fence's deal, Galosh's artifact job,
    // Rusty's first job. ---
    travel_to(&mut pair, 1);
    talk(&mut pair, 4, &[0, 0, 0, 0, 0]);
    talk(&mut pair, 5, &[0, 0, 0]);
    let xp_after_fence = pair.candidate_trace().0.experience;
    talk(&mut pair, 7, &[3, 0]);
    talk(&mut pair, 6, &[0, 0, 0, 0]);
    let trace = pair.candidate_trace().0;
    assert!(trace.unlocked[2], "Galosh unlocked the bandits' base");
    assert!(trace.unlocked[3], "Rusty unlocked the forest road");
    assert!(xp_after_fence >= 70, "Fence's deal paid its experience");
    assert_eq!(
        trace.phases.iter().find(|(name, _)| *name == "rusty"),
        Some(&("rusty", 2))
    );

    // --- Galosh's optional artifact mission `/l2`: fight through all three
    // sections to the map re-grant, picking up the Jellyfish. ---
    travel_to(&mut pair, 2);
    assert!(!pair.candidate_trace().0.map_available);
    goto_section(&mut pair, 1);
    let jellyfish = pair.interactive_with_code(120);
    pair.fire_at_interactive(jellyfish);
    pair.compare_shop("jellyfish pickup");
    pair.press_shop_switch();
    pair.press_shop_confirm();
    goto_section(&mut pair, 2);
    assert!(
        pair.candidate_trace().0.map_available,
        "the deep clear reward re-granted the map"
    );

    // --- Forest road `/l3`: Rusty's first mission is the spawn fight. ---
    travel_to(&mut pair, 3);
    goto_section(&mut pair, 0);
    assert!(pair.candidate_trace().0.map_available);

    // --- Back to the village: the map open pays the forest-road commit
    // (Rusty to phase 3), Rusty's sewerage job, and Galosh's thanks. ---
    travel_to(&mut pair, 1);
    let trace = pair.candidate_trace().0;
    assert_eq!(
        trace.phases.iter().find(|(name, _)| *name == "rusty"),
        Some(&("rusty", 3))
    );
    assert_eq!(
        trace.phases.iter().find(|(name, _)| *name == "galosh"),
        Some(&("galosh", 1))
    );
    talk(&mut pair, 6, &[0, 0, 0, 0]);
    talk(&mut pair, 7, &[0, 0]);
    let trace = pair.candidate_trace().0;
    assert!(trace.unlocked[4], "Rusty unlocked the sewerage");
    assert_eq!(
        trace.phases.iter().find(|(name, _)| *name == "rusty"),
        Some(&("rusty", 4))
    );

    // Tier-1 merchant: supplies for the sewerage's radiation stretch.
    open_merchant(&mut pair, 1);
    sell_loot(
        &mut pair,
        &[
            stalker_engine::items::ItemId(107),
            stalker_engine::items::ItemId(108),
            stalker_engine::items::ItemId(109),
        ],
    );
    stock_up(&mut pair, 3, 2);
    pair.press_shop_close();

    // --- Sewerage `/l4`: the live route to the quest-gated Whistler:
    // section 9's clear reward drops quest item 127, the gate at section 7
    // opens on it, and the helped Whistler raises the map. ---
    travel_to(&mut pair, 4);
    pair.activate(103);
    goto_section(&mut pair, 7);
    goto_section(&mut pair, 9);
    assert_eq!(
        total_carried(&pair, stalker_engine::items::ItemId(127)),
        1,
        "the gate key dropped"
    );
    goto_section(&mut pair, 7);
    pair.fire_at_connection(1);
    assert_eq!(
        pair.candidate_trace().0.mode,
        "sublevel-connection",
        "quest item 127 opened the sewerage gate"
    );
    pair.wait_for_playing();
    assert!(carried(&pair, "field-first-aid-kit") > 0);
    talk(&mut pair, 16, &[0, 0, 0]);
    let trace = pair.candidate_trace().0;
    assert!(trace.map_available, "Whistler raised the map");

    // --- Back to the village: the sewerage commit (Rusty to phase 5), the
    // helped-Whistler radio handover, and radio broadcast 1. ---
    travel_to(&mut pair, 1);
    let trace = pair.candidate_trace().0;
    assert_eq!(
        trace.phases.iter().find(|(name, _)| *name == "rusty"),
        Some(&("rusty", 5))
    );
    talk(&mut pair, 6, &[0]);
    let trace = pair.candidate_trace().0;
    assert!(trace.radio, "the helped Whistler branch handed the radio");
    assert_eq!(
        trace.phases.iter().find(|(name, _)| *name == "rusty"),
        Some(&("rusty", 6))
    );
    // The radio outranks the map on the right soft key.
    pair.press_map_key();
    assert_eq!(pair.candidate_trace().0.mode, "dialogue");
    press_choice(&mut pair, 0);
    press_choice(&mut pair, 0);
    let trace = pair.candidate_trace().0;
    assert!(trace.unlocked[5], "the broadcast unlocked the bandits' den");
    assert!(!trace.radio, "the broadcast consumed the radio");

    // --- Bandits' den `/l5`: the live route to Coward, the Flash artifact,
    // and the stalkers'-camp unlock. ---
    travel_to(&mut pair, 5);
    goto_section(&mut pair, 10);
    let flash = pair.interactive_with_code(123);
    pair.fire_at_interactive(flash);
    pair.compare_shop("flash pickup");
    pair.press_shop_switch();
    pair.press_shop_confirm();
    pair.activate(123);
    assert_eq!(pair.candidate_trace().0.maximum_health, 150);
    let money = pair.interactive_with_code(140);
    pair.fire_at_interactive(money);
    talk(&mut pair, 15, &[0, 0]);
    assert!(pair.candidate_trace().0.unlocked[6]);

    // --- Stalkers' camp `/l6`: one Mole hint, Muzzle's job, then spend
    // below 500 at the tier-2 merchant so Parent's choice lands on the
    // battery quest. ---
    travel_to(&mut pair, 6);
    let money_before_mole = pair.candidate_trace().0.money;
    talk(&mut pair, 8, &[0, 0, 0]);
    assert_eq!(
        pair.candidate_trace().0.money,
        money_before_mole - 50,
        "Mole's hint charged its fifty"
    );
    talk(&mut pair, 10, &[0, 0]);
    assert!(pair.candidate_trace().0.unlocked[8]);
    open_merchant(&mut pair, 2);
    sell_loot(
        &mut pair,
        &[
            stalker_engine::items::ItemId(107),
            stalker_engine::items::ItemId(108),
            stalker_engine::items::ItemId(109),
        ],
    );
    let bought_chain = pair.candidate_trace().0.money >= 500;
    if bought_chain {
        buy(&mut pair, stalker_engine::items::ItemId(111));
    }
    while pair.candidate_trace().0.money >= 500 {
        buy(&mut pair, stalker_engine::items::ItemId(101));
    }
    pair.press_shop_close();
    if bought_chain {
        pair.activate(111);
    }
    talk(&mut pair, 9, &[0, 0, 0, 0]);
    let trace = pair.candidate_trace().0;
    assert!(trace.unlocked[7], "Parent opened the battery mission");
    assert_eq!(
        trace.phases.iter().find(|(name, _)| *name == "parent"),
        Some(&("parent", 1))
    );

    // --- Muzzle's mission `/l8`: the spawn fight re-grants the map and
    // drops a leather jacket. ---
    travel_to(&mut pair, 8);
    goto_section(&mut pair, 0);
    assert!(pair.candidate_trace().0.map_available);
    pair.activate(110);

    // --- Back at the camp: the cope-with-bandits commit pays Muzzle's
    // overalls. ---
    travel_to(&mut pair, 6);
    let trace = pair.candidate_trace().0;
    assert_eq!(
        trace.phases.iter().find(|(name, _)| *name == "muzzle"),
        Some(&("muzzle", 2))
    );
    talk(&mut pair, 10, &[0]);
    assert_eq!(
        total_carried(&pair, stalker_engine::items::ItemId(112)),
        1,
        "Muzzle paid the overalls"
    );
    pair.activate(112);

    // --- Battery mission `/l7`: fight to the scripted cache, equip the
    // Battery, and let the map open pay Parent's phase 2. ---
    travel_to(&mut pair, 7);
    goto_section(&mut pair, 8);
    let cache = pair.interactive_with_code(56);
    pair.fire_at_interactive(cache);
    pair.compare_shop("battery cache");
    assert!(pair.candidate_trace().0.map_available);
    pair.press_shop_switch();
    pair.press_shop_confirm();
    pair.press_shop_confirm();
    pair.activate(125);
    assert!(pair.candidate_trace().0.equipped.contains(&125));

    // --- Checkpoint A: the journey back to the camp writes the retail
    // record with the battery equipped and the trade session closed; the
    // run continues through the real menu LOADING entry. ---
    let save = travel_capturing_save(&mut pair, 6);
    let trace = pair.candidate_trace().0;
    assert_eq!(
        trace.phases.iter().find(|(name, _)| *name == "parent"),
        Some(&("parent", 2))
    );
    let mut pair = checkpoint_restart(pair, &directory, &save, 0x5EED_C101);

    // --- Parent's handover: the equipped Battery is deactivated on its way
    // out, and location 9 opens. ---
    talk(&mut pair, 9, &[0]);
    let trace = pair.candidate_trace().0;
    assert!(trace.unlocked[9], "the handover unlocked location 9");
    assert!(!trace.equipped.contains(&125));
    assert_eq!(
        trace.phases.iter().find(|(name, _)| *name == "parent"),
        Some(&("parent", 3))
    );

    // Restock for the radiation gauntlet.
    open_merchant(&mut pair, 2);
    sell_loot(
        &mut pair,
        &[
            stalker_engine::items::ItemId(107),
            stalker_engine::items::ItemId(108),
            stalker_engine::items::ItemId(109),
            stalker_engine::items::ItemId(120),
        ],
    );
    stock_up(&mut pair, 4, 5);
    pair.press_shop_close();

    // --- Location 9 `/l9`: the radiation gauntlet to Cap. ---
    travel_to(&mut pair, 9);
    goto_section(&mut pair, 9);
    talk(&mut pair, 18, &[0, 0, 0]);
    let trace = pair.candidate_trace().0;
    assert!(trace.unlocked[10], "Cap unlocked the liquidation");
    assert!(trace.map_available);

    // --- Manikovskiy `/l10`: the live route to the scientist, spared. ---
    travel_to(&mut pair, 10);
    goto_section(&mut pair, 6);
    talk(&mut pair, 17, &[1, 0]);
    let trace = pair.candidate_trace().0;
    assert!(trace.unlocked[12], "the spared scientist opened the camp");
    assert!(trace.map_available, "the spare branch raised the map");
    assert!(
        !trace
            .phases
            .iter()
            .any(|(name, phase)| *name == "manikovskiy" && *phase != 0),
        "the spare branch keeps Manikovskiy's phase"
    );

    // Spend the accumulated levels before the checkpoint: health first,
    // then endurance for the carry weight.
    let level = pair.candidate_trace().0.player_level;
    let spent: i32 = pair.candidate_trace().0.upgrades.iter().sum();
    for index in 0..(level - spent).max(0) {
        upgrade(&mut pair, if index % 2 == 0 { 1 } else { 2 });
    }

    // --- Checkpoint B: the journey to Kainazovskiy's camp carries the
    // post-upgrade state into the retail record — with an anti-radiation
    // charge deliberately active. The world-map journey freezes simulation
    // time, so the charge is still live at the completion save; the record
    // has no field for it, and the continue must drop it on both sides. ---
    assert!(
        total_carried(&pair, stalker_engine::items::ItemId(103)) > 0,
        "a complex survived the exclusion zone for the checkpoint"
    );
    pair.activate(103);
    assert!(pair.candidate_trace().0.anti_radiation);
    let save = travel_capturing_save(&mut pair, 12);
    assert!(
        pair.candidate_trace().0.anti_radiation,
        "the frozen charge survived to the completion save"
    );
    let mut pair = checkpoint_restart(pair, &directory, &save, 0x5EED_C102);
    assert!(
        !pair.candidate_trace().0.anti_radiation,
        "the record stores no charge, so the continue drops it on both sides"
    );

    // --- Kainazovskiy's camp `/l12`: Hose's and Belomor's jobs, then the
    // finale unlock. ---
    talk(&mut pair, 12, &[0, 0]);
    talk(&mut pair, 13, &[0, 0, 0, 0, 0]);
    talk(&mut pair, 14, &[0, 1, 0, 0, 0]);
    let trace = pair.candidate_trace().0;
    assert!(trace.unlocked[14], "Hose unlocked the CD mission");
    assert!(trace.unlocked[13], "Belomor unlocked his friends");
    assert!(trace.unlocked[15], "Kainazovskiy unlocked the shelter");

    // --- Belomor's mission `/l13`: the six-bandit spawn fight. ---
    travel_to(&mut pair, 13);
    goto_section(&mut pair, 0);
    assert!(pair.candidate_trace().0.map_available);
    travel_to(&mut pair, 12);
    let trace = pair.candidate_trace().0;
    assert_eq!(
        trace.phases.iter().find(|(name, _)| *name == "belomor"),
        Some(&("belomor", 2))
    );
    talk(&mut pair, 13, &[0, 0]);

    // --- Hose's CD mission `/l14`: the live route to the scripted map
    // re-grant behind the sewerage fights. Section 8 sits behind an
    // item-127 gate; the key drops from section 6's clear reward, one room
    // off the main line.
    travel_to(&mut pair, 14);
    goto_section(&mut pair, 5);
    goto_section(&mut pair, 6);
    assert!(
        total_carried(&pair, stalker_engine::items::ItemId(127)) >= 1,
        "the sewerage gate key dropped"
    );
    goto_section(&mut pair, 5);
    pair.fire_at_connection(1);
    assert_eq!(
        pair.candidate_trace().0.mode,
        "sublevel-connection",
        "quest item 127 opened the sewerage gate"
    );
    pair.wait_for_playing();
    assert_eq!(pair.candidate.gameplay().unwrap().current_section, 8);
    goto_section(&mut pair, 7);
    let scripted = pair.interactive_with_code(58);
    pair.fire_at_interactive(scripted);
    assert!(pair.candidate_trace().0.map_available);

    // --- Back at the camp: the CD commit, Hose's 2000 payout, Gutalin's
    // training, and the tier-3 shopping run. ---
    travel_to(&mut pair, 12);
    let trace = pair.candidate_trace().0;
    assert_eq!(
        trace.phases.iter().find(|(name, _)| *name == "hose"),
        Some(&("hose", 2))
    );
    talk(&mut pair, 12, &[0, 0]);
    let trace = pair.candidate_trace().0;
    assert_eq!(
        trace.phases.iter().find(|(name, _)| *name == "hose"),
        Some(&("hose", -1)),
        "the delivered CD exhausts Hose"
    );
    // The delivered CD spends Hose's trigger: the code is cleared in the
    // level table on both sides, so no interactive carries 12 any more and
    // a FIRE at his spot shoots the pistol instead of talking.
    assert!(
        !pair.candidate.gameplay().unwrap().interactive_trigger_codes[0]
            .contains(&stalker_engine::items::TriggerCode(12)),
        "the exhausted Hose's trigger was spent"
    );
    pair.fire();
    assert_eq!(pair.candidate_trace().0.mode, "playing");
    talk(&mut pair, 11, &[0]);
    let trace = pair.candidate_trace().0;
    assert_eq!(
        trace.phases.iter().find(|(name, _)| *name == "gutalin"),
        Some(&("gutalin", 1)),
        "Gutalin's training was bought"
    );

    open_merchant(&mut pair, 3);
    sell_loot(
        &mut pair,
        &[
            stalker_engine::items::ItemId(107),
            stalker_engine::items::ItemId(108),
            stalker_engine::items::ItemId(109),
        ],
    );
    if pair.candidate_trace().0.money >= 1200 {
        buy(&mut pair, stalker_engine::items::ItemId(114));
    }
    stock_up(&mut pair, 4, 2);
    pair.press_shop_close();
    if total_carried(&pair, stalker_engine::items::ItemId(114)) > 0 {
        pair.activate(114);
    }

    // --- The shelter `/l15`: the eight-section gauntlet with the SEVA flak
    // jacket picked up on the way, then Kobold's finale jump. The jacket's
    // aim window is out of the section-3 arrival viewpoint's yaw bounds, so
    // the pickup is made from the far viewpoint after stepping through to
    // section 4 and back — exactly the walk the original demands.
    travel_to(&mut pair, 15);
    goto_section(&mut pair, 3);
    goto_section(&mut pair, 4);
    goto_section(&mut pair, 3);
    let seva = pair.interactive_with_code(113);
    pair.fire_at_interactive(seva);
    pair.compare_shop("seva pickup");
    pair.press_shop_switch();
    pair.press_shop_confirm();
    pair.activate(113);
    goto_section(&mut pair, 8);
    talk_into(&mut pair, 19, &[0, 0, 0, 0], "load-location");
    pair.idle(1, 100);
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "playing");
    assert_eq!(trace.location, 16, "Kobold's jump reached the shelter");

    // --- The finale. ---
    finale_l16_to_ending(&mut pair);
}

/// The kill-route campaign, single-session: Rusty's radio deal skips the
/// sewerage entirely, Parent's same-press pay quirk opens location 9, the
/// killed Manikovskiy re-raises the radio, and broadcast two unlocks the
/// exit point — the only route that ever reaches `/l11` — whose arrival
/// arms Parent's phase 4 and, through him, Kainazovskiy's camp. The end
/// asserts the untouched optional branches, proving the ending is
/// reachable without any of them.
#[ignore = "retired: the modern game deliberately diverges from the recovered inventory/equipment/armor rules; see docs/BEHAVIORAL_DIFFERENCES.md"]
#[test]
fn campaign_kill_route_completes_the_ending_through_the_exit_point() {
    let Some((mut pair, _cleanup)) = Pair::boot("campaign-kill", 0x5EED_C002) else {
        eprintln!("corpus absent; skipping the campaign oracle");
        return;
    };

    // --- Crash site `/l0`: the money pickups, then the map fight. ---
    for code in [147i16, 146, 26] {
        let index = pair.interactive_with_code(code);
        pair.fire_at_interactive(index);
    }
    assert_eq!(pair.candidate_trace().0.money, 175);
    goto_section(&mut pair, 1);
    assert!(pair.candidate_trace().0.map_available);

    // --- Village `/l1`: only Rusty's first job. ---
    travel_to(&mut pair, 1);
    talk(&mut pair, 6, &[0, 0, 0, 0]);
    assert!(pair.candidate_trace().0.unlocked[3]);

    // --- Forest road `/l3`: the spawn fight is the mission. ---
    travel_to(&mut pair, 3);
    goto_section(&mut pair, 0);
    assert!(pair.candidate_trace().0.map_available);

    // --- Back at the village: Rusty phase 3 takes the RADIO DEAL — the
    // recovered shortcut that skips the sewerage job entirely. One
    // anti-radiation complex for the den's hot section. ---
    travel_to(&mut pair, 1);
    talk(&mut pair, 6, &[0, 0, 1]);
    let trace = pair.candidate_trace().0;
    assert_eq!(
        trace.phases.iter().find(|(name, _)| *name == "rusty"),
        Some(&("rusty", 6)),
        "the radio deal jumps Rusty straight to phase 6"
    );
    assert!(trace.radio, "the deal handed the radio over");
    assert!(
        !trace.unlocked[4],
        "the sewerage mission never opens on this route"
    );
    // Rusty's phase-6 line: the deal stands.
    talk(&mut pair, 6, &[0]);
    open_merchant(&mut pair, 1);
    sell_loot(
        &mut pair,
        &[
            stalker_engine::items::ItemId(107),
            stalker_engine::items::ItemId(108),
            stalker_engine::items::ItemId(109),
        ],
    );
    stock_up(&mut pair, 1, 1);
    pair.press_shop_close();

    // Radio broadcast one: the den unlock consumes the radio.
    pair.press_map_key();
    assert_eq!(pair.candidate_trace().0.mode, "dialogue");
    press_choice(&mut pair, 0);
    press_choice(&mut pair, 0);
    let trace = pair.candidate_trace().0;
    assert!(trace.unlocked[5]);
    assert!(!trace.radio);

    // --- Bandits' den `/l5`: the walk to Coward, with the optional
    // item-128 gate detour to the scripted Hollow cache in section 11. ---
    travel_to(&mut pair, 5);
    goto_section(&mut pair, 6);
    assert!(
        total_carried(&pair, stalker_engine::items::ItemId(128)) >= 1,
        "section 6's clear reward dropped the item-128 gate key"
    );
    goto_section(&mut pair, 4);
    pair.fire_at_connection(2);
    assert_ne!(
        pair.candidate_trace().0.mode,
        "playing",
        "quest item 128 opened the cache gate"
    );
    pair.wait_for_playing();
    assert_eq!(pair.candidate.gameplay().unwrap().current_section, 11);
    let cache = pair.interactive_with_code(25);
    pair.fire_at_interactive(cache);
    pair.compare_shop("hollow cache");
    pair.press_shop_switch();
    pair.press_shop_confirm();
    pair.press_shop_confirm();
    assert_eq!(
        pair.candidate_trace().0.mode,
        "playing",
        "the emptied cache closed the screen"
    );
    assert_eq!(
        total_carried(&pair, stalker_engine::items::ItemId(126)),
        1,
        "the Hollow is carried"
    );
    goto_section(&mut pair, 10);
    let flash = pair.interactive_with_code(123);
    pair.fire_at_interactive(flash);
    pair.compare_shop("flash pickup");
    pair.press_shop_switch();
    pair.press_shop_confirm();
    pair.activate(123);
    assert_eq!(pair.candidate_trace().0.maximum_health, 150);
    let money = pair.interactive_with_code(140);
    pair.fire_at_interactive(money);
    talk(&mut pair, 15, &[0, 0]);
    assert!(pair.candidate_trace().0.unlocked[6]);

    // --- Stalkers' camp `/l6`: sell the den loot, then hit Parent's
    // recovered same-press quirk: asking for the job with 500 on hand
    // pays immediately — find-battery is unlocked and closed in the same
    // press, location 9 opens, and Parent settles at phase 3. ---
    travel_to(&mut pair, 6);
    open_merchant(&mut pair, 2);
    sell_loot(
        &mut pair,
        &[
            stalker_engine::items::ItemId(107),
            stalker_engine::items::ItemId(108),
            stalker_engine::items::ItemId(109),
            stalker_engine::items::ItemId(126),
            stalker_engine::items::ItemId(102),
        ],
    );
    let money = pair.candidate_trace().0.money;
    assert!(money >= 500, "the den loot funds the pay route ({money})");
    pair.press_shop_close();
    let money_before_parent = pair.candidate_trace().0.money;
    talk(&mut pair, 9, &[0, 0, 0]);
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.money, money_before_parent - 500, "the quirk paid");
    assert!(trace.unlocked[9], "location 9 opened");
    assert!(
        trace.unlocked[7] && trace.closed[7],
        "find-battery was opened and closed in the same press"
    );
    assert_eq!(
        trace.phases.iter().find(|(name, _)| *name == "parent"),
        Some(&("parent", 3))
    );
    // Restock for the exclusion-zone radiation.
    open_merchant(&mut pair, 2);
    stock_up(&mut pair, 2, 3);
    pair.press_shop_close();

    // --- Location 9 `/l9`: the radiation gauntlet to Cap. ---
    travel_to(&mut pair, 9);
    goto_section(&mut pair, 9);
    talk(&mut pair, 18, &[0, 0, 0]);
    let trace = pair.candidate_trace().0;
    assert!(trace.unlocked[10]);
    assert!(trace.map_available);

    // --- Manikovskiy `/l10`, KILLED: the trigger clears, the radio comes
    // back, the kill flag arms Kainazovskiy's alternative arm — and the
    // map does NOT come back; the second broadcast is the only way out. ---
    travel_to(&mut pair, 10);
    goto_section(&mut pair, 6);
    talk(&mut pair, 17, &[0]);
    let trace = pair.candidate_trace().0;
    assert!(trace.radio, "the kill re-raised the radio");
    assert!(!trace.map_available, "the kill branch leaves the map down");
    assert!(!trace.unlocked[12], "the camp stays locked on this branch");

    // Broadcast two: the exit point unlocks and the map returns.
    pair.press_map_key();
    assert_eq!(pair.candidate_trace().0.mode, "dialogue");
    press_choice(&mut pair, 0);
    press_choice(&mut pair, 0);
    press_choice(&mut pair, 0);
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "playing");
    assert!(trace.unlocked[11], "the exit point is unlocked");
    assert!(trace.map_available, "the broadcast raised the map");
    assert!(!trace.radio);

    // --- Exit point `/l11`: the only route that ever reaches it. The
    // spawn fight's clear reward drops the Groza, the Enfield, and the
    // map. ---
    travel_to(&mut pair, 11);
    goto_section(&mut pair, 0);
    let trace = pair.candidate_trace().0;
    assert!(trace.map_available);
    assert!(
        total_carried(&pair, stalker_engine::items::ItemId(118))
            + total_carried(&pair, stalker_engine::items::ItemId(119))
            > 0
    );

    // --- Back to the camp: the exit-point commit armed Parent's phase 4,
    // who opens Kainazovskiy's camp. ---
    travel_to(&mut pair, 6);
    let trace = pair.candidate_trace().0;
    assert_eq!(
        trace.phases.iter().find(|(name, _)| *name == "parent"),
        Some(&("parent", 4))
    );
    talk(&mut pair, 9, &[0, 0]);
    assert!(pair.candidate_trace().0.unlocked[12]);

    // --- Kainazovskiy's camp `/l12`: the kill-flag arm of his opening
    // conversation — choice zero at the second node only advances with
    // chose-to-kill-manikovskiy raised — then the shelter unlock and the
    // tier-3 war chest: the exit-point rifles fund the stalker overalls. ---
    travel_to(&mut pair, 12);
    talk(&mut pair, 14, &[0, 0, 0, 0, 0]);
    let trace = pair.candidate_trace().0;
    assert!(trace.unlocked[15], "the shelter is unlocked");
    assert_eq!(
        trace
            .phases
            .iter()
            .find(|(name, _)| *name == "kainazovskiy"),
        Some(&("kainazovskiy", 1))
    );
    let level = trace.player_level;
    let spent: i32 = trace.upgrades.iter().sum();
    for index in 0..(level - spent).max(0) {
        upgrade(&mut pair, if index % 2 == 0 { 1 } else { 2 });
    }
    open_merchant(&mut pair, 3);
    sell_loot(
        &mut pair,
        &[
            stalker_engine::items::ItemId(118),
            stalker_engine::items::ItemId(119),
            stalker_engine::items::ItemId(107),
            stalker_engine::items::ItemId(108),
            stalker_engine::items::ItemId(109),
            stalker_engine::items::ItemId(102),
        ],
    );
    if pair.candidate_trace().0.money >= 1200 {
        buy(&mut pair, stalker_engine::items::ItemId(114));
    }
    stock_up(&mut pair, 4, 1);
    pair.press_shop_close();
    if total_carried(&pair, stalker_engine::items::ItemId(114)) > 0 {
        pair.activate(114);
    }

    // --- The shelter `/l15` and the shared finale. ---
    travel_to(&mut pair, 15);
    goto_section(&mut pair, 3);
    goto_section(&mut pair, 4);
    goto_section(&mut pair, 3);
    let seva = pair.interactive_with_code(113);
    pair.fire_at_interactive(seva);
    pair.compare_shop("seva pickup");
    pair.press_shop_switch();
    pair.press_shop_confirm();
    pair.activate(113);
    goto_section(&mut pair, 8);

    // The minimal-path proof: every skipped optional branch is untouched.
    let trace = pair.candidate_trace().0;
    for (name, expected) in [
        ("wonk", 0),
        ("fence", 0),
        ("galosh", 0),
        ("mole", 0),
        ("muzzle", 0),
        ("gutalin", 0),
        ("hose", 0),
        ("belomor", 0),
        ("whistler", 0),
    ] {
        assert_eq!(
            trace.phases.iter().find(|(n, _)| *n == name),
            Some(&(name, expected)),
            "the skipped {name} branch stayed untouched"
        );
    }
    assert!(!trace.unlocked[2], "Galosh's mission never opened");
    assert!(!trace.unlocked[4], "the sewerage never opened");
    assert!(!trace.unlocked[8], "Muzzle's mission never opened");
    assert!(!trace.unlocked[13], "Belomor's mission never opened");
    assert!(!trace.unlocked[14], "Hose's mission never opened");

    talk_into(&mut pair, 19, &[0, 0, 0, 0], "load-location");
    pair.idle(1, 100);
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "playing");
    assert_eq!(trace.location, 16);
    finale_l16_to_ending(&mut pair);
}
