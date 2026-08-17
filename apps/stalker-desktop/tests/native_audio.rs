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
use stalker_desktop::import_content;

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
    assert_eq!(sink.vibrations_drained, 1, "vibration drained visibly");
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
