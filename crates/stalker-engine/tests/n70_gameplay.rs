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
/// construction. They observe byte-identical section and viewpoint camera
/// seeds because both run the same `LevelWorld::build`.
///
/// Both modes read exactly the level records in the supplied content. This
/// test deliberately supplies the N70 archive, so it covers recovered rooms;
/// the play-export source gates cover the modern compiled rooms separately.
/// Conditional Whistler-at-his-fire state is absent from every fresh campaign
/// world. A level that differs here is a divergence nobody decided.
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
    assert_eq!(
        gameplay.player.current_weapon_slot,
        stalker_engine::items::weapon_slot::PISTOL
    );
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
    holding_from_zero_with(content, key, GameConfig::default())
}

fn holding_from_zero_with(
    content: &Arc<ContentDatabase>,
    key: AimKey,
    config: GameConfig,
) -> GameSession {
    let mut game = GameSession::new(Arc::clone(content), config).unwrap();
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

/// Modern keyboard aim is continuous and belongs to elapsed time, not the
/// host's frame count.
///
/// Two hundred milliseconds at the calibrated 40 degrees/second followed by
/// two hundred at 80 degrees/second is 24 degrees. Every host cadence must produce that same
/// total, while a 60 Hz frame must observe a partial degree rather than wait
/// for a recovered 100 ms step.
#[test]
fn the_key_aim_rate_follows_the_recovered_clock_not_the_host_frame_rate() {
    let Some(content) = content() else {
        eprintln!("corpus absent; skipping the aim-rate gate");
        return;
    };
    const HOLD_MILLIS: u64 = 400;
    const EXPECTED_YAW_DEGREES: f32 = 24.0;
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
        assert!(
            (*yaw - EXPECTED_YAW_DEGREES).abs() < 0.0001,
            "a {HOLD_MILLIS} ms hold turned {yaw} degrees at a {cadence} ms host frame, \
             not the continuous {EXPECTED_YAW_DEGREES}; measured {measured:?}"
        );
    }

    let mut smooth = holding_from_zero(&content, AimKey::Left);
    smooth.advance(16, Vec::new()).unwrap();
    let first = smooth.gameplay().unwrap().aim.yaw_degrees;
    smooth.advance(32, Vec::new()).unwrap();
    let second = smooth.gameplay().unwrap().aim.yaw_degrees;
    assert!(first > 0.0 && second > first && second < 2.0);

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
    assert!((released - EXPECTED_YAW_DEGREES).abs() < 0.0001);
    for frame in 1..=4u64 {
        game.advance(HOLD_MILLIS + frame * 100, Vec::new()).unwrap();
    }
    assert_eq!(
        game.gameplay().unwrap().aim.yaw_degrees,
        released,
        "a released key must not keep turning"
    );
}

#[test]
fn clearing_continuous_key_aim_restores_recovered_steps() {
    let Some(content) = content() else {
        eprintln!("corpus absent; skipping the recovered aim gate");
        return;
    };
    let config = GameConfig {
        continuous_key_aim: false,
        ..GameConfig::default()
    };
    let mut game = holding_from_zero_with(&content, AimKey::Left, config);
    for frame in 1..=4u64 {
        game.advance(frame * 100, Vec::new()).unwrap();
    }
    assert_eq!(game.gameplay().unwrap().aim.yaw_degrees, 26.0);
}

/// Fixed-point the authored room graph with every quest-key source the world
/// dispatcher can actually award. Section-clear rows count only where a last
/// enemy exists to trigger `awardLevelCompletionItems`.
#[test]
fn the_only_graph_blocked_n70_stash_room_is_l9s8() {
    let Some(content) = content() else {
        eprintln!("corpus absent; skipping the quest-gate audit");
        return;
    };
    let mut blocked_item_rooms = Vec::new();
    for level_id in content.level_ids() {
        let level = content.level(level_id).unwrap();
        let map = &level.map;
        let mut reached =
            std::collections::BTreeSet::from([map.initial_section_index.unwrap_or(0)]);
        let mut keys = std::collections::BTreeSet::<u8>::new();
        loop {
            let before = (reached.len(), keys.len());
            for section_index in reached.clone() {
                let section = &map.sections[section_index];
                if !section.enemies.is_empty() {
                    keys.extend(
                        section
                            .indices
                            .iter()
                            .copied()
                            .filter(|item| (127..=129).contains(item)),
                    );
                }
                for state in section
                    .instances
                    .iter()
                    .filter_map(|instance| instance.state)
                {
                    match state {
                        26 | 52 | 127 => {
                            keys.insert(127);
                        }
                        51 | 128 => {
                            keys.insert(128);
                        }
                        129 => {
                            keys.insert(129);
                        }
                        _ => {}
                    }
                }
                for viewpoint in &section.viewpoints {
                    if viewpoint.transition_index.is_none()
                        || viewpoint
                            .transition_index
                            .is_some_and(|item| keys.contains(&item))
                    {
                        if let Some(destination) = viewpoint.destination_section_index {
                            reached.insert(destination);
                        }
                    }
                }
            }
            if before == (reached.len(), keys.len()) {
                break;
            }
        }
        blocked_item_rooms.extend(
            map.sections
                .iter()
                .filter(|section| !reached.contains(&section.index))
                .filter_map(|section| {
                    let item_states = section
                        .instances
                        .iter()
                        .filter_map(|instance| instance.state)
                        .filter(|state| *state > 21)
                        .collect::<Vec<_>>();
                    (!item_states.is_empty())
                        .then(|| (level_id.as_str().to_owned(), section.index, item_states))
                }),
        );
    }
    assert_eq!(
        blocked_item_rooms,
        vec![("levels/l9".to_owned(), 8, vec![126, 123])],
        "only l9s8's Hollow and Flash should remain behind an unsatisfied quest gate"
    );
}
