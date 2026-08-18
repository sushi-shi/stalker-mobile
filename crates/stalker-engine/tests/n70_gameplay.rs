//! Corpus-gated integration tests for the shared level construction and the
//! faithful gameplay world over the real N70 archive.

use stalker_content::{ContentDatabase, LevelId};
use stalker_engine::{
    AimKey, GameConfig, GameSession, InputCommand, InspectionSession, PlayMode, SaveGame,
};
use std::{fs, path::PathBuf, sync::Arc};

fn content() -> Option<Arc<ContentDatabase>> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_originals/nokia-n70_ru.jar");
    let bytes = fs::read(path).ok()?;
    Some(Arc::new(ContentDatabase::import_jar(&bytes).unwrap()))
}

/// The hard convergence criterion: play and inspection consume one level
/// construction. `GameSession::load_level` and `InspectionSession::open_level`
/// must observe byte-identical section and viewpoint camera seeds because
/// both run the same `LevelWorld::build`.
#[test]
fn play_and_inspection_share_one_level_construction() {
    let Some(content) = content() else {
        eprintln!("corpus absent; skipping the shared-construction check");
        return;
    };
    for level_id in content.level_ids().cloned().collect::<Vec<_>>() {
        let inspection = InspectionSession::open_level(Arc::clone(&content), &level_id).unwrap();
        let mut game = GameSession::new(Arc::clone(&content), GameConfig::default()).unwrap();
        game.load_level(&level_id).unwrap();
        let played = game.level_world().expect("load_level builds the world");
        let inspected = inspection.level_world();
        assert_eq!(played.level_id(), inspected.level_id());
        assert_eq!(
            played.initial_section_index(),
            inspected.initial_section_index()
        );
        assert_eq!(
            played.initial_viewpoint_index(),
            inspected.initial_viewpoint_index()
        );
        assert_eq!(
            played.inspection_sections(),
            inspected.inspection_sections(),
            "level {level_id}: the two modes diverged from one construction"
        );
        assert!(Arc::ptr_eq(played.map(), inspected.map()) || played.map() == inspected.map());
    }
}

/// A fresh campaign on `/l0` starts with the recovered new-game baseline and
/// simulates deterministically through the live `advance` path.
#[test]
fn l0_new_game_baseline_and_deterministic_frames() {
    let Some(content) = content() else {
        eprintln!("corpus absent; skipping the gameplay smoke check");
        return;
    };
    let level = LevelId::new("levels/l0").unwrap();
    let mut game = GameSession::new(Arc::clone(&content), GameConfig::default()).unwrap();
    game.load_level(&level).unwrap();

    // The fresh campaign opens on the recovered OPENING_NARRATIVE mode; the
    // dismissal (right soft / scroll ran out) enters play.
    {
        let snapshot = game.snapshot();
        let gameplay = snapshot.gameplay.as_ref().expect("gameplay is active");
        assert_eq!(gameplay.mode, PlayMode::OpeningNarrative);
    }
    game.advance(0, vec![InputCommand::DismissNarrative])
        .unwrap();

    let snapshot = game.snapshot();
    let gameplay = snapshot.gameplay.as_ref().expect("gameplay is active");
    assert_eq!(gameplay.mode, PlayMode::Playing);
    assert_eq!(gameplay.player.current_health, 100);
    assert_eq!(gameplay.player.maximum_health, 100);
    assert_eq!(gameplay.player.weapon_ammo_by_slot, [12, 0, 0, 0]);
    assert_eq!(gameplay.player.current_weapon_slot, 0);
    assert!(gameplay.player.switch_animation_active);
    assert_eq!(snapshot.money, 0);
    assert_eq!(
        snapshot.inventory,
        vec![stalker_engine::items::item_id::FORT_12_PISTOL]
    );
    assert_eq!(snapshot.attributes.get("player-level"), Some(&1));
    assert_eq!(snapshot.attributes.get("experience"), Some(&0));
    // resetDialoguePhases: every phase 0 except kobold's recovered 1.
    assert_eq!(snapshot.dialogue_phases.get("kobold"), Some(&1));

    // Two identically-seeded sessions stay in lockstep across live frames.
    let mut twin = GameSession::new(Arc::clone(&content), GameConfig::default()).unwrap();
    twin.load_level(&level).unwrap();
    twin.advance(0, vec![InputCommand::DismissNarrative])
        .unwrap();
    for frame in 1..=20u64 {
        let commands = if frame % 3 == 0 {
            vec![InputCommand::Fire]
        } else {
            vec![InputCommand::Aim {
                yaw_delta: 2.0,
                pitch_delta: 0.0,
            }]
        };
        game.advance(frame * 100, commands.clone()).unwrap();
        twin.advance(frame * 100, commands).unwrap();
    }
    let ours = game.snapshot();
    let theirs = twin.snapshot();
    assert_eq!(ours.gameplay, theirs.gameplay);
    assert_eq!(ours.random_state, theirs.random_state);

    // The complete gameplay world round-trips through the save path.
    let bytes = game.save().to_bytes().unwrap();
    let mut restored = GameSession::new(Arc::clone(&content), GameConfig::default()).unwrap();
    restored
        .restore(SaveGame::from_bytes(&bytes).unwrap())
        .unwrap();
    let reloaded = restored.snapshot();
    assert_eq!(reloaded.gameplay, ours.gameplay);
    assert_eq!(reloaded.level, ours.level);
    assert_eq!(reloaded.random_state, ours.random_state);
}

