//! Provenance gates for the repository-owned modern-game level sources.
//!
//! The archive is evidence, not the seed of the playable tree. These tests
//! pair each compiled source with the N70 member imported once to create it:
//! fifteen campaign levels remain byte-identical, while l0 and l2 differ only
//! in the four reviewed authored records asserted below. Five later members
//! are standalone one-section encounter maps copied from reviewed source
//! sections.

use std::path::PathBuf;

use stalker_content::{AuthoredLanguages, ContentDatabase, LevelId};
use stalker_engine::items::trigger_code;
use stalker_scene::{LevelInstanceKind, LevelMap};

fn originals() -> Option<PathBuf> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_originals");
    let authored = AuthoredLanguages::shipped().expect("the authored language tree reads");
    let archive = stalker_play_export::baseline_archive(authored.set())
        .expect("the tree names a baseline")
        .to_owned();
    path.join(archive).is_file().then_some(path)
}

fn archive_member(name: &str) -> Vec<u8> {
    let authored = AuthoredLanguages::shipped().expect("the authored language tree reads");
    let archive = stalker_play_export::baseline_archive(authored.set())
        .expect("the tree names a baseline")
        .to_owned();
    let bytes = std::fs::read(originals().expect("the archives are here").join(archive))
        .expect("the archive reads");
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("the archive opens");
    let mut entry = zip.by_name(name).expect("the archive holds the member");
    let mut data = Vec::new();
    std::io::Read::read_to_end(&mut entry, &mut data).expect("the member reads");
    data
}

fn map(bytes: &[u8]) -> LevelMap {
    stalker_scene::from_level(bytes).expect("the level parses")
}

fn interactives(map: &LevelMap, section: usize) -> Vec<(i16, [f32; 3])> {
    map.sections[section]
        .instances
        .iter()
        .filter(|instance| instance.kind == LevelInstanceKind::Interactive)
        .map(|instance| (i16::from(instance.state.unwrap_or(0)), instance.position))
        .collect()
}

#[test]
fn the_play_tree_copies_every_compiled_source() {
    let Some(originals) = originals() else {
        return;
    };
    let built = stalker_play_export::build_tree(&originals).expect("the tree builds");
    let compiled = stalker_content::compile_shipped_levels().expect("the sources compile");
    assert_eq!(compiled.len(), 23);
    for (name, bytes) in compiled {
        assert_eq!(built.members.get(&name), Some(&bytes), "{name}");
    }
    let content = ContentDatabase::import_members(built.members).expect("the tree imports");
    for index in 0..=21 {
        assert!(
            content
                .level(&LevelId::new(format!("levels/l{index}")).unwrap())
                .is_some(),
            "l{index}"
        );
    }
}

#[test]
fn clearing_l21_restores_the_route_map_instead_of_softlocking() {
    let Some(originals) = originals() else {
        return;
    };
    let built = stalker_play_export::build_tree(&originals).expect("the play tree builds");
    let content = std::sync::Arc::new(
        ContentDatabase::import_members(built.members).expect("the play content imports"),
    );
    let map_positions = stalker_engine::locations::map_location_positions(&content).unwrap();
    let mut session = stalker_engine::GameSession::new(
        std::sync::Arc::clone(&content),
        stalker_engine::GameConfig::default(),
    )
    .unwrap();
    session
        .load_level(&LevelId::new("levels/l0").unwrap())
        .unwrap();
    let l21 = stalker_scene::from_level(&stalker_content::compile_shipped_levels().unwrap()["l21"])
        .unwrap();

    // Install an active l21 route encounter, then run its ordinary section
    // loader so every combat array has the standalone room's real shape.
    let mut snapshot = session.snapshot();
    snapshot.level = Some(LevelId::new("levels/l21").unwrap());
    let gameplay = snapshot.gameplay.as_mut().unwrap();
    gameplay.mode = stalker_engine::PlayMode::Playing;
    gameplay.current_location = 3;
    gameplay.current_section = 0;
    // Reproduce the bad state reported by play: the transient marker has
    // fallen back to the route's starting location before the last kill.
    gameplay.map_position_override = Some(map_positions[3]);
    gameplay.map_continuation_destination = Some(6);
    gameplay.interactive_trigger_codes = vec![Vec::new()];
    gameplay.clear_reward_items = vec![Vec::new()];
    gameplay.defeated = vec![vec![false; l21.sections[0].enemies.len()]];
    let route = stalker_engine::encounter::EncounterRoute {
        origin_location: 3,
        destination_location: 6,
        fraction_per_mille: 500,
    };
    let encounter_position = route.map_position(&map_positions).unwrap();
    assert_ne!(encounter_position, map_positions[3]);
    gameplay.ambush = Some(stalker_engine::encounter::PlannedAmbush {
        map: stalker_engine::encounter::EncounterMap {
            level: 21,
            map_location: 7,
        },
        archetypes: vec![
            stalker_engine::items::EnemyArchetype::MercenaryEnfield;
            l21.sections[0].enemies.len()
        ],
        reward: None,
        route,
        resident: true,
    });
    snapshot.flags.remove("map-available");
    session
        .restore(stalker_engine::SaveGame { snapshot })
        .unwrap();
    session.enter_section_for_diagnostic(0, 0).unwrap();
    session.advance(16, []).unwrap();

    // Put that real encounter on its last-kill frame. The completion path,
    // not combat accuracy, is under test.
    let mut snapshot = session.snapshot();
    snapshot.gameplay.as_mut().unwrap().defeated[0].fill(true);
    snapshot.flags.remove("map-available");
    session
        .restore(stalker_engine::SaveGame { snapshot })
        .unwrap();
    session.advance(32, []).unwrap();
    let cleared = session.snapshot();
    assert!(cleared.gameplay.as_ref().unwrap().ambush.is_none());
    assert!(cleared.flags.contains("map-available"));
    assert_eq!(
        cleared.gameplay.as_ref().unwrap().map_position_override,
        Some(encounter_position)
    );

    session
        .advance(48, [stalker_engine::InputCommand::OpenMap])
        .unwrap();
    assert_eq!(
        session.gameplay().unwrap().mode,
        stalker_engine::PlayMode::WorldMap,
        "the map is the intentional exit from a connectionless encounter"
    );
}

