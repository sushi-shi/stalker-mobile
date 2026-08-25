//! The Enfield's telescopic sight narrows the extracted camera.
//!
//! The recovered `GameState.setPerspective` pair: 50 degrees ordinarily,
//! 30 while `weaponZoomActive`. The engine owns the toggle and its guards
//! (pinned in `stalker-engine/tests/enfield_zoom.rs`); this pins the
//! presentation half — the frame's vertical FOV follows the flag, and the
//! shared camera builds its projection from that value.

use std::sync::Arc;

use stalker_content::{ContentDatabase, LevelId};
use stalker_engine::items::item_id;
use stalker_engine::{GameConfig, GameSession, InputCommand};

fn content() -> Option<Arc<ContentDatabase>> {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../_originals/nokia-n70_ru.jar");
    let jar = std::fs::read(path).ok()?;
    Some(Arc::new(ContentDatabase::import_jar(&jar).ok()?))
}

#[test]
fn the_frame_fov_follows_the_zoom() {
    let Some(content) = content() else {
        return; // resources not fetched; see `just bootstrap`
    };
    let mut session = GameSession::new(content, GameConfig::default()).unwrap();
    session
        .load_level(&LevelId::new("levels/l0").unwrap())
        .unwrap();
    session
        .advance(16, vec![InputCommand::DismissNarrative])
        .unwrap();

    let frame = stalker_present::Presentation::extract_game_frame(&session.snapshot())
        .expect("a live frame extracts");
    assert_eq!(frame.camera.vertical_fov_degrees, 50.0, "the recovered FOV");

    session.give_item(item_id::ENFIELD_L85S).unwrap();
    session.give_item(item_id::ENFIELD_L85S_MAGAZINE).unwrap();
    session.use_item(item_id::ENFIELD_L85S).unwrap();
    session.advance(32, vec![InputCommand::ToggleZoom]).unwrap();

    let frame = stalker_present::Presentation::extract_game_frame(&session.snapshot())
        .expect("a live frame extracts");
    assert_eq!(
        frame.camera.vertical_fov_degrees, 30.0,
        "the sight narrows the camera"
    );
}
