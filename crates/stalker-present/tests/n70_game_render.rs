//! Corpus-gated proof that a live `GameSession` feeds the same generalized
//! render path the museum inspection uses: one shared `LevelWorld`
//! construction, one bundle extraction, plus the dynamic game frame.

use stalker_content::{ContentDatabase, LevelId};
use stalker_engine::{GameConfig, GameSession, InputCommand, InspectionSession};
use stalker_present::{level_render_bundle, world_render_bundle, Presentation};
use stalker_scene::LevelRuntimeProfile;
use std::{fs, path::PathBuf, sync::Arc};

fn content() -> Option<Arc<ContentDatabase>> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_originals/nokia-n70_ru.jar");
    let bytes = fs::read(path).ok()?;
    Some(Arc::new(ContentDatabase::import_jar(&bytes).unwrap()))
}

/// The render bundle extracted from a live game's `LevelWorld` is the same
/// bundle the read-only inspection produces: the inspection adapter and the
/// game path go through one extraction over one construction.
#[test]
fn game_and_inspection_extract_the_same_render_bundle() {
    let Some(content) = content() else {
        eprintln!("corpus absent; skipping the shared-bundle check");
        return;
    };
    let level = LevelId::new("levels/l0").unwrap();
    let inspection = InspectionSession::open_level(Arc::clone(&content), &level).unwrap();
    let mut game = GameSession::new(Arc::clone(&content), GameConfig::default()).unwrap();
    game.load_level(&level).unwrap();

    let from_inspection = level_render_bundle(&inspection, LevelRuntimeProfile::M3g).unwrap();
    let from_game = world_render_bundle(
        game.level_world().expect("load_level builds the world"),
        game.content(),
        LevelRuntimeProfile::M3g,
    )
    .unwrap();
    assert_eq!(
        serde_json::to_string(&from_game).unwrap(),
        serde_json::to_string(&from_inspection).unwrap(),
        "play and inspection must feed the renderer identical static bundles"
    );
}

/// A live l0 session produces a coherent dynamic frame: the recovered
/// viewpoint camera, and after travelling to the bandit section, live enemy
/// state for the renderer.
#[test]
fn live_l0_game_produces_render_frames() {
    let Some(content) = content() else {
        eprintln!("corpus absent; skipping the live-frame check");
        return;
    };
    let level = LevelId::new("levels/l0").unwrap();
    let mut game = GameSession::new(Arc::clone(&content), GameConfig::default()).unwrap();
    game.load_level(&level).unwrap();
    // The fresh campaign opens on the recovered narrative mode; dismiss it.
    game.advance(0, [InputCommand::DismissNarrative]).unwrap();

    let frame = Presentation::extract_game_frame(&game.snapshot()).unwrap();
    assert_eq!(frame.section_index, 0, "l0 boots in its camp section");
    // The recovered initial viewpoint of l0 section 0.
    assert_eq!(frame.camera.position, [-5.0, 1.6, 7.0]);
    assert_eq!(frame.camera.yaw_degrees, -18.0);
    assert!(frame.enemies.is_empty(), "the camp section has no enemies");
    let hud = Presentation::extract_game_hud(&game.snapshot()).unwrap();
    assert_eq!((hud.health, hud.ammo), (100, 12));

    // Aim at the recovered connection toward the bandit section and fire to
    // travel, then let the transition finish through live frames.
    let target_yaw = {
        let snapshot = game.snapshot();
        let gameplay = snapshot.gameplay.unwrap();
        gameplay.connections.yaw_degrees[1]
    };
    game.advance(
        100,
        [InputCommand::Aim {
            yaw_delta: target_yaw,
            pitch_delta: 0.0,
        }],
    )
    .unwrap();
    game.advance(200, [InputCommand::Fire]).unwrap();
    let mut now = 200;
    for _ in 0..100 {
        now += 100;
        game.advance(now, []).unwrap();
        let frame = Presentation::extract_game_frame(&game.snapshot()).unwrap();
        if frame.section_index == 1 && frame.mode == stalker_engine::PlayMode::Playing {
            break;
        }
    }
    let frame = Presentation::extract_game_frame(&game.snapshot()).unwrap();
    assert_eq!(frame.section_index, 1, "the fire press travelled to l0/1");
    assert_eq!(frame.camera.position, [243.0, 1.6, 12.0]);
    assert_eq!(
        frame.enemies.len(),
        2,
        "the bandit section carries both recovered spawns"
    );
    assert!(
        game.snapshot().gameplay.unwrap().enemies.visible[..2]
            .iter()
            .all(|visible| *visible),
        "both bandits spawn on the arrival connection"
    );

    // But `updateEnemyRuntime`'s final loop then switches off every undefeated
    // enemy that is not the active one, so only the attacking bandit is drawn.
    // Reading the spawn-connection gate here instead put a second bandit on
    // screen posed off its own stale stance clock, which is what a playtester
    // saw as the wrong animation while the other one shot.
    let mut attacked = false;
    for _ in 0..60 {
        now += 100;
        game.advance(now, []).unwrap();
        let gameplay = game.snapshot().gameplay.unwrap();
        let frame = Presentation::extract_game_frame(&game.snapshot()).unwrap();
        assert_eq!(
            frame
                .enemies
                .iter()
                .map(|enemy| enemy.visible)
                .collect::<Vec<_>>(),
            (0..2)
                .map(|index| index == gameplay.enemies.active)
                .collect::<Vec<_>>(),
            "one live bandit is drawn at a time: the active one"
        );
        let Ok(active) = usize::try_from(gameplay.enemies.active) else {
            continue;
        };
        attacked = true;
        // Its pose is the recovered clip frame, recorded where the original
        // calls `Group.animate` -- inside the stance window it was rolled
        // into, and pinned to that window's end for the 1,500 ms it fires.
        let stance = gameplay.enemies.direction[active];
        let (start, end) = stalker_present::stance_animation_window(stance);
        let pose = frame.enemies[active].pose_time_ms as i32;
        assert!(
            (start..=end).contains(&pose),
            "the drawn bandit is posed inside stance {stance}'s window \
             {start}..={end}, not at {pose}"
        );
        if gameplay.enemies.damage_window_active {
            assert_eq!(
                pose, end,
                "a firing bandit holds its stance window's end frame"
            );
        }
    }
    assert!(attacked, "a bandit took its attack turn");
}
