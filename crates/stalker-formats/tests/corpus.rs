#[test]
fn parses_z1_mesh_fixture() {
    let mesh = stalker_formats::z1::parse(include_bytes!("fixtures/Asphalt1_00.z1")).unwrap();
    assert_eq!(mesh.header, 10_000_000);
    assert_eq!(mesh.materials[0].texture, "texobj2.png");
    assert!(!mesh.positions.is_empty());
    assert!(!mesh.triangles.is_empty());
}

#[test]
fn parses_and_transcribes_every_unique_smaf_file() {
    let database = rusqlite::Connection::open("../../_reference/resources.sqlite3").unwrap();
    let mut statement = database
        .prepare("SELECT sha256, data FROM resources WHERE kind='audio/mmf' ORDER BY sha256")
        .unwrap();
    let blobs = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(blobs.len(), 3);

    let mut summaries = Vec::new();
    for (sha256, blob) in blobs {
        let file =
            stalker_formats::smaf::parse(&blob).unwrap_or_else(|error| panic!("{sha256}: {error}"));
        summaries.push((
            sha256.clone(),
            file.tracks.len(),
            file.event_count(),
            file.note_count(),
            file.tracks
                .iter()
                .map(|track| track.setup_messages.len())
                .sum::<usize>(),
            file.duration_ms().unwrap(),
        ));
        assert_eq!(file.trailer, [0x1d, 0x0f], "{sha256} trailer");
        assert!(file.contents.is_some(), "{sha256} contents");
        assert!(file.unknown_chunks.is_empty(), "{sha256} root chunks");
        assert!(file.tracks.iter().all(|track| {
            track.format_type == 0
                && track.sequence_type == 0
                && track.channel_status.len() == 2
                && track.duration_time_base_ms.is_some()
                && track.gate_time_base_ms.is_some()
                && !track.events.is_empty()
        }));
        assert!(file
            .tracks
            .iter()
            .all(|track| track.setup_messages.iter().all(|message| matches!(
                message,
                stalker_formats::smaf::SetupMessage::SystemExclusive(_)
            ))));
        assert!(file
            .tracks
            .iter()
            .flat_map(|track| &track.events)
            .filter_map(|event| match event.kind {
                stalker_formats::smaf::EventKind::Note { gate, .. } => Some(gate),
                _ => None,
            })
            .all(|gate| gate > 0));
        assert!(file
            .tracks
            .iter()
            .flat_map(|track| &track.events)
            .all(|event| !matches!(
                event.kind,
                stalker_formats::smaf::EventKind::ReservedShort { .. }
                    | stalker_formats::smaf::EventKind::UnknownControl { .. }
                    | stalker_formats::smaf::EventKind::Unknown(_)
            )));

        let midi = file
            .to_approximate_smf()
            .unwrap_or_else(|error| panic!("{sha256} MIDI: {error}"));
        assert_eq!(&midi[..4], b"MThd", "{sha256} MIDI header");
        assert_eq!(
            u16::from_be_bytes(midi[10..12].try_into().unwrap()),
            file.tracks.len() as u16 + 1,
            "{sha256} MIDI tracks"
        );

        let declared_end = 8 + file.declared_size as usize;
        for length in 0..declared_end {
            assert!(
                stalker_formats::smaf::parse(&blob[..length]).is_err(),
                "{sha256} accepted truncation at {length}/{declared_end}"
            );
        }
    }
    assert_eq!(
        summaries,
        [
            (
                "32d9a6a93c456ae68512abddcac069c77a0b209c5c29c4312b2295f9ba722417".into(),
                1,
                14,
                2,
                2,
                448,
            ),
            (
                "421e154a5b0106b75a3e031d942e01a3b48f750b2d8333f7f2606e1bc2ce1dd6".into(),
                4,
                898,
                462,
                15,
                29_564,
            ),
            (
                "9f19ef267e6091713ca60384d00b3ab8cbb9bbcbcbaf4ca9218331503cfa2d92".into(),
                1,
                8,
                1,
                1,
                372,
            ),
        ]
    );
}

