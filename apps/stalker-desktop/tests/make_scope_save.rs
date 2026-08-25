//! One-off generator for a playtest save (not part of any battery).
//!
//! Builds a session over the *served* play tree (`web/_public/play/content`)
//! so the save's content fingerprint matches the site, arms the player with
//! the Enfield L85S and spare magazines, and writes `_temp/save-scope.json`.
//! Run by name: `cargo test -p stalker-desktop --test make_scope_save -- --ignored`.

use stalker_content::LevelId;
use stalker_engine::items::item_id;
use stalker_engine::{GameConfig, GameSession, InputCommand};

#[test]
#[ignore = "generator, run on demand"]
fn write_scope_playtest_save() {
    let root =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../web/_public/play/content");
    let content = stalker_desktop::import_content_tree(&root).expect("the served tree imports");
    let mut session = GameSession::new(content, GameConfig::default()).unwrap();
    session
        .load_level(&LevelId::new("levels/l0").unwrap())
        .unwrap();
    session
        .advance(16, vec![InputCommand::DismissNarrative])
        .unwrap();

    session.give_item(item_id::ENFIELD_L85S).unwrap();
    for _ in 0..5 {
        session.give_item(item_id::ENFIELD_L85S_MAGAZINE).unwrap();
    }
    session.give_item(item_id::FIELD_FIRST_AID_KIT).unwrap();
    session.use_item(item_id::ENFIELD_L85S).unwrap();
    // Let the draw-weapon transition finish so the save restores at rest.
    let mut now = 16u64;
    for _ in 0..8 {
        now += 200;
        session.advance(now, Vec::new()).unwrap();
    }

    let bytes = session.save().to_bytes().expect("the save serializes");
    let out = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_temp");
    std::fs::create_dir_all(&out).unwrap();
    let path = out.join("save-scope.json");
    std::fs::write(&path, &bytes).unwrap();
    eprintln!("wrote {} ({} bytes)", path.display(), bytes.len());

    // Round-trip proof: the same tree restores it and the Enfield is in hand.
    let content = stalker_desktop::import_content_tree(&root).unwrap();
    let mut restored = GameSession::new(content, GameConfig::default()).unwrap();
    restored
        .restore(stalker_engine::SaveGame::from_bytes(&bytes).unwrap())
        .expect("the save restores against the served tree");
    let snapshot = restored.snapshot();
    let gameplay = snapshot.gameplay.as_ref().unwrap();
    assert_eq!(
        gameplay.player.current_weapon_slot,
        stalker_engine::items::weapon_slot::ENFIELD_L85S,
        "the Enfield restores in hand"
    );
}
