//! Starting a new game from the menu, and what the world does afterwards.
//!
//! Everything here is driven by *keystrokes* into the real router, not by
//! calling the game layer directly. That is the point: a new game is reachable
//! only through `MainMenuScreen` row 1 -> `LoadingScreen` context 9 ->
//! `performSynchronousResourceAction`'s `START_NEW_GAME` arm, and the value of
//! this file is that the whole chain runs.

use stalker_game_xlat::hud::RenderBranch;
use stalker_game_xlat::screens::ScreenRef;
use stalker_game_xlat::world_mode::WorldMode;
use stalker_linux::input::HostKey;
use stalker_linux::session::{Canvas, Session};
use stalker_platform::{AudioEvent, RecordStorage};

const N70: Canvas = Canvas {
    width: 176,
    height: 208,
};

fn set_dialogue_phase(
    state: &mut stalker_game_xlat::game_state::GameState,
    speaker_id: i16,
    phase: i8,
) {
    use stalker_game_xlat::dialogue::speaker;

    let fields = &mut state.fields;
    match speaker_id {
        speaker::WONK => fields.wonk_dialogue_phase = phase,
        speaker::FENCE => fields.fence_dialogue_phase = phase,
        speaker::RUSTY => fields.rusty_dialogue_phase = phase,
        speaker::GALOSH => fields.galosh_dialogue_phase = phase,
        speaker::MOLE => fields.mole_dialogue_phase = phase,
        speaker::PARENT => fields.parent_dialogue_phase = phase,
        speaker::MUZZLE => fields.muzzle_dialogue_phase = phase,
        speaker::GUTALIN => fields.gutalin_dialogue_phase = phase,
        speaker::HOSE => fields.hose_dialogue_phase = phase,
        speaker::BELOMOR => fields.belomor_dialogue_phase = phase,
        speaker::KAINAZOVSKIY => fields.kainazovskiy_dialogue_phase = phase,
        speaker::COWARD => fields.coward_dialogue_phase = phase,
        speaker::WHISTLER => fields.whistler_dialogue_phase = phase,
        speaker::MANIKOVSKIY => fields.manikovskiy_dialogue_phase = phase,
        speaker::CAP => fields.cap_dialogue_phase = phase,
        speaker::KOBOLD => fields.kobold_dialogue_phase = phase,
        speaker::GHOST => fields.ghost_dialogue_phase = phase,
        speaker::RADIO => fields.radio_dialogue_phase = phase,
        _ => {}
    }
}

fn archive() -> Option<std::path::PathBuf> {
    let path = std::path::Path::new("../../../_originals/Stalker_ru_nokn70.jar");
    path.exists().then(|| path.to_path_buf())
}

/// A private record-store directory per test: no test may touch a real save.
fn scratch(label: &str) -> std::path::PathBuf {
    let base = std::env::temp_dir().join(format!(
        "stalker-progression-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&base);
    base
}

struct Cleanup(std::path::PathBuf);
impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn raw_session(label: &str) -> Option<(Session, Cleanup)> {
    let path = archive()?;
    let directory = scratch(label);
    let mut session =
        Session::open_with_storage(&path, N70, &directory).expect("the archive opens");
    // A virtual clock: `Hud`'s narrative scroll and travel marker are wall-clock
    // timed, so a test that ran on the machine's clock would be a race.
    session.use_virtual_clock(0);
    Some((session, Cleanup(directory)))
}

/// Drives the constructor route to the first menu frame.
///
/// A fresh store asks the sound question; a store that already contains
/// `qpset` applies it during bootstrap and goes directly to the menu.
fn finish_fresh_boot_with_sound(session: &mut Session, enable_sound: bool) {
    assert_eq!(session.active_screen(), Some(ScreenRef::Loading));
    session.frame();
    assert_eq!(session.active_screen(), Some(ScreenRef::Loading));
    session.frame();
    assert_eq!(session.active_screen(), Some(ScreenRef::Loading));
    session.advance_clock(stalker_game_xlat::loading_screen::MINIMUM_SPLASH_MILLIS + 1);
    session.frame();
    if session.active_screen() == Some(ScreenRef::ConfirmationDialog) {
        let answer = if enable_sound {
            HostKey::Escape
        } else {
            HostKey::Backspace
        };
        session.set_key(answer, true);
        session.set_key(answer, false);
    }
    assert_eq!(session.active_screen(), Some(ScreenRef::MainMenu));
}

fn finish_fresh_boot(session: &mut Session) {
    finish_fresh_boot_with_sound(session, false);
}

fn session(label: &str) -> Option<(Session, Cleanup)> {
    let (mut session, cleanup) = raw_session(label)?;
    finish_fresh_boot(&mut session);
    Some((session, cleanup))
}

/// A normal fresh boot whose visible confirmation route enables sound.
///
/// Tests that claim a call reached MMAPI must not silently inherit the default
/// fixture's deliberate "no sound" answer and then patch AudioManager fields.
fn session_with_sound(label: &str) -> Option<(Session, Cleanup)> {
    let (mut session, cleanup) = raw_session(label)?;
    finish_fresh_boot_with_sound(&mut session, true);
    Some((session, cleanup))
}

/// A fresh process reaches the two screens that used to exist only in the
/// transliterated `LoadingScreen` unit tests.
#[test]
fn a_fresh_install_boots_through_the_splash_and_sound_prompt() {
    let Some((mut session, _cleanup)) = raw_session("fresh-boot") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };

    assert_eq!(session.active_screen(), Some(ScreenRef::Loading));
    assert_eq!(
        session.world().scene.len(),
        1,
        "Application construction must create only the empty scene World"
    );
    assert!(session.world().active_camera.is_none());
    assert!(session.world().renderer_cold_start);
    assert!(
        session.load_log.is_empty(),
        "boot loaded a level before NEW GAME"
    );
    assert!(!session.runtime().hud.state.resources_loaded);
    session.frame();
    assert_eq!(session.active_screen(), Some(ScreenRef::Loading));
    assert!(
        session
            .last_hud_calls
            .iter()
            .any(|call| call == "drawImage /i0.png 0 0 0"),
        "the constructor's retained splash image was not drawn"
    );
    assert!(
        session.pixels().iter().any(|pixel| *pixel != 0),
        "the retained splash draw left an empty framebuffer"
    );
    assert!(session.last_replay.unresolved_images.is_empty());

    // Paint two draws the splash once more, bootstraps, and then remains inside
    // the recovered one-shot wait. The native host retains that frame while
    // keeping its event loop pumpable.
    session.frame();
    assert_eq!(session.active_screen(), Some(ScreenRef::Loading));
    assert_eq!(session.runtime().loading.startup_paint_count, 2);
    assert!(session.runtime().resources.images
        [stalker_game_xlat::resource_manager::image_slot::SPLASH]
        .is_some());
    let retained_splash = session.pixels().to_vec();

    // IntervalTimer uses a strict `now > deadline` check. Exactly 3000 ms is
    // still the splash; one more millisecond publishes the confirmation.
    session.advance_clock(stalker_game_xlat::loading_screen::MINIMUM_SPLASH_MILLIS);
    session.frame();
    assert_eq!(session.active_screen(), Some(ScreenRef::Loading));
    assert_eq!(session.runtime().loading.startup_paint_count, 2);
    assert_eq!(
        session.pixels(),
        retained_splash,
        "the timer wait must retain the second splash framebuffer"
    );
    session.advance_clock(1);
    session.frame();
    assert_eq!(session.active_screen(), Some(ScreenRef::ConfirmationDialog));
    assert_eq!(session.world().scene.len(), 1, "the splash loaded `/l0`");
    assert!(!session.runtime().hud.state.resources_loaded);
    assert_eq!(
        session.runtime().confirmation_dialog.selected_context,
        stalker_game_xlat::screens::confirmation_context::ENABLE_SOUND,
        "the boot path used an empty dialog row instead of ENABLE_SOUND"
    );
    assert!(session.runtime().resources.images
        [stalker_game_xlat::resource_manager::image_slot::SPLASH]
        .is_none());

    session.frame();
    assert!(
        session.pixels().iter().any(|pixel| *pixel != 0),
        "the confirmation dialog left an empty framebuffer"
    );
    assert!(session.last_replay.fully_understood());
    assert!(session.last_replay.unresolved_images.is_empty());

    session.set_key(HostKey::Backspace, true);
    session.set_key(HostKey::Backspace, false);
    assert_eq!(session.active_screen(), Some(ScreenRef::MainMenu));
    assert_eq!(session.runtime().audio.sound_setting, 0);
}

/// Accepting sound must reach the MMAPI player backend, not merely change
/// `AudioManager.activePlayerIndex` in game state.
#[test]
fn accepting_sound_starts_the_preloaded_menu_player() {
    let Some((mut session, _cleanup)) = raw_session("menu-audio") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };

    session.frame();
    session.frame();
    session.advance_clock(stalker_game_xlat::loading_screen::MINIMUM_SPLASH_MILLIS + 1);
    session.frame();
    assert_eq!(session.active_screen(), Some(ScreenRef::ConfirmationDialog));
    let before = session.audio_events().len();

    // Right soft key accepts ENABLE_SOUND and routes to MainMenu context 1,
    // whose activation calls AudioManager.play(MENU_MUSIC).
    session.set_key(HostKey::Escape, true);
    session.set_key(HostKey::Escape, false);

    assert_eq!(session.active_screen(), Some(ScreenRef::MainMenu));
    assert!(session.runtime().audio.sound_enabled);
    assert_eq!(session.runtime().audio.active_player_index, 0);
    assert_eq!(
        &session.audio_events()[before..],
        &[
            AudioEvent::Volume {
                player: 0,
                level: 80,
            },
            AudioEvent::Started(0),
        ],
        "the visible menu route did not reach the preloaded MIDI Player"
    );
    assert!(session.runtime().audio.commands.is_empty());
}

/// Accepting the fresh-run question writes `qpset`; the next process loads it
/// during the splash bootstrap and therefore skips the question.
#[test]
fn the_sound_choice_survives_a_restart() {
    let Some(path) = archive() else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    let directory = scratch("sound-setting");
    let _cleanup = Cleanup(directory.clone());

    {
        let mut first =
            Session::open_with_storage(&path, N70, &directory).expect("the archive opens");
        first.use_virtual_clock(0);
        first.frame();
        first.frame();
        first.advance_clock(stalker_game_xlat::loading_screen::MINIMUM_SPLASH_MILLIS + 1);
        first.frame();
        assert_eq!(first.active_screen(), Some(ScreenRef::ConfirmationDialog));
        first.set_key(HostKey::Backspace, true);
        first.set_key(HostKey::Backspace, false);
        assert_eq!(first.runtime().audio.sound_setting, 0);
    }

    let mut second =
        Session::open_with_storage(&path, N70, &directory).expect("the archive reopens");
    second.use_virtual_clock(0);
    second.frame();
    second.frame();
    second.advance_clock(stalker_game_xlat::loading_screen::MINIMUM_SPLASH_MILLIS + 1);
    second.frame();
    assert_eq!(second.runtime().audio.sound_setting, 0);
    assert_eq!(
        second.active_screen(),
        Some(ScreenRef::MainMenu),
        "persisted sound-off should bypass ENABLE_SOUND"
    );
}

/// Presses FIRE on the main menu's NEW GAME row and runs the loading screen's
/// one paint.
fn press_new_game(session: &mut Session) {
    assert_eq!(session.active_screen(), Some(ScreenRef::MainMenu));
    session.set_key(HostKey::Enter, true);
    session.set_key(HostKey::Enter, false);
    assert_eq!(
        session.active_screen(),
        Some(ScreenRef::Loading),
        "row 1 routes to LoadingScreen context 9"
    );
    // `LoadingScreen.render` transitions *during* the paint: the frame that
    // draws "loading" is the one that performs the resource action and installs
    // the destination.
    session.frame();
}

/// NEW GAME really resets the world, and lands in the opening narrative.
#[test]
fn new_game_resets_the_world_and_enters_the_narrative() {
    let Some((mut session, _cleanup)) = session("new-game") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    press_new_game(&mut session);

    // `MainMenuScreen.activate(RESUME_GAMEPLAY)` installs gameplay and refuses
    // the transition, so the router lands on `GameplayScreen`.
    assert_eq!(session.active_screen(), Some(ScreenRef::Gameplay));
    // `World.setWorldMode(WorldModeCode.UNINITIALIZED)` -- -2, LOAD_REQUESTED.
    assert_eq!(session.world().world_mode, WorldMode::LoadRequested);
    // `World.resetForNewGame`'s twelve assignments.
    assert!(session.world().opening_narrative_pending);
    assert_eq!(session.world().current_location_id, 0);
    assert_eq!(session.world().selected_map_location_id, 0);
    assert_eq!(session.world().enemy_movement_cycle_millis, 2000);
    assert!(
        session.world().location_repeatable[1],
        "`/l1` is the one place a fresh game can already travel to"
    );
    assert!(
        session
            .world()
            .location_repeatable
            .iter()
            .enumerate()
            .all(|(slot, repeatable)| (slot == 1) == *repeatable),
        "and it is the only one"
    );
    assert!(session.world().location_closed.iter().all(|closed| !closed));
    assert!(session
        .world()
        .location_unlocked
        .iter()
        .all(|unlocked| !unlocked));
    // `GameState.resetForNewGame()`, the thirteenth line.
    assert_eq!(session.runtime().game_state.current_health, 100);
    assert_eq!(
        session.runtime().game_state.fields.weapon_ammo_by_slot[0],
        12
    );

    // One frame: `updateWorld` walks LOAD_REQUESTED -> LOAD_LOCATION, loads
    // `/l0`, and -- because the narrative is pending -- enters it rather than
    // PLAYING.
    session.frame();
    assert_eq!(session.world().world_mode, WorldMode::LoadLocation);
    session.frame();
    assert_eq!(
        session.world().world_mode,
        WorldMode::OpeningNarrative,
        "openingNarrativePending routes past PLAYING"
    );
    assert!(
        !session.world().renderer_cold_start,
        "the NEW GAME route must consume the renderer's first-load branch"
    );
    assert_eq!(
        session.runtime().hud.last_render_branch,
        Some(RenderBranch::OpeningNarrative)
    );
    assert!(
        session.runtime().hud.opening_narrative_lines.len() > 1,
        "text 378 wraps to more than one line at 115 pixels"
    );
    assert_eq!(
        session
            .runtime()
            .hud
            .timing
            .opening_narrative_scroll_duration,
        (session.runtime().hud.opening_narrative_lines.len() as i32 - 1) * 2000
    );
}