#[test]
fn every_z1_render_constant_stays_in_the_java_verified_domain() {
    let database = rusqlite::Connection::open("../../_reference/resources.sqlite3").unwrap();
    let mut statement = database
        .prepare("SELECT data FROM resources WHERE kind='custom/z1' ORDER BY sha256")
        .unwrap();
    let blobs = statement
        .query_map([], |row| row.get::<_, Vec<u8>>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(blobs.len(), 63);

    let meshes = blobs
        .iter()
        .map(|blob| stalker_formats::z1::parse(blob).unwrap())
        .collect::<Vec<_>>();
    let flags = meshes
        .iter()
        .flat_map(|mesh| mesh.materials.iter().map(|material| material.flags))
        .collect::<BTreeSet<_>>();
    let blending = meshes
        .iter()
        .flat_map(|mesh| mesh.materials.iter().map(|material| material.blending_mode))
        .collect::<BTreeSet<_>>();
    let alpha_thresholds = meshes
        .iter()
        .flat_map(|mesh| {
            mesh.materials
                .iter()
                .map(|material| material.alpha_threshold_percent)
        })
        .collect::<BTreeSet<_>>();
    let strip_lengths = meshes
        .iter()
        .flat_map(|mesh| mesh.triangles.iter().map(|triangle| triangle.strip_length))
        .collect::<BTreeSet<_>>();

    assert!(meshes.iter().all(|mesh| {
        mesh.materials
            .iter()
            .map(|material| material.flags)
            .collect::<BTreeSet<_>>()
            .len()
            == 1
    }));

    assert_eq!(flags, BTreeSet::from([0, 1]));
    assert_eq!(blending, BTreeSet::from([0, 65]));
    assert_eq!(alpha_thresholds, BTreeSet::from([0, 50, 100]));
    assert_eq!(strip_lengths, BTreeSet::from([3]));
}

#[test]
fn parses_object_table_fixture() {
    let table = stalker_formats::objects::parse(include_bytes!("fixtures/objects")).unwrap();
    assert_eq!(table.objects.len(), 99);
    assert!(table
        .objects
        .iter()
        .any(|entry| entry.model.ends_with(".z1")));
}

#[test]
fn parses_small_and_large_level_fixtures() {
    let small = stalker_formats::level::parse(include_bytes!("fixtures/l0")).unwrap();
    let large = stalker_formats::level::parse(include_bytes!("fixtures/l10")).unwrap();
    assert_eq!(small.header.version, 1);
    assert_eq!(small.sections.len(), 2);
    assert_eq!(large.header.version, 1);
    assert_eq!(large.sections.len(), 8);

    let database = rusqlite::Connection::open("../../_reference/resources.sqlite3").unwrap();
    let mut statement = database
        .prepare("SELECT sha256, data FROM resources WHERE kind='custom/level' ORDER BY sha256")
        .unwrap();
    let blobs = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(blobs.len(), 34);
    let mut totals = [0_usize; 8];
    for (sha256, blob) in blobs {
        let level = stalker_formats::level::parse(&blob)
            .unwrap_or_else(|error| panic!("{sha256}: {error}"));
        assert_eq!(level.header.version, 1, "{sha256} version");
        totals[0] += level.sections.len();
        for section in level.sections {
            totals[1] += section.records_a.len();
            totals[2] += section.records_b.len();
            totals[3] += section.records_c.len();
            totals[4] += section.records_d.len();
            totals[5] += section.records_e.len();
            totals[6] += section.records_f.len();
            totals[7] += section.records_g.len();
        }
    }
    assert_eq!(totals, [182, 338, 186, 1_428, 310, 1_034, 128, 432]);
}

#[test]
fn parses_g2d_and_reconstructs_pngs() {
    let pack = stalker_formats::g2d::parse(include_bytes!("fixtures/g2d")).unwrap();
    assert_eq!(pack.images.len(), 7);
    for image in &pack.images {
        let png = image.to_png();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&png[png.len() - 12..], b"\x00\x00\x00\x00IEND\xaeB`\x82");
    }
}

#[test]
fn parses_monolithic_data_pack() {
    let pack = stalker_formats::data_pack::parse(include_bytes!("fixtures/d")).unwrap();
    assert_eq!(pack.fonts.len(), 2);
    assert!(!pack.text.offsets.is_empty());
    assert!(!pack.text.glyph_indices.is_empty());
    assert!(!pack.sprites.image_indices.is_empty());
}

#[test]
fn parses_single_font_l6_data_pack() {
    let pack = stalker_formats::data_pack::parse(include_bytes!("fixtures/d-l6")).unwrap();
    assert_eq!(pack.fonts.len(), 1);
    assert!(!pack.text.glyph_indices.is_empty());
}

