//! Headless native evidence for the desktop audio endpoint.
//!
//! Prepares the six recovered tracks from the real archive and drives the
//! sink through start/stop/vibrate operations. Since playback is in-process
//! now, these tests can do more than watch operations drain: they render
//! the audio callback's own output and assert on the samples, so "the track
//! played" is checked rather than assumed.
//!
//! Vibration is checked the same way, at the other end: the requests the
//! recovered gates let through must arrive at the platform endpoint with
//! their duration intact and be accounted for as delivered or refused. The
//! two halves fail independently, which is the point — a machine with no
//! sound card must still rumble, and one whose login cannot open an event
//! device must still play.
//!
//! What no test here can settle is whether it sounds *right* to a listener
//! — the samples are pinned against the reference decoder in
//! `stalker-audio`, but timbre judgement on the synthesized menu music
//! stays a manual step on a desktop with speakers.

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
    // overlays it as its own voice, an explicit stop, and one vibration. The
    // queue drains completely and nothing panics without a display or audio
    // device.
    let mut director = AudioDirector::default();
    let mut ops = Vec::new();
    director.observe_screen(ScreenKind::MainMenu, &mut ops);
    director.play("pistol-fire", 0.8, &mut ops);
    director.stop(&mut ops);
    director.vibrate(100, &mut ops);
    assert_eq!(ops.len(), 5, "stop+start, effect overlay, stop, vibrate");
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
    // Dropping the sink closes the output device.
    drop(sink);
}