/// `GameState.resetForNewGame` ends by activating the pistol. If the previous
/// game left the static zoom flag set, that activation reaches
/// `selectWeaponSlot`, whose Java body restores the retained active camera to
/// 50 degrees. The LoadingScreen host adapter must not discard that call.
#[test]
fn starting_new_game_from_a_scoped_session_restores_the_retained_camera() {
    let Some((mut session, _cleanup)) = session("new-game-zoom") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    into_the_world(&mut session);
    equip_and_scope_enfield(&mut session);
    return_scoped_game_to_main_menu(&mut session);

    press_new_game(&mut session);

    assert!(!session.runtime().game_state.fields.weapon_zoom_active);
    assert_eq!(session.runtime().game_state.fields.current_weapon_slot, 0);
    assert_eq!(
        live_camera_field_of_view(&session),
        50.0,
        "New Game cleared zoom without performing selectWeaponSlot's camera call"
    );
}

/// The narrative scroll ends by itself, and the world starts.
///
/// The clock it runs on is the **wall** clock, not the simulation clock: the
/// narrative is one of the three modes `updateAndRenderFrame` does not call
/// `updateWorld` for at all, so `World.simulationTimeMillis` cannot advance
/// while it is on screen.
#[test]
fn the_narrative_times_out_into_the_world() {
    let Some((mut session, _cleanup)) = session("narrative") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    press_new_game(&mut session);
    for _ in 0..2 {
        session.frame();
    }
    assert_eq!(session.world().world_mode, WorldMode::OpeningNarrative);
    let frozen = session.simulation_time_millis();

    // Six seconds of hold plus the scroll, in 500 ms steps.
    let budget = 6_000
        + session
            .runtime()
            .hud
            .timing
            .opening_narrative_scroll_duration
        + 4_000;
    let mut entered_world = false;
    for _ in 0..(budget / 500) {
        session.advance_clock(500);
        assert_eq!(
            session.simulation_time_millis(),
            frozen,
            "the narrative freezes the simulation clock"
        );
        session.frame();
        if session.world().world_mode == WorldMode::Playing {
            entered_world = true;
            break;
        }
    }
    assert!(entered_world, "the scroll never ended");
    // The frame that leaves the narrative is the first one to clock, and
    // `updateClocks` clamps its delta to 250 ms however long the scroll took.
    assert_eq!(session.simulation_time_millis(), frozen + 250);
    assert!(!session.world().opening_narrative_pending);
    assert!(!session.runtime().hud.timing.opening_narrative_finished);

    // And now the world really draws.
    session.frame();
    assert_eq!(
        session.runtime().hud.last_render_branch,
        Some(RenderBranch::Gameplay)
    );
    assert!(session.geometry_report().triangles() > 0);
}

/// The PLAYING-only tail of `GameState.update` must reach both a same-owner
/// progression method and the host-owned MMAPI player arena. Direct tests of
/// either callee cannot prove that the live frame invokes them in this order.
#[test]
fn the_live_game_state_tail_levels_up_and_plays_the_weapon_switch_sound() {
    let Some((mut session, _cleanup)) = session_with_sound("update-tail") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    into_the_world(&mut session);

    let simulation_time = session.world().simulation_time_millis;
    {
        let state = &mut session.runtime_mut().game_state;
        state.fields.player_level = 1;
        state.fields.experience_points = 150;
        state.fields.weapon_reload_animation_active = false;
        state.fields.weapon_switch_animation_active = true;
        state.fields.weapon_transition_sound_played = false;
        state.fields.weapon_switch_started_at_world_millis =
            simulation_time as i32 - (state.fields.weapon_switch_duration_millis as i32 / 2);
    }
    let audio_before = session.audio_events().len();

    session.frame();

    assert_eq!(session.runtime().game_state.fields.player_level, 2);
    assert!(
        session
            .runtime()
            .game_state
            .fields
            .weapon_transition_sound_played
    );
    assert_eq!(
        session.runtime().audio.active_player_index,
        stalker_game_xlat::audio_manager::sound_id::WEAPON_SWITCH
    );
    assert!(session.audio_events()[audio_before..].contains(&AudioEvent::Started(3)));
    assert!(
        session.runtime().audio.commands.is_empty(),
        "the GameState audio call was recorded but stranded before MMAPI"
    );
}

/// The keypad weapon controls must cross every owner boundary reached by
/// `GameState.handleGameplayInput`: World recoil, MMAPI audio, the retained M3G
/// camera, inventory consumption and weapon selection.  The paired state
/// oracle proves the decisions, but it cannot prove these native endpoints are
/// wired to the real input route.
///
/// Two surprising projection results are shipped N70 behavior. Reload clears
/// `weaponZoomActive` without restoring the camera, and the right soft key
/// clears the flag before `togglePistolAndLongGun`, so that route also leaves
/// the narrow projection installed. Locking those results prevents a host-side
/// "repair" from drifting away from the recovered application.
#[test]
fn the_live_weapon_keys_reach_camera_audio_reload_healing_and_toggle() {
    use stalker_game_xlat::inventory::{self, item_id};

    let Some((mut session, _cleanup)) = session_with_sound("weapon-keys") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    into_the_world(&mut session);

    // New Game selects the pistol and starts its real 1,000 ms transition.
    // Let the HUD complete it instead of disabling the animation in the test.
    for _ in 0..12 {
        if !session
            .runtime()
            .game_state
            .fields
            .weapon_switch_animation_active
        {
            break;
        }
        session.advance_clock(100);
        session.frame();
    }
    assert!(
        !session
            .runtime()
            .game_state
            .fields
            .weapon_switch_animation_active,
        "the initial pistol transition did not finish"
    );

    // Remove the connection/NPC alternatives which have priority over firing.
    // These arrays are the previous frame's real proximity result, exactly what
    // `handleGameplayInput` consumes before World refreshes them later in the
    // same frame.
    session.world_mut().connection_inside_aim_bounds.fill(false);
    session
        .world_mut()
        .interactive_inside_aim_bounds
        .fill(false);
    let audio_before = session.audio_events().len();
    session.set_key(HostKey::Enter, true);
    session.frame();
    session.set_key(HostKey::Enter, false);

    assert_eq!(
        session.runtime().game_state.fields.weapon_ammo_by_slot[0],
        11
    );
    assert!(session.world().weapon_recoil_active);
    assert!(
        !session.runtime().game_state.fields.muzzle_flash_pending,
        "the live HUD must consume the one-frame muzzle-flash latch"
    );
    assert!(
        session
            .last_hud_calls
            .iter()
            .any(|call| call.contains("/wm.png")),
        "the shot never reached the visible muzzle-flash draw"
    );
    assert_eq!(
        session.runtime().audio.active_player_index,
        stalker_game_xlat::audio_manager::sound_id::PISTOL_FIRE
    );
    assert!(
        session.audio_events()[audio_before..].contains(&AudioEvent::Started(
            stalker_game_xlat::audio_manager::sound_id::PISTOL_FIRE as u32
        ))
    );
    assert!(
        session.runtime().audio.commands.is_empty(),
        "the gunshot was recorded but never delivered to MMAPI"
    );

    // Install an Enfield through the recovered inventory operations. Adding a
    // weapon also adds its first magazine; activating it consumes that magazine
    // and selects slot three.
    {
        let (state, world, hud) = session.interaction_parts();
        inventory::add_inventory_item(state, hud, world, item_id::ENFIELD_L85S).unwrap();
        inventory::activate_inventory_item(
            state,
            hud,
            world,
            &mut Vec::new(),
            item_id::ENFIELD_L85S,
        )
        .unwrap();
    }
    for _ in 0..12 {
        if !session
            .runtime()
            .game_state
            .fields
            .weapon_switch_animation_active
        {
            break;
        }
        session.advance_clock(100);
        session.frame();
    }
    assert_eq!(session.runtime().game_state.fields.current_weapon_slot, 3);
    assert!(
        !session
            .runtime()
            .game_state
            .fields
            .weapon_switch_animation_active
    );

    // POUND/Z scopes the actual loaded M3G camera, not just the GameState flag.
    session.set_key(HostKey::Hash, true);
    session.frame();
    session.set_key(HostKey::Hash, false);
    assert!(session.runtime().game_state.fields.weapon_zoom_active);
    assert_eq!(live_camera_field_of_view(&session), 30.0);

    // Give the rifle a second magazine, empty it, and reload through NUM1/R.
    // Retail clears the zoom flag here but leaves the camera at 30 degrees.
    {
        let (state, world, hud) = session.interaction_parts();
        inventory::add_inventory_item(state, hud, world, item_id::ENFIELD_L85S_MAGAZINE).unwrap();
        state.fields.weapon_ammo_by_slot[3] = 0;
    }
    session.set_key(HostKey::Digit(1), true);
    session.frame();
    session.set_key(HostKey::Digit(1), false);
    assert_eq!(
        session.runtime().game_state.fields.weapon_ammo_by_slot[3],
        25
    );
    assert!(
        !inventory::has_inventory_item(
            &session.runtime().game_state,
            item_id::ENFIELD_L85S_MAGAZINE as i32
        ),
        "reload did not consume the Enfield magazine"
    );
    assert!(
        session
            .runtime()
            .game_state
            .fields
            .weapon_reload_animation_active
    );
    assert!(!session.runtime().game_state.fields.weapon_zoom_active);
    assert_eq!(
        live_camera_field_of_view(&session),
        30.0,
        "reload invented a camera reset absent from the Java method"
    );

    // NUM3/H prefers the field kit even when both kits exist.
    {
        let (state, world, hud) = session.interaction_parts();
        state.current_health = 50;
        inventory::add_inventory_item(state, hud, world, item_id::FIELD_FIRST_AID_KIT).unwrap();
        inventory::add_inventory_item(state, hud, world, item_id::MILITARY_FIRST_AID_KIT).unwrap();
    }
    session.set_key(HostKey::Digit(3), true);
    session.frame();
    session.set_key(HostKey::Digit(3), false);
    assert_eq!(session.runtime().game_state.current_health, 75);
    assert!(!inventory::has_inventory_item(
        &session.runtime().game_state,
        item_id::FIELD_FIRST_AID_KIT as i32
    ));
    assert!(inventory::has_inventory_item(
        &session.runtime().game_state,
        item_id::MILITARY_FIRST_AID_KIT as i32
    ));

    // Finish the recovered reload animation, re-enter the scope, then use the
    // right soft key. With radio and map unavailable this is the weapon-toggle
    // arm; its shipped call order leaves the narrow camera behind.
    for _ in 0..12 {
        if !session
            .runtime()
            .game_state
            .fields
            .weapon_reload_animation_active
        {
            break;
        }
        session.advance_clock(100);
        session.frame();
    }
    assert!(
        !session
            .runtime()
            .game_state
            .fields
            .weapon_reload_animation_active,
        "the Enfield reload animation did not finish"
    );
    session.set_key(HostKey::Hash, true);
    session.frame();
    session.set_key(HostKey::Hash, false);
    assert!(session.runtime().game_state.fields.weapon_zoom_active);
    {
        let state = &mut session.runtime_mut().game_state;
        state.fields.radio_available = false;
        state.fields.map_available = false;
    }
    session.set_key(HostKey::Escape, true);
    session.frame();
    session.set_key(HostKey::Escape, false);
    assert_eq!(session.runtime().game_state.fields.current_weapon_slot, 0);
    assert!(!session.runtime().game_state.fields.weapon_zoom_active);
    assert_eq!(
        live_camera_field_of_view(&session),
        30.0,
        "right-soft weapon toggle changed the recovered retained projection"
    );
}

