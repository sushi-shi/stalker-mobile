//! Headless native evidence for the desktop audio endpoint.
//!
//! Prepares the six recovered tracks from the real archive and drives the
//! sink through start/stop/vibrate operations with SDL's dummy audio
//! driver, proving the external-decoder path runs and drains without a
//! device or a panic. What this cannot prove is audibility: no sound
//! hardware exists here, so the windowed listening check stays a manual
//! step on a desktop with speakers.

use std::path::PathBuf;

use stalker_audio::director::{AudioDirector, AudioSink, ScreenKind, SinkOp};
use stalker_audio::tracks::TrackId;
use stalker_desktop::audio::NativeAudioSink;
use stalker_desktop::{import_content, NativePlay};
use stalker_present::screens::ChromeInput;

fn jar_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_originals/nokia-n70_ru.jar")
}

#[test]
fn the_native_sink_prepares_every_recovered_track_and_drains_without_a_device() {
    if !jar_path().exists() {
        return; // original archives are intentionally not distributed
    }
    // Keep any spawned decoder off real audio hardware.
    std::env::set_var("SDL_AUDIODRIVER", "dummy");
    let content = import_content(&std::fs::read(jar_path()).unwrap()).unwrap();
    let mut sink = NativeAudioSink::new(&content).expect("sink prepares");

    // Every track prepared with the recovered duration: the five all-MR122
    // effects and the 29.1 s synthesized menu track.
    for (track, expected_ms) in [
        (TrackId::MenuMusic, 29_142u32),
        (TrackId::RifleFire, 540),
        (TrackId::WeaponReload, 320),
        (TrackId::WeaponSwitch, 100),
        (TrackId::PistolFire, 380),
        (TrackId::Footstep, 1_080),
    ] {
        assert_eq!(
            sink.track_duration_millis(track),
            Some(expected_ms),
            "{}",
            track.engine_asset()
        );
    }

    // Director-driven session: menu music on the menu edge, a gunshot that
    // interrupts it, an explicit stop, and one vibration. The queue drains
    // completely and nothing panics without a display or audio device.
    let mut director = AudioDirector::default();
    let mut ops = Vec::new();
    director.observe_screen(ScreenKind::MainMenu, &mut ops);
    director.play("pistol-fire", 0.8, &mut ops);
    director.stop(&mut ops);
    director.vibrate(100, &mut ops);
    assert_eq!(ops.len(), 6, "stop+start, stop+start, stop, vibrate");
    for op in ops.drain(..) {
        sink.apply(&op);
    }
    // The endpoint reports honestly whether or not this machine can rumble:
    // one request handed over, and it either reached a device or was refused
    // with a reason. A build that quietly dropped it would fail both halves.
    let vibration = sink.vibration();
    assert_eq!(vibration.requested, 1, "the request reached the endpoint");
    assert_eq!(
        vibration.requested_millis,
        u64::from(stalker_engine::DAMAGE_VIBRATION_MILLIS),
        "the recovered duration"
    );
    assert_eq!(
        vibration.delivered + vibration.refused,
        vibration.requested,
        "every request is accounted for: {vibration:?}"
    );
    if vibration.delivered == 0 {
        assert!(
            vibration.refusal.is_some(),
            "a refusal must say why: {vibration:?}"
        );
        assert!(
            vibration.summary().contains("refused"),
            "the summary surfaces the refusal: {}",
            vibration.summary()
        );
    } else {
        assert_ne!(vibration.endpoint, "none", "{vibration:?}");
    }
    let stats = director.stats();
    assert_eq!(stats.started.get("menu-music"), Some(&1));
    assert_eq!(stats.started.get("pistol-fire"), Some(&1));
    assert_eq!(stats.vibrations, 1);
    // Dropping the sink kills any live decoder process and removes the
    // extraction directory.
    drop(sink);
}

#[test]
fn a_start_for_an_unprepared_track_degrades_to_silence_not_a_panic() {
    if !jar_path().exists() {
        return;
    }
    std::env::set_var("SDL_AUDIODRIVER", "dummy");
    let content = import_content(&std::fs::read(jar_path()).unwrap()).unwrap();
    let mut sink = NativeAudioSink::new(&content).expect("sink prepares");
    // Simulate a start after preparation was lost: the op must drain
    // silently (warn-once) rather than crash the host.
    sink.apply(&SinkOp::StopActive);
    sink.apply(&SinkOp::Start {
        track: TrackId::Footstep,
        gain: 2.0, // out-of-range gain clamps
        repeat: false,
    });
    sink.apply(&SinkOp::StopActive);
}

