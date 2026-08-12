use rusqlite::Connection;
use stalker_render::{load_catalog_scene, render, SnapshotOptions};
use std::path::PathBuf;

fn database() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_reference/resources.sqlite3")
}

struct ReferenceCase {
    label: &'static str,
    model_sha256: &'static str,
    archive: &'static str,
    texture_sha256: &'static [&'static str],
    pixel_fnv1a64: u64,
    foreground_pixels: usize,
}

const CASES: &[ReferenceCase] = &[
    ReferenceCase {
        label: "industry-standard",
        model_sha256: "7ce450c1579113705a458658309757e33550536baeea2a598fc4f3fb3cb96de4",
        archive: "Stalker_en_nok6630.jar",
        texture_sha256: &[
            "a3ced8a96d2c3ca18f989721b9a7d60a338abc816f7272fd478ffcf5c739a8ca",
            "6bba23272b7a8f8033279258e1a1fff351e050360cdb528c1e8e6d76e564c990",
            "3b1bc65d57c04d2d492b9f5116fe1f067675bb1665a543bb14bba95218c14b3e",
        ],
        pixel_fnv1a64: 0xbc9ac4f6cc25aef0,
        foreground_pixels: 11_134,
    },
    ReferenceCase {
        label: "industry-6230i",
        model_sha256: "7ce450c1579113705a458658309757e33550536baeea2a598fc4f3fb3cb96de4",
        archive: "Stalker_en_nok6230i.jar",
        texture_sha256: &[
            "a3ced8a96d2c3ca18f989721b9a7d60a338abc816f7272fd478ffcf5c739a8ca",
            "6bba23272b7a8f8033279258e1a1fff351e050360cdb528c1e8e6d76e564c990",
            "2e29d2c4307cc70d21b86892864581ab72315987cacee0d60ea1370fabf891cd",
        ],
        pixel_fnv1a64: 0x31bb63def8ab5439,
        foreground_pixels: 11_134,
    },
    ReferenceCase {
        label: "industry-n70-hires",
        model_sha256: "7ce450c1579113705a458658309757e33550536baeea2a598fc4f3fb3cb96de4",
        archive: "Stalker_ru_nokn70.jar",
        texture_sha256: &[
            "34eb4c5d8ef47cc64a868b9a97f21a81687c28d9edb47775ff67d6f0b1fa49dd",
            "cdf28210d9f21a7f5cf2d5a806faaec58af2a30b39f2933dbecb2b74155edd1b",
            "cceb2d30c8355cca7093488918bb51425f36de5085f6d564dd3a549b1f076ae3",
        ],
        pixel_fnv1a64: 0x6e03ccfb5bb884fc,
        foreground_pixels: 11_134,
    },
    ReferenceCase {
        label: "green-acid-additive",
        model_sha256: "f7fd1669aa982b7df07cb49e69dfc08ede014edd1d2ef8b83f914b33aaad0dda",
        archive: "Stalker_en_nok6630.jar",
        texture_sha256: &["a3ced8a96d2c3ca18f989721b9a7d60a338abc816f7272fd478ffcf5c739a8ca"],
        pixel_fnv1a64: 0x2a6bb0102f0d4a35,
        foreground_pixels: 6_789,
    },
    ReferenceCase {
        label: "barrel-cull-none",
        model_sha256: "e5298305bf96301e845b64f63f626acced3f3d546e600215f983ddef950f81d4",
        archive: "Stalker_en_nok6630.jar",
        texture_sha256: &["6bba23272b7a8f8033279258e1a1fff351e050360cdb528c1e8e6d76e564c990"],
        pixel_fnv1a64: 0x3c36b6950437b784,
        foreground_pixels: 19_847,
    },
];

#[test]
fn reference_snapshots_match_model_texture_and_pixel_evidence() {
    for case in CASES {
        let loaded = load_catalog_scene(&database(), case.model_sha256, case.archive)
            .unwrap_or_else(|error| panic!("{} failed to load: {error}", case.label));
        let actual_textures = loaded
            .texture_sha256
            .iter()
            .flatten()
            .map(String::as_str)
            .collect::<Vec<_>>();
        assert_eq!(
            actual_textures, case.texture_sha256,
            "{} textures",
            case.label
        );
        let snapshot = render(&loaded.scene, &loaded.textures, SnapshotOptions::default())
            .unwrap_or_else(|error| panic!("{} failed to render: {error}", case.label));
        assert_eq!(
            snapshot.fnv1a64(),
            case.pixel_fnv1a64,
            "{} pixels",
            case.label
        );
        assert_eq!(
            snapshot.foreground_pixels(),
            case.foreground_pixels,
            "{} coverage",
            case.label
        );
    }
}

