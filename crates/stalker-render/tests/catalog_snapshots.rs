use rusqlite::Connection;
use stalker_render::{load_catalog_scene, render, SnapshotOptions, Texture};
use std::path::PathBuf;

fn database() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_reference/resources.sqlite3")
}

fn catalog_blob(sha256: &str) -> Vec<u8> {
    Connection::open(database())
        .unwrap()
        .query_row(
            "SELECT data FROM resources WHERE sha256=?",
            rusqlite::params![sha256],
            |row| row.get(0),
        )
        .unwrap_or_else(|error| panic!("catalog blob {sha256}: {error}"))
}

/// Palette entry 0 of `t3.bmp`, the only Mascot atlas whose colour key is a
/// drawable-looking colour rather than a near-black. Kept literal because the
/// point of the test below is that this exact triple must never be painted.
const T3_COLOUR_KEY: [u8; 3] = [252, 2, 252];

/// Both surviving `t3.bmp` payloads and a build that packages each.
const T3_ATLASES: &[(&str, &str)] = &[
    (
        "4831d549cd128bea0c730dd2d1e105992764019beca43f3f953a95ebbb1dbc29",
        "sony-ericsson-k300_en.jar",
    ),
    (
        "e3f3e70030e12e1e9b3c67c10013ef18ffe41530ffd7db13c3becc6689d87a86",
        "sony-ericsson-k750_en.jar",
    ),
];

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
        archive: "nokia-6630_en.jar",
        texture_sha256: &[
            "a3ced8a96d2c3ca18f989721b9a7d60a338abc816f7272fd478ffcf5c739a8ca",
            "6bba23272b7a8f8033279258e1a1fff351e050360cdb528c1e8e6d76e564c990",
            "3b1bc65d57c04d2d492b9f5116fe1f067675bb1665a543bb14bba95218c14b3e",
        ],
        pixel_fnv1a64: 0x4fdc_f5cd_247b_83d4,
        foreground_pixels: 11_134,
    },
    ReferenceCase {
        label: "industry-6230i",
        model_sha256: "7ce450c1579113705a458658309757e33550536baeea2a598fc4f3fb3cb96de4",
        archive: "nokia-6230i_en.jar",
        texture_sha256: &[
            "a3ced8a96d2c3ca18f989721b9a7d60a338abc816f7272fd478ffcf5c739a8ca",
            "6bba23272b7a8f8033279258e1a1fff351e050360cdb528c1e8e6d76e564c990",
            "2e29d2c4307cc70d21b86892864581ab72315987cacee0d60ea1370fabf891cd",
        ],
        pixel_fnv1a64: 0x3405_eb46_9d56_6c95,
        foreground_pixels: 11_134,
    },
    ReferenceCase {
        label: "industry-n70-hires",
        model_sha256: "7ce450c1579113705a458658309757e33550536baeea2a598fc4f3fb3cb96de4",
        archive: "nokia-n70_ru.jar",
        texture_sha256: &[
            "34eb4c5d8ef47cc64a868b9a97f21a81687c28d9edb47775ff67d6f0b1fa49dd",
            "cdf28210d9f21a7f5cf2d5a806faaec58af2a30b39f2933dbecb2b74155edd1b",
            "cceb2d30c8355cca7093488918bb51425f36de5085f6d564dd3a549b1f076ae3",
        ],
        // Canonical Z1/Mascot inspection units change one nearest-sampled
        // texel through f32 perspective interpolation; coverage is unchanged.
        pixel_fnv1a64: 0x01d9_59a8_2181_c548,
        foreground_pixels: 11_134,
    },
    ReferenceCase {
        label: "green-acid-additive",
        model_sha256: "f7fd1669aa982b7df07cb49e69dfc08ede014edd1d2ef8b83f914b33aaad0dda",
        archive: "nokia-6630_en.jar",
        texture_sha256: &["a3ced8a96d2c3ca18f989721b9a7d60a338abc816f7272fd478ffcf5c739a8ca"],
        pixel_fnv1a64: 0x8611_8dbb_3a37_165b,
        foreground_pixels: 6_921,
    },
    ReferenceCase {
        label: "barrel-cull-none",
        model_sha256: "e5298305bf96301e845b64f63f626acced3f3d546e600215f983ddef950f81d4",
        archive: "nokia-6630_en.jar",
        texture_sha256: &["6bba23272b7a8f8033279258e1a1fff351e050360cdb528c1e8e6d76e564c990"],
        // As above, the coordinate rebase changes one nearest-sampled texel
        // while retaining the exact 19,847-pixel silhouette.
        pixel_fnv1a64: 0x99d6_b160_3b6f_5f2b,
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
    let loaded =
        load_catalog_scene(&database(), model_sha256, "sony-ericsson-k500_en.jar").unwrap();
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
fn ported_stalker_walk_pose_closes_the_head_seam() {
    let mut loaded = load_catalog_scene(
        &database(),
        "e530b484a7dc1ce77908c1362d8e5fc43058c1de927e80dc9752c07e4caac204",
        "sony-ericsson-k750_en.jar",
    )
    .unwrap();
    loaded.scene = stalker_scene::port_mascot_character_to_m3g(loaded.scene).unwrap();
    for (time, expected_hash, expected_foreground) in [
        (0.0, 0x48c8_36d8_6f93_25bd, 11_366),
        (1_400.0, 0x757c_3592_a2fc_08f9, 17_534),
        (2_400.0, 0x4fb1_3d6a_71c0_1189, 15_471),
    ] {
        let snapshot = render(
            &loaded.scene,
            &loaded.textures,
            SnapshotOptions {
                width: 640,
                height: 480,
                yaw_radians: std::f32::consts::PI,
                pitch_radians: 0.0,
                distance_in_radii: 2.0,
                animation_time_ms: time,
                show_back_faces: false,
            },
        )
        .unwrap();
        assert_eq!(snapshot.fnv1a64(), expected_hash, "pose at {time} ms");
        assert_eq!(
            snapshot.foreground_pixels(),
            expected_foreground,
            "coverage at {time} ms"
        );
    }
}

#[test]
fn orphaned_mascot_sky3_does_not_borrow_fire_and_foliage_atlas_cells() {
    let sky3 = load_catalog_scene(
        &database(),
        "d2fe435b0899c4429e7ddad025c2853bd7d4e4141576030f917b59f07bc19831",
        "sony-ericsson-k500_en.jar",
    )
    .unwrap();
    assert!(sky3
        .scene
        .materials
        .iter()
        .all(|material| material.texture.is_none()));
    assert!(sky3.textures.iter().all(Option::is_none));
    assert!(sky3.texture_sha256.iter().all(Option::is_none));

    // This is specific to the unregistered third model. A registered sibling
    // still resolves the real t3 atlas through the object table.
    let sky1 = load_catalog_scene(
        &database(),
        "e11496446a3585e7b59619a3cd5bea250738115e4eb0f9da3097947116b36dff",
        "sony-ericsson-k500_en.jar",
    )
    .unwrap();
    assert!(sky1.textures.iter().any(Option::is_some));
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
        if matches!(
            model_sha256.as_str(),
            "d2fe435b0899c4429e7ddad025c2853bd7d4e4141576030f917b59f07bc19831"
                | "6825c8c18f04a3bbe21fd108b5de2f17beb68e01246cf645ae11efa416a6bf9d"
        ) {
            assert!(loaded.textures.iter().all(Option::is_none));
        } else {
            assert!(loaded.textures.iter().any(Option::is_some));
        }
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
        let loaded = load_catalog_scene(&database(), model_sha256, "nokia-6630_en.jar")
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
            assert_eq!(snapshot.fnv1a64(), 0x5738_5732_05fb_3283);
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
            assert_eq!(animated.fnv1a64(), 0x6e4e_c0e3_8864_0caa);
            assert_eq!(animated.foreground_pixels(), 533);
        }
    }
}

