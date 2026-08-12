use stalker_content::{ContentDatabase, LevelId};
use stalker_engine::InspectionSession;
use stalker_present::Presentation;
use std::{fs, path::PathBuf, sync::Arc};

#[test]
fn real_jar_room_flows_through_shared_inspection_and_presentation() {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_originals/Stalker_ru_nokn70.jar");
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
