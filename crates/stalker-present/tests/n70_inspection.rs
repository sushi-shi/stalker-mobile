use stalker_content::{ContentDatabase, DialogueId, LevelId};
use stalker_engine::{DialogueContext, InspectionSession};
use stalker_present::{level_render_bundle, world_render_bundle_for_campaign, Presentation};
use stalker_scene::LevelRuntimeProfile;
use std::{fs, path::PathBuf, sync::Arc};

#[test]
fn real_jar_room_flows_through_shared_inspection_and_presentation() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_originals/nokia-n70_ru.jar");
    if !path.exists() {
        return;
    }
    let content = Arc::new(ContentDatabase::import_jar(&fs::read(path).unwrap()).unwrap());
    let level = LevelId::new("levels/l0").unwrap();
    let mut session = InspectionSession::open_level(Arc::clone(&content), &level).unwrap();
    session.advance_animation(200.0);

    let inspection = session.snapshot();
    let render = Presentation::extract_inspection(&inspection);
    assert_eq!(render.level.as_ref(), Some(&level));
    assert_eq!(render.section_index, Some(inspection.section_index));
    assert_eq!(render.camera.position, inspection.camera.position);
    assert_eq!(render.animation_time_milliseconds, 200.0);
}

#[test]
fn third_person_locations_ship_the_scripted_player_group() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_originals/nokia-n70_ru.jar");
    if !path.exists() {
        return;
    }
    let content = Arc::new(ContentDatabase::import_jar(&fs::read(path).unwrap()).unwrap());
    let level = LevelId::new("levels/l2").unwrap();
    let session = InspectionSession::open_level(content, &level).unwrap();
    let bundle = level_render_bundle(&session, LevelRuntimeProfile::M3g).unwrap();
    assert!(bundle
        .manifest
        .sections
        .iter()
        .all(|section| section.player.is_some()));
    for section in &bundle.manifest.sections {
        let weapon_slots: Vec<_> = section
            .player
            .as_ref()
            .expect("third-person player")
            .components
            .iter()
            .filter_map(|component| component.player_weapon_slot)
            .collect();
        assert_eq!(weapon_slots, vec![1, 2, 3]);
    }
    assert!(bundle.assets.iter().any(|asset| {
        asset.model == "pers.m3g" && asset.texture.as_deref() == Some("pstalker.png")
    }));
}

#[test]
fn m3g_levels_ship_one_resident_blood_marker_per_section() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_originals/nokia-n70_ru.jar");
    if !path.exists() {
        return;
    }
    let content = Arc::new(ContentDatabase::import_jar(&fs::read(path).unwrap()).unwrap());
    let level = LevelId::new("levels/l0").unwrap();
    let session = InspectionSession::open_level(content, &level).unwrap();
    let bundle = level_render_bundle(&session, LevelRuntimeProfile::M3g).unwrap();
    assert!(bundle.manifest.sections.iter().all(|section| section
        .target_marker
        .as_ref()
        .map(|marker| marker.name.as_str())
        == Some("blood.png")));
    assert!(bundle
        .sprite_textures
        .iter()
        .any(|name| name == "blood.png"));
}

#[test]
fn l1s0_trader_changes_to_the_military_skin_only_after_coffee() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_originals/nokia-n70_ru.jar");
    if !path.exists() {
        return;
    }
    let content = Arc::new(ContentDatabase::import_jar(&fs::read(path).unwrap()).unwrap());
    let level = LevelId::new("levels/l1").unwrap();
    let session = InspectionSession::open_level(content, &level).unwrap();
    let is_military = |bundle: &stalker_present::LevelRenderBundle| {
        let trader = bundle.manifest.sections[0]
            .instances
            .iter()
            .find(|instance| instance.interactive_index == Some(3))
            .expect("l1s0 trader placement");
        trader.character_components.iter().any(|component| {
            component.model.name.ends_with("pers_soldier.mbac")
                || component
                    .texture_override
                    .as_ref()
                    .is_some_and(|texture| texture.name == "psoldier.png")
        })
    };

    let novice = level_render_bundle(&session, LevelRuntimeProfile::M3g).unwrap();
    assert!(!is_military(&novice));

    let mut campaign = DialogueContext::default();
    campaign
        .dialogue_phases
        .insert(DialogueId::new("parent").unwrap(), 3);
    let secret = world_render_bundle_for_campaign(
        session.level_world(),
        session.content(),
        LevelRuntimeProfile::M3g,
        &campaign,
    )
    .unwrap();
    assert!(is_military(&secret));
}

