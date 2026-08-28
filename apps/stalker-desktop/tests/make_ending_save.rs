//! One-off generator for an "at the ending" playtest save.
//!
//! Builds a session over the served play tree (`web/_public/play/content`) so
//! the save's content fingerprint matches the site, loads the l16 ending
//! shelter, and opens Ghost's final conversation (speaker 20) directly. Loading
//! the save drops the player straight into that conversation; clicking through
//! it fires the ending trigger, which completes the campaign and returns to the
//! main menu -- where the campaign-end song plays.
//!
//! The full recovered route is the l16 final door -> Kobold's line -> a ~10 s
//! timed cutscene -> Ghost; this save skips to Ghost so the ending (and the
//! song) is reached reliably without the timed wait.
//!
//! Run by name:
//! `cargo test -p stalker-desktop --test make_ending_save -- --ignored`.

use stalker_content::{DialogueId, LevelId};
use stalker_engine::{GameConfig, GameEvent, GameSession, InputCommand, PlayMode, SaveGame};

fn open_ghost_ending_session(root: &std::path::Path) -> GameSession {
    let content = stalker_desktop::import_content_tree(root).expect("the served tree imports");
    let mut session = GameSession::new(content, GameConfig::default()).unwrap();
    session
        .load_level(&LevelId::new("levels/l16").unwrap())
        .unwrap();
    // Load into ordinary play at the ending shelter, dismissing the level's
    // opening narrative on the way in.
    let mut now = 0u64;
    for _ in 0..80 {
        if session.snapshot().gameplay.as_ref().map(|g| g.mode) == Some(PlayMode::Playing) {
            break;
        }
        now += 50;
        session
            .advance(now, vec![InputCommand::DismissNarrative])
            .unwrap();
    }
    assert_eq!(
        session.snapshot().gameplay.as_ref().unwrap().mode,
        PlayMode::Playing,
        "the ending shelter reaches ordinary play"
    );
    // Open Ghost's final conversation directly (speaker 20). Its last node runs
    // `trigger_ending`, which arms the timed ENDING mode and completes the run.
    session
        .start_dialogue(&DialogueId::new("ghost").unwrap(), 0)
        .unwrap();
    assert_eq!(
        session.snapshot().gameplay.as_ref().unwrap().mode,
        PlayMode::Dialogue,
        "the session mounts the Ghost conversation"
    );
    session
}

#[test]
#[ignore = "generator, run on demand"]
fn write_ending_playtest_save() {
    let root =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../web/_public/play/content");
    let mut session = open_ghost_ending_session(&root);

    let bytes = session.save().to_bytes().expect("the save serializes");
    let out = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_temp");
    std::fs::create_dir_all(&out).unwrap();
    let path = out.join("save-ending.json");
    std::fs::write(&path, &bytes).unwrap();
    eprintln!("wrote {} ({} bytes)", path.display(), bytes.len());

    // Round-trip: restore against the served tree, click through Ghost, and
    // confirm the campaign actually completes -- `CampaignCompleted` is exactly
    // the event that returns to the menu and cues the campaign-end song.
    let mut restored = open_restored(&root, &bytes);
    assert_eq!(
        restored.snapshot().gameplay.as_ref().unwrap().mode,
        PlayMode::Dialogue,
        "the save loads straight into the Ghost conversation"
    );
    let mut completed = false;
    let mut now = 1_000u64;
    for _ in 0..120 {
        let events = restored
            .advance(now, vec![InputCommand::DialogueChoice { index: 0 }])
            .unwrap();
        if events
            .game
            .iter()
            .any(|event| matches!(event, GameEvent::CampaignCompleted))
        {
            completed = true;
            break;
        }
        now += 100;
    }
    assert!(
        completed,
        "clicking through Ghost completes the campaign (the campaign-end song's cue)"
    );
}

/// A companion save parked at the l16 final door (location 16, section 6,
/// arrival viewpoint 0) so the full recovered ending -- Kobold's line, the
/// third-person cutscene tableau where the enemy strobes, then Ghost -- can be
/// watched. Writes `_temp/save-ending-door.json`.
#[test]
#[ignore = "generator, run on demand"]
fn write_final_door_playtest_save() {
    let root =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../web/_public/play/content");
    let content = stalker_desktop::import_content_tree(&root).expect("the served tree imports");
    let mut session = GameSession::new(content, GameConfig::default()).unwrap();
    session
        .load_level(&LevelId::new("levels/l16").unwrap())
        .unwrap();
    // The final door: `finalize_sublevel_connection` triggers the ending
    // cutscene at location 16, section 6, arrival viewpoint 0.
    session.enter_section_for_diagnostic(6, 0).unwrap();

    let bytes = session.save().to_bytes().expect("the save serializes");
    let out = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_temp");
    std::fs::create_dir_all(&out).unwrap();
    let path = out.join("save-ending-door.json");
    std::fs::write(&path, &bytes).unwrap();
    eprintln!("wrote {} ({} bytes)", path.display(), bytes.len());

    let mut restored = open_restored(&root, &bytes);
    restored.advance(16, Vec::new()).unwrap();
    let snapshot = restored.snapshot();
    let gameplay = snapshot.gameplay.as_ref().unwrap();
    assert_eq!(gameplay.current_location, 16, "at the ending shelter");
    assert!(
        matches!(gameplay.mode, PlayMode::Dialogue)
            || snapshot.flags.contains("ending-cutscene-active"),
        "the ending cutscene begins on load; mode was {:?}",
        gameplay.mode
    );
}

fn open_restored(root: &std::path::Path, bytes: &[u8]) -> GameSession {
    let content = stalker_desktop::import_content_tree(root).unwrap();
    let mut restored = GameSession::new(content, GameConfig::default()).unwrap();
    restored
        .restore(SaveGame::from_bytes(bytes).unwrap())
        .expect("the save restores against the served tree");
    restored
}
