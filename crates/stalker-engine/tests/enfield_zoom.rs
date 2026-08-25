//! The Enfield's telescopic sight: the recovered pound-key arm.
//!
//! `GameState`'s pound handler toggles `weaponZoomActive` only while
//! `currentWeaponSlot == 3` — the Enfield L85S is the one weapon with a
//! scope — and reload and weapon switch both drop the zoom through their
//! own arms. The FOV change (50 to 30 degrees) is presentation and is
//! pinned in `stalker-present`'s frame-extraction tests.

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

fn booted_session() -> Option<GameSession> {
    let mut session = GameSession::new(content()?, GameConfig::default()).unwrap();
    session
        .load_level(&LevelId::new("levels/l0").unwrap())
        .unwrap();
    session
        .advance(16, vec![InputCommand::DismissNarrative])
        .unwrap();
    Some(session)
}

fn zoom_active(session: &mut GameSession) -> bool {
    session
        .snapshot()
        .gameplay
        .as_ref()
        .expect("a loaded gameplay world")
        .player
        .zoom_active
}

#[test]
fn only_the_enfield_toggles_the_zoom() {
    let Some(mut session) = booted_session() else {
        return; // resources not fetched; see `just bootstrap`
    };

    // The starting pistol has no scope: the toggle is a silent no-op.
    session.advance(16, vec![InputCommand::ToggleZoom]).unwrap();
    assert!(!zoom_active(&mut session), "the pistol has no scope");

    session.give_item(item_id::ENFIELD_L85S).unwrap();
    session.give_item(item_id::ENFIELD_L85S_MAGAZINE).unwrap();
    session.use_item(item_id::ENFIELD_L85S).unwrap();
    session.advance(16, vec![InputCommand::ToggleZoom]).unwrap();
    assert!(zoom_active(&mut session), "the Enfield's sight engages");
    session.advance(16, vec![InputCommand::ToggleZoom]).unwrap();
    assert!(!zoom_active(&mut session), "the same key disengages it");
}

#[test]
fn reload_and_weapon_switch_drop_the_zoom() {
    let Some(content) = content() else {
        return; // resources not fetched; see `just bootstrap`
    };
    // The recovered reload flow: `reloadWeapon` drops the zoom before it
    // ever looks at the magazine, so the drop needs no spent round. (The
    // shipped modern flow additionally makes reload inert on a full clip;
    // the zoom interaction under it is the same once a reload really runs.)
    let config = GameConfig {
        modern_reload_flow: false,
        ..GameConfig::default()
    };
    let mut session = GameSession::new(content, config).unwrap();
    session
        .load_level(&LevelId::new("levels/l0").unwrap())
        .unwrap();
    session
        .advance(16, vec![InputCommand::DismissNarrative])
        .unwrap();
    session.give_item(item_id::ENFIELD_L85S).unwrap();
    session.give_item(item_id::ENFIELD_L85S_MAGAZINE).unwrap();
    session.give_item(item_id::ENFIELD_L85S_MAGAZINE).unwrap();
    session.use_item(item_id::ENFIELD_L85S).unwrap();
    // `advance` caps each step at 250 ms of simulation, and the draw-weapon
    // transition needs a full second before reload stops refusing.
    let mut now = 16u64;
    let mut step = |session: &mut GameSession, millis: u64, commands: Vec<InputCommand>| {
        now += millis;
        session.advance(now, commands).unwrap();
    };
    for _ in 0..8 {
        step(&mut session, 200, Vec::new());
    }

    step(&mut session, 16, vec![InputCommand::ToggleZoom]);
    assert!(zoom_active(&mut session));
    step(&mut session, 16, vec![InputCommand::Reload]);
    assert!(
        !zoom_active(&mut session),
        "the recovered reload arm drops the zoom"
    );

    // Let the reload animation expire, then re-engage and switch away.
    for _ in 0..8 {
        step(&mut session, 200, Vec::new());
    }
    step(&mut session, 16, vec![InputCommand::ToggleZoom]);
    assert!(zoom_active(&mut session));
    session.use_item(item_id::FORT_12_PISTOL).unwrap();
    assert!(
        !zoom_active(&mut session),
        "switching weapons drops the zoom"
    );
}