/// The right soft key skips the scroll, which is a different exit from the
/// timed one: it also releases the UI atlases.
#[test]
fn the_soft_key_skips_the_narrative() {
    let Some((mut session, _cleanup)) = session("skip") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    press_new_game(&mut session);
    for _ in 0..2 {
        session.frame();
    }
    assert_eq!(session.world().world_mode, WorldMode::OpeningNarrative);

    // Press, one frame, release: `GameCanvas.keyReleased` clears the polled
    // flag whatever the screen, so a press and release with no paint between
    // them is a keystroke the game never sees.
    session.set_key(HostKey::Escape, true);
    session.frame();
    session.set_key(HostKey::Escape, false);
    assert_eq!(session.world().world_mode, WorldMode::Playing);
    assert!(!session.world().opening_narrative_pending);
}

/// A save round-trips through the player's record store.
///
/// `saveGame` is reached from the map-travel arm of `GameState.update`; this
/// drives the two halves directly so the store, not just the encoder, is
/// proved.
#[test]
fn a_save_written_by_the_game_loads_back() {
    let Some((mut session, _cleanup)) = session("save") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    press_new_game(&mut session);
    for _ in 0..2 {
        session.frame();
    }
    assert!(!session.has_save(), "a fresh profile has no save");

    let record = stalker_game_xlat::save::save_game(
        session.world(),
        &session.runtime().game_state,
        &session.runtime().hud.timing,
    );
    let decoded = stalker_game_xlat::save::read_save_record(&record).expect("the record decodes");
    assert_eq!(decoded.current_location_id, 0);
    assert_eq!(decoded.current_health, 100);
    assert_eq!(decoded.weapon_ammo_by_slot[0], 12);
    assert!(decoded.location_repeatable[1]);
    assert_eq!(
        stalker_game_xlat::save::write_save_record(&decoded),
        record,
        "save(load(save(x))) is byte-identical"
    );
}

/// Drives a fresh game as far as the world, with the narrative skipped.
fn into_the_world(session: &mut Session) {
    press_new_game(session);
    for _ in 0..2 {
        session.frame();
    }
    assert_eq!(session.world().world_mode, WorldMode::OpeningNarrative);
    session.set_key(HostKey::Escape, true);
    session.frame();
    session.set_key(HostKey::Escape, false);
    // A few frames of world so the two proximity scans have run at least once:
    // `handleGameplayInput` reads the arrays `advanceWorldMode` fills, and on
    // the very first frame they are still the load's zeroes.
    for _ in 0..4 {
        session.advance_clock(100);
        session.frame();
    }
    assert_eq!(session.world().world_mode, WorldMode::Playing);
}

/// Installs the one weapon whose recovered input path can enter a scope and
/// narrows the actual M3G camera.  Tests which only set `weaponZoomActive`
/// cannot prove that `selectWeaponSlot -> Camera.setPerspective` reached the
/// cross-owner runtime object.
fn equip_and_scope_enfield(session: &mut Session) {
    {
        let (state, world, hud) = session.interaction_parts();
        stalker_game_xlat::inventory::add_inventory_item(
            state,
            hud,
            world,
            stalker_game_xlat::inventory::item_id::ENFIELD_L85S,
        )
        .unwrap();
        stalker_game_xlat::inventory::activate_inventory_item(
            state,
            hud,
            world,
            &mut Vec::new(),
            stalker_game_xlat::inventory::item_id::ENFIELD_L85S,
        )
        .unwrap();
        state.fields.weapon_switch_animation_active = false;
        state.fields.weapon_zoom_active = true;
    }
    let world = session.world_mut();
    let camera = world.active_camera.expect("loaded location camera");
    world
        .scene
        .set_perspective(camera, 12.0, 176.0 / 208.0, 0.1, 10_000.0)
        .expect("zoom projection");
}

fn live_camera_field_of_view(session: &Session) -> f32 {
    let world = session.world();
    let camera = world.active_camera.expect("loaded location camera");
    world
        .scene
        .get(camera)
        .projection
        .expect("camera projection")
        .field_of_view
}

/// Observe the completed `loadSublevelRuntime` through the retained graph that
/// the next real frame renders. This deliberately checks record-to-node
/// effects, not helper-local arithmetic: omitting any placement stage leaves a
/// loaded model at its template transform and fails here.
fn assert_live_sublevel_runtime_placements(session: &Session) {
    use stalker_me::m3g::{light_mode, OrientationOp};

    let world = session.world();
    let sublevel = world.current_sublevel_id.max(0) as usize;
    let root = world.scene_world.expect("loaded scene World");
    let header = &world.section_headers[sublevel];

    // `loadCombatEffectSprites` is nested inside instantiation rather than one
    // of the seven later placement stages. Both nodes must remain resident and
    // attached across section swaps; only the blood/target marker receives the
    // recovered 0.6 scale.
    let marker = world
        .enemy_target_marker_sprite
        .expect("resident enemy target marker");
    let flash = world.muzzle_flash_sprite.expect("resident muzzle flash");
    assert_ne!(marker, flash);
    assert_eq!(world.scene.get(marker).parent, Some(root));
    assert_eq!(world.scene.get(marker).scale, [0.6; 3]);
    assert_eq!(world.scene.get(flash).parent, Some(root));

    assert_eq!(world.background_color, header[7] as i32);
    let ambient_intensity = header[6] / 100.0;
    if ambient_intensity == 0.0 {
        assert!(world.ambient_light.is_none());
    } else {
        let ambient = world.ambient_light.expect("section ambient light");
        let node = world.scene.get(ambient);
        assert_eq!(node.parent, Some(root));
        assert_eq!(node.light_mode, light_mode::AMBIENT);
        assert_eq!(node.light_color_argb, header[5] as i32);
        assert_eq!(node.light_intensity, ambient_intensity);
    }

    for index in 0..world.light_count_by_sublevel[sublevel] as usize {
        let record = &world.light_instance_records[sublevel][index];
        let node = world
            .scene
            .get(world.light_nodes[index].expect("placed light"));
        assert_eq!(node.parent, Some(root));
        assert_eq!(node.translation, [record[0], record[1], record[2]]);
        assert_eq!(
            node.orientation_ops.last(),
            Some(&OrientationOp {
                kind: 0,
                angle_degrees: record[3],
                axis: [0.0, 1.0, 0.0],
            })
        );
    }

    for index in 0..world.scenery_count_by_sublevel[sublevel] as usize {
        let record = &world.scenery_instance_records[sublevel][index];
        let mesh = world.scenery_mesh_models[index];
        let sprite = world.scenery_sprite_models[index];
        assert_ne!(mesh.is_some(), sprite.is_some(), "scenery slot {index}");
        let node = world.scene.get(mesh.or(sprite).expect("placed scenery"));
        assert_eq!(node.parent, Some(root), "scenery slot {index}");
        assert_eq!(
            node.translation,
            [record[0], record[1], record[2]],
            "scenery slot {index}"
        );
        if mesh.is_some() {
            assert_eq!(
                node.orientation_ops.last(),
                Some(&OrientationOp {
                    kind: 0,
                    angle_degrees: record[3],
                    axis: [0.0, 1.0, 0.0],
                }),
                "scenery slot {index}"
            );
        } else {
            assert_eq!(node.scale, [record[5]; 3], "scenery sprite {index}");
        }
    }

    for index in 0..world.oriented_prop_count_by_sublevel[sublevel] as usize {
        let record = &world.oriented_prop_records[sublevel][index];
        let node = world
            .scene
            .get(world.oriented_prop_models[index].expect("placed oriented prop"));
        assert_eq!(node.parent, Some(root), "oriented prop {index}");
        assert_eq!(
            node.translation,
            [record[0], record[1], record[2]],
            "oriented prop {index}"
        );
        let expected = [
            OrientationOp {
                kind: 1,
                angle_degrees: record[3],
                axis: [1.0, 0.0, 0.0],
            },
            OrientationOp {
                kind: 1,
                angle_degrees: record[5],
                axis: [0.0, 0.0, 1.0],
            },
            OrientationOp {
                kind: 1,
                angle_degrees: record[4],
                axis: [0.0, 1.0, 0.0],
            },
        ];
        assert!(node.orientation_ops.ends_with(&expected));
    }

    for index in 0..world.interactive_count_by_sublevel[sublevel] as usize {
        let record = &world.interactive_records[sublevel][index];
        let node_id = world.interactive_mesh_models[index]
            .or(world.interactive_model_groups[index])
            .expect("placed interactive");
        let node = world.scene.get(node_id);
        assert_eq!(node.parent, Some(root), "interactive {index}");
        assert_eq!(
            node.translation,
            [record[0], record[1], record[2]],
            "interactive {index}"
        );
        assert_eq!(
            node.orientation_ops.last(),
            Some(&OrientationOp {
                kind: 0,
                angle_degrees: record[4],
                axis: [0.0, 1.0, 0.0],
            }),
            "interactive {index}"
        );
    }

    for index in 0..world.enemy_count_by_sublevel[sublevel] as usize {
        let node = world
            .scene
            .get(world.enemy_model_groups[index].expect("placed enemy group"));
        assert_eq!(node.parent, Some(root), "enemy {index}");
        // `initializeEnemyRuntime` tail-calls the first enemy update. Its
        // promoted attacker is already interpolated between the spawn and its
        // stance target, while inactive enemies remain exactly at
        // `enemyCurrentPositions`.
        if world.active_enemy_index != index as i8 {
            assert_eq!(
                node.translation,
                [
                    world.enemy_current_positions[index][0],
                    world.enemy_current_positions[index][1],
                    world.enemy_current_positions[index][2],
                ],
                "inactive enemy {index}"
            );
        }
        assert!(node.translation.iter().all(|value| value.is_finite()));
        assert_eq!(
            world.enemy_death_animation_ends_at_millis[index],
            world.simulation_time_millis as i32 + 500,
            "enemy {index} death deadline"
        );
    }
    assert_eq!(world.defeated_enemy_count, 0);
}

/// Uses the recovered ending/menu teardown rather than installing MainMenu by
/// hand. `World.unloadWorld` deliberately retains `activeCamera`, just as the
/// Java static does, so a following New Game or Load can still perform the
/// projection side effect of `selectWeaponSlot` against that object.
fn return_scoped_game_to_main_menu(session: &mut Session) {
    stalker_game_xlat::world_mode::return_gameplay_to_menu(session.world_mut()).unwrap();
    session.frame();
    assert_eq!(session.active_screen(), Some(ScreenRef::MainMenu));
    assert!(session.runtime().game_state.fields.weapon_zoom_active);
    assert_eq!(live_camera_field_of_view(session), 12.0);
}

/// FIRE at the player start enters the sublevel connection rather than firing,
/// and the walk really arrives in section 1.
///
/// `/l0` section 0 viewpoint 1 is only ever passed *through*: the transition
/// walks the camera to it over two recovered leg durations and then loads
/// section 1 at its own viewpoint 0, whose recorded yaw bounds are 44 and 51.
/// The magazine is the discriminator -- `fireWeapon` decrements it before the
/// accuracy roll, so 12/12 surviving is proof FIRE never reached the weapon.
#[test]
fn fire_at_the_player_start_walks_to_section_one() {
    let Some((mut session, _cleanup)) = session("section1") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    into_the_world(&mut session);
    let section_zero_pixels = session.pixels().to_vec();
    let marker_before = session
        .world()
        .enemy_target_marker_sprite
        .expect("section 0 target marker");
    let flash_before = session
        .world()
        .muzzle_flash_sprite
        .expect("section 0 muzzle flash");
    assert_eq!(session.world().current_sublevel_id, 0);
    assert!(
        session.world().connection_inside_aim_bounds[1],
        "the connection at viewpoint 1 is in the resting aim window"
    );

    session.set_key(HostKey::Enter, true);
    session.frame();
    session.set_key(HostKey::Enter, false);
    assert_eq!(
        session.world().world_mode,
        WorldMode::SublevelConnection,
        "FIRE reached tryEnterAdjacentLevel, not fireWeapon"
    );
    assert_eq!(
        session.runtime().game_state.fields.weapon_ammo_by_slot[0],
        12,
        "the magazine is untouched"
    );

    // The walk: 500 ms of turn, then two legs, then finishSublevelConnection.
    let mut arrived = false;
    for _ in 0..400 {
        session.advance_clock(50);
        session.frame();
        if session.world().current_sublevel_id == 1
            && session.world().world_mode == WorldMode::Playing
        {
            arrived = true;
            break;
        }
    }
    assert!(arrived, "the transition never completed");
    assert_eq!(session.world().current_connection_index, 0);
    assert_eq!(
        session.runtime().hud.state.loading_step_count,
        16,
        "instantiateSublevelRuntime's nine and loadSublevelRuntime's seven counter calls"
    );
    assert_eq!(session.world().scenery_count_by_sublevel[1], 9);
    assert_eq!(session.world().light_count_by_sublevel[1], 2);
    assert_eq!(session.world().oriented_prop_count_by_sublevel[1], 1);
    assert_eq!(session.world().interactive_count_by_sublevel[1], 0);
    assert_eq!(session.world().enemy_count_by_sublevel[1], 2);
    assert_eq!(
        session.world().enemy_target_marker_sprite,
        Some(marker_before),
        "loadCombatEffectSprites must reuse the target marker"
    );
    assert_eq!(
        session.world().muzzle_flash_sprite,
        Some(flash_before),
        "loadCombatEffectSprites must reuse the muzzle flash"
    );
    assert_live_sublevel_runtime_placements(&session);
    assert!(session.geometry_report().triangles() > 0, "section 1 draws");
    assert_ne!(
        session.pixels(),
        section_zero_pixels,
        "the transition reached a visibly different final framebuffer"
    );
    // Section 1 viewpoint 0's recorded aim window, from the level's own record.
    let bounds = stalker_linux::world_camera::aim_bounds(
        session.world(),
        session.world().current_sublevel_id,
        session.world().current_connection_index,
    )
    .expect("current viewpoint bounds");
    assert_eq!(bounds.0 as i32, 44);
    assert_eq!(bounds.1 as i32, 51);
}

