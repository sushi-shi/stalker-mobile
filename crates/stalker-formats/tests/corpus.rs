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
use std::collections::BTreeSet;
