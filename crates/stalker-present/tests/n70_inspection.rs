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
