use stalker_content::{ContentDatabase, ExhibitId, LevelId, TextKey};
use stalker_exhibit::{BoardRoom, ExhibitLayoutV1, PortalEndpoint, RoomRef};
use std::{fs, path::PathBuf};

#[test]
fn exhibit_metadata_validates_against_real_recovered_rooms() {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_originals/Stalker_ru_nokn70.jar");
    if !path.exists() {
        return;
    }
    let content = ContentDatabase::import_jar(&fs::read(path).unwrap()).unwrap();
    let room = RoomRef {
        level: LevelId::new("levels/l0").unwrap(),
        section: 0,
    };
    let layout = ExhibitLayoutV1 {
        id: ExhibitId::new("village-tour").unwrap(),
        title: TextKey::new("exhibit-village").unwrap(),
        entry: PortalEndpoint {
            room: room.clone(),
            viewpoint: None,
        },
        rooms: vec![BoardRoom {
            room,
            board_position: [0.0, 0.0],
            presentation_order: 0,
            visible: true,
        }],
        portals: Vec::new(),
        bookmarks: Vec::new(),
        routes: Vec::new(),
        annotations: Vec::new(),
    };
    assert!(layout.validate(&content).is_valid());

    let decoded = ExhibitLayoutV1::from_json(&layout.to_json_pretty().unwrap()).unwrap();
    assert_eq!(decoded, layout);
}