#[test]
fn every_catalog_z1_rasterizes_with_its_first_surviving_texture_set() {
    let connection = Connection::open(database()).unwrap();
    let mut statement = connection
        .prepare(
            "SELECT r.sha256, min(b.archive) FROM resources r \
             JOIN occurrences o ON o.resource_id=r.id \
             JOIN builds b ON b.id=o.build_id \
             WHERE r.kind='custom/z1' GROUP BY r.id ORDER BY r.sha256",
        )
        .unwrap();
    let cases = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(cases.len(), 63);
    for (model_sha256, archive) in cases {
        let loaded = load_catalog_scene(&database(), &model_sha256, &archive)
            .unwrap_or_else(|error| panic!("{model_sha256} in {archive}: {error}"));
        let snapshot = render(
            &loaded.scene,
            &loaded.textures,
            SnapshotOptions {
                width: 96,
                height: 72,
                ..SnapshotOptions::default()
            },
        )
        .unwrap_or_else(|error| panic!("{model_sha256} in {archive}: {error}"));
        assert!(
            snapshot.foreground_pixels() > 0,
            "{model_sha256} in {archive} produced an empty snapshot"
        );
    }
}

#[test]
fn mascot_character_binds_its_atlas_and_changes_pose() {
    let model_sha256 = "6711478afd0ca5b52b7220bbfd755a257de5584fcecfb0e7b77ecd6ec14ba153";
    let loaded = load_catalog_scene(&database(), model_sha256, "Stalker_SEK500.jar").unwrap();
    assert_eq!(loaded.scene.source_format, "mascot-mbac");
    assert_eq!(loaded.scene.skeleton.as_ref().unwrap().bones.len(), 12);
    assert_eq!(loaded.scene.animation_duration_ms, Some(9_333.333));
    assert_eq!(
        loaded.texture_sha256.iter().flatten().next().unwrap(),
        "4831d549cd128bea0c730dd2d1e105992764019beca43f3f953a95ebbb1dbc29"
    );
    let first = render(
        &loaded.scene,
        &loaded.textures,
        SnapshotOptions {
            animation_time_ms: 0.0,
            ..SnapshotOptions::default()
        },
    )
    .unwrap();
    let later = render(
        &loaded.scene,
        &loaded.textures,
        SnapshotOptions {
            animation_time_ms: 3_000.0,
            ..SnapshotOptions::default()
        },
    )
    .unwrap();
    assert_ne!(first.fnv1a64(), later.fnv1a64());
    assert!(first.foreground_pixels() > 1_000);
    assert!(later.foreground_pixels() > 1_000);
}

#[test]
fn every_mascot_model_resolves_its_build_texture_and_scene() {
    let connection = Connection::open(database()).unwrap();
    let mut statement = connection
        .prepare(
            "SELECT r.sha256, min(b.archive) FROM resources r \
             JOIN occurrences o ON o.resource_id=r.id \
             JOIN builds b ON b.id=o.build_id \
             WHERE r.kind='model/mascot-mbac' GROUP BY r.id ORDER BY r.sha256",
        )
        .unwrap();
    let cases = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(cases.len(), 164);
    for (model_sha256, archive) in cases {
        let loaded = load_catalog_scene(&database(), &model_sha256, &archive)
            .unwrap_or_else(|error| panic!("{model_sha256} in {archive}: {error}"));
        assert_eq!(loaded.scene.source_format, "mascot-mbac");
        assert!(!loaded.scene.primitives.is_empty());
        assert!(loaded.textures.iter().any(Option::is_some));
        assert!(loaded.scene.bounds.radius.is_finite());
        let snapshot = render(
            &loaded.scene,
            &loaded.textures,
            SnapshotOptions {
                width: 96,
                height: 72,
                ..SnapshotOptions::museum_preview()
            },
        )
        .unwrap_or_else(|error| panic!("{model_sha256} in {archive}: {error}"));
        assert!(
            snapshot.foreground_pixels() > 0,
            "{model_sha256} in {archive} produced an empty museum snapshot"
        );
    }
}

