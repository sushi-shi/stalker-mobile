//! Gates for the one-owner ambush plan on the world-map road.
//!
//! The regression that motivated the consolidation: an ambush interrupting a
//! journey out of a *cleared* room once judged itself against that departed
//! room's kill ledger — the plan self-cleared before its level loaded, and
//! the load collapsed into a phantom reload of the origin (the reported
//! "l3s0 -> l3s0 encounter"). The plan's whole life now sits in
//! `GameplayState::ambush`, and residency flips only inside the load, so the
//! departed room's state must be unable to change the outcome at all.

use std::sync::Arc;

use stalker_content::{ContentDatabase, LevelId};
use stalker_engine::{GameConfig, GameSession, InputCommand, PlayMode};

/// The play packaging: archive runtime members, repository levels on top,
/// and the shipped definitions member naming the ambush tables.
fn shipped_content() -> Option<Arc<ContentDatabase>> {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../_originals/nokia-n70_ru.jar");
    let jar = std::fs::read(path).ok()?;
    let mut members = ContentDatabase::jar_members(&jar).ok()?;
    members.extend(stalker_content::compile_shipped_levels().ok()?);
    members.insert(
        stalker_content::DEFINITIONS_MEMBER.to_owned(),
        stalker_content::SHIPPED_DEFINITIONS_SOURCE
            .as_bytes()
            .to_vec(),
    );
    Some(Arc::new(ContentDatabase::import_members(members).ok()?))
}

/// Drives one journey from l3 section 0 toward camp 6 with the given seed,
/// with the departed room's kill ledger set by `cleared`. Returns
/// `Some((loaded_level, ambush_resident))` when the confirm rolled a plan
/// and the marker reached it; `None` when the chance roll missed.
fn drive_departure(
    content: &Arc<ContentDatabase>,
    seed: i64,
    cleared: bool,
) -> Option<(String, bool)> {
    let mut session = GameSession::new(Arc::clone(content), GameConfig::default()).unwrap();
    session
        .load_level(&LevelId::new("levels/l3").unwrap())
        .unwrap();
    session
        .advance(16, vec![InputCommand::DismissNarrative])
        .unwrap();
    session.advance(32, Vec::new()).unwrap();

    let mut save = session.save();
    {
        let snapshot = &mut save.snapshot;
        let camp = stalker_engine::locations::location_name(6);
        snapshot.unlocked_locations.insert(camp.clone());
        snapshot.repeatable_locations.insert(camp);
        let gameplay = snapshot.gameplay.as_mut().expect("a loaded campaign");
        gameplay.mode = PlayMode::WorldMap;
        gameplay.map_return_mode = PlayMode::Playing;
        gameplay.current_location = 3;
        gameplay.current_section = 0;
        gameplay.selected_location = 6;
        // The departed room's kill ledger: three enemies, all down when
        // `cleared`, exactly as a player who swept l3s0 leaves it.
        gameplay.defeated[0] = vec![cleared; 3];
    }
    session.restore(save).unwrap();
    session.seed_random(seed);

    // Confirm the selected camp on the map screen; the roll happens here.
    let mut now = 48;
    session.advance(now, vec![InputCommand::OpenMap]).unwrap();
    assert!(
        session.gameplay().unwrap().travel.active,
        "the confirm should begin the journey (seed {seed})"
    );
    session.gameplay().unwrap().ambush.as_ref()?;

    // Ride the marker until the interruption resolves into a loaded level.
    for _ in 0..600 {
        now += 250;
        session.advance(now, Vec::new()).unwrap();
        let gameplay = session.gameplay().unwrap();
        if gameplay.mode == PlayMode::Playing && !gameplay.travel.active {
            let level = session
                .level_world()
                .map(|world| world.level_id().as_str().to_owned())
                .unwrap_or_default();
            let origin = gameplay
                .encounter_origin
                .as_ref()
                .expect("the interrupted location is parked");
            assert_eq!(origin.location, 3);
            assert_eq!(
                origin.defeated[0],
                vec![cleared; 3],
                "the ambush parks the origin's exact kill ledger"
            );
            return Some((level, gameplay.ambush_resident()));
        }
    }
    panic!("the journey never resolved (seed {seed})");
}

/// The departed room's kill ledger must not change the ambush: cleared or
/// not, the same seed lands in the same standalone room, resident — never in
/// a reload of the origin.
#[test]
fn departing_a_cleared_room_still_gets_a_real_ambush() {
    let Some(content) = shipped_content() else {
        return; // resources not fetched; see `just bootstrap`
    };
    let mut ambushes_seen = 0;
    for seed in 0..64i64 {
        let Some((cleared_level, cleared_resident)) = drive_departure(&content, seed, true) else {
            continue; // the chance roll missed; the same seed misses for both
        };
        let (fresh_level, fresh_resident) =
            drive_departure(&content, seed, false).expect("same seed, same roll");
        ambushes_seen += 1;
        assert_eq!(
            (cleared_level.as_str(), cleared_resident),
            (fresh_level.as_str(), fresh_resident),
            "the departed room's kill ledger must not change the ambush (seed {seed})"
        );
        assert_ne!(
            cleared_level, "levels/l3",
            "an interruption must never reload its own origin (seed {seed})"
        );
        assert!(
            (17..=22).contains(
                &cleared_level
                    .strip_prefix("levels/l")
                    .and_then(|n| n.parse::<i32>().ok())
                    .unwrap_or(-1)
            ),
            "the ambush wears a standalone room, got {cleared_level} (seed {seed})"
        );
        assert!(cleared_resident, "the loaded ambush is resident");
    }
    assert!(ambushes_seen > 0, "no seed in range rolled an ambush");
}

/// A legacy save that still carries the session-side `pending_encounter`
/// grafts its resident ambush into the one owner on restore.
#[test]
fn a_legacy_resident_encounter_grafts_into_the_plan() {
    let Some(content) = shipped_content() else {
        return; // resources not fetched; see `just bootstrap`
    };
    let mut session = GameSession::new(Arc::clone(&content), GameConfig::default()).unwrap();
    session
        .load_level(&LevelId::new("levels/l3").unwrap())
        .unwrap();
    session
        .advance(16, vec![InputCommand::DismissNarrative])
        .unwrap();

    let mut save = session.save();
    let route = stalker_engine::encounter::EncounterRoute {
        origin_location: 3,
        destination_location: 6,
        fraction_per_mille: 500,
    };
    save.snapshot.pending_encounter = Some(stalker_engine::encounter::Encounter {
        map: stalker_engine::encounter::EncounterMap {
            level: 21,
            map_location: 7,
        },
        archetypes: Vec::new(),
        reward: None,
        route: Some(route),
        active: true,
    });
    save.snapshot.gameplay.as_mut().unwrap().ambush = None;
    session.restore(save).unwrap();

    let plan = session
        .gameplay()
        .unwrap()
        .ambush
        .clone()
        .expect("the legacy encounter grafts");
    assert!(plan.resident);
    assert_eq!(plan.map.level, 21);
    assert_eq!(plan.route, route);
}