/// Section 1's two enemies actually fight: an enemy is promoted into the
/// one-at-a-time duel, the 1500 ms damage window opens mid-cycle, and turning
/// the reticle into that enemy's authored aim window engages the aim snap.
///
/// This is the host-wiring guard for the chain that was silently absent while
/// `initializeEnemyRuntime` had no transliteration, `enemyDamageWindowActive`
/// no writer and `resolveHostileAttack` no caller: the state oracle proves the
/// functions byte-exact, and this proves the session actually runs them. The
/// per-cycle promotion and stance rolls are RNG, so the assertions are about
/// the duel *happening* across five cycles rather than about any one roll.
#[test]
fn section_one_enemies_fight_back() {
    let Some((mut session, _cleanup)) = session_with_sound("combat") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    into_the_world(&mut session);
    session.set_key(HostKey::Enter, true);
    session.frame();
    session.set_key(HostKey::Enter, false);
    let mut arrived = false;
    for _ in 0..400 {
        session.advance_clock(50);
        session.frame();
        if session.world().current_sublevel_id == 1
            && session.world().world_mode == WorldMode::Playing
        {
            arrived = true;
            break;
        }
    }
    assert!(arrived, "the transition never completed");

    let mut promoted = false;
    let mut window_seen = false;
    let mut snap_seen = false;
    let mut crosshair_seen = false;
    let mut damage_seen = false;
    for _ in 0..200 {
        session.advance_clock(50);
        session.frame();
        let (active, target_yaw, aim_yaw, damage_window, aim_snap, damage_applied) = {
            let world = session.world();
            let active = world.active_enemy_index;
            (
                active,
                (active >= 0).then(|| world.enemy_yaw_degrees[active as usize]),
                world.aim_yaw_degrees,
                world.enemy_damage_window_active,
                world.aim_snap_active,
                session
                    .runtime()
                    .game_state
                    .fields
                    .damage_applied_for_current_enemy_action,
            )
        };
        promoted |= active != -1;
        window_seen |= damage_window;
        snap_seen |= aim_snap;
        crosshair_seen |= session
            .runtime()
            .game_state
            .fields
            .hostile_target_in_crosshair;

        // `World.updateWorld` opens the damage window after GameState's turn.
        // Pin the shared Java RNG now, so the immediately following real frame
        // proves `GameState.update -> resolveHostileAttack -> applyDamage` and
        // both native MMAPI endpoints without making enemy promotion itself a
        // test-authored shortcut. Seed 42's first recovered randomInt(100) is
        // 13, a hit for every shipped enemy weapon.
        if damage_window && active != -1 && !damage_applied && !damage_seen {
            let health_before = session.runtime().game_state.current_health;
            let audio_before = session.audio_events().len();
            let vibration_before = session.vibration_requests().len();
            session.seed_game_random(42);
            session.advance_clock(50);
            session.frame();

            assert!(
                session.runtime().game_state.current_health < health_before,
                "the open enemy window never reached the player's health"
            );
            assert!(
                session
                    .runtime()
                    .game_state
                    .fields
                    .damage_applied_for_current_enemy_action,
                "applyDamage did not latch the current enemy action"
            );
            assert!(session.runtime().hud.state.damage_overlay_active);
            assert!(session.audio_events()[audio_before..].contains(&AudioEvent::Started(1)));
            assert_eq!(
                &session.vibration_requests()[vibration_before..],
                &[100],
                "the hostile hit did not reach Display.vibrate"
            );
            damage_seen = true;
        }

        if promoted && window_seen && snap_seen && crosshair_seen && damage_seen {
            break;
        }

        // `acquireEnemyAim` is a lock-on inside a +/-10-degree window, not an
        // automatic turn from anywhere. Before configureCameraAndAimBounds was
        // wired, the untouched zero table made this test lock by accident.
        // Follow the active enemy with the same left/right input a player uses
        // so the production path has to compute and consume its real window.
        if !aim_snap {
            if let Some(target_yaw) = target_yaw {
                session.set_key(HostKey::Left, target_yaw > aim_yaw);
                session.set_key(HostKey::Right, target_yaw < aim_yaw);
            }
        }
    }
    session.set_key(HostKey::Left, false);
    session.set_key(HostKey::Right, false);
    assert!(promoted, "an enemy was promoted into the duel");
    assert!(window_seen, "the 1500 ms firing window opened");
    assert!(
        damage_seen,
        "an open firing window never damaged the player"
    );
    assert!(
        snap_seen,
        "the aim snapped onto the active enemy: active={}, aimed={}, aim=({}, {}), enemyYaw={:?}, enemyPitch={:?}..{:?}, inside={:?}, visible={:?}, directions={:?}",
        session.world().active_enemy_index,
        session.world().aimed_enemy_index,
        session.world().aim_yaw_degrees,
        session.world().aim_pitch_degrees,
        session.world().enemy_yaw_degrees,
        session.world().enemy_min_pitch_degrees,
        session.world().enemy_max_pitch_degrees,
        session.world().enemy_inside_aim_bounds,
        session.world().enemy_visible_at_current_viewpoint,
        session.world().enemy_movement_direction,
    );
    assert!(
        crosshair_seen,
        "World.acquireEnemyAim never published hostileTargetInCrosshair"
    );
}

/// The world map: opening it, choosing a second location, and travelling there.
///
/// The map is not available on a fresh game -- `mapAvailable` is set by the map
/// unlock item -- so the right soft key reaches `togglePistolAndLongGun`
/// instead. Granting the unlock is what puts the map behind that key, and from
/// there `handleMapTravelInput` runs the selection and the journey.
///
/// Arriving is the game's **only autosave point**: `Hud.drawMapTravelMarker`
/// sets `mapTravelCompletePending` and the next `GameState.update` writes
/// `qpmrsp` and asks the world to load the new location.
#[test]
fn the_world_map_travels_to_a_second_location() {
    let Some((mut session, _cleanup)) = session("map") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    into_the_world(&mut session);

    // `ItemId.MAP_UNLOCK`, which `activateInventoryItem` turns into
    // `unlockMapLocation` and `mapAvailable`.
    {
        let (state, world, hud) = session.interaction_parts();
        stalker_game_xlat::inventory::add_inventory_item(state, hud, world, 100).unwrap();
    }
    assert!(
        session.runtime().game_state.fields.map_available,
        "the unlock makes the map available"
    );

    // The right soft key now opens the map instead of swapping weapons.
    session.set_key(HostKey::Escape, true);
    session.frame();
    session.set_key(HostKey::Escape, false);
    assert_eq!(session.world().world_mode, WorldMode::WorldMap);
    session.frame();
    assert_eq!(
        session.runtime().hud.last_render_branch,
        Some(RenderBranch::WorldMap)
    );
    assert_eq!(
        session.world().selected_map_location_id,
        0,
        "commitMapTravelSelection centres on where you are"
    );

    // RIGHT walks the selection backwards through the available locations. A
    // fresh game has exactly two -- the crash site and the first camp.
    session.set_key(HostKey::Right, true);
    session.frame();
    session.set_key(HostKey::Right, false);
    assert_eq!(session.world().selected_map_location_id, 1);

    // Confirm. The journey starts, `currentLocationId` moves at once, and the
    // marker walks the line over the recovered duration.
    session.set_key(HostKey::Enter, true);
    session.frame();
    session.set_key(HostKey::Enter, false);
    assert!(session.runtime().hud.timing.map_travel_active);
    assert_eq!(session.world().current_location_id, 1);

    // The autosave captures the journey state before the new level is loaded;
    // seed a discriminating quest inventory so the following live
    // `World.loadLocation -> resetLocationRuntimeState` must clear it across
    // the World/GameState ownership boundary.
    session.runtime_mut().game_state.fields.quest_item_ids = vec![127, 128, 129, 130, 131];

    let mut arrived = false;
    for _ in 0..200 {
        session.advance_clock(100);
        session.frame();
        if session.world().world_mode == WorldMode::Playing
            && session.world().current_location_id == 1
        {
            arrived = true;
            break;
        }
    }
    assert!(arrived, "the journey never completed");
    assert!(
        session.has_save(),
        "arriving wrote qpmrsp -- the game's only autosave"
    );
    let saved = session
        .storage()
        .get_record("qpmrsp", 1)
        .expect("autosave record one");
    let decoded = stalker_game_xlat::save::read_save_record(&saved)
        .expect("the live autosave uses the recovered qpmrsp layout");
    assert_eq!(decoded.current_location_id, 1);
    assert_eq!(
        decoded.current_health,
        session.runtime().game_state.current_health
    );
    assert_eq!(
        session.runtime().game_state.fields.quest_item_ids,
        vec![-1; 5],
        "the live location load retained quest items from the previous level"
    );
    assert!(session.geometry_report().triangles() > 0, "`/l1` draws");
}

/// The corpses on `/l0` are searchable, and talking to an NPC opens a
/// conversation.
///
/// `/l0` section 0's four bodies carry direct-grant and pickup trigger codes,
/// so FIRE on one runs `dispatchWorldEntityInteraction` -- either handing the
/// item straight over or opening the transfer screen. `/l1`'s NPCs carry
/// speaker codes instead, which begin a dialogue and switch the world into
/// `DIALOGUE`. Neither happened while the dispatch was a recorded-but-dropped
/// effect.
#[test]
fn bodies_are_searchable_and_npcs_talk() {
    let Some((mut session, _cleanup)) = session("interact") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    into_the_world(&mut session);

    // `/l0` section 0's bodies carry the codes the level ships; entity 0's is
    // 147, a 50-money pickup, which the direct-grant arm hands over and then
    // clears. Driven through the same call `handleGameplayInput`'s FIRE makes,
    // because reaching it by aim needs a pose where the *connection* scan also
    // answers no, and every yaw at the player start has one in range.
    let money_before = session.runtime().game_state.fields.money_balance;
    let mut effects = Vec::new();
    {
        let (state, world, hud) = session.interaction_parts();
        stalker_game_xlat::dialogue::dispatch_world_entity_interaction(
            state,
            world,
            hud,
            &mut effects,
            0,
        )
        .unwrap();
    }
    assert!(
        session.runtime().game_state.fields.money_balance > money_before,
        "the body handed over its money"
    );
    assert_eq!(
        stalker_game_xlat::world_updates::get_dialogue_trigger_code(session.world(), 0).unwrap(),
        0,
        "a direct grant clears its trigger, so a body cannot be looted twice"
    );

    // A speaker code instead of an item code starts a conversation. This half
    // goes through the real FIRE key so the whole chain runs -- including the
    // `InitializeDialogueHud` effect, without which the title draw indexes an
    // empty wrapped-text cache and the frame panics.
    {
        let world = session.world_mut();
        stalker_game_xlat::world_updates::set_dialogue_trigger_code(
            world,
            0,
            stalker_game_xlat::dialogue::speaker::WONK,
        )
        .unwrap();
        // `findNearbyUsableSublevelConnection` runs *first* and answers at
        // every yaw the player start can reach, so the connection has to be
        // out of the aim window for FIRE to reach the interactive at all.
        for inside in world.connection_inside_aim_bounds.iter_mut() {
            *inside = false;
        }
        // ...and the interactive has to be inside it.
        for inside in world.interactive_inside_aim_bounds.iter_mut() {
            *inside = true;
        }
    }
    session.set_key(HostKey::Enter, true);
    session.frame();
    session.set_key(HostKey::Enter, false);
    assert_eq!(
        session.world().world_mode,
        WorldMode::Dialogue,
        "the speaker code opened a conversation"
    );
    assert!(
        session
            .runtime()
            .game_state
            .fields
            .dialogue_text_ids
            .is_some(),
        "the speaker's phase-0 text table loaded"
    );

    // The screen draws, and FIRE walks the conversation to its end rather than
    // hanging or sticking. Wonk's phase-0 graph is four nodes.
    session.frame();
    assert_eq!(
        session.runtime().hud.last_render_branch,
        Some(RenderBranch::Dialogue),
        "the dialogue screen renders"
    );
    let mut left_dialogue = false;
    for _ in 0..40 {
        session.set_key(HostKey::Enter, true);
        session.advance_clock(50);
        session.frame();
        session.set_key(HostKey::Enter, false);
        session.advance_clock(50);
        session.frame();
        if session.world().world_mode != WorldMode::Dialogue {
            left_dialogue = true;
            break;
        }
    }
    assert!(left_dialogue, "the conversation never ended");
}