/// Boots `/l0` into PLAYING at clock zero with one direction key already
/// down, so the recovered hold timer starts at the same instant on every
/// cadence the caller then steps at.
fn holding_from_zero(content: &Arc<ContentDatabase>, key: AimKey) -> GameSession {
    let mut game = GameSession::new(Arc::clone(content), GameConfig::default()).unwrap();
    game.load_level(&LevelId::new("levels/l0").unwrap())
        .unwrap();
    game.advance(
        0,
        vec![
            InputCommand::DismissNarrative,
            InputCommand::AimKey { key, pressed: true },
        ],
    )
    .unwrap();
    assert_eq!(
        game.gameplay().unwrap().mode,
        PlayMode::Playing,
        "the dismissal frame enters play"
    );
    game
}

/// The aim rate belongs to the recovered clock, not to the host's frame
/// rate.
///
/// The original steps 2 degrees (8 past the 200 ms hold) once per *painted
/// device frame*, so the same hold has to produce the same rotation whether
/// the host paints at 4 frames a second or 140. A 400 ms hold covers four
/// recovered paint frames: one before the acceleration threshold and three
/// after, which is `2 + 8 + 8 + 8 = 26` degrees. The exact expected total is
/// what keeps this honest — a run that silently clamped against the
/// viewpoint's yaw window, or that dropped every step, would agree with
/// itself across cadences and still be wrong.
#[test]
fn the_key_aim_rate_follows_the_recovered_clock_not_the_host_frame_rate() {
    let Some(content) = content() else {
        eprintln!("corpus absent; skipping the aim-rate gate");
        return;
    };
    const HOLD_MILLIS: u64 = 400;
    const EXPECTED_YAW_DEGREES: f32 = 2.0 + 8.0 + 8.0 + 8.0;
    // 143 Hz, 60 Hz, 30 Hz, the recovered 10 Hz, and a 4 Hz crawl.
    const CADENCES_MILLIS: [u64; 5] = [7, 16, 33, 100, 250];

    let mut measured: Vec<(u64, f32)> = Vec::new();
    for cadence in CADENCES_MILLIS {
        let mut game = holding_from_zero(&content, AimKey::Left);
        let mut now = 0u64;
        while now < HOLD_MILLIS {
            now = (now + cadence).min(HOLD_MILLIS);
            game.advance(now, Vec::new()).unwrap();
        }
        measured.push((cadence, game.gameplay().unwrap().aim.yaw_degrees));
    }

    for (cadence, yaw) in &measured {
        assert_eq!(
            *yaw, EXPECTED_YAW_DEGREES,
            "a {HOLD_MILLIS} ms hold stepped {yaw} degrees at a {cadence} ms host frame, \
             not the recovered {EXPECTED_YAW_DEGREES}; measured {measured:?}"
        );
    }

    // Releasing stops the steps, and a fresh press restarts the recovered
    // hold timer rather than staying accelerated.
    let mut game = holding_from_zero(&content, AimKey::Left);
    for frame in 1..=4u64 {
        game.advance(frame * 100, Vec::new()).unwrap();
    }
    game.advance(
        HOLD_MILLIS,
        vec![InputCommand::AimKey {
            key: AimKey::Left,
            pressed: false,
        }],
    )
    .unwrap();
    let released = game.gameplay().unwrap().aim.yaw_degrees;
    assert_eq!(released, EXPECTED_YAW_DEGREES);
    for frame in 1..=4u64 {
        game.advance(HOLD_MILLIS + frame * 100, Vec::new()).unwrap();
    }
    assert_eq!(
        game.gameplay().unwrap().aim.yaw_degrees,
        released,
        "a released key must not keep turning"
    );
}
