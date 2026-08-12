use stalker_content::{ContentDatabase, LevelId, N70_TEXT_SLOT_COUNT};
use std::{fs, path::PathBuf};

fn n70_jar() -> Option<Vec<u8>> {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_originals/Stalker_ru_nokn70.jar");
    path.exists().then(|| fs::read(path).unwrap())
}

#[test]
fn imports_the_real_n70_archive_without_unpacking() {
    let Some(bytes) = n70_jar() else {
        return;
    };
    let content = ContentDatabase::import_jar(&bytes).unwrap();
    assert_eq!(content.legacy_text_count(), N70_TEXT_SLOT_COUNT);
    assert_eq!(content.level_ids().count(), 17);
    assert!(content.asset("pers.m3g").is_some());

    let level = content.level(&LevelId::new("levels/l0").unwrap()).unwrap();
    assert!(!level.map.sections.is_empty());
    assert!(level.map.object_registry.is_some());
}