/// The live FIRE-to-speaker path builds Hud's cache before dialogue renders.
///
/// The renderer deliberately does not repair a missing cache: Java builds it
/// in the same call graph that enters `DIALOGUE`, so a test-only fallback would
/// hide a broken production edge and recreate the original false green.
#[test]
fn the_live_npc_call_path_builds_the_dialogue_cache() {
    let Some((mut session, _cleanup)) = session("dialoguecache") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    into_the_world(&mut session);

    assert!(session.runtime().hud.dialogue.text_lines.is_empty());
    {
        let world = session.world_mut();
        stalker_game_xlat::world_updates::set_dialogue_trigger_code(
            world,
            0,
            stalker_game_xlat::dialogue::speaker::WONK,
        )
        .unwrap();
        world.connection_inside_aim_bounds.fill(false);
        world.interactive_inside_aim_bounds.fill(true);
    }

    session.set_key(HostKey::Enter, true);
    session.frame();
    session.set_key(HostKey::Enter, false);
    assert_eq!(session.world().world_mode, WorldMode::Dialogue);
    let text_count = session
        .runtime()
        .game_state
        .fields
        .dialogue_text_ids
        .as_ref()
        .expect("speaker text IDs")
        .len();
    assert_eq!(session.runtime().hud.dialogue.text_lines.len(), text_count);
    assert_eq!(
        session.runtime().hud.last_render_branch,
        Some(RenderBranch::Dialogue),
        "the cache existed before the dialogue render"
    );
}

/// Every speaker at every phase can be talked through, drawn, and left.
///
/// The generalisation of a single "talking to X froze the game" report. The
/// dialogue screen indexes three different tables per frame -- the wrapped
/// title cache at `pair * 2`, the option text at `(pair + option) * 2 + 1`,
/// and the choice layout at the node -- and wraps real text records through
/// `BitmapFont.wrapText`, which the recovered loop can only exit on corpus
/// invariants. A bad cursor is not a cosmetic slip: it is an out-of-bounds
/// index or a non-terminating wrap, and both reach the player as a freeze.
/// This drives the whole recovered graph against the real archive rather than
/// the one conversation someone happened to open.
#[test]
fn every_speaker_and_phase_can_be_talked_through() {
    let Some((mut session, _cleanup)) = session("speakers") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    into_the_world(&mut session);

    for speaker_id in
        stalker_game_xlat::dialogue::speaker::FIRST..=stalker_game_xlat::dialogue::speaker::LAST
    {
        let phase_count = stalker_game_xlat::dialogue::choice_layout_count(
            &session.runtime().game_state,
            speaker_id,
        );
        for phase in 0..phase_count as i8 {
            // Back to a clean gameplay frame, then open this conversation the
            // way `dispatchWorldEntityInteraction` does.
            stalker_game_xlat::world_mode::set_world_mode(session.world_mut(), WorldMode::Playing);
            // The Kobold's last phase latches the ending cutscene, which the
            // HUD prefers over every other branch; clear it so each
            // conversation is judged on its own.
            session
                .runtime_mut()
                .game_state
                .fields
                .ending_cutscene_active = false;
            set_dialogue_phase(&mut session.runtime_mut().game_state, speaker_id, phase);
            let mut effects = Vec::new();
            {
                let (state, world, _hud) = session.interaction_parts();
                stalker_game_xlat::dialogue::begin_dialogue(
                    state,
                    world,
                    &mut effects,
                    speaker_id,
                    0,
                );
            }
            if session.world().world_mode != WorldMode::Dialogue {
                // A phase with no text table never opens a screen, which is
                // what the original's unmatched switch arm does.
                continue;
            }
            session.apply_effects(&effects);

            // Draw it, then walk it with FIRE until it ends. Several arms end
            // by leaving `DIALOGUE` outright -- the Ghost's last node starts
            // the ending cutscene -- so the draw assertion only covers frames
            // the conversation is actually on screen for.
            for _ in 0..40 {
                session.frame();
                if session.world().world_mode != WorldMode::Dialogue {
                    break;
                }
                assert_eq!(
                    session.runtime().hud.last_render_branch,
                    Some(RenderBranch::Dialogue),
                    "speaker {speaker_id} phase {phase} stopped drawing"
                );
                session.set_key(HostKey::Enter, true);
                session.advance_clock(50);
                session.frame();
                session.set_key(HostKey::Enter, false);
                if session.world().world_mode != WorldMode::Dialogue {
                    break;
                }
            }
        }
    }
}

/// Every option row of every conversation can be selected and drawn.
///
/// The companion to the FIRE-only walk above, and the sharper of the two:
/// `drawDialogueOptions` derives its text index from the *option* cursor --
/// `(pair + option) * 2 + 1` -- and both reads `dialogueTextIds` and writes
/// the wrapped-line cache at it. Pressing FIRE alone never moves the
/// selection, so a player who arrows through the replies reaches indices this
/// suite otherwise never evaluates. Out of range is an instant frame death,
/// which is what a freeze looks like from the other side of the screen.
#[test]
fn every_dialogue_option_row_can_be_selected_and_drawn() {
    let Some((mut session, _cleanup)) = session("options") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    into_the_world(&mut session);

    for speaker_id in
        stalker_game_xlat::dialogue::speaker::FIRST..=stalker_game_xlat::dialogue::speaker::LAST
    {
        let phase_count = stalker_game_xlat::dialogue::choice_layout_count(
            &session.runtime().game_state,
            speaker_id,
        );
        for phase in 0..phase_count as i8 {
            stalker_game_xlat::world_mode::set_world_mode(session.world_mut(), WorldMode::Playing);
            session
                .runtime_mut()
                .game_state
                .fields
                .ending_cutscene_active = false;
            set_dialogue_phase(&mut session.runtime_mut().game_state, speaker_id, phase);
            let mut effects = Vec::new();
            {
                let (state, world, _hud) = session.interaction_parts();
                stalker_game_xlat::dialogue::begin_dialogue(
                    state,
                    world,
                    &mut effects,
                    speaker_id,
                    0,
                );
            }
            if session.world().world_mode != WorldMode::Dialogue {
                continue;
            }
            session.apply_effects(&effects);

            // Walk the conversation, and at every node draw every reply the
            // player could have highlighted.
            for _ in 0..24 {
                if session.world().world_mode != WorldMode::Dialogue {
                    break;
                }
                let layout = session
                    .runtime()
                    .game_state
                    .fields
                    .dialogue_choice_layout
                    .clone()
                    .unwrap_or_default();
                let node = session
                    .runtime()
                    .game_state
                    .fields
                    .dialogue_node_index
                    .max(0) as usize;
                let choices = layout.get(node).copied().unwrap_or(0).max(1);
                for choice in 0..choices {
                    session
                        .runtime_mut()
                        .game_state
                        .fields
                        .selected_dialogue_choice = choice;
                    session.frame();
                    assert_eq!(
                        session.runtime().hud.last_render_branch,
                        Some(RenderBranch::Dialogue),
                        "speaker {speaker_id} phase {phase} node {node} choice {choice}"
                    );
                }
                session.set_key(HostKey::Enter, true);
                session.advance_clock(50);
                session.frame();
                session.set_key(HostKey::Enter, false);
            }
        }
    }
}

/// Talking to a real NPC on the camp level, reached by travelling there.
///
/// The camp `/l1` is where the game's actual speakers stand -- `/l0` carries
/// only corpses -- so a conversation opened from its own level data, with its
/// own interactive records and its own loaded character models, is the case a
/// player hits first and the one the `/l0` sweeps cannot reach.
#[test]
fn a_camp_npc_can_be_talked_to_after_travelling() {
    let Some((mut session, _cleanup)) = session("camp") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    into_the_world(&mut session);
    {
        let (state, world, hud) = session.interaction_parts();
        stalker_game_xlat::inventory::add_inventory_item(state, hud, world, 100).unwrap();
    }
    // Open the map, pick the camp, confirm, and let the marker walk.
    session.set_key(HostKey::Escape, true);
    session.frame();
    session.set_key(HostKey::Escape, false);
    session.set_key(HostKey::Right, true);
    session.frame();
    session.set_key(HostKey::Right, false);
    session.set_key(HostKey::Enter, true);
    session.frame();
    session.set_key(HostKey::Enter, false);
    let mut arrived = false;
    for _ in 0..200 {
        session.advance_clock(100);
        session.frame();
        if session.world().world_mode == WorldMode::Playing
            && session.world().current_location_id == 1
        {
            arrived = true;
            break;
        }
    }
    assert!(arrived, "never reached the camp");
    assert!(
        session.world().interactive_count_by_sublevel[session.world().current_sublevel_id as usize]
            > 0,
        "the camp route must exercise positionInteractiveRuntime"
    );
    assert_live_sublevel_runtime_placements(&session);

    // Find a speaker among the camp's own interactives.
    let sublevel = session.world().current_sublevel_id.max(0) as usize;
    let count = session.world().interactive_count_by_sublevel[sublevel];
    let mut speaker_entity = None;
    for entity in 0..count {
        let code =
            stalker_game_xlat::world_updates::get_dialogue_trigger_code(session.world(), entity)
                .unwrap();
        if (stalker_game_xlat::dialogue::speaker::FIRST
            ..=stalker_game_xlat::dialogue::speaker::LAST)
            .contains(&code)
        {
            speaker_entity = Some((entity, code));
            break;
        }
    }
    assert!(
        speaker_entity.is_some(),
        "the camp has no speaker among its {count} interactives"
    );

    // Every speaker standing in the camp, not just the first. Drive the actual
    // FIRE route: directly calling `dispatchWorldEntityInteraction` bypasses
    // the host seam where `setWorldMode(DIALOGUE)`'s synchronous resource load
    // was once stranded, and therefore used to make this test falsely green.
    for entity in 0..count {
        let code =
            stalker_game_xlat::world_updates::get_dialogue_trigger_code(session.world(), entity)
                .unwrap();
        if !(stalker_game_xlat::dialogue::speaker::FIRST
            ..=stalker_game_xlat::dialogue::speaker::LAST)
            .contains(&code)
        {
            continue;
        }
        {
            let world = session.world_mut();
            world.connection_inside_aim_bounds.fill(false);
            world.interactive_inside_aim_bounds.fill(false);
            world.interactive_inside_aim_bounds[entity as usize] = true;
        }
        session.set_key(HostKey::Enter, true);
        session.frame();
        session.set_key(HostKey::Enter, false);
        assert_eq!(
            session.world().world_mode,
            WorldMode::Dialogue,
            "speaker {code} on entity {entity} opened no conversation"
        );
        assert!(
            session
                .runtime()
                .game_state
                .fields
                .dialogue_choice_layout
                .is_some(),
            "speaker {code} opened with no choice layout, so nothing can advance it"
        );
        assert!(
            session.last_world_effects().is_empty(),
            "speaker {code} stranded synchronous effects: {:?}",
            session.last_world_effects()
        );
        assert!(
            session.last_replay.unresolved_images.is_empty(),
            "speaker {code} opened an incomplete frame: {:?}",
            session.last_replay.unresolved_images
        );

        let mut left = false;
        for _ in 0..40 {
            session.frame();
            if session.world().world_mode != WorldMode::Dialogue {
                left = true;
                break;
            }
            assert_eq!(
                session.runtime().hud.last_render_branch,
                Some(RenderBranch::Dialogue),
                "speaker {code} stopped drawing"
            );
            assert!(
                session.last_replay.unresolved_images.is_empty(),
                "speaker {code} lost a dialogue asset: {:?}",
                session.last_replay.unresolved_images
            );
            session.set_key(HostKey::Enter, true);
            session.advance_clock(50);
            session.frame();
            session.set_key(HostKey::Enter, false);
            if session.world().world_mode != WorldMode::Dialogue {
                left = true;
                break;
            }
        }
        assert!(
            left,
            "speaker {code} on entity {entity} never ended: FIRE leaves the \
             conversation on screen for ever"
        );
    }
}