#[test]
fn every_geometry_m3g_rasterizes_with_original_external_textures() {
    for model_sha256 in [
        "69e03807ddb703512aa188a12ec2aadadcb9e577b6cbdfac4cd23f9937c1a901",
        "642315ad490375c0db7cce99069e75b66cc2b016185296eed14f15cac3940c06",
    ] {
        let loaded = load_catalog_scene(&database(), model_sha256, "Stalker_en_nok6630.jar")
            .unwrap_or_else(|error| panic!("{model_sha256}: {error}"));
        assert_eq!(loaded.scene.source_format, "m3g");
        assert!(loaded.texture_sha256.iter().any(Option::is_some));
        for (material, texture_sha256) in loaded.scene.materials.iter().zip(&loaded.texture_sha256)
        {
            assert_eq!(
                material.texture.is_some(),
                texture_sha256.is_some(),
                "{model_sha256} texture resolution for {}",
                material.name
            );
        }
        let snapshot = render(
            &loaded.scene,
            &loaded.textures,
            SnapshotOptions {
                width: 160,
                height: 120,
                ..SnapshotOptions::default()
            },
        )
        .unwrap_or_else(|error| panic!("{model_sha256}: {error}"));
        assert!(
            snapshot.foreground_pixels() > 0,
            "{model_sha256} produced an empty M3G snapshot"
        );
        if model_sha256.starts_with("642315") {
            assert_eq!(snapshot.fnv1a64(), 0x078e_72f0_cb83_9480);
            assert_eq!(snapshot.foreground_pixels(), 538);
            let animated = render(
                &loaded.scene,
                &loaded.textures,
                SnapshotOptions {
                    width: 160,
                    height: 120,
                    animation_time_ms: 700.0,
                    ..SnapshotOptions::default()
                },
            )
            .unwrap();
            assert_eq!(animated.fnv1a64(), 0x15f8_6e15_7754_6bf4);
            assert_eq!(animated.foreground_pixels(), 533);
        }
    }
}

#[test]
fn barrel_cull_none_is_visible_from_both_sides_with_both_texture_sets() {
    let model_sha256 = "e5298305bf96301e845b64f63f626acced3f3d546e600215f983ddef950f81d4";
    for archive in ["Stalker_en_nok6630.jar", "Stalker_ru_nokn70.jar"] {
        let loaded = load_catalog_scene(&database(), model_sha256, archive).unwrap();
        assert!(!loaded.scene.cull_back_faces);
        assert!(loaded.scene.two_sided_lighting);
        assert!(loaded
            .scene
            .materials
            .iter()
            .all(|material| !material.linear_filtering));
        for yaw_radians in [0.75, 0.75 + std::f32::consts::PI] {
            let snapshot = render(
                &loaded.scene,
                &loaded.textures,
                SnapshotOptions {
                    width: 160,
                    height: 120,
                    yaw_radians,
                    ..SnapshotOptions::default()
                },
            )
            .unwrap();
            assert!(
                snapshot.foreground_pixels() > 1_000,
                "{archive} barrel disappeared at yaw {yaw_radians}"
            );
        }
    }
}

#[test]
fn museum_inspection_keeps_open_stone_visible_from_below() {
    let model_sha256 = "c9a11db49081b5b7f0dd31f37a0f2c0d143336ced9ffa2d3ed1114945d358aad";
    let loaded = load_catalog_scene(&database(), model_sha256, "Stalker_ru_nokn70.jar").unwrap();
    assert!(loaded.scene.cull_back_faces);

    let game = render(
        &loaded.scene,
        &loaded.textures,
        SnapshotOptions {
            width: 160,
            height: 120,
            pitch_radians: -0.75,
            ..SnapshotOptions::default()
        },
    )
    .unwrap();
    let museum = render(
        &loaded.scene,
        &loaded.textures,
        SnapshotOptions {
            width: 160,
            height: 120,
            pitch_radians: -0.75,
            show_back_faces: true,
            ..SnapshotOptions::default()
        },
    )
    .unwrap();

    assert!(game.foreground_pixels() < 100);
    assert!(museum.foreground_pixels() > 1_000);
    assert!(museum.foreground_pixels() > game.foreground_pixels() * 40);
}