#[test]
fn parses_every_unique_m3g_container_from_the_catalog() {
    let database = rusqlite::Connection::open("../../_reference/resources.sqlite3").unwrap();
    let mut statement = database
        .prepare("SELECT data FROM resources WHERE kind='model/m3g' ORDER BY sha256")
        .unwrap();
    let blobs = statement
        .query_map([], |row| row.get::<_, Vec<u8>>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(blobs.len(), 3);

    let files = blobs
        .iter()
        .map(|blob| stalker_formats::m3g::parse(blob).unwrap())
        .collect::<Vec<_>>();
    assert!(files
        .iter()
        .all(|file| file.header.authoring_field == "H3T Export Plugin Ver.1.2"));
    assert!(files.iter().all(|file| file.header.major_version == 1));
    assert!(files.iter().all(|file| file.object_count() > 10));
    assert!(files.iter().any(|file| {
        file.object_counts()
            .contains_key(&stalker_formats::m3g::ObjectType::Mesh)
    }));

    let graphs = files
        .iter()
        .map(|file| stalker_formats::m3g_objects::decode(file).unwrap())
        .collect::<Vec<_>>();
    let mut mesh_counts = graphs
        .iter()
        .map(|graph| graph.count(stalker_formats::m3g::ObjectType::Mesh))
        .collect::<Vec<_>>();
    mesh_counts.sort_unstable();
    assert_eq!(mesh_counts, [0, 7, 20]);
    assert_eq!(
        graphs
            .iter()
            .map(|graph| graph.count(stalker_formats::m3g::ObjectType::SkinnedMesh))
            .sum::<usize>(),
        0
    );
    assert_eq!(
        graphs
            .iter()
            .map(|graph| graph.count(stalker_formats::m3g::ObjectType::AnimationController))
            .sum::<usize>(),
        3
    );
    assert_eq!(
        graphs
            .iter()
            .map(|graph| graph.count(stalker_formats::m3g::ObjectType::AnimationTrack))
            .sum::<usize>(),
        37
    );
    assert_eq!(
        graphs
            .iter()
            .map(|graph| graph.count(stalker_formats::m3g::ObjectType::KeyframeSequence))
            .sum::<usize>(),
        37
    );
    assert_eq!(
        graphs
            .iter()
            .map(|graph| graph.count(stalker_formats::m3g::ObjectType::VertexBuffer))
            .sum::<usize>(),
        27
    );
    let mut polygon_modes = BTreeSet::new();
    let mut appearance_layers = BTreeSet::new();
    let mut compositing_flags = BTreeSet::new();
    let mut compositing_blends = BTreeSet::new();
    let mut texture_modes = BTreeSet::new();
    let mut material_tracking = BTreeSet::new();
    let mut vertex_color_arrays = BTreeSet::new();
    let mut animation_properties = BTreeSet::new();
    let mut animation_durations = BTreeSet::new();
    let mut animation_interpolations = BTreeSet::new();
    let mut animation_components = BTreeSet::new();
    let mut animation_keyframe_counts = BTreeSet::new();
    let mut node_scopes = BTreeSet::new();
    let mut lights = Vec::new();
    for object in graphs.iter().flat_map(|graph| &graph.objects) {
        match object {
            stalker_formats::m3g_objects::DecodedObject::PolygonMode(mode) => {
                polygon_modes.insert((
                    mode.culling,
                    mode.shading,
                    mode.winding,
                    mode.two_sided_lighting_enabled,
                    mode.local_camera_lighting_enabled,
                    mode.perspective_correction_enabled,
                ));
            }
            stalker_formats::m3g_objects::DecodedObject::Appearance(appearance) => {
                appearance_layers.insert(appearance.layer);
            }
            stalker_formats::m3g_objects::DecodedObject::CompositingMode(mode) => {
                compositing_flags.insert((
                    mode.depth_test_enabled,
                    mode.depth_write_enabled,
                    mode.color_write_enabled,
                    mode.alpha_write_enabled,
                    mode.alpha_threshold,
                ));
                compositing_blends.insert(mode.blending);
                assert_eq!(mode.depth_offset_factor, 0.0);
                assert_eq!(mode.depth_offset_units, 0.0);
            }
            stalker_formats::m3g_objects::DecodedObject::Texture2d(texture) => {
                texture_modes.insert((
                    texture.blending,
                    texture.wrapping_s,
                    texture.wrapping_t,
                    texture.level_filter,
                    texture.image_filter,
                ));
            }
            stalker_formats::m3g_objects::DecodedObject::Material(material) => {
                material_tracking.insert(material.vertex_color_tracking_enabled);
                // Specular is dormant in every shipped material. The runtime
                // still implements it, but current game pixels cannot exercise
                // that term and must not be used to claim otherwise.
                assert_eq!(material.specular_color, [0, 0, 0]);
            }
            stalker_formats::m3g_objects::DecodedObject::VertexBuffer(buffer) => {
                vertex_color_arrays.insert(buffer.colors);
            }
            stalker_formats::m3g_objects::DecodedObject::AnimationController(controller) => {
                assert_eq!(controller.speed, 1.0);
                assert_eq!(controller.weight, 1.0);
                assert_eq!(controller.active_interval_start, 0);
                assert_eq!(controller.active_interval_end, 0);
                assert_eq!(controller.reference_sequence_time, 0.0);
                assert_eq!(controller.reference_world_time, 0);
            }
            stalker_formats::m3g_objects::DecodedObject::AnimationTrack(track) => {
                animation_properties.insert(track.property_id);
            }
            stalker_formats::m3g_objects::DecodedObject::KeyframeSequence(sequence) => {
                animation_durations.insert(sequence.duration);
                animation_interpolations.insert(sequence.interpolation);
                animation_components.insert(sequence.component_count);
                animation_keyframe_counts.insert(sequence.keyframes.len());
                assert_eq!(sequence.repeat_mode, 193);
                assert_eq!(sequence.encoding, 0);
                assert_eq!(sequence.valid_range_first, 0);
                assert_eq!(
                    sequence.valid_range_last as usize + 1,
                    sequence.keyframes.len()
                );
                assert_eq!(sequence.keyframes.first().unwrap().time, 0);
                assert_eq!(sequence.keyframes.last().unwrap().time, sequence.duration);
            }
            stalker_formats::m3g_objects::DecodedObject::Light(light) => {
                node_scopes.insert(light.node.scope);
                lights.push((
                    light.node.transformable.object.user_id,
                    light.mode,
                    light.node.transformable.object.animation_tracks.clone(),
                ));
                assert!(light.node.rendering_enabled);
                assert_eq!(light.node.scope, u32::MAX);
                assert!(light.intensity >= 0.0);
                assert!(light.attenuation.iter().all(|value| *value >= 0.0));
                assert!(light.attenuation.iter().any(|value| *value > 0.0));
                assert!((0.0..=90.0).contains(&light.spot_angle_degrees));
                assert!((0.0..=128.0).contains(&light.spot_exponent));
            }
            stalker_formats::m3g_objects::DecodedObject::Mesh(mesh) => {
                node_scopes.insert(mesh.node.scope);
            }
            stalker_formats::m3g_objects::DecodedObject::Group(group) => {
                node_scopes.insert(group.node.scope);
            }
            stalker_formats::m3g_objects::DecodedObject::World(world) => {
                node_scopes.insert(world.group.node.scope);
            }
            _ => {}
        }
    }
    assert_eq!(
        polygon_modes,
        BTreeSet::from([(160, 165, 168, false, false, true)])
    );
    // `Appearance.layer` is JSR-184's only ordering control for the retained
    // `Graphics3D.render(World)` call the game makes, and every shipped
    // appearance sits in layer 0. The content therefore encodes no draw order,
    // which is why `stalker-gpu` supplies the opaque-then-blended-back-to-front
    // rule itself instead of reading one out of the files.
    assert_eq!(appearance_layers, BTreeSet::from([0]));
    // (depth test, depth write, color write, alpha write, alpha threshold).
    // The depth-write column is load-bearing evidence, not trivia: it is the
    // JSR-184 bit that would tell a renderer to stop a blended surface from
    // occluding what is behind it, and every shipped compositing mode sets it
    // `true`. `stalker-gpu`'s pipelines therefore derive the rule from the
    // blend equation instead of from content. If a build ever turns up with
    // `false` here, that decision has to be revisited rather than quietly
    // overridden -- which is why this asserts the exact set.
    assert_eq!(
        compositing_flags,
        BTreeSet::from([(true, true, true, false, 0)])
    );
    assert_eq!(compositing_blends, BTreeSet::from([64, 68]));
    assert_eq!(texture_modes, BTreeSet::from([(227, 241, 241, 208, 210)]));
    assert_eq!(material_tracking, BTreeSet::from([false]));
    assert_eq!(vertex_color_arrays, BTreeSet::from([0]));
    assert_eq!(node_scopes, BTreeSet::from([u32::MAX]));
    assert_eq!(animation_properties, BTreeSet::from([258, 265, 268, 275]));
    assert_eq!(animation_durations, BTreeSet::from([1_000, 2_800]));
    assert_eq!(animation_interpolations, BTreeSet::from([176, 177]));
    assert_eq!(animation_components, BTreeSet::from([1, 3, 4]));
    assert_eq!(animation_keyframe_counts, BTreeSet::from([11, 29]));
    lights.sort_by_key(|light| light.0);
    let registry_lights = lights
        .iter()
        .filter(|light| (1..=10).contains(&light.0))
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(
        registry_lights,
        vec![
            (1, 130, vec![]),
            (2, 130, vec![8, 9]),
            (3, 130, vec![]),
            (4, 130, vec![]),
            (5, 130, vec![]),
            (6, 131, vec![7]),
            (7, 130, vec![]),
            (8, 130, vec![]),
            (9, 130, vec![]),
            (10, 130, vec![10]),
        ]
    );
    // Two model-local lights exist in addition to the ten definitions in
    // Lights.m3g. Keep them visible to the corpus guard so a future decoder
    // cannot silently regress to treating embedded Light objects as raw data.
    assert!(lights.contains(&(50, 130, vec![70])));
    assert!(lights.contains(&(59, 128, vec![])));

    for graph in &graphs {
        for object in &graph.objects {
            let stalker_formats::m3g_objects::DecodedObject::AnimationTrack(track) = object else {
                continue;
            };
            assert!(matches!(
                graph.get(track.keyframe_sequence),
                Some(stalker_formats::m3g_objects::DecodedObject::KeyframeSequence(_))
            ));
            assert!(matches!(
                graph.get(track.animation_controller),
                Some(stalker_formats::m3g_objects::DecodedObject::AnimationController(_))
            ));
        }
    }
}

#[test]
fn parses_every_unique_mascot_model_and_action_table_from_the_catalog() {
    let database = rusqlite::Connection::open("../../_reference/resources.sqlite3").unwrap();
    let mut model_statement = database
        .prepare("SELECT data FROM resources WHERE kind='model/mascot-mbac' ORDER BY sha256")
        .unwrap();
    let model_blobs = model_statement
        .query_map([], |row| row.get::<_, Vec<u8>>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(model_blobs.len(), 164);
    let models = model_blobs
        .iter()
        .map(|blob| stalker_formats::mascot::parse_model(blob).unwrap())
        .collect::<Vec<_>>();

    let mut action_statement = database
        .prepare("SELECT data FROM resources WHERE kind='animation/mascot-mtra' ORDER BY sha256")
        .unwrap();
    let action_blobs = action_statement
        .query_map([], |row| row.get::<_, Vec<u8>>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(action_blobs.len(), 3);
    let actions = action_blobs
        .iter()
        .map(|blob| stalker_formats::mascot::parse_action_table(blob).unwrap())
        .collect::<Vec<_>>();

    assert!(models.iter().all(|model| {
        model.version == 5
            && model.vertex_format == 2
            && model.normal_format == 2
            && model.polygon_format == 3
            && model.bone_format == 1
            && model.texture_count == 1
            && model.color_count == 0
            && model.colored_polygons.is_empty()
            && model.normals.len() == model.vertices.len()
    }));
    assert_eq!(
        models
            .iter()
            .map(|model| model.bones.len())
            .collect::<BTreeSet<_>>(),
        BTreeSet::from([1, 12])
    );
    assert_eq!(
        models
            .iter()
            .map(|model| model.patterns.len())
            .collect::<BTreeSet<_>>(),
        BTreeSet::from([1, 6])
    );
    assert_eq!(
        models
            .iter()
            .map(|model| model.vertices.len())
            .sum::<usize>(),
        9_990
    );
    assert_eq!(
        models
            .iter()
            .map(|model| model.textured_polygons.len())
            .sum::<usize>(),
        8_820
    );
    assert_eq!(
        models
            .iter()
            .flat_map(|model| {
                model
                    .textured_polygons
                    .iter()
                    .map(|polygon| polygon.material)
            })
            .collect::<BTreeSet<_>>(),
        BTreeSet::from([32, 49, 52, 288, 292, 304, 308, 309, 544, 545, 561, 564, 565])
    );

    assert!(actions
        .iter()
        .all(|table| table.version == 5 && table.actions.len() == 1));
    assert_eq!(
        actions
            .iter()
            .map(|table| table.bone_count)
            .collect::<BTreeSet<_>>(),
        BTreeSet::from([1, 12])
    );
    assert_eq!(
        actions
            .iter()
            .map(|table| table.transform_type_counts)
            .collect::<BTreeSet<_>>(),
        BTreeSet::from([[0, 0, 0, 0, 0, 0, 1, 0], [0, 0, 0, 0, 0, 0, 12, 0],])
    );
    assert_eq!(
        actions
            .iter()
            .map(|table| table.actions[0].frame_count)
            .collect::<BTreeSet<_>>(),
        BTreeSet::from([140, 280])
    );
    assert_eq!(
        actions
            .iter()
            .map(|table| table.declared_data_size)
            .collect::<BTreeSet<_>>(),
        BTreeSet::from([33, 359, 3_225])
    );
    assert!(actions
        .iter()
        .all(|table| table.actions[0].dynamic_patterns.len() == 1));

    let mut texture_statement = database
        .prepare(
            "SELECT DISTINCT r.data FROM resources r JOIN occurrences o ON o.resource_id=r.id \
             WHERE r.kind='image/bmp' AND o.path IN ('t1.bmp','t2.bmp','t3.bmp') \
             ORDER BY r.sha256",
        )
        .unwrap();
    let texture_blobs = texture_statement
        .query_map([], |row| row.get::<_, Vec<u8>>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(texture_blobs.len(), 6);
    let textures = texture_blobs
        .iter()
        .map(|blob| stalker_formats::mascot::parse_texture(blob).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        textures
            .iter()
            .map(|texture| (texture.width, texture.height))
            .collect::<BTreeSet<_>>(),
        BTreeSet::from([(196, 196), (256, 256)])
    );
    assert!(textures
        .iter()
        .all(|texture| texture.rgba.chunks_exact(4).any(|pixel| pixel[3] == 0)));
}
use std::collections::{BTreeMap, BTreeSet};

/// An M3G container is a palette, not a scene: `World.createRuntimeObject`
/// loads the file, calls `World.find(objectFlags[objectId])`, duplicates that
/// one node, then nulls the loaded world and calls `System.gc()`. Both the
/// `M3G_LIGHT` (type 2) and the `M3G_MESH` (type 3) arm do it, so the `flags`
/// byte of a registry definition *is* the node user ID.
///
/// This pins what each shipped node is actually used for, because the museum
/// presents these files one node at a time and states those counts. Two facts
/// here are findings rather than trivia:
///
/// * `ForestDecors.m3g` ships seven meshes and no definition in any surviving
///   build names 6 or 7. They are authored content the game cannot reach.
/// * A declaration is not a placement. Every M3G level carries the whole
///   99-entry registry, so all five reachable ForestDecors entries are
///   *declared* by all seventeen levels while only twenty-five records place
///   one.
#[test]
fn every_m3g_palette_node_has_a_recovered_usage() {
    let database = rusqlite::Connection::open("../../_reference/resources.sqlite3").unwrap();

    let mut statement = database
        .prepare(
            "SELECT (SELECT o.path FROM occurrences o WHERE o.resource_id=r.id LIMIT 1), r.data \
             FROM resources r WHERE r.kind='model/m3g' ORDER BY r.sha256",
        )
        .unwrap();
    let models = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let mut shipped = BTreeMap::<String, (BTreeSet<u32>, BTreeSet<u32>)>::new();
    for (path, blob) in &models {
        let graph =
            stalker_formats::m3g_objects::decode(&stalker_formats::m3g::parse(blob).unwrap())
                .unwrap();
        let entry = shipped.entry(path.to_lowercase()).or_default();
        for object in &graph.objects {
            match object {
                stalker_formats::m3g_objects::DecodedObject::Mesh(mesh) => {
                    entry.0.insert(mesh.node.transformable.object.user_id);
                }
                stalker_formats::m3g_objects::DecodedObject::Light(light) => {
                    entry.1.insert(light.node.transformable.object.user_id);
                }
                _ => {}
            }
        }
    }
    assert_eq!(
        shipped
            .iter()
            .map(|(path, (meshes, lights))| (path.as_str(), meshes.len(), lights.len()))
            .collect::<Vec<_>>(),
        [
            // The rig's own omni light is the muzzle flash, node 50.
            ("forestdecors.m3g", 7, 1),
            ("lights.m3g", 0, 10),
            ("pers.m3g", 20, 1),
        ]
    );
    assert_eq!(
        shipped["forestdecors.m3g"].0,
        (1..=7).collect::<BTreeSet<_>>()
    );
    // The unreachable pair is not stray geometry: 2, 5, 6 and 7 are the same
    // twelve-vertex, six-triangle tree curtain, and 6 and 7 are the enlarged
    // copies. That is why a whole-file view of this palette reads as a defect:
    // it stacks four overlapping curtains around a road.
    let forest = &models
        .iter()
        .find(|(path, _)| path == "ForestDecors.m3g")
        .expect("ForestDecors payload")
        .1;
    let graph = stalker_formats::m3g_objects::decode(&stalker_formats::m3g::parse(forest).unwrap())
        .unwrap();
    let curtain = |user_id: u32| {
        let stalker_formats::m3g_objects::DecodedObject::Mesh(mesh) = graph
            .objects
            .iter()
            .find(|object| {
                matches!(object,
                stalker_formats::m3g_objects::DecodedObject::Mesh(mesh)
                    if mesh.node.transformable.object.user_id == user_id)
            })
            .unwrap_or_else(|| panic!("ForestDecors has no mesh {user_id}"))
        else {
            unreachable!()
        };
        let Some(stalker_formats::m3g_objects::DecodedObject::VertexBuffer(buffer)) =
            graph.get(mesh.vertex_buffer)
        else {
            panic!("mesh {user_id} has no vertex buffer")
        };
        let Some(stalker_formats::m3g_objects::DecodedObject::VertexArray(positions)) =
            graph.get(buffer.positions)
        else {
            panic!("mesh {user_id} has no position array")
        };
        let strips = mesh
            .submeshes
            .iter()
            .map(|submesh| match graph.get(submesh.index_buffer) {
                Some(stalker_formats::m3g_objects::DecodedObject::TriangleStripArray(strips)) => {
                    strips.strip_lengths.clone()
                }
                _ => panic!("mesh {user_id} has no triangle strips"),
            })
            .collect::<Vec<_>>();
        // Extent of the stored positions, before the node transform: the
        // authored size of the curtain itself.
        let extent = (0..3)
            .map(|axis| {
                let values = positions
                    .components
                    .iter()
                    .skip(axis)
                    .step_by(usize::from(positions.component_count));
                let (minimum, maximum) = values.fold((i16::MAX, i16::MIN), |(low, high), value| {
                    (low.min(*value), high.max(*value))
                });
                i32::from(maximum) - i32::from(minimum)
            })
            .collect::<Vec<_>>();
        (positions.vertex_count, strips, extent)
    };
    let (curtain_vertices, curtain_strips, small) = curtain(2);
    for user_id in [5, 6, 7] {
        let (vertices, strips, _) = curtain(user_id);
        assert_eq!(vertices, curtain_vertices, "mesh {user_id} vertex count");
        assert_eq!(strips, curtain_strips, "mesh {user_id} strip layout");
    }
    // Stored extents, before each node's own transform. All four share their
    // authored depth and differ modestly in width, so the much larger placed
    // size of 6 and 7 -- which the museum reports from the converted scene --
    // comes from the node transforms rather than from different geometry.
    assert_eq!(
        [small, curtain(5).2, curtain(6).2, curtain(7).2],
        [
            [4_380, 1_712, 6_554],
            [4_380, 1_718, 6_554],
            [4_812, 1_214, 6_554],
            [4_814, 1_214, 6_554],
        ]
    );
    assert_eq!(shipped["lights.m3g"].1, (1..=10).collect::<BTreeSet<_>>());
    // `CharacterNodeId`: body 1-12, enemy weapons 22-24, the third-person
    // player attachment 25, and the four target anchors 30-33.
    assert_eq!(
        shipped["pers.m3g"].0,
        (1..=12)
            .chain(22..=25)
            .chain(30..=33)
            .collect::<BTreeSet<_>>()
    );

    // Every registry definition that addresses an M3G node, and the builds
    // that ship it. A definition is a declaration only.
    let mut registry_statement = database
        .prepare("SELECT sha256, data FROM resources WHERE kind='custom/objects' ORDER BY sha256")
        .unwrap();
    let registries = registry_statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let mut declared = BTreeSet::<(String, u32)>::new();
    let mut tables = BTreeMap::new();
    for (sha256, blob) in &registries {
        let table = stalker_formats::objects::parse(blob).unwrap();
        for definition in &table.objects {
            if matches!(definition.object_type, 2 | 3) {
                declared.insert((
                    definition.model.to_lowercase(),
                    u32::try_from(definition.flags).unwrap(),
                ));
            }
        }
        tables.insert(sha256.clone(), table);
    }
    assert_eq!(
        declared,
        (1..=5)
            .map(|user_id| ("forestdecors.m3g".to_owned(), user_id))
            .chain((1..=10).map(|user_id| ("lights.m3g".to_owned(), user_id)))
            .collect::<BTreeSet<_>>(),
        "no registry in any build names ForestDecors nodes 6 or 7"
    );

    // Replay every unique (registry, level) pair and attribute each placed
    // record to the node its definition selects. Counting per build would
    // multiply one placement by the twenty builds that share these payloads.
    let mut placement_statement = database
        .prepare(
            "SELECT DISTINCT registry.sha256, level.sha256, levels.path, level.data \
             FROM occurrences levels \
             JOIN resources level ON level.id = levels.resource_id \
             JOIN occurrences registries ON registries.build_id = levels.build_id \
             JOIN resources registry ON registry.id = registries.resource_id \
             WHERE level.kind='custom/level' AND registry.kind='custom/objects' \
             ORDER BY registry.sha256, levels.path",
        )
        .unwrap();
    let placements = placement_statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(2)?,
                row.get::<_, Vec<u8>>(3)?,
            ))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let mut instances = BTreeMap::<(String, u32), usize>::new();
    let mut rooms = BTreeMap::<(String, u32), BTreeSet<(String, usize)>>::new();
    for (registry_sha256, path, blob) in &placements {
        let table = &tables[registry_sha256];
        let level = stalker_formats::level::parse(blob).unwrap();
        for (section_index, section) in level.sections.iter().enumerate() {
            let indices = section
                .records_c
                .iter()
                .map(|record| record.signed_4)
                .chain(section.records_d.iter().map(|record| record.signed_4))
                .chain(section.records_e.iter().map(|record| record.signed_6))
                .chain(
                    section
                        .records_f
                        .iter()
                        .map(|record| record.unsigned_6_to_7[0] as i8),
                );
            for object_index in indices {
                let Some(definition) = usize::try_from(object_index)
                    .ok()
                    .and_then(|index| table.objects.get(index))
                else {
                    continue;
                };
                if !matches!(definition.object_type, 2 | 3) {
                    continue;
                }
                let key = (
                    definition.model.to_lowercase(),
                    u32::try_from(definition.flags).unwrap(),
                );
                *instances.entry(key.clone()).or_default() += 1;
                rooms
                    .entry(key)
                    .or_default()
                    .insert((path.clone(), section_index));
            }
        }
    }
    let counts = |model: &str, range: std::ops::RangeInclusive<u32>| {
        range
            .map(|user_id| {
                instances
                    .get(&(model.to_owned(), user_id))
                    .copied()
                    .unwrap_or_default()
            })
            .collect::<Vec<_>>()
    };
    // Twenty-five placements of five distinct entries. The embankment (1) and
    // the road strip (3) sit beside tree curtains (2, 5) in the file, which is
    // exactly why drawing the whole palette at once looks like a defect.
    assert_eq!(counts("forestdecors.m3g", 1..=7), [3, 7, 6, 4, 5, 0, 0]);
    assert_eq!(
        counts("lights.m3g", 1..=10),
        [63, 7, 11, 24, 20, 4, 4, 1, 9, 12]
    );
    let forest_rooms = (1..=5)
        .filter_map(|user_id| rooms.get(&("forestdecors.m3g".to_owned(), user_id)))
        .flatten()
        .cloned()
        .collect::<BTreeSet<_>>();
    assert_eq!(
        forest_rooms.len(),
        9,
        "sections placing a ForestDecors node"
    );
    assert_eq!(
        forest_rooms
            .iter()
            .map(|(level, _)| level.as_str())
            .collect::<BTreeSet<_>>()
            .len(),
        8,
        "levels placing a ForestDecors node"
    );

    // The two registries are parallel catalogs of one game, and they differ on
    // how a glow is made. Where the Mascot registry places `Fire1_00` and
    // `LampGlare1_00` as meshes, the M3G registry puts a `SCALED_SPRITE` in
    // the same slot and places real `Lights.m3g` lights beside it. The acid
    // pool is the exception that keeps the claim honest: both lineages ship
    // `GreenAcid1_00` as a mesh, and M3G adds the acid-green light 9 on top.
    let slot = |table: &stalker_formats::objects::ObjectTable, index: usize| {
        let definition = &table.objects[index];
        (
            definition.object_type,
            definition.model.clone(),
            definition.texture.clone(),
        )
    };
    let m3g = &tables["a827b319675d7129b7382119f0012091bdd2d3d2b4fd4e96c81015fc95170975"];
    let mascot = &tables["b5aaf6a390389c16275d2fc0e07505ae8863c04f7f75818fc815654c2a5879fb"];
    assert_eq!(
        slot(m3g, 10),
        (1, "none".to_owned(), "sfire1.png".to_owned())
    );
    assert_eq!(
        slot(mascot, 10),
        (0, "Fire1_00.mbac".to_owned(), "t3.bmp".to_owned())
    );
    assert_eq!(
        slot(m3g, 18),
        (1, "none".to_owned(), "sglare1.png".to_owned())
    );
    assert_eq!(
        slot(mascot, 18),
        (0, "LampGlare1_00.mbac".to_owned(), "t1.bmp".to_owned())
    );
    let glow_meshes = |table: &stalker_formats::objects::ObjectTable| {
        table
            .objects
            .iter()
            .filter(|definition| {
                ["fire", "glare", "acid"]
                    .iter()
                    .any(|name| definition.model.to_lowercase().contains(name))
            })
            .map(|definition| definition.model.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(glow_meshes(m3g), ["GreenAcid1_00.z1"]);
    assert_eq!(
        glow_meshes(mascot),
        [
            "Fire1_00.mbac",
            "LampGlare1_00.mbac",
            "RedGlare_00.mbac",
            "GreenAcid1_00.mbac"
        ]
    );
}

/// The `d` pack of each recovered language, from
/// `java/reconstruction/content/localization.toml`.
const LANGUAGE_DATA_PACKS: &[(&str, &str, &str, usize)] = &[
    (
        "en",
        "english",
        "fa7675ea072c163f7187c59a7ac5da712da9c56078b06bf7570ba54d555e1a54",
        118,
    ),
    (
        "ru",
        "russian",
        "1aa9c0f94dd5681640ab77e2ad113f72dc396cd8592f6bbc512ff9a1db21de7c",
        118,
    ),
    (
        "cz",
        "czech",
        "25d532291b19ae62c479fbc2636f0562d5f46c033b68021190f0bf8ff8ba9791",
        109,
    ),
];

/// One reading table, read out of the tree that ships them.
fn code_page(name: &str) -> stalker_formats::text::CodePage {
    let path = stalker_formats::text::recovered_pages_dir()
        .join(name)
        .join(stalker_formats::text::CODE_PAGE_FILE);
    let source = std::fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!("{}: {error}", path.display());
    });
    stalker_formats::text::CodePage::parse(&source).unwrap()
}

fn language_packs() -> Vec<(
    &'static str,
    stalker_formats::text::CodePage,
    stalker_formats::data_pack::DataPack,
    usize,
)> {
    let database = rusqlite::Connection::open("../../_reference/resources.sqlite3").unwrap();
    LANGUAGE_DATA_PACKS
        .iter()
        .map(|&(language, page, digest, atlas_cells)| {
            let blob: Vec<u8> = database
                .query_row(
                    "SELECT data FROM resources WHERE sha256=?",
                    [digest],
                    |row| row.get(0),
                )
                .unwrap_or_else(|error| panic!("{language} data pack {digest}: {error}"));
            let pack = stalker_formats::data_pack::parse(&blob).unwrap();
            assert_eq!(pack.text.entry_count(), 395, "{language} slot count");
            (language, code_page(page), pack, atlas_cells)
        })
        .collect()
}

fn decode_slot(page: &stalker_formats::text::CodePage, glyphs: &[u8]) -> String {
    glyphs
        .iter()
        .map(|&glyph| match glyph {
            stalker_formats::text::NEWLINE_GLYPH => '\n',
            stalker_formats::text::SPACE_GLYPH => ' ',
            index => page
                .character(index)
                .unwrap_or_else(|| panic!("glyph {index} has no reading in {page:?}")),
        })
        .collect()
}

/// Each recovered page reads every cell its own build actually references,
/// and re-encoding the decoded slot reproduces the shipped bytes.
///
/// This proves the page is a *consistent bijection* over the shipped text -
/// no missing cell, no two characters sharing an index by accident. It
/// deliberately cannot prove the readings are the right ones: permuting two
/// entries survives it, which is why the cross-build gate below exists.
#[test]
fn every_recovered_code_page_covers_its_own_text_table() {
    for (language, page, pack, expected_cells) in language_packs() {
        // A page may never claim a cell the shipped atlas does not have. It
        // may claim fewer: English and Russian ship a byte-identical
        // 118-cell atlas and English simply never spells the Cyrillic 40,
        // while the Czech atlas ships a 109th cell no slot references.
        let atlas_cells = pack.fonts[0].glyph_width.len();
        assert_eq!(atlas_cells, expected_cells, "{language} atlas size");
        assert!(
            page.glyph_count() <= atlas_cells,
            "{language} page claims {} of {atlas_cells} atlas cells",
            page.glyph_count()
        );
        for slot in 0..pack.text.entry_count() {
            let glyphs = pack.text.entry(slot).unwrap();
            let decoded = decode_slot(&page, glyphs);
            assert_eq!(
                page.encode(&decoded).as_deref(),
                Ok(glyphs),
                "{language} slot {slot} ({decoded:?}) does not re-encode"
            );
        }
    }
}

/// The reading of each cell, checked against a build that did not supply it.
///
/// Eighteen slots were never translated out of Latin in any language, so the
/// three builds spell the same string with three different index runs. Their
/// agreement is external evidence: it is the English page, read from the 6630
/// build, that says what the Czech and Russian cells must draw. A permuted
/// page fails here even though it round-trips its own table.
#[test]
fn the_untranslated_slots_agree_across_every_recovered_page() {
    /// The recovered strings, reviewed once and pinned. `61 63` and `314-316`
    /// are the blank/space sentinels the ledger already classifies.
    const SHARED: &[(usize, &str)] = &[
        (2, "ok"),
        (31, "here we are"),
        (63, " "),
        (66, "$"),
        (67, "+"),
        (71, "bullet faka:"),
        (72, "radiation faka:"),
        (73, "anomaly faka:"),
        (76, "%"),
        (314, " "),
        (315, " "),
        (316, " "),
        (377, "/"),
        (380, "Qplaze"),
        (381, "www.qplaze.com"),
        (383, "Nomoc"),
        (384, "www.nomoc.com"),
        (392, "S.T.A.L.K.E.R."),
    ];

    let packs = language_packs();
    let mut pinned = std::collections::BTreeSet::new();
    for &(slot, expected) in SHARED {
        for (language, page, pack, _) in &packs {
            let decoded = decode_slot(page, pack.text.entry(slot).unwrap());
            assert_eq!(
                decoded, expected,
                "{language} slot {slot} disagrees with the shared reading"
            );
        }
        pinned.extend(expected.chars());
    }
    // The agreement is only worth as much as the alphabet it covers.
    assert_eq!(pinned.len(), 37, "shared slots pin {pinned:?}");
}

/// Czech slot 60 is the Latin alphabet, in order.
///
/// The build ships `abcdefghijklmnopqrstuvwxyz` as one slot, which pins
/// twenty-six Czech cells against nothing but their own ordering: any
/// permutation of the Latin letters in the page stops the slot from reading
/// as the alphabet. Russian ships its own alphabet in the same slot.
#[test]
fn the_alphabet_slots_pin_their_pages_letter_by_letter() {
    let packs = language_packs();
    let read = |language: &str| {
        let (_, page, pack, _) = packs
            .iter()
            .find(|(name, _, _, _)| *name == language)
            .expect("language present");
        decode_slot(page, pack.text.entry(60).unwrap())
    };
    assert_eq!(read("cz"), "abcdefghijklmnopqrstuvwxyz");
    // The Russian slot is the Cyrillic alphabet, and reading it through the
    // primary readings shows the page's whole structure at once: every letter
    // that has a Latin-shaped cell comes back Latin (`a b e k m h o n p c y
    // x w` for `а в е к м н о п р с у х ш`) and only the Cyrillic-only cells
    // come back Cyrillic. A reading table deliberately does not guess which
    // reading a slot meant - that heuristic belongs to
    // `tools/corpus/decode_localization.py`, which owns the readable
    // catalog.
    assert_eq!(read("ru"), "aбbгдeжзийkлmhonpcтyфxцчwщъыьэюя ");
}

/// The accented Czech cells, against reviewed readings of the shipped text.
///
/// The cross-build gate cannot reach these: no other language spells them.
/// Their evidence is the atlas bitmap plus the fact that the whole 395-slot
/// table decodes into fluent Czech, and these slots are the reviewed record
/// of that reading. Between them they exercise every accented cell the Czech
/// text table actually uses; the uppercase accents `Ď É Ň Ó Ť Ů Ý` are drawn
/// by the atlas but referenced by no slot, so only the bitmap speaks for
/// them and no test can say more.
#[test]
fn the_reviewed_czech_readings_hold() {
    const REVIEWED: &[(usize, &str)] = &[
        (6, "zpět"),
        (8, "uložit"),
        (14, "nové nastavení?"),
        (16, "přepsat?"),
        (24, "nápověda"),
        (39, "úroveň:"),
        (50, "inventář"),
        (91, "-Ano, zelenáči?"),
        (132, "-Můžeš mi říct něco o Zóně?"),
        (259, "-Vezmi si ho. A teď ty dva tisíce."),
        (292, "-Cože? Jsem mrtvý?"),
        (368, "POKRAČOVÁNÍ"),
        (369, "PŘÍŠTĚ..."),
    ];
    /// `Ú`, `ť` and `Ž` appear only inside long item and dialogue slots;
    /// pinning a fragment keeps the reviewed evidence readable.
    const REVIEWED_FRAGMENTS: &[(usize, &str)] = &[
        (266, "Ano? Cože? Útok? Hej! Hej!"),
        (289, "Vezmi si tuhle paměťovou kartu"),
        (322, "Žoldácká vesta"),
    ];
    let packs = language_packs();
    let (_, page, pack, _) = packs
        .iter()
        .find(|(name, _, _, _)| *name == "cz")
        .expect("the Czech build");
    let mut seen = std::collections::BTreeSet::new();
    for &(slot, expected) in REVIEWED {
        assert_eq!(
            decode_slot(page, pack.text.entry(slot).unwrap()),
            expected,
            "Czech slot {slot}"
        );
        seen.extend(expected.chars().filter(|character| !character.is_ascii()));
    }
    for &(slot, fragment) in REVIEWED_FRAGMENTS {
        let decoded = decode_slot(page, pack.text.entry(slot).unwrap());
        assert!(
            decoded.contains(fragment),
            "Czech slot {slot} does not contain {fragment:?}: {decoded:?}"
        );
        seen.extend(fragment.chars().filter(|character| !character.is_ascii()));
    }
    // Every accented cell the Czech table references, exercised at least once.
    let referenced: std::collections::BTreeSet<char> = (0..pack.text.entry_count())
        .flat_map(|slot| {
            decode_slot(page, pack.text.entry(slot).unwrap())
                .chars()
                .collect::<Vec<_>>()
        })
        .filter(|character| !character.is_ascii())
        .collect();
    assert_eq!(seen, referenced, "reviewed slots miss an accented cell");
}