/// FIRE on the camp's actual Botanist must perform `setWorldMode(DIALOGUE)`'s
/// resource work before the new mode stops world updates.
///
/// This is deliberately not a direct call to `begin_dialogue`: the native
/// defect lived between `handleGameplayInput` and the host's world-effect
/// adapter.  Direct dialogue tests continued to pass while the three UI
/// atlases remained unloaded for every real speaker conversation.
#[test]
fn talking_to_botanik_loads_the_dialogue_ui_on_the_transition_frame() {
    use stalker_game_xlat::resource_manager::{self, image_slot};

    let Some((mut session, _cleanup)) = session("botanik") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    session.enter_gameplay_at(1);

    let sublevel = session.world().current_sublevel_id.max(0) as usize;
    let count = session.world().interactive_count_by_sublevel[sublevel];
    let botanik = (0..count)
        .find(|entity| {
            stalker_game_xlat::world_updates::get_dialogue_trigger_code(session.world(), *entity)
                .unwrap()
                == stalker_game_xlat::dialogue::speaker::WONK
        })
        .expect("/l1 contains the Botanist/Wonk speaker") as usize;

    // The campaign load releases these atlases before normal play. Reproduce
    // that residency state even though `enter_gameplay_at` is a debug shortcut.
    resource_manager::release_ui_images(&mut session.runtime_mut().resources);
    for slot in [
        image_slot::UI_FIRST,
        image_slot::UI_SECOND,
        image_slot::UI_THIRD,
    ] {
        assert!(session.runtime().resources.images[slot].is_none());
    }

    // Seed the result of the preceding world's aim-bound pass. The next real
    // frame starts at `handleGameplayInput`, exactly like a player pressing
    // FIRE while the interaction ring is on the Botanist.
    {
        let world = session.world_mut();
        world.connection_inside_aim_bounds.fill(false);
        world.interactive_inside_aim_bounds.fill(false);
        world.interactive_inside_aim_bounds[botanik] = true;
    }
    session.set_key(HostKey::Enter, true);
    session.frame();
    session.set_key(HostKey::Enter, false);

    assert_eq!(session.world().world_mode, WorldMode::Dialogue);
    assert_eq!(
        session.runtime().game_state.fields.dialogue_speaker_id,
        stalker_game_xlat::dialogue::speaker::WONK
    );
    assert!(
        session.last_world_effects().is_empty(),
        "setWorldMode's synchronous effects were stranded: {:?}",
        session.last_world_effects()
    );
    for slot in [
        image_slot::UI_FIRST,
        image_slot::UI_SECOND,
        image_slot::UI_THIRD,
    ] {
        assert_eq!(
            session.runtime().resources.images[slot].as_deref(),
            Some(format!("/i{slot}.png").as_str()),
            "dialogue UI slot {slot} was not resident on its first frame"
        );
    }
    assert!(
        session
            .frame()
            .steps
            .contains(&stalker_game_xlat::gameplay_screen::FrameStep::HudRender),
        "DIALOGUE must reach the HUD instead of inventing a GameState fault"
    );
    assert_eq!(
        session.runtime().hud.last_render_branch,
        Some(RenderBranch::Dialogue)
    );
    assert_eq!(
        session.pixels()[0],
        0xFF00_0000,
        "the dialogue's full-screen black fill replaced the previous world frame"
    );
    assert!(session.last_replay.unresolved_images.is_empty());

    // Walk the same live input route through Wonk's four nodes and the final
    // terminal-state dismissal. A drawable first frame is not enough if the
    // host stops delivering subsequent FIRE presses.
    for _ in 0..8 {
        session.set_key(HostKey::Enter, true);
        session.advance_clock(50);
        session.frame();
        session.set_key(HostKey::Enter, false);
        session.advance_clock(50);
        session.frame();
        if session.world().world_mode != WorldMode::Dialogue {
            break;
        }
        assert!(session.last_replay.unresolved_images.is_empty());
    }
    assert_eq!(
        session.world().world_mode,
        WorldMode::Playing,
        "the Botanist conversation did not return to live gameplay"
    );
}

/// A real camp merchant must remain connected to the translated trade
/// mutation through the desktop screen router.
///
/// `GameState.buyItem`/`sellItem` have a byte-exact function oracle, but that
/// alone cannot prove that FIRE selects the merchant, that the two carousel
/// panels dispatch to the right operation, or that leaving the screen resumes
/// gameplay without consuming the merchant's reusable trigger.
#[test]
fn a_camp_merchant_can_buy_sell_and_return_to_gameplay() {
    use stalker_game_xlat::inventory_screens::{ActivePanel, InventoryChild};
    use stalker_game_xlat::resource_manager::{self, image_slot};

    let Some((mut session, _cleanup)) = session("merchant") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    session.enter_gameplay_at(1);
    session.use_virtual_clock(10_000);

    let sublevel = session.world().current_sublevel_id.max(0) as usize;
    let count = session.world().interactive_count_by_sublevel[sublevel];
    let merchant = (0..count)
        .find_map(|entity| {
            let trigger = stalker_game_xlat::world_updates::get_dialogue_trigger_code(
                session.world(),
                entity,
            )
            .unwrap();
            (stalker_game_xlat::dialogue::trigger_code::MERCHANT_BASIC
                ..=stalker_game_xlat::dialogue::trigger_code::MERCHANT_FULL)
                .contains(&trigger)
                .then_some((entity as usize, trigger))
        })
        .expect("/l1 contains a merchant");

    {
        let (state, world, hud) = session.interaction_parts();
        stalker_game_xlat::inventory::reset_for_new_game(state, hud, world).unwrap();
        state.fields.money_balance = 5_000;
    }
    {
        let runtime = session.runtime_mut();
        resource_manager::release_ui_images(&mut runtime.resources);
    }
    {
        let world = session.world_mut();
        world.connection_inside_aim_bounds.fill(false);
        world.interactive_inside_aim_bounds.fill(false);
        world.interactive_inside_aim_bounds[merchant.0] = true;
    }

    session.set_key(HostKey::Enter, true);
    session.frame();
    session.set_key(HostKey::Enter, false);
    assert_eq!(
        session.active_screen(),
        Some(ScreenRef::InventoryController)
    );
    assert_eq!(
        session.runtime().inventory.controller.active_child,
        Some(InventoryChild::Trade)
    );
    assert_eq!(
        session.runtime().inventory.trade.active_panel,
        ActivePanel::PlayerCarousel
    );
    assert_eq!(
        session.last_gameplay_effects(),
        &[
            stalker_game_xlat::gameplay_input::GameplayInputEffect::LoadInventoryUiImages,
            stalker_game_xlat::gameplay_input::GameplayInputEffect::OpenMerchantScreen,
        ],
        "the live adapter changed openMerchantScreen's call order"
    );
    for slot in [
        image_slot::UI_FIRST,
        image_slot::UI_SECOND,
        image_slot::UI_THIRD,
    ] {
        assert!(
            session.runtime().resources.images[slot].is_some(),
            "merchant UI slot {slot} was not loaded before activation"
        );
    }
    session.frame();
    assert!(session.last_replay.unresolved_images.is_empty());
    assert!(session.pixels().iter().any(|pixel| *pixel != 0));

    let item = session
        .runtime()
        .game_state
        .fields
        .merchant_item_ids
        .as_ref()
        .unwrap()[0];
    let price = stalker_game_xlat::game_state::item_price_raw(item);
    let balance_before = session.runtime().game_state.fields.money_balance;
    let count_before = session.runtime().game_state.fields.inventory_item_count;

    // Up follows the Java carousel link from the player's strip to the
    // merchant's. `switchActiveCarousel` resets ScrollableTextScreen's three
    // statics before returning; inspect them before any repaint can repair a
    // delayed implementation.
    {
        let panel = &mut session.runtime_mut().inventory.scrollable_text_globals;
        panel.scroll_offset_pixels = 777;
        panel.scroll_cycle_started_at_millis = 0;
        panel.last_auto_scroll_elapsed_millis = 888;
    }
    session.advance_clock(321);
    session.set_key(HostKey::Up, true);
    let panel = &session.runtime().inventory.scrollable_text_globals;
    assert_eq!(panel.scroll_offset_pixels, 0);
    assert_eq!(panel.scroll_cycle_started_at_millis, 10_321);
    assert_eq!(panel.last_auto_scroll_elapsed_millis, 0);
    session.set_key(HostKey::Up, false);
    assert_eq!(
        session.runtime().inventory.trade.active_panel,
        ActivePanel::CounterpartyCarousel
    );
    // FIRE buys the selected first item.
    session.set_key(HostKey::Enter, true);
    session.set_key(HostKey::Enter, false);
    assert_eq!(
        session.runtime().game_state.fields.money_balance,
        balance_before - price
    );
    assert_eq!(
        session.runtime().game_state.fields.inventory_item_count,
        count_before + 1
    );

    // Return to the player strip, move from the pistol to the newly bought
    // item, and sell it back for the original integer-halved margin.
    session.set_key(HostKey::Up, true);
    session.set_key(HostKey::Up, false);
    session.set_key(HostKey::Right, true);
    session.set_key(HostKey::Right, false);
    assert_eq!(
        session.runtime().inventory.carousel.player_selected_index,
        1
    );
    session.set_key(HostKey::Enter, true);
    session.set_key(HostKey::Enter, false);
    assert_eq!(
        session.runtime().game_state.fields.money_balance,
        balance_before - price + price / 2
    );
    assert_eq!(
        session.runtime().game_state.fields.inventory_item_count,
        count_before
    );

    // Right-soft leaves trade but does not clear a merchant: unlike a corpse,
    // the same entity must be usable again.
    session.set_key(HostKey::Escape, true);
    session.set_key(HostKey::Escape, false);
    assert_eq!(session.active_screen(), Some(ScreenRef::Gameplay));
    assert_eq!(session.world().world_mode, WorldMode::Playing);
    assert_eq!(
        stalker_game_xlat::world_updates::get_dialogue_trigger_code(
            session.world(),
            merchant.0 as i8,
        )
        .unwrap(),
        merchant.1
    );
    for slot in [
        image_slot::UI_FIRST,
        image_slot::UI_SECOND,
        image_slot::UI_THIRD,
    ] {
        assert!(session.runtime().resources.images[slot].is_none());
    }
}

/// Selling the equipped scoped rifle reaches `deactivateInventoryItem`, which
/// selects the pistol and resets `World.activeCamera` in Java. Trade is a
/// second caller of that cross-owner edge; Equipment coverage alone is not
/// enough.
#[test]
fn selling_a_scoped_rifle_restores_the_live_camera_projection() {
    use stalker_game_xlat::inventory_screens::InventoryChild;

    let Some((mut session, _cleanup)) = session("trade-zoom") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    session.enter_gameplay_at(1);

    let sublevel = session.world().current_sublevel_id.max(0) as usize;
    let count = session.world().interactive_count_by_sublevel[sublevel];
    let merchant = (0..count)
        .find(|entity| {
            let trigger = stalker_game_xlat::world_updates::get_dialogue_trigger_code(
                session.world(),
                *entity,
            )
            .unwrap();
            (stalker_game_xlat::dialogue::trigger_code::MERCHANT_BASIC
                ..=stalker_game_xlat::dialogue::trigger_code::MERCHANT_FULL)
                .contains(&trigger)
        })
        .expect("/l1 contains a merchant") as usize;

    {
        let (state, world, hud) = session.interaction_parts();
        stalker_game_xlat::inventory::reset_for_new_game(state, hud, world).unwrap();
        stalker_game_xlat::inventory::add_inventory_item(
            state,
            hud,
            world,
            stalker_game_xlat::inventory::item_id::ENFIELD_L85S,
        )
        .unwrap();
        stalker_game_xlat::inventory::activate_inventory_item(
            state,
            hud,
            world,
            &mut Vec::new(),
            stalker_game_xlat::inventory::item_id::ENFIELD_L85S,
        )
        .unwrap();
        state.fields.weapon_switch_animation_active = false;
        state.fields.weapon_zoom_active = true;
    }
    {
        let world = session.world_mut();
        let camera = world.active_camera.expect("loaded location camera");
        world
            .scene
            .set_perspective(camera, 12.0, 176.0 / 208.0, 0.1, 10_000.0)
            .expect("zoom projection");
        world.connection_inside_aim_bounds.fill(false);
        world.interactive_inside_aim_bounds.fill(false);
        world.interactive_inside_aim_bounds[merchant] = true;
    }

    session.set_key(HostKey::Enter, true);
    session.frame();
    session.set_key(HostKey::Enter, false);
    assert_eq!(
        session.runtime().inventory.controller.active_child,
        Some(InventoryChild::Trade)
    );
    session.frame();
    session.set_key(HostKey::Right, true);
    session.set_key(HostKey::Right, false);
    assert_eq!(
        session.runtime().inventory.carousel.player_selected_index,
        1
    );
    session.set_key(HostKey::Enter, true);
    session.set_key(HostKey::Enter, false);

    assert_eq!(session.runtime().game_state.fields.current_weapon_slot, 0);
    assert!(!session.runtime().game_state.fields.weapon_zoom_active);
    let world = session.world();
    let camera = world.active_camera.expect("loaded location camera");
    assert_eq!(
        world
            .scene
            .get(camera)
            .projection
            .expect("camera projection")
            .field_of_view,
        50.0,
        "Trade cleared zoom without restoring the camera"
    );
}