/// Every interactive trigger the repository level sources place is either a
/// code the recovered dispatch understands or an authored body the shipped
/// definitions give a transfer list. An orphaned code would be a body that
/// silently does nothing when used; this ties the two authored sources —
/// levels and definitions — to each other.
#[test]
fn every_placed_trigger_is_recovered_known_or_defined() {
    let compiled = stalker_content::compile_shipped_levels().expect("sources compile");
    let shipped =
        stalker_content::DefinitionSet::from_toml(stalker_content::SHIPPED_DEFINITIONS_SOURCE)
            .expect("the shipped definitions parse");
    let defined: std::collections::BTreeSet<i16> =
        shipped.triggers.iter().map(|row| row.code).collect();
    // The recovered dispatch: merchants and speakers (0..=21), the recovered
    // gap codes 25/26, the engine-generated spoils body 29, the scripted run
    // 50..=58, and the recovered pun — a code that *is* an item ID grants
    // above 126 and opens a single-item body at 100..=126.
    let recovered_known = |code: i16| {
        (0..=21).contains(&code)
            || code == 25
            || code == 26
            || code == 29
            || (50..=58).contains(&code)
            || (100..=126).contains(&code)
            || code > 126
    };
    let mut checked = 0;
    for (name, bytes) in &compiled {
        let parsed = stalker_formats::level::parse(bytes)
            .unwrap_or_else(|error| panic!("{name} parses: {error}"));
        for (section_index, section) in parsed.sections.iter().enumerate() {
            for record in &section.records_f {
                let code = i16::from(record.unsigned_6_to_7[1]);
                if code == 0 {
                    continue;
                }
                assert!(
                    recovered_known(code) || defined.contains(&code),
                    "{name} s{section_index} places trigger {code}, which neither the \
                     recovered dispatch nor the shipped definitions know"
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 0, "the sources place no triggers at all");
}

#[test]
fn untouched_sources_still_match_the_n70_archive_byte_for_byte() {
    let Some(_) = originals() else {
        return;
    };
    let compiled = stalker_content::compile_shipped_levels().expect("the sources compile");
    for (name, bytes) in compiled {
        let index = name
            .strip_prefix('l')
            .and_then(|digits| digits.parse::<usize>().ok())
            .unwrap();
        if index > 16 {
            continue;
        }
        if matches!(name.as_str(), "l0" | "l2") {
            assert_ne!(bytes, archive_member(&name), "{name} is authored");
        } else {
            assert_eq!(bytes, archive_member(&name), "{name}");
        }
    }
}

#[test]
fn encounter_sources_are_independent_one_section_maps() {
    let sources = stalker_content::SHIPPED_LEVEL_SOURCES
        .into_iter()
        .collect::<std::collections::BTreeMap<_, _>>();
    for (encounter, source, section) in [
        ("l17", "l0", 1usize),
        ("l18", "l3", 0),
        ("l19", "l8", 0),
        ("l20", "l10", 7),
        ("l21", "l7", 9),
        ("l22", "l13", 0),
    ] {
        let encounter = stalker_content::parse_level_source(sources[encounter]).unwrap();
        assert_eq!(encounter.initial_section_1_based, 1);
        assert_eq!(encounter.sections.len(), 1);

        let source = stalker_content::parse_level_source(sources[source]).unwrap();
        let mut expected = source.sections[section].clone();
        for viewpoint in &mut expected.viewpoints {
            viewpoint.destination_section_1_based = 0;
            viewpoint.destination_viewpoint_1_based = 0;
            viewpoint.transition_kind = 0;
            viewpoint.transition_index = None;
        }
        expected.transition_paths.clear();
        expected.link = None;
        // The ambush wears the source room's geometry, enemies, and lighting
        // but not its loot: a cleared encounter leaves only its separately
        // rolled road reward, so the copied `indices` are dropped.
        assert!(
            encounter.sections[0].indices.is_empty(),
            "{} carries copied spoils",
            encounter.initial_section_1_based
        );
        expected.indices.clear();
        assert_eq!(encounter.sections[0], expected);
    }
}

#[test]
fn l0_source_owns_exactly_its_two_authored_edits() {
    let Some(_) = originals() else {
        return;
    };
    let compiled = stalker_content::compile_shipped_levels().expect("the sources compile");
    let shipped = stalker_formats::level::parse(&compiled["l0"]).expect("source l0 parses");
    let mut expected =
        stalker_formats::level::parse(&archive_member("l0")).expect("archive l0 parses");

    expected.sections[0].records_f[2].unsigned_6_to_7[1] =
        u8::try_from(trigger_code::PICKUP_FIRST_AID_KIT_AND_PDA.0).unwrap();
    expected.sections[0]
        .records_f
        .push(shipped.sections[0].records_f.last().unwrap().clone());
    assert_eq!(shipped, expected);

    let shipped = map(&compiled["l0"]);
    let recovered = map(&archive_member("l0"));
    let opening = interactives(&shipped, 0);
    let recovered_opening = interactives(&recovered, 0);
    assert_eq!(opening.len(), recovered_opening.len() + 1);
    assert_eq!(opening[2].0, trigger_code::PICKUP_FIRST_AID_KIT_AND_PDA.0);
    let tutorial = opening.last().unwrap();
    assert_eq!(tutorial.0, trigger_code::PICKUP_JACKET_AND_ANTI_RADIATION.0);
    assert_eq!(tutorial.1, [5.0, 0.0, -2.76]);
    assert_eq!(interactives(&shipped, 1), interactives(&recovered, 1));

    let camera = shipped.sections[0].viewpoints[0].position;
    let anchor = shipped.sections[0].anchor;
    let forward = [anchor[0] - camera[0], anchor[2] - camera[2]];
    let toward_body = [tutorial.1[0] - camera[0], tutorial.1[2] - camera[2]];
    let turn = ((forward[0] * toward_body[1] - forward[1] * toward_body[0])
        .atan2(forward[0] * toward_body[0] + forward[1] * toward_body[1]))
    .to_degrees()
    .abs();
    assert!(
        turn > 15.0,
        "the tutorial body should require a turn, got {turn}"
    );
}

#[test]
fn l2_source_owns_only_the_rightmost_shooters_mercenary_archetype() {
    let Some(_) = originals() else {
        return;
    };
    let compiled = stalker_content::compile_shipped_levels().expect("the sources compile");
    let shipped = stalker_formats::level::parse(&compiled["l2"]).expect("source l2 parses");
    let mut expected =
        stalker_formats::level::parse(&archive_member("l2")).expect("archive l2 parses");
    expected.sections[2].records_g[2].signed_8_to_14[6] = 6;
    assert_eq!(shipped, expected);

    let shipped = map(&compiled["l2"]);
    assert_eq!(
        shipped.sections[2]
            .enemies
            .iter()
            .map(|enemy| enemy.archetype)
            .collect::<Vec<_>>(),
        vec![0, 1, 6]
    );
    assert_eq!(
        stalker_engine::data::GameData::shipped()
            .enemy_hit_points(stalker_engine::items::EnemyArchetype::MercenaryEnfield),
        4
    );
    assert_eq!(
        stalker_engine::items::enemy_weapon_type(
            stalker_engine::items::EnemyArchetype::MercenaryEnfield
        ),
        3
    );
}