/// The retired Whistler renders where gameplay stages him: the campaign
/// world build appends the seated character to l1s0, and the shared bundle
/// carries it into both hosts. The authored (museum) world never shows him.
#[test]
fn l1s0_seats_whistler_only_in_the_retired_campaign_world() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_originals/nokia-n70_ru.jar");
    if !path.exists() {
        return;
    }
    let content = Arc::new(ContentDatabase::import_jar(&fs::read(path).unwrap()).unwrap());
    let level = LevelId::new("levels/l1").unwrap();

    let mut campaign = DialogueContext::default();
    campaign
        .flags
        .insert("gave-first-aid-to-whistler".to_owned());
    campaign
        .dialogue_phases
        .insert(DialogueId::new("parent").unwrap(), 3);

    let authored = stalker_engine::LevelWorld::build(&content, &level).unwrap();
    let staged = stalker_engine::LevelWorld::build_for_campaign(
        &content,
        &level,
        &campaign,
        &stalker_engine::data::GameData::shipped(),
    )
    .unwrap();
    let authored_bundle =
        world_render_bundle_for_campaign(&authored, &content, LevelRuntimeProfile::M3g, &campaign)
            .unwrap();
    let staged_bundle =
        world_render_bundle_for_campaign(&staged, &content, LevelRuntimeProfile::M3g, &campaign)
            .unwrap();

    let authored_count = authored_bundle.manifest.sections[0].instances.len();
    assert_eq!(
        staged_bundle.manifest.sections[0].instances.len(),
        authored_count + 1,
    );
    let whistler = staged_bundle.manifest.sections[0]
        .instances
        .iter()
        .find(|instance| instance.interactive_index == Some(5))
        .expect("the appended camp interactive renders");
    assert!(
        !whistler.character_components.is_empty(),
        "the camp Whistler is a composed character body"
    );
}

/// The scripted third-person walk wears the equipped suit: the chain armour
/// jacket is bandit gear and the mercenary overalls are the killers', so the
/// bundle carries one body variant per faction with the armor ids that
/// select it. Every armor id is covered exactly once — there is no untagged
/// default body — and single-skin builds collapse to one stalker variant
/// carrying them all.
#[test]
fn the_walk_body_variants_cover_every_suit_once() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_originals/nokia-n70_ru.jar");
    if !path.exists() {
        return;
    }
    let content = Arc::new(ContentDatabase::import_jar(&fs::read(path).unwrap()).unwrap());
    // Location 2 is one of the four recovered third-person walk locations
    // (`THIRD_PERSON_TRANSITION_BY_LOCATION`).
    let level = LevelId::new("levels/l2").unwrap();
    let session = InspectionSession::open_level(Arc::clone(&content), &level).unwrap();
    let bundle = level_render_bundle(&session, LevelRuntimeProfile::M3g).unwrap();
    let player = bundle
        .manifest
        .sections
        .iter()
        .find_map(|section| section.player.as_ref())
        .expect("l2 carries the scripted third-person player");

    let bodies: Vec<_> = player
        .components
        .iter()
        .filter(|component| !component.player_armor_items.is_empty())
        .collect();
    assert!(
        bodies.len() > 1,
        "the four-skin N70 build distinguishes faction bodies"
    );
    let mut covered: Vec<i16> = bodies
        .iter()
        .flat_map(|component| component.player_armor_items.clone())
        .collect();
    covered.sort_unstable();
    assert_eq!(
        covered,
        vec![-1, 110, 111, 112, 113, 114, 115],
        "every suit plus the unarmored walk is selected exactly once"
    );

    let body_for = |armor: i16| {
        bodies
            .iter()
            .find(|component| component.player_armor_items.contains(&armor))
            .and_then(|component| component.texture_override.as_ref())
            .map(|texture| texture.name.clone())
            .expect("each armor selects a body")
    };
    assert_eq!(
        body_for(111),
        "pbandit.png",
        "chain armour walks as a bandit"
    );
    assert_eq!(body_for(112), "pkiller.png", "the overalls walk as a merc");
    for armor in [-1, 110, 113, 114, 115] {
        assert_eq!(body_for(armor), "pstalker.png", "armor {armor}");
    }

    // Weapons and the attachment stay untagged: they show for every suit.
    let untagged = player
        .components
        .iter()
        .filter(|component| component.player_armor_items.is_empty())
        .count();
    assert_eq!(untagged, 4, "three long guns plus the backpack attachment");
}