/// Taking the last item from a transfer screen must atomically spend the
/// interaction, release the UI, and return to gameplay.
///
/// The level entity is real; its trigger is set to the retail scripted
/// single-item pickup code so this test can isolate the complete host boundary
/// without depending on which corpus corpse happens to carry which reward.
#[test]
fn taking_the_last_pickup_clears_the_entity_and_resumes_gameplay() {
    use stalker_game_xlat::inventory_screens::{ActivePanel, InventoryChild};
    use stalker_game_xlat::resource_manager::{self, image_slot};

    let Some((mut session, _cleanup)) = session("pickup") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    session.enter_gameplay_at(0);

    let entity = 0usize;
    {
        let (state, world, hud) = session.interaction_parts();
        stalker_game_xlat::inventory::reset_for_new_game(state, hud, world).unwrap();
    }
    {
        let runtime = session.runtime_mut();
        resource_manager::release_ui_images(&mut runtime.resources);
    }
    {
        let world = session.world_mut();
        stalker_game_xlat::world_updates::set_dialogue_trigger_code(
            world,
            entity as i8,
            stalker_game_xlat::dialogue::trigger_code::PICKUP_FIELD_FIRST_AID_KIT,
        )
        .unwrap();
        world.connection_inside_aim_bounds.fill(false);
        world.interactive_inside_aim_bounds.fill(false);
        world.interactive_inside_aim_bounds[entity] = true;
    }
    let count_before = session.runtime().game_state.fields.inventory_item_count;

    session.set_key(HostKey::Enter, true);
    session.frame();
    session.set_key(HostKey::Enter, false);
    assert_eq!(
        session.active_screen(),
        Some(ScreenRef::InventoryController)
    );
    assert_eq!(
        session.runtime().inventory.controller.active_child,
        Some(InventoryChild::ItemTransfer)
    );
    assert_eq!(
        session
            .runtime()
            .game_state
            .fields
            .pickup_item_ids
            .as_deref(),
        Some(&[stalker_game_xlat::inventory::item_id::FIELD_FIRST_AID_KIT][..])
    );
    assert_eq!(
        session.last_gameplay_effects(),
        &[
            stalker_game_xlat::gameplay_input::GameplayInputEffect::LoadInventoryUiImages,
            stalker_game_xlat::gameplay_input::GameplayInputEffect::OpenPickupScreen,
        ]
    );
    session.frame();
    assert!(session.last_replay.unresolved_images.is_empty());

    session.set_key(HostKey::Up, true);
    session.set_key(HostKey::Up, false);
    assert_eq!(
        session.runtime().inventory.item_transfer.active_panel,
        ActivePanel::CounterpartyCarousel
    );
    session.set_key(HostKey::Enter, true);
    session.set_key(HostKey::Enter, false);

    assert_eq!(session.active_screen(), Some(ScreenRef::Gameplay));
    assert_eq!(session.world().world_mode, WorldMode::Playing);
    assert_eq!(
        session.runtime().game_state.fields.inventory_item_count,
        count_before + 1
    );
    assert_eq!(
        session
            .runtime()
            .game_state
            .fields
            .pickup_item_ids
            .as_deref(),
        Some(&[][..])
    );
    assert_eq!(
        stalker_game_xlat::world_updates::get_dialogue_trigger_code(session.world(), entity as i8,)
            .unwrap(),
        stalker_game_xlat::world_updates::DIALOGUE_TRIGGER_NONE
    );
    for slot in [
        image_slot::UI_FIRST,
        image_slot::UI_SECOND,
        image_slot::UI_THIRD,
    ] {
        assert!(session.runtime().resources.images[slot].is_none());
    }
}

/// `addInventoryItem(MAP_UNLOCK)` reads `World.currentLocationId`: location
/// ten converts the pickup into the radio instead of the map. The live
/// interaction adapter must thread that World-owned value into the translated
/// inventory method rather than silently substituting location zero.
#[test]
fn the_location_ten_map_pickup_grants_the_radio_on_the_live_path() {
    let Some((mut session, _cleanup)) = session("location-ten-radio") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    // `/l10` has no usable interactive in its initial section. Use `/l0`'s
    // real interaction geometry while setting the sole World static this
    // branch reads to the discriminating location.
    session.enter_gameplay_at(0);

    let entity = 0usize;
    {
        let (state, world, hud) = session.interaction_parts();
        stalker_game_xlat::inventory::reset_for_new_game(state, hud, world).unwrap();
        assert!(!state.fields.map_available);
        assert!(!state.fields.radio_available);
    }
    {
        let world = session.world_mut();
        world.current_location_id = 10;
        stalker_game_xlat::world_updates::set_dialogue_trigger_code(
            world,
            entity as i8,
            stalker_game_xlat::inventory::item_id::MAP_UNLOCK,
        )
        .unwrap();
        world.connection_inside_aim_bounds.fill(false);
        world.interactive_inside_aim_bounds.fill(false);
        world.interactive_inside_aim_bounds[entity] = true;
    }

    session.set_key(HostKey::Enter, true);
    session.frame();
    session.set_key(HostKey::Enter, false);

    assert!(session.runtime().game_state.fields.radio_available);
    assert!(
        !session.runtime().game_state.fields.map_available,
        "location ten must not take the ordinary map-unlock arm"
    );
    assert_eq!(
        stalker_game_xlat::world_updates::get_dialogue_trigger_code(session.world(), entity as i8,)
            .unwrap(),
        stalker_game_xlat::world_updates::DIALOGUE_TRIGGER_NONE
    );
}

/// Unequipping the currently scoped rifle through Equipment must execute
/// `selectWeaponSlot(FORT_12)`'s camera side effect, not only clear the
/// GameState zoom flag.
#[test]
fn unequipping_a_scoped_rifle_restores_the_live_camera_projection() {
    use stalker_game_xlat::inventory_screens::InventoryChild;

    let Some((mut session, _cleanup)) = session("equipment-zoom") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    session.enter_gameplay_at(0);

    {
        let (state, world, hud) = session.interaction_parts();
        stalker_game_xlat::inventory::reset_for_new_game(state, hud, world).unwrap();
        stalker_game_xlat::inventory::add_inventory_item(
            state,
            hud,
            world,
            stalker_game_xlat::inventory::item_id::ENFIELD_L85S,
        )
        .unwrap();
        stalker_game_xlat::inventory::activate_inventory_item(
            state,
            hud,
            world,
            &mut Vec::new(),
            stalker_game_xlat::inventory::item_id::ENFIELD_L85S,
        )
        .unwrap();
        state.fields.weapon_zoom_active = true;
        assert_eq!(state.fields.inventory_item_count, 2);
        assert_eq!(
            &state.fields.inventory_item_ids[..2],
            &[
                stalker_game_xlat::inventory::item_id::FORT_12_PISTOL,
                stalker_game_xlat::inventory::item_id::ENFIELD_L85S,
            ]
        );
    }
    {
        let world = session.world_mut();
        let camera = world.active_camera.expect("loaded location camera");
        world
            .scene
            .set_perspective(camera, 12.0, 176.0 / 208.0, 0.1, 10_000.0)
            .expect("zoom projection");
    }

    // Pause row 0 -> row 1 -> row 3 (row 2 is the recovered blank) opens
    // InventoryContext.EQUIPMENT.
    session.set_key(HostKey::Backspace, true);
    session.frame();
    session.set_key(HostKey::Backspace, false);
    for _ in 0..2 {
        session.set_key(HostKey::Down, true);
        session.set_key(HostKey::Down, false);
    }
    session.set_key(HostKey::Enter, true);
    session.set_key(HostKey::Enter, false);
    assert_eq!(
        session.active_screen(),
        Some(ScreenRef::InventoryController)
    );
    assert_eq!(
        session.runtime().inventory.controller.active_child,
        Some(InventoryChild::Equipment)
    );
    assert_eq!(
        session
            .runtime()
            .inventory
            .player_items_carousel
            .player_item_count,
        2
    );
    // Equipment.render publishes ItemCarousel.context before the following
    // key, as the repaint requested by showScreen does on the device.
    session.frame();
    assert!(session.last_replay.unresolved_images.is_empty());

    // Activating the rifle consumed its magazine, so the strip is now
    // [pistol, Enfield]. Select the rifle and toggle it off.
    session.set_key(HostKey::Right, true);
    session.set_key(HostKey::Right, false);
    assert_eq!(
        session.runtime().inventory.carousel.player_selected_index,
        1
    );
    session.set_key(HostKey::Enter, true);
    session.set_key(HostKey::Enter, false);

    assert!(!session.runtime().game_state.fields.weapon_zoom_active);
    assert_eq!(session.runtime().game_state.fields.current_weapon_slot, 0);
    let world = session.world();
    let camera = world.active_camera.expect("loaded location camera");
    assert_eq!(
        world
            .scene
            .get(camera)
            .projection
            .expect("camera projection")
            .field_of_view,
        50.0,
        "Equipment cleared the zoom flag without restoring the camera"
    );
}

/// The Character row must route through InventoryController context five and
/// spend points through `CharacterScreen.keyPressed`, including its deliberate
/// SOFT_LEFT-only activation rule.
#[test]
fn the_live_character_screen_spends_only_the_available_points() {
    use stalker_game_xlat::inventory_screens::InventoryChild;

    let Some((mut session, _cleanup)) = session("character-upgrade") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    session.enter_gameplay_at(0);
    {
        let runtime = session.runtime_mut();
        runtime.game_state.fields.player_level = 2;
        runtime.game_state.fields.attribute_upgrade_counts.fill(0);
        runtime.game_state.fields.weapon_accuracy_percent = 50;
        runtime.game_state.fields.maximum_health = 100;
        runtime.game_state.fields.maximum_carry_weight_tenths = 350;
    }

    session.set_key(HostKey::Backspace, true);
    session.frame();
    session.set_key(HostKey::Backspace, false);
    // Pause row 0 -> 1 -> 3 -> 4; row 2 is blank and skipped.
    for _ in 0..3 {
        session.set_key(HostKey::Down, true);
        session.set_key(HostKey::Down, false);
    }
    session.set_key(HostKey::Enter, true);
    session.set_key(HostKey::Enter, false);
    assert_eq!(
        session.active_screen(),
        Some(ScreenRef::InventoryController)
    );
    assert_eq!(
        session.runtime().inventory.controller.active_child,
        Some(InventoryChild::Character)
    );
    session.frame();
    assert!(session.last_replay.unresolved_images.is_empty());

    // Left soft upgrades accuracy. FIRE is intentionally inert on this screen.
    session.set_key(HostKey::Backspace, true);
    session.set_key(HostKey::Backspace, false);
    assert_eq!(
        session.runtime().game_state.fields.attribute_upgrade_counts,
        vec![1, 0, 0]
    );
    assert_eq!(
        session.runtime().game_state.fields.weapon_accuracy_percent,
        55
    );
    session.set_key(HostKey::Enter, true);
    session.set_key(HostKey::Enter, false);
    assert_eq!(
        session.runtime().game_state.fields.attribute_upgrade_counts,
        vec![1, 0, 0]
    );

    session.set_key(HostKey::Down, true);
    session.set_key(HostKey::Down, false);
    session.set_key(HostKey::Backspace, true);
    session.set_key(HostKey::Backspace, false);
    assert_eq!(
        session.runtime().game_state.fields.attribute_upgrade_counts,
        vec![1, 1, 0]
    );
    assert_eq!(session.runtime().game_state.fields.maximum_health, 110);

    // The level-two budget is now exhausted; moving to endurance and pressing
    // the upgrade key must spend nothing.
    session.set_key(HostKey::Down, true);
    session.set_key(HostKey::Down, false);
    session.set_key(HostKey::Backspace, true);
    session.set_key(HostKey::Backspace, false);
    assert_eq!(
        session.runtime().game_state.fields.attribute_upgrade_counts,
        vec![1, 1, 0]
    );
    assert_eq!(
        session
            .runtime()
            .game_state
            .fields
            .maximum_carry_weight_tenths,
        350
    );

    session.set_key(HostKey::Escape, true);
    session.set_key(HostKey::Escape, false);
    assert_eq!(session.active_screen(), Some(ScreenRef::ListMenu));
    assert!(session.world().simulation_paused);
}

/// The four unused inventory contexts still own concrete EmptySceneScreen
/// bodies. Force one through the real screen dispatcher and retained LCDUI
/// framebuffer so oracle-equal calls cannot be dropped by the host.
#[test]
fn a_forced_empty_inventory_context_draws_its_device_text() {
    use stalker_game_xlat::inventory_screens::{inventory_context, InventoryChild};

    let Some((mut session, _cleanup)) = session("empty-inventory") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    into_the_world(&mut session);

    // Opening the pause menu first reproduces the inventory-UI residency the
    // regular equipment/character routes receive before their controller is
    // installed. The empty slots themselves have no retail destination.
    session.set_key(HostKey::Backspace, true);
    session.frame();
    session.set_key(HostKey::Backspace, false);
    assert_eq!(session.active_screen(), Some(ScreenRef::ListMenu));

    let screen_clock = stalker_platform::VirtualClock::new(0);
    stalker_game_xlat::application::force_show_screen(
        session.runtime_mut(),
        ScreenRef::InventoryController,
        inventory_context::UNUSED_0,
        &screen_clock,
    )
    .expect("the private inventory context activates");
    assert_eq!(
        session.runtime().inventory.controller.active_child,
        Some(InventoryChild::EmptyScene)
    );

    let before = session.pixels().to_vec();
    session.frame();
    assert!(session.last_replay.fully_understood());
    assert!(session.last_replay.unresolved_images.is_empty());
    assert_eq!(
        session.last_hud_calls.last().map(String::as_str),
        Some("drawString Empty scene 88 104 17")
    );
    assert_ne!(session.pixels(), before.as_slice());
    assert!(
        session.pixels().iter().any(|pixel| *pixel != 0xFF00_0000),
        "the controller clear reached pixels but its child did not"
    );

    // Its only key arm is live too: SOFT_RIGHT returns through Application's
    // normal pause-menu route, while the unconditional repaint request is
    // consumed by the same host delivery boundary.
    session.set_key(HostKey::Escape, true);
    session.set_key(HostKey::Escape, false);
    assert_eq!(session.active_screen(), Some(ScreenRef::ListMenu));
}