#[test]
fn barrel_cull_none_is_visible_from_both_sides_with_both_texture_sets() {
    let model_sha256 = "e5298305bf96301e845b64f63f626acced3f3d546e600215f983ddef950f81d4";
    for archive in ["nokia-6630_en.jar", "nokia-n70_ru.jar"] {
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

/// A pixel whose hue can only have come from a `t3.bmp` colour-key texel.
///
/// The key survives lighting as a scaled `(252, 2, 252)`, so an exact match
/// would miss it on a lit material. Red equal to blue with green under a
/// sixteenth of them selects palette entry 0 of `t3.bmp` and *nothing else* in
/// any surviving Mascot atlas -- t1, t2 and the rest of t3 contain no entry
/// that clears it -- and the `[2, 3, 2]` snapshot background stays under the
/// brightness floor.
fn wears_the_colour_key(pixel: &[u8]) -> bool {
    pixel[0] == pixel[2] && pixel[0] >= 32 && u32::from(pixel[1]) * 16 < u32::from(pixel[0])
}

#[test]
fn the_mascot_colour_key_only_decodes_transparent_through_the_catalog_route() {
    for (texture_sha256, archive) in T3_ATLASES {
        let blob = catalog_blob(texture_sha256);
        let keyed = stalker_formats::mascot::parse_texture(&blob).unwrap();
        let keyed_out = keyed
            .rgba
            .chunks_exact(4)
            .filter(|texel| texel[3] == 0)
            .count();
        assert!(keyed_out > 0, "{archive} keys no texel out");
        // Transparency and the key colour are the same set: the atlas keys out
        // exactly the texels drawn in palette entry 0, and leaves none opaque.
        assert!(
            keyed
                .rgba
                .chunks_exact(4)
                .all(|texel| (texel[3] == 0) == (texel[..3] == T3_COLOUR_KEY)),
            "{archive} colour key and alpha disagree"
        );

        // The general BMP decoder has no notion of the key, so it hands every
        // one of those texels back opaque in its raw magenta. That is what
        // painted the tree curtains into solid rectangles.
        let generic = image::load_from_memory(&blob).unwrap().into_rgba8();
        assert_eq!(
            generic
                .pixels()
                .filter(|pixel| pixel.0[3] == 255 && pixel.0[..3] == T3_COLOUR_KEY)
                .count(),
            keyed_out,
            "{archive} generic decode should leave every keyed texel opaque"
        );

        let expected = Texture::from_rgba(keyed.width, keyed.height, keyed.rgba).unwrap();
        assert_eq!(
            Texture::decode_catalog(&blob).unwrap(),
            expected,
            "{archive} catalog decode must honour the colour key"
        );
        assert_ne!(
            Texture::decode(&blob).unwrap(),
            expected,
            "{archive} general decode must not silently match"
        );
    }
}

#[test]
fn a_mascot_level_preview_never_paints_the_atlas_colour_key() {
    use stalker_scene::compose::{
        assemble_level_scene, LevelModelAsset, LevelPlacementInstance, LevelPlacementManifest,
        LevelPlacementResource, LevelPlacementSection,
    };
    use std::collections::HashMap;
    use std::rc::Rc;

    // The tree curtain: the model that showed the defect, and its atlas.
    let model_sha256 = "afbf2cce1226a8e6209f81714a88b175cd9b60bde64e7a6752015bfe6fe523d4";
    let (texture_sha256, archive) = T3_ATLASES[0];
    let loaded = load_catalog_scene(&database(), model_sha256, archive).unwrap();
    assert_eq!(loaded.scene.source_format, "mascot-mbac");
    // Flag bit 0 is what asks for the alpha test; without it the colour key
    // would be a texture the material never inspects and this test would pass
    // for the wrong reason.
    assert!(
        loaded
            .scene
            .materials
            .iter()
            .any(|material| material.render_flag & 1 != 0 && material.use_texture_alpha),
        "{model_sha256} sets no alpha-tested Mascot material"
    );

    let blob = catalog_blob(texture_sha256);
    let resource = |name: &str, sha256: &str| LevelPlacementResource {
        name: name.to_owned(),
        sha256: Some(sha256.to_owned()),
        asset_key: None,
    };
    let manifest = LevelPlacementManifest {
        runtime_profile: stalker_scene::LevelRuntimeProfile::Mascot,
        initial_section_index: None,
        initial_viewpoint_index: None,
        sections: vec![LevelPlacementSection {
            index: 0,
            ambient_light_color: 0x00ff_ffff,
            ambient_light_intensity: 1.0,
            background_color: 0,
            viewpoints: Vec::new(),
            instances: vec![LevelPlacementInstance {
                interactive_index: None,
                object_type: 0,
                render_mode: 0,
                flags: 0,
                model: resource("ForestWall1_00.mbac", model_sha256),
                texture: resource("t3.bmp", texture_sha256),
                source_user_ids: Vec::new(),
                texture_override_user_ids: Vec::new(),
                sprite: None,
                animation_time_ms: 0.0,
                character_components: Vec::new(),
                transform: Some(stalker_scene::NodeTransform::default()),
            }],
            enemies: Vec::new(),
            player: None,
            target_marker: None,
            muzzle_flash: None,
        }],
    };

    // The exporter's whole-level preview: one asset table keyed exactly as
    // `assemble_level_scene` looks placements up, then the museum preview
    // camera. The only variable is how the override atlas was decoded.
    let preview = |override_image: Texture| {
        let mut assets = HashMap::new();
        assets.insert(
            (model_sha256.to_owned(), texture_sha256.to_owned()),
            LevelModelAsset {
                scene: Rc::new(loaded.scene.clone()),
                texture_override_image: Some(override_image),
                material_texture_images: loaded.textures.clone(),
            },
        );
        let assembled = assemble_level_scene(&manifest, &assets, &HashMap::new()).unwrap();
        render(
            &assembled.scene,
            &assembled.texture_images,
            SnapshotOptions::museum_preview(),
        )
        .unwrap()
    };

    let keyed = preview(Texture::decode_catalog(&blob).unwrap());
    assert!(
        keyed.foreground_pixels() > 1_000,
        "the curtain must still draw its foliage"
    );
    assert_eq!(
        keyed
            .rgba
            .chunks_exact(4)
            .filter(|pixel| wears_the_colour_key(pixel))
            .count(),
        0,
        "an alpha-tested Mascot preview painted the atlas colour key"
    );

    // Canary: decoding the same atlas generically is the defect, so the
    // assertion above cannot pass vacuously.
    let generic = preview(Texture::decode(&blob).unwrap());
    assert!(
        generic
            .rgba
            .chunks_exact(4)
            .filter(|pixel| wears_the_colour_key(pixel))
            .count()
            > 100,
        "the generic decode should still reproduce the magenta curtain"
    );
}

#[test]
fn museum_inspection_keeps_open_stone_visible_from_below() {
    let model_sha256 = "c9a11db49081b5b7f0dd31f37a0f2c0d143336ced9ffa2d3ed1114945d358aad";
    let loaded = load_catalog_scene(&database(), model_sha256, "nokia-n70_ru.jar").unwrap();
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

    assert!(
        game.foreground_pixels() < 500,
        "faithful={} inspection={}",
        game.foreground_pixels(),
        museum.foreground_pixels()
    );
    assert!(museum.foreground_pixels() > 1_000);
    assert!(museum.foreground_pixels() > game.foreground_pixels() * 10);
}