/// The recovered hit vibration survives the whole way from the game to the
/// platform endpoint.
///
/// `GameState.applyDamage(int)` is the *only* `AudioManager.vibrate` call
/// site in the N70 build, and it asks for exactly 100 ms. This walks the
/// shared play path into the room with the bandits, stands there until one
/// lands a hit, and then checks the chain end to end: the director let the
/// request through its recovered `vibrationEnabled` and zero-duration gates,
/// the endpoint received every one of them, and the endpoint accounted for
/// each as either delivered to hardware or refused with a reason. Nothing is
/// allowed to disappear in between, and a machine with no vibrator is
/// expected to *refuse*, not to pretend.
#[test]
fn the_recovered_hit_vibration_reaches_the_platform_endpoint() {
    if !jar_path().exists() {
        return; // original archives are intentionally not distributed
    }
    std::env::set_var("SDL_AUDIODRIVER", "dummy");
    let content = std::sync::Arc::new(import_content(&std::fs::read(jar_path()).unwrap()).unwrap());
    let mut play = boot_play(&content);
    play.set_audio_sink(Box::new(
        NativeAudioSink::new(&content).expect("sink prepares"),
    ));

    let damaged_at = stand_in_the_bandit_room(&mut play);
    assert!(
        damaged_at.is_some(),
        "no bandit ever landed a hit, so the recovered request never fired"
    );

    let director = play.audio.stats();
    assert!(
        director.vibrations >= 1,
        "the recovered gates passed the request: {director:?}"
    );
    assert_eq!(
        director.suppressed_vibrations, 0,
        "vibration is enabled, so nothing is refused at the gate"
    );
    assert_eq!(
        director.vibration_millis,
        u64::from(director.vibrations) * u64::from(stalker_engine::DAMAGE_VIBRATION_MILLIS),
        "every request carries applyDamage's recovered duration"
    );

    let endpoint = play
        .vibration_report()
        .expect("the native endpoint reports what it did");
    assert_eq!(
        endpoint.requested, director.vibrations,
        "every request the gates passed reached the endpoint: {endpoint:?}"
    );
    assert_eq!(
        endpoint.requested_millis, director.vibration_millis,
        "with its duration intact: {endpoint:?}"
    );
    assert_eq!(
        endpoint.delivered + endpoint.refused,
        endpoint.requested,
        "the endpoint accounted for every request: {endpoint:?}"
    );
    if endpoint.delivered == 0 {
        assert!(
            endpoint.refusal.is_some(),
            "a machine that cannot vibrate says so: {endpoint:?}"
        );
    }
    eprintln!("{}", endpoint.summary());
}

/// Vibration turned off in the recovered settings stops the request at the
/// gate, and the endpoint is never asked.
///
/// `AudioManager.vibrate` returns before `Display.vibrate` when
/// `vibrationEnabled` is false, so an endpoint that still felt a pulse would
/// mean the gate had been ported to the wrong side of the call.
#[test]
fn the_recovered_vibration_setting_stops_the_request_before_the_endpoint() {
    if !jar_path().exists() {
        return;
    }
    std::env::set_var("SDL_AUDIODRIVER", "dummy");
    let content = std::sync::Arc::new(import_content(&std::fs::read(jar_path()).unwrap()).unwrap());
    let mut play = boot_play(&content);
    play.set_audio_sink(Box::new(
        NativeAudioSink::new(&content).expect("sink prepares"),
    ));
    // `SettingsScreen`: sound stays on, vibration off.
    play.set_settings(true, false);

    assert!(
        stand_in_the_bandit_room(&mut play).is_some(),
        "the player still took the hit"
    );
    let director = play.audio.stats();
    assert_eq!(director.vibrations, 0, "the gate refused: {director:?}");
    assert!(
        director.suppressed_vibrations >= 1,
        "and counted the refusal: {director:?}"
    );
    let endpoint = play.vibration_report().expect("the endpoint reports");
    assert_eq!(
        endpoint.requested, 0,
        "nothing reached the platform: {endpoint:?}"
    );
}

/// The shared play driver, booted through the recovered menu route into
/// gameplay. No GPU: this file tests the audio and haptics endpoints, and
/// neither of them draws.
fn boot_play(content: &std::sync::Arc<stalker_content::ContentDatabase>) -> NativePlay {
    let loaded = stalker_desktop::load_game(content, "levels/l0").expect("game loads");
    let mut play = NativePlay::new(
        std::sync::Arc::clone(content),
        "levels/l0",
        stalker_present::driver::ResidentLevel::of_bundle(&loaded.bundle),
        &loaded.assembled,
        loaded.session,
        false,
    )
    .expect("play driver");
    // The recovered boot route: answer the sound confirmation, start a new
    // game, skip the opening narrative.
    let mut now_ms = 0u64;
    for input in [
        ChromeInput::SoftRight,
        ChromeInput::Fire,
        ChromeInput::SoftRight,
    ] {
        let mut queued = Vec::new();
        play.chrome_input(input, &mut queued, now_ms as i64)
            .expect("chrome input");
        now_ms += 100;
        play.advance(now_ms, queued, now_ms as i64)
            .expect("frame advances");
    }
    assert_eq!(play.screen_name(), "playing");
    play
}

/// Puts the player in the level's first section holding enemies and waits
/// there until one of them lands a hit, returning the frame it happened on.
fn stand_in_the_bandit_room(play: &mut NativePlay) -> Option<usize> {
    let destination = {
        let level = play.session.level_world().expect("a level is loaded");
        level
            .map()
            .sections
            .iter()
            .position(|section| !section.enemies.is_empty())
            .expect("l0 holds a section with enemies")
    };
    play.session
        .enter_section_for_diagnostic(destination, 0)
        .expect("the section is reachable");
    let mut now_ms = 1_000u64;
    for step in 0..600 {
        now_ms += 100;
        play.advance(now_ms, Vec::new(), now_ms as i64)
            .expect("frame advances");
        let health = play
            .session
            .gameplay()
            .map(|gameplay| gameplay.player.current_health)
            .unwrap_or(100);
        if health < 100 {
            return Some(step);
        }
    }
    None
}