/// Opening the pause menu must run `GameState.rebuildAvailableMapLocations`
/// before `ListMenuScreen.activate(PAUSE_MENU)` snapshots the journal count.
///
/// The translated method was complete and unit-tested, but the native effect
/// adapter used to replace it with an empty-list stub. That made row 6 look
/// disabled for the whole campaign and is exactly the kind of correct-but-
/// orphaned implementation that a function-level oracle cannot expose.
#[test]
fn opening_the_pause_menu_rebuilds_and_opens_the_live_journal() {
    use stalker_game_xlat::screen_state::list_menu_context;

    let Some((mut session, _cleanup)) = session("live-journal") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    into_the_world(&mut session);

    // Location 3 is first in `mapLocationOrder`, hence text id 354. Location 1
    // is repeatable in a fresh game but deliberately absent from that order.
    session.world_mut().location_unlocked[3] = true;

    session.set_key(HostKey::Backspace, true);
    session.frame();
    session.set_key(HostKey::Backspace, false);

    assert_eq!(session.active_screen(), Some(ScreenRef::ListMenu));
    assert_eq!(
        session.runtime().list_menu.framed.selected_context,
        list_menu_context::PAUSE_MENU
    );
    let fields = &session.runtime().game_state.fields;
    assert_eq!(fields.available_map_location_count, 1);
    let location_ids = fields
        .available_map_location_ids
        .as_deref()
        .expect("the Java method allocates the 13-entry location-id table");
    let text_ids = fields
        .available_map_location_text_ids
        .as_deref()
        .expect("the Java method allocates the 13-entry text-id table");
    assert_eq!(location_ids.len(), 13);
    assert_eq!(text_ids.len(), 13);
    assert_eq!(location_ids[0], 3);
    assert_eq!(text_ids[0], 354);

    // Cross the real ListMenuScreen key path as well. Pause navigation skips
    // blank row 2, so five DOWN presses reach JOURNAL at row 6.
    for _ in 0..5 {
        session.set_key(HostKey::Down, true);
        session.set_key(HostKey::Down, false);
    }
    assert_eq!(
        session.runtime().list_menu.list.selected_item_index,
        stalker_game_xlat::screens::PAUSE_MENU_ITEM_TEXT_IDS.len() as i32 - 1
    );
    session.set_key(HostKey::Enter, true);
    session.set_key(HostKey::Enter, false);

    assert_eq!(session.active_screen(), Some(ScreenRef::ListMenu));
    assert_eq!(
        session.runtime().list_menu.framed.selected_context,
        list_menu_context::JOURNAL
    );
    assert_eq!(session.runtime().list_menu.list.item_count, 1);
    assert_eq!(session.runtime().list_menu.list.item_text_ids.len(), 13);
    assert_eq!(session.runtime().list_menu.list.item_text_ids[0], 354);
    assert!(session.runtime().list_menu.list.item_text_ids[1..]
        .iter()
        .all(|text_id| *text_id == 0));
    session.frame();
    assert!(session.last_replay.fully_understood());
    assert!(session.last_replay.unresolved_images.is_empty());
}

/// Leaving the pause menu resumes the simulation.
///
/// `World.simulationPaused` is one static on the device and now has exactly one
/// owner in the port. The screen router receives that owner by mutable borrow.
#[test]
fn leaving_the_pause_menu_resumes_the_simulation() {
    let Some((mut session, _cleanup)) = session("menuresume") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    into_the_world(&mut session);

    // Left soft key opens the pause menu and pauses the world.
    session.set_key(HostKey::Backspace, true);
    session.frame();
    session.set_key(HostKey::Backspace, false);
    assert!(
        session.world().simulation_paused,
        "the menu pauses the world"
    );

    // FIRE on row 0 -- continue -- returns to gameplay.
    session.set_key(HostKey::Enter, true);
    session.frame();
    session.set_key(HostKey::Enter, false);
    assert!(
        !session.world().simulation_paused,
        "the continue row resumes the world"
    );

    // And the clock really moves again.
    let before = session.world().simulation_time_millis;
    for _ in 0..3 {
        session.advance_clock(100);
        session.frame();
    }
    assert!(
        session.world().simulation_time_millis > before,
        "the simulation clock advances after the menu closes"
    );
}

/// Changing the map selection repaints the whole map: the previous
/// selection's green crosshair lines must not survive under the new one.
///
/// The original's `drawWorldMap` repaints the `/i2.png` background before the
/// crosshair every frame, so stale lines are impossible on the device. A port
/// that skips or drops any earlier call of that sequence accumulates them on
/// the persistent surface instead -- which is exactly what a played build
/// showed when the selection moved.
#[test]
fn changing_the_map_selection_leaves_no_stale_crosshair() {
    let Some((mut session, _cleanup)) = session("mapredraw") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    into_the_world(&mut session);
    {
        let (state, world, hud) = session.interaction_parts();
        stalker_game_xlat::inventory::add_inventory_item(state, hud, world, 100).unwrap();
    }
    session.set_key(HostKey::Escape, true);
    session.frame();
    session.set_key(HostKey::Escape, false);
    assert_eq!(session.world().world_mode, WorldMode::WorldMap);
    session.frame();
    // A crosshair is one near-full-height green column and one near-full-width
    // green row. Counting *lines* rather than pixels: a stale selection leaves
    // a second column/row behind, while legitimate overdraw (markers, labels)
    // only shortens the current one.
    let crosshair_lines = |pixels: &[u32]| {
        let is_green = |pixel: u32| pixel & 0x00FF_FFFF == 0x0000_FF00;
        let columns = (0..176usize)
            .filter(|x| (0..208).filter(|y| is_green(pixels[y * 176 + x])).count() > 60)
            .count();
        let rows = (0..208usize)
            .filter(|y| (0..176).filter(|x| is_green(pixels[y * 176 + x])).count() > 60)
            .count();
        (columns, rows)
    };
    let baseline = crosshair_lines(session.pixels());
    assert_eq!(baseline, (1, 1), "one crosshair draws at the selection");
    // The `/i12.png` background must actually replay: with it skipped, the 3D
    // world shows through the map and the overlay accumulates instead of
    // repainting.
    assert!(
        session.last_replay.unresolved_images.is_empty(),
        "the map frame skipped images: {:?}",
        session.last_replay.unresolved_images
    );

    session.set_key(HostKey::Right, true);
    session.frame();
    session.set_key(HostKey::Right, false);
    session.frame();
    let after = crosshair_lines(session.pixels());
    assert_eq!(
        after,
        (1, 1),
        "the previous selection's crosshair must not survive"
    );
}

/// The two developer pages are constructed by retail code but have no menu
/// destination. Force that existing object, then require raw input, LCDUI text
/// replay, concrete-instance selection, and digit-zero RMS deletion to cross
/// the same native host seams a real `GameCanvas` key does.
#[test]
fn the_forced_debug_screen_draws_selects_and_wipes_rms() {
    use stalker_platform::RecordStorage;

    let Some((mut session, _cleanup)) = raw_session("debug-screen") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    assert_eq!(session.runtime().debug.titles, ["players", "timers"]);

    session.runtime_mut().debug.active_index = 0;
    let screen_clock = stalker_platform::VirtualClock::new(0);
    stalker_game_xlat::application::force_show_screen(
        session.runtime_mut(),
        ScreenRef::Debug,
        0,
        &screen_clock,
    )
    .expect("the forced retail debugger activates");
    session.frame();
    assert!(session.runtime().debug.choosing_debugger);
    assert!(session
        .last_hud_calls
        .contains(&"drawString players 15 13 0".to_string()));
    assert!(session
        .last_hud_calls
        .contains(&"drawString timers 15 35 0".to_string()));
    assert!(session.last_replay.fully_understood());
    assert_eq!(session.pixels()[0], 0xFFFF_FFFF, "the screen clears white");
    assert!(
        session.pixels().contains(&0xFF20_2020),
        "the chooser's rectangles and system-font text reached pixels"
    );

    session.set_key(HostKey::Down, true);
    session.set_key(HostKey::Down, false);
    assert_eq!(session.runtime().debug.selected_index, 1);
    session.set_key(HostKey::Enter, true);
    session.set_key(HostKey::Enter, false);
    assert_eq!(session.active_screen(), Some(ScreenRef::Debug));
    assert_eq!(session.runtime().debug.active_index, 1);
    assert!(!session.runtime().debug.choosing_debugger);
    session.frame();
    assert!(session
        .last_hud_calls
        .contains(&"drawString timers 88 13 17".to_string()));
    assert!(session
        .last_hud_calls
        .contains(&"drawString Empty debugger 15 35 0".to_string()));
    assert!(session.last_replay.fully_understood());

    // This surprising source behavior is intentional: DebugScreen compares
    // the normalized action with raw STAR (42), while N70 maps STAR to zero.
    session.set_key(HostKey::Star, true);
    session.set_key(HostKey::Star, false);
    assert_eq!(
        session.runtime().debug.lines[1][0].as_deref(),
        Some("Empty debugger")
    );

    for (index, name) in ["qpset", "qppla", "qpmrsp", "extension"].iter().enumerate() {
        session.storage().open(name, true).unwrap();
        session
            .storage()
            .add_record(name, &[index as u8 + 1])
            .unwrap();
        session.storage().close(name).unwrap();
    }
    session.runtime_mut().app.player_count = 2;
    session.runtime_mut().app.selected_player_profile_index = 1;
    session.set_key(HostKey::Digit(0), true);
    session.set_key(HostKey::Digit(0), false);
    assert!(
        session.storage().list_stores().is_none(),
        "digit zero deleted the complete RMS snapshot"
    );
    assert_eq!(session.runtime().app.player_count, 0);
    assert_eq!(session.runtime().app.selected_player_profile_index, -1);
}

/// A saved game loads back through `LoadingScreen`'s `LOAD_SAVED_GAME` arm.
///
/// The arm is three statements: `ResourceManager.loadGame()`,
/// `Hud.initializeMapLocationPositions()` and `GameState.enterMapTravelScreen()`.
/// A load therefore does **not** enter the world -- it opens the world map at
/// the saved location, and travelling from there is what loads the level.
#[test]
fn a_saved_game_loads_into_the_world_map() {
    let Some(path) = archive() else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    let directory = scratch("load");
    let _cleanup = Cleanup(directory.clone());

    // First run: reach the world, then write a save whose state is
    // distinguishable from a fresh game.
    {
        let mut session =
            Session::open_with_storage(&path, N70, &directory).expect("the archive opens");
        session.use_virtual_clock(0);
        finish_fresh_boot(&mut session);
        into_the_world(&mut session);
        {
            let runtime = session.runtime_mut();
            runtime.game_state.fields.money_balance = 1234;
            runtime.game_state.fields.experience_points = 567;
            runtime.game_state.current_health = 42;
        }
        session.world_mut().location_unlocked[5] = true;
        session.save_game_for_test();
        assert!(session.has_save());
    }

    // Second run: the same record store, a fresh process.
    let mut session =
        Session::open_with_storage(&path, N70, &directory).expect("the archive opens");
    session.use_virtual_clock(0);
    finish_fresh_boot(&mut session);
    assert!(session.has_save(), "the store survived the session");
    assert_eq!(
        session.runtime().game_state.fields.money_balance,
        0,
        "a boot starts from GameState's own initial values"
    );

    // `LoadingScreen` context 10 -- the LOAD row's destination.
    let screen_clock = stalker_platform::VirtualClock::new(0);
    stalker_game_xlat::application::show_screen(
        session.runtime_mut(),
        ScreenRef::Loading,
        stalker_game_xlat::loading_screen::loading_context::LOAD_SAVED_GAME,
        &screen_clock,
    )
    .expect("the loading screen activates");
    // One paint: the interstitial transitions during it.
    session.frame();

    assert_eq!(session.runtime().game_state.fields.money_balance, 1234);
    assert_eq!(session.runtime().game_state.fields.experience_points, 567);
    assert_eq!(session.runtime().game_state.current_health, 42);
    assert!(session.world().location_unlocked[5]);
    assert_eq!(
        session.world().world_mode,
        WorldMode::WorldMap,
        "a load opens the map, not the world"
    );
}

/// `ResourceManager.loadGame` invokes `selectWeaponSlot` immediately after it
/// reads the saved slot. In a same-process return to the menu, the Java static
/// active camera and zoom flag still exist, so this mid-stream call must reset
/// the real projection before the map is shown.
#[test]
fn loading_a_save_from_a_scoped_session_restores_the_retained_camera() {
    let Some((mut session, _cleanup)) = session("load-zoom") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    into_the_world(&mut session);
    equip_and_scope_enfield(&mut session);
    session.save_game_for_test();
    assert!(session.has_save());
    return_scoped_game_to_main_menu(&mut session);

    assert!(
        session.runtime().main_menu.active_destination_variant
            == Some(stalker_game_xlat::main_menu::MenuVariant::WithProfiles),
        "the save must expose the recovered Load row"
    );
    session.set_key(HostKey::Right, true);
    session.set_key(HostKey::Right, false);
    assert_eq!(session.runtime().main_menu.selected_index, 2);
    session.set_key(HostKey::Enter, true);
    session.set_key(HostKey::Enter, false);
    assert_eq!(session.active_screen(), Some(ScreenRef::Loading));
    session.frame();

    assert_eq!(session.world().world_mode, WorldMode::WorldMap);
    assert!(!session.runtime().game_state.fields.weapon_zoom_active);
    assert_eq!(
        live_camera_field_of_view(&session),
        50.0,
        "Load Game cleared zoom without performing selectWeaponSlot's camera call"
    );
}