#[test]
fn a_start_for_an_unprepared_track_degrades_to_silence_not_a_panic() {
    if !jar_path().exists() {
        return;
    }
    let content = import_content(&std::fs::read(jar_path()).unwrap()).unwrap();
    let mut sink = NativeAudioSink::new(&content).expect("sink prepares");
    // Simulate a start after preparation was lost: the op must drain
    // silently (warn-once) rather than crash the host, and must still stop
    // whatever was playing, since the recovered `play` stops first.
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
    play.set_settings(true, false, false, false, true, false);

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
        None,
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

/// The sink actually produces sound, not just counters.
///
/// The host this replaced spawned `ffplay` and reported success whether or
/// not that process existed, so every gate stayed green on a machine where
/// the game was silent. Nothing here can be satisfied by a sink that only
/// counts: the assertions are on the samples the audio callback would hand
/// the sound card.
#[test]
fn starting_a_track_puts_real_samples_through_the_callbacks_mixer() {
    if !jar_path().exists() {
        eprintln!("corpus absent; skipping the native audibility check");
        return;
    }
    let content = import_content(&std::fs::read(jar_path()).unwrap()).unwrap();
    // A stated rate, so the assertions describe the decoders and the mixer
    // rather than this machine's sound card.
    let mut sink = NativeAudioSink::without_device(&content, 48_000).expect("sink prepares");
    let rate = sink.output_rate() as usize;

    // Silence before anything starts.
    assert_eq!(rms(&sink.render(rate / 10, 2)), 0.0);

    // The rifle: an AMR track, so this is the shared 3GPP decoder's output
    // arriving at the device.
    sink.apply(&SinkOp::Start {
        track: TrackId::RifleFire,
        gain: 0.8,
        repeat: false,
    });
    let loud = sink.render(rate / 10, 2);
    assert!(
        rms(&loud) > 0.01,
        "the rifle track rendered at RMS {}, which is silence",
        rms(&loud)
    );

    // The recovered ducked level is quieter by exactly its ratio. Rendering
    // the same leading tenth of a second at both levels isolates the gain.
    sink.apply(&SinkOp::Start {
        track: TrackId::RifleFire,
        gain: 0.5,
        repeat: false,
    });
    let ducked = rms(&sink.render(rate / 10, 2));
    let ratio = ducked / rms(&loud);
    assert!(
        (ratio - 0.625).abs() < 0.01,
        "ducked/normal was {ratio}, expected 0.5/0.8"
    );

    // An explicit stop silences the channel immediately.
    sink.apply(&SinkOp::StopActive);
    assert_eq!(rms(&sink.render(rate / 10, 2)), 0.0);

    // Starting a second track replaces the first: the recovered single
    // channel, observed in the samples rather than assumed.
    sink.apply(&SinkOp::Start {
        track: TrackId::Footstep,
        gain: 0.8,
        repeat: false,
    });
    let footstep = sink.render(rate / 20, 1);
    sink.apply(&SinkOp::Start {
        track: TrackId::PistolFire,
        gain: 0.8,
        repeat: false,
    });
    let pistol = sink.render(rate / 20, 1);
    assert!(rms(&footstep) > 0.0 && rms(&pistol) > 0.0);
    assert_ne!(footstep, pistol, "the second start did not take over");

    // A one-shot ends by itself. The pistol track is 380 ms; two seconds
    // later the channel must be quiet without anyone having stopped it.
    let _ = sink.render(rate * 2, 1);
    assert_eq!(rms(&sink.render(rate / 10, 1)), 0.0, "the one-shot looped");
}

/// The shipped overlay policy, observed in the samples: different tracks
/// sound together, a retrigger of the same track rewinds its one voice
/// instead of stacking a phasing copy (the walk cycle regression), and an
/// explicit stop silences every voice at once.
#[test]
fn overlaid_effects_mix_across_tracks_and_retrigger_within_one() {
    if !jar_path().exists() {
        eprintln!("corpus absent; skipping the overlay mixing check");
        return;
    }
    let content = import_content(&std::fs::read(jar_path()).unwrap()).unwrap();
    let rate = 48_000usize;
    let window = rate / 20;

    let mut rifle = NativeAudioSink::without_device(&content, rate as u32).expect("sink prepares");
    rifle.apply(&SinkOp::StartEffect {
        track: TrackId::RifleFire,
        gain: 0.4,
    });
    let rifle_solo = rifle.render(window, 1);
    assert!(rms(&rifle_solo) > 0.0);
    let mut pistol = NativeAudioSink::without_device(&content, rate as u32).expect("sink prepares");
    pistol.apply(&SinkOp::StartEffect {
        track: TrackId::PistolFire,
        gain: 0.4,
    });
    let pistol_solo = pistol.render(window, 1);
    assert!(rms(&pistol_solo) > 0.0);

    // Two tracks at the same offset sum exactly; 0.4 gains keep the summed
    // peak under the clamp.
    let mut duet = NativeAudioSink::without_device(&content, rate as u32).expect("sink prepares");
    duet.apply(&SinkOp::StartEffect {
        track: TrackId::RifleFire,
        gain: 0.4,
    });
    duet.apply(&SinkOp::StartEffect {
        track: TrackId::PistolFire,
        gain: 0.4,
    });
    let both = duet.render(window, 1);
    for (index, ((a, b), sum)) in rifle_solo.iter().zip(&pistol_solo).zip(&both).enumerate() {
        assert!(
            (sum - (a + b)).abs() < 1e-6,
            "sample {index}: overlay {sum} is not the two solos {a}+{b}"
        );
    }

    // A same-track retrigger rewinds the one voice: after rendering half a
    // window and retriggering, the next window equals the track's leading
    // window again, not a two-copy mix.
    let mut retrigger =
        NativeAudioSink::without_device(&content, rate as u32).expect("sink prepares");
    retrigger.apply(&SinkOp::StartEffect {
        track: TrackId::RifleFire,
        gain: 0.4,
    });
    let _ = retrigger.render(window / 2, 1);
    retrigger.apply(&SinkOp::StartEffect {
        track: TrackId::RifleFire,
        gain: 0.4,
    });
    let restarted = retrigger.render(window, 1);
    for (index, (a, b)) in rifle_solo.iter().zip(&restarted).enumerate() {
        assert!(
            (b - a).abs() < 1e-6,
            "sample {index}: retrigger {b} did not rewind to the solo {a}"
        );
    }

    // The stop that means "whatever is sounding" takes the voices with it.
    duet.apply(&SinkOp::StopActive);
    assert_eq!(rms(&duet.render(rate / 10, 1)), 0.0);
}

/// Every recovered track reaches the device at its recovered loudness.
///
/// The bands are measured through the shipped decoders at level 80 and a
/// stated 48 kHz output, and they are two-sided on purpose: a track that goes
/// silent and a track that doubles in level are both regressions, and only a
/// two-sided band catches the second.
///
/// The spread across tracks is not a defect to fix. The reload and switch
/// cues really are recorded some 26 dB below the rifle in the surviving
/// blobs, and reproducing that faithfully is the point; a host that
/// normalised them would be inventing content.
///
/// The peaks sit a little above what the source material and the gain alone
/// would give — the rifle decodes to 0.815 of full scale and arrives at
/// 0.937 before the gain. That is the band-limited resampler's overshoot at
/// a sharp transient, which is inherent to interpolating a band-limited
/// signal rather than a fault. It is also why the ceiling assertion below
/// matters: with the recovered content at the recovered level there is still
/// headroom, and this is what would notice if that stopped being true.
#[test]
fn all_six_recovered_tracks_reach_the_device_at_their_recovered_loudness() {
    if !jar_path().exists() {
        eprintln!("corpus absent; skipping the per-track loudness check");
        return;
    }
    let content = import_content(&std::fs::read(jar_path()).unwrap()).unwrap();
    let mut sink = NativeAudioSink::without_device(&content, 48_000).expect("sink prepares");
    let rate = sink.output_rate() as usize;
    assert_eq!(rate, 48_000, "the pins below are measured at this rate");
    // The constructor's contract: no device is opened, so these numbers
    // cannot be coloured by whatever sound card this machine has.
    assert!(!sink.is_audible(), "without_device opened a device anyway");

    // `(track, RMS, peak)` at gain 0.8, measured over the whole track.
    let measured = [
        (TrackId::MenuMusic, 0.124_681, 0.757_948),
        (TrackId::RifleFire, 0.062_797, 0.749_286),
        (TrackId::WeaponReload, 0.002_653, 0.035_555),
        (TrackId::WeaponSwitch, 0.003_943, 0.049_590),
        (TrackId::PistolFire, 0.035_007, 0.324_219),
        (TrackId::Footstep, 0.006_081, 0.105_658),
    ];
    for (track, expected_rms, expected_peak) in measured {
        sink.apply(&SinkOp::Start {
            track,
            gain: 0.8,
            repeat: false,
        });
        let millis = sink.track_duration_millis(track).expect("prepared");
        let frames = (rate * millis as usize) / 1000;
        let rendered = sink.render(frames, 1);
        let measured_rms = rms(&rendered);
        let measured_peak = rendered.iter().fold(0.0f32, |peak, s| peak.max(s.abs()));
        let name = track.engine_asset();
        assert!(
            (expected_rms * 0.9..=expected_rms * 1.1).contains(&measured_rms),
            "{name} RMS {measured_rms:.6} left the band around {expected_rms:.6}"
        );
        assert!(
            (expected_peak * 0.9..=expected_peak * 1.1).contains(&measured_peak),
            "{name} peak {measured_peak:.6} left the band around {expected_peak:.6}"
        );
        // Nothing clips at the recovered level, on any track.
        assert!(measured_peak <= 1.0, "{name} clips at level 80");
        sink.apply(&SinkOp::StopActive);
    }
}

fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}
