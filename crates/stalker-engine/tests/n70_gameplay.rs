//! Corpus-gated integration tests for the shared level construction and the
//! faithful gameplay world over the real N70 archive.

use stalker_content::{ContentDatabase, LevelId};
use stalker_engine::{
    GameConfig, GameSession, InputCommand, InspectionSession, PlayMode, SaveGame,
};
use std::{fs, path::PathBuf, sync::Arc};

fn content() -> Option<Arc<ContentDatabase>> {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_originals/Stalker_ru_nokn70.jar");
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
    assert_eq!(snapshot.inventory.get("fort-12-pistol"), Some(&1));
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
