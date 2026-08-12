//! The same `.m3g` bytes through both M3G decoders, object for object.
//!
//! `stalker-me`'s `Loader` is the **device-runtime** decoder: it materialises
//! live JSR-184 objects into `Scene`'s arenas, because `World.loadLocation`
//! cannot run without them. `stalker-formats::m3g_objects` is the
//! **analysis-side** decoder: it produces a typed graph, and a corpus test in
//! that crate proves every object payload re-encodes to the original bytes.
//!
//! They are deliberately two implementations, following the same rule
//! CLAUDE.md states for Z1. The bug this test exists to have caught is exactly
//! the one that was in the tree: the device loader read a `Mesh`'s
//! vertex-buffer reference and threw it away, and the Java-side stub in
//! `tools/java/compile_named_java.py` did the same thing for the same reason, so
//! the retail oracle compared two empty scenes and reported success. One
//! implementation used twice cannot disagree with itself.
//!
//! What is compared, per corpus blob:
//!
//! * every object index materialises to the same class on both sides;
//! * every node's user ID, rendering flag, component transform and generic
//!   matrix;
//! * every mesh's resolved `VertexBuffer` -- positions with their scale and
//!   bias, normals, colours, both texture-coordinate units, default colour;
//! * every submesh's resolved `TriangleStripArray` indices and strip lengths,
//!   including the implicit-run encodings;
//! * every submesh's resolved `Appearance` and the whole chain under it:
//!   `Material` colours and shininess, `CompositingMode` write masks, blending
//!   and alpha threshold, `PolygonMode` culling, shading and winding, and the
//!   `Texture2D` wrap/filter/blend state plus the external image it names.
//!
//! The corpus totals at the bottom are the second half of the gate: agreeing
//! on nothing is not agreeing.

use stalker_formats::m3g_objects::{
    Appearance as RefAppearance, CompositingMode as RefCompositingMode, DecodedObject,
    Graph as RefGraph, Material as RefMaterial, PolygonMode as RefPolygonMode,
    Texture2d as RefTexture2d, TriangleStripArray as RefStrip, VertexBuffer as RefVertexBuffer,
};
use stalker_me::m3g::{load, LoadedObject, NodeKind, Scene, VertexAttribute};

/// Every unique `.m3g` blob in the catalog, by SHA-256.
fn corpus() -> Vec<(String, Vec<u8>)> {
    let database = rusqlite::Connection::open("../../../_reference/resources.sqlite3")
        .expect("the resource catalog opens");
    let mut statement = database
        .prepare("SELECT sha256, data FROM resources WHERE kind='model/m3g' ORDER BY sha256")
        .expect("the catalog has a resources table");
    let blobs = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
        })
        .expect("the query runs")
        .collect::<Result<Vec<_>, _>>()
        .expect("every row reads");
    assert_eq!(blobs.len(), 3, "the corpus deduplicates to three M3G blobs");
    blobs
}

/// The reference decoder's typed graph for one blob.
fn reference_graph(blob: &[u8]) -> RefGraph {
    let file = stalker_formats::m3g::parse(blob).expect("the container parses");
    stalker_formats::m3g_objects::decode(&file).expect("the objects decode")
}

/// `0xAARRGGBB` from the reference decoder's stored byte order.
fn rgba(color: [u8; 4]) -> i32 {
    ((u32::from(color[3]) << 24)
        | (u32::from(color[0]) << 16)
        | (u32::from(color[1]) << 8)
        | u32::from(color[2])) as i32
}

fn rgb(color: [u8; 3]) -> i32 {
    (i32::from(color[0]) << 16) | (i32::from(color[1]) << 8) | i32::from(color[2])
}

/// The class name the reference decoder gives one object index, for the
/// class-by-class alignment check.
fn reference_class(object: &DecodedObject) -> &'static str {
    match object {
        DecodedObject::World(_) => "World",
        DecodedObject::Group(_) => "Group",
        DecodedObject::Mesh(_) => "Mesh",
        DecodedObject::Light(_) => "Light",
        DecodedObject::Raw(object_type, _) => match object_type {
            stalker_formats::m3g::ObjectType::Camera => "Camera",
            stalker_formats::m3g::ObjectType::Sprite3D => "Sprite3D",
            _ => "other",
        },
        _ => "other",
    }
}

fn device_class(object: LoadedObject, scene: &Scene) -> &'static str {
    match object {
        LoadedObject::World(_) => "World",
        LoadedObject::Node(id) => match scene.get(id).kind {
            NodeKind::Group => "Group",
            NodeKind::World => "World",
            NodeKind::Camera => "Camera",
            NodeKind::Light => "Light",
            NodeKind::Mesh => "Mesh",
            NodeKind::Sprite3D => "Sprite3D",
        },
        LoadedObject::Other => "other",
    }
}

/// One blob's counters, so "they agree" cannot mean "they agree on nothing".
#[derive(Debug, Default, PartialEq, Eq)]
struct Totals {
    lights: usize,
    meshes: usize,
    meshes_with_geometry: usize,
    vertices: usize,
    indices: usize,
    triangles: usize,
    submeshes: usize,
    submeshes_with_appearance: usize,
    textured_submeshes: usize,
}

fn compare_blob(sha256: &str, blob: &[u8]) -> Totals {
    let graph = reference_graph(blob);
    let mut scene = Scene::new();
    let objects = load(&mut scene, blob).unwrap_or_else(|error| panic!("{sha256}: {error:?}"));

    assert_eq!(
        objects.len(),
        graph.objects.len() + 1,
        "{sha256}: object index 0 is JSR-184's null, so the device table is one longer"
    );

    let mut totals = Totals::default();

    for (index, reference) in graph.objects.iter().enumerate() {
        let object_index = index + 1;
        let device = objects[object_index];
        assert_eq!(
            device_class(device, &scene),
            reference_class(reference),
            "{sha256}: object {object_index} decoded as a different class"
        );

        // Node state, for every node class the corpus contains.
        if let Some(node) = reference_node(reference) {
            let id = match device {
                LoadedObject::World(id) | LoadedObject::Node(id) => id,
                LoadedObject::Other => unreachable!("the class check above passed"),
            };
            let live = scene.get(id);
            let transformable = &node.transformable;
            assert_eq!(
                live.user_id, transformable.object.user_id,
                "{sha256}: object {object_index} user ID"
            );
            assert_eq!(
                live.animation_track_count as usize,
                transformable.object.animation_tracks.len(),
                "{sha256}: object {object_index} animation track count"
            );
            assert_eq!(
                live.rendering_enabled, node.rendering_enabled,
                "{sha256}: object {object_index} rendering flag"
            );
            assert_eq!(
                live.scope, node.scope,
                "{sha256}: object {object_index} scope mask"
            );
            match &transformable.component {
                Some(component) => {
                    assert_eq!(
                        live.translation, component.translation,
                        "{sha256}: object {object_index} translation"
                    );
                    assert_eq!(
                        live.scale, component.scale,
                        "{sha256}: object {object_index} scale"
                    );
                    assert_eq!(
                        live.orientation_ops.len(),
                        1,
                        "{sha256}: object {object_index} orientation log"
                    );
                    assert_eq!(
                        live.orientation_ops[0].angle_degrees, component.orientation_angle_degrees,
                        "{sha256}: object {object_index} orientation angle"
                    );
                    assert_eq!(
                        live.orientation_ops[0].axis, component.orientation_axis,
                        "{sha256}: object {object_index} orientation axis"
                    );
                }
                None => assert!(
                    live.orientation_ops.is_empty(),
                    "{sha256}: object {object_index} has no component transform in the file"
                ),
            }
            if let Some(matrix) = transformable.general_matrix {
                assert_eq!(
                    live.general.get(),
                    matrix,
                    "{sha256}: object {object_index} generic matrix"
                );
            }
        }

        // Every Light field consumed by the live raster path. The independent
        // analysis decoder is the oracle here; comparing only node transforms
        // would let a correctly placed but semantically empty light pass.
        if let DecodedObject::Light(light) = reference {
            totals.lights += 1;
            let LoadedObject::Node(id) = device else {
                unreachable!("the class check above passed")
            };
            let live = scene.get(id);
            assert_eq!(
                live.light_attenuation, light.attenuation,
                "{sha256}: light {object_index} attenuation"
            );
            assert_eq!(
                live.light_color,
                [
                    f32::from(light.color[0]) / 255.0,
                    f32::from(light.color[1]) / 255.0,
                    f32::from(light.color[2]) / 255.0,
                ],
                "{sha256}: light {object_index} color"
            );
            assert_eq!(
                live.light_color_argb,
                (i32::from(light.color[0]) << 16)
                    | (i32::from(light.color[1]) << 8)
                    | i32::from(light.color[2]),
                "{sha256}: light {object_index} packed color"
            );
            assert_eq!(
                live.light_mode, light.mode,
                "{sha256}: light {object_index} mode"
            );
            assert_eq!(
                live.light_intensity, light.intensity,
                "{sha256}: light {object_index} intensity"
            );
            assert_eq!(
                live.light_spot_angle, light.spot_angle_degrees,
                "{sha256}: light {object_index} spot angle"
            );
            assert_eq!(
                live.light_spot_exponent, light.spot_exponent,
                "{sha256}: light {object_index} spot exponent"
            );
        }

        // The whole chain a mesh needs in order to draw.
        if let DecodedObject::Mesh(mesh) = reference {
            totals.meshes += 1;
            let LoadedObject::Node(id) = device else {
                unreachable!("the class check above passed")
            };
            let live = scene.get(id).clone();
            assert_eq!(
                live.submeshes.len(),
                mesh.submeshes.len(),
                "{sha256}: mesh {object_index} submesh count"
            );
            totals.submeshes += mesh.submeshes.len();

            let buffer = match live.vertex_buffer {
                Some(buffer) => {
                    totals.meshes_with_geometry += 1;
                    buffer
                }
                None => panic!(
                    "{sha256}: mesh {object_index} resolved no vertex buffer \
                     (the file names object {})",
                    mesh.vertex_buffer
                ),
            };
            let DecodedObject::VertexBuffer(expected) = graph
                .get(mesh.vertex_buffer)
                .unwrap_or_else(|| panic!("{sha256}: dangling vertex buffer"))
            else {
                panic!("{sha256}: mesh {object_index} names a non-buffer");
            };
            totals.vertices +=
                compare_vertex_buffer(sha256, object_index, &scene, &graph, buffer, expected);

            for (slot, submesh) in mesh.submeshes.iter().enumerate() {
                let live_submesh = live.submeshes[slot];
                let strip_id = live_submesh.index_buffer.unwrap_or_else(|| {
                    panic!(
                        "{sha256}: mesh {object_index} submesh {slot} resolved no index buffer \
                         (the file names object {})",
                        submesh.index_buffer
                    )
                });
                let DecodedObject::TriangleStripArray(expected) = graph
                    .get(submesh.index_buffer)
                    .unwrap_or_else(|| panic!("{sha256}: dangling index buffer"))
                else {
                    panic!("{sha256}: mesh {object_index} submesh {slot} names a non-strip");
                };
                let live_strip = scene.index_buffer(strip_id);
                compare_strip(sha256, object_index, slot, live_strip, expected);
                totals.indices += live_strip.indices.len();
                totals.triangles += live_strip
                    .strip_lengths
                    .iter()
                    .map(|length| (*length).max(2) as usize - 2)
                    .sum::<usize>();

                if submesh.appearance == 0 {
                    assert!(
                        live_submesh.appearance.is_none(),
                        "{sha256}: mesh {object_index} submesh {slot} invented an appearance"
                    );
                    continue;
                }
                totals.submeshes_with_appearance += 1;
                let appearance_id = live_submesh.appearance.unwrap_or_else(|| {
                    panic!(
                        "{sha256}: mesh {object_index} submesh {slot} resolved no appearance \
                         (the file names object {})",
                        submesh.appearance
                    )
                });
                let DecodedObject::Appearance(expected) = graph
                    .get(submesh.appearance)
                    .unwrap_or_else(|| panic!("{sha256}: dangling appearance"))
                else {
                    panic!("{sha256}: mesh {object_index} submesh {slot} names a non-appearance");
                };
                if compare_appearance(
                    sha256,
                    object_index,
                    slot,
                    &scene,
                    &graph,
                    appearance_id,
                    expected,
                ) {
                    totals.textured_submeshes += 1;
                }
            }
        }
    }

    totals
}

fn reference_node(object: &DecodedObject) -> Option<&stalker_formats::m3g_objects::Node> {
    match object {
        DecodedObject::World(world) => Some(&world.group.node),
        DecodedObject::Group(group) => Some(&group.node),
        DecodedObject::Mesh(mesh) => Some(&mesh.node),
        DecodedObject::Light(light) => Some(&light.node),
        _ => None,
    }
}

/// Compares one resolved `VertexBuffer`, returning its vertex count.
fn compare_vertex_buffer(
    sha256: &str,
    object_index: usize,
    scene: &Scene,
    graph: &RefGraph,
    buffer: stalker_me::m3g::VertexBufferId,
    expected: &RefVertexBuffer,
) -> usize {
    let live = scene.vertex_buffer(buffer);
    assert_eq!(
        live.default_color,
        rgba(expected.default_color),
        "{sha256}: mesh {object_index} default colour"
    );

    let positions = live
        .positions
        .clone()
        .unwrap_or_else(|| panic!("{sha256}: mesh {object_index} has no positions"));
    assert_eq!(
        positions.scale, expected.position_scale,
        "{sha256}: mesh {object_index} position scale"
    );
    assert_eq!(
        positions.bias, expected.position_bias,
        "{sha256}: mesh {object_index} position bias"
    );
    let vertex_count = compare_array(
        sha256,
        object_index,
        "positions",
        scene,
        graph,
        positions.array,
        expected.positions,
    );

    compare_optional_array(
        sha256,
        object_index,
        "normals",
        scene,
        graph,
        live.normals,
        expected.normals,
    );
    compare_optional_array(
        sha256,
        object_index,
        "colours",
        scene,
        graph,
        live.colors,
        expected.colors,
    );

    for (unit, expected_unit) in expected.texcoord_arrays.iter().enumerate().take(2) {
        let attribute: &VertexAttribute = live.tex_coords[unit].as_ref().unwrap_or_else(|| {
            panic!("{sha256}: mesh {object_index} texture unit {unit} did not resolve")
        });
        assert_eq!(
            attribute.scale, expected_unit.scale,
            "{sha256}: mesh {object_index} texture unit {unit} scale"
        );
        assert_eq!(
            attribute.bias, expected_unit.bias,
            "{sha256}: mesh {object_index} texture unit {unit} bias"
        );
        compare_array(
            sha256,
            object_index,
            "texture coordinates",
            scene,
            graph,
            attribute.array,
            expected_unit.tex_coords,
        );
    }
    assert!(
        expected.texcoord_arrays.len() <= 2,
        "{sha256}: mesh {object_index} declares more texture units than JSR-184 exposes"
    );

    vertex_count
}

/// Compares one resolved `VertexArray` against the object the file names,
/// returning the vertex count.
///
/// This is where the delta encoding is checked: both decoders accumulate the
/// stored per-component deltas and reinterpret the running total at the
/// declared width, and the whole component vector has to match.
fn compare_array(
    sha256: &str,
    object_index: usize,
    label: &str,
    scene: &Scene,
    graph: &RefGraph,
    array: stalker_me::m3g::VertexArrayId,
    reference: u32,
) -> usize {
    let live = scene.vertex_array(array);
    let DecodedObject::VertexArray(expected) = graph
        .get(reference)
        .unwrap_or_else(|| panic!("{sha256}: mesh {object_index} {label}: dangling array"))
    else {
        panic!("{sha256}: mesh {object_index} {label} names a non-array");
    };
    assert_eq!(
        live.vertex_count,
        i32::from(expected.vertex_count),
        "{sha256}: mesh {object_index} {label} vertex count"
    );
    assert_eq!(
        live.component_count,
        i32::from(expected.component_count),
        "{sha256}: mesh {object_index} {label} component count"
    );
    assert_eq!(
        live.component_size,
        i32::from(expected.component_size),
        "{sha256}: mesh {object_index} {label} component size"
    );
    assert_eq!(
        live.components, expected.components,
        "{sha256}: mesh {object_index} {label} components (encoding {})",
        expected.encoding
    );
    assert!(
        !live.components.is_empty(),
        "{sha256}: mesh {object_index} {label} decoded no components"
    );
    live.vertex_count.max(0) as usize
}

fn compare_optional_array(
    sha256: &str,
    object_index: usize,
    label: &str,
    scene: &Scene,
    graph: &RefGraph,
    live: Option<stalker_me::m3g::VertexArrayId>,
    reference: u32,
) {
    match (live, reference) {
        (None, 0) => {}
        (Some(_), 0) => panic!("{sha256}: mesh {object_index} invented {label}"),
        (None, _) => panic!("{sha256}: mesh {object_index} dropped {label}"),
        (Some(id), _) => {
            compare_array(sha256, object_index, label, scene, graph, id, reference);
        }
    }
}

fn compare_strip(
    sha256: &str,
    object_index: usize,
    slot: usize,
    live: &stalker_me::m3g::IndexBuffer,
    expected: &RefStrip,
) {
    let expected_indices: Vec<i32> = expected.indices.iter().map(|index| *index as i32).collect();
    let expected_lengths: Vec<i32> = expected
        .strip_lengths
        .iter()
        .map(|length| *length as i32)
        .collect();
    assert_eq!(
        live.strip_lengths, expected_lengths,
        "{sha256}: mesh {object_index} submesh {slot} strip lengths"
    );
    assert_eq!(
        live.indices, expected_indices,
        "{sha256}: mesh {object_index} submesh {slot} indices \
         (encoding {})",
        expected.encoding
    );
}

/// Compares one resolved `Appearance` and everything under it. Returns whether
/// it carries a texture, for the corpus totals.
#[allow(clippy::too_many_arguments)]
fn compare_appearance(
    sha256: &str,
    object_index: usize,
    slot: usize,
    scene: &Scene,
    graph: &RefGraph,
    id: stalker_me::m3g::AppearanceId,
    expected: &RefAppearance,
) -> bool {
    let live = scene.appearance(id);
    let where_ = format!("{sha256}: mesh {object_index} submesh {slot}");
    assert_eq!(
        live.layer,
        i32::from(expected.layer as i8),
        "{where_} appearance layer"
    );

    match (live.material, expected.material) {
        (None, 0) => {}
        (Some(_), 0) => panic!("{where_} invented a material"),
        (None, _) => panic!("{where_} dropped its material"),
        (Some(material), reference) => {
            let DecodedObject::Material(expected) =
                graph.get(reference).expect("dangling material")
            else {
                panic!("{where_} names a non-material");
            };
            compare_material(&where_, scene.material(material), expected);
        }
    }

    match (live.compositing_mode, expected.compositing_mode) {
        (None, 0) => {}
        (Some(_), 0) => panic!("{where_} invented a compositing mode"),
        (None, _) => panic!("{where_} dropped its compositing mode"),
        (Some(mode), reference) => {
            let DecodedObject::CompositingMode(expected) =
                graph.get(reference).expect("dangling compositing mode")
            else {
                panic!("{where_} names a non-compositing-mode");
            };
            compare_compositing_mode(&where_, scene.compositing_mode(mode), expected);
        }
    }

    match (live.polygon_mode, expected.polygon_mode) {
        (None, 0) => {}
        (Some(_), 0) => panic!("{where_} invented a polygon mode"),
        (None, _) => panic!("{where_} dropped its polygon mode"),
        (Some(mode), reference) => {
            let DecodedObject::PolygonMode(expected) =
                graph.get(reference).expect("dangling polygon mode")
            else {
                panic!("{where_} names a non-polygon-mode");
            };
            compare_polygon_mode(&where_, scene.polygon_mode(mode), expected);
        }
    }

    let mut textured = false;
    for unit in 0..2 {
        let reference = expected.textures.get(unit).copied().unwrap_or(0);
        match (live.textures[unit], reference) {
            (None, 0) => {}
            (Some(_), 0) => panic!("{where_} invented texture unit {unit}"),
            (None, _) => panic!("{where_} dropped texture unit {unit}"),
            (Some(texture), reference) => {
                let DecodedObject::Texture2d(expected) =
                    graph.get(reference).expect("dangling texture")
                else {
                    panic!("{where_} names a non-texture");
                };
                compare_texture(&where_, unit, scene, graph, texture, expected);
                textured = true;
            }
        }
    }
    textured
}

fn compare_material(where_: &str, live: &stalker_me::m3g::Material, expected: &RefMaterial) {
    assert_eq!(
        live.ambient_color,
        rgb(expected.ambient_color),
        "{where_} ambient colour"
    );
    assert_eq!(
        live.diffuse_color,
        rgba(expected.diffuse_color),
        "{where_} diffuse colour"
    );
    assert_eq!(
        live.emissive_color,
        rgb(expected.emissive_color),
        "{where_} emissive colour"
    );
    assert_eq!(
        live.specular_color,
        rgb(expected.specular_color),
        "{where_} specular colour"
    );
    assert_eq!(live.shininess, expected.shininess, "{where_} shininess");
    assert_eq!(
        live.vertex_color_tracking_enabled, expected.vertex_color_tracking_enabled,
        "{where_} vertex colour tracking"
    );
}

fn compare_compositing_mode(
    where_: &str,
    live: &stalker_me::m3g::CompositingMode,
    expected: &RefCompositingMode,
) {
    assert_eq!(
        live.blending,
        i32::from(expected.blending),
        "{where_} blending"
    );
    assert_eq!(
        live.alpha_threshold,
        f32::from(expected.alpha_threshold) / 255.0,
        "{where_} alpha threshold"
    );
    assert_eq!(
        live.depth_test_enabled, expected.depth_test_enabled,
        "{where_} depth test"
    );
    assert_eq!(
        live.depth_write_enabled, expected.depth_write_enabled,
        "{where_} depth write"
    );
    assert_eq!(
        live.color_write_enabled, expected.color_write_enabled,
        "{where_} colour write"
    );
    assert_eq!(
        live.alpha_write_enabled, expected.alpha_write_enabled,
        "{where_} alpha write"
    );
    assert_eq!(
        live.depth_offset_factor, expected.depth_offset_factor,
        "{where_} depth offset factor"
    );
    assert_eq!(
        live.depth_offset_units, expected.depth_offset_units,
        "{where_} depth offset units"
    );
}

fn compare_polygon_mode(
    where_: &str,
    live: &stalker_me::m3g::PolygonMode,
    expected: &RefPolygonMode,
) {
    assert_eq!(
        live.culling,
        i32::from(expected.culling),
        "{where_} culling"
    );
    assert_eq!(
        live.shading,
        i32::from(expected.shading),
        "{where_} shading"
    );
    assert_eq!(
        live.winding,
        i32::from(expected.winding),
        "{where_} winding"
    );
    assert_eq!(
        live.two_sided_lighting_enabled, expected.two_sided_lighting_enabled,
        "{where_} two-sided lighting"
    );
    assert_eq!(
        live.local_camera_lighting_enabled, expected.local_camera_lighting_enabled,
        "{where_} local camera lighting"
    );
    assert_eq!(
        live.perspective_correction_enabled, expected.perspective_correction_enabled,
        "{where_} perspective correction"
    );
}

fn compare_texture(
    where_: &str,
    unit: usize,
    scene: &Scene,
    graph: &RefGraph,
    live: stalker_me::m3g::Texture2dId,
    expected: &RefTexture2d,
) {
    let texture = scene.texture2d(live);
    assert_eq!(
        texture.blending,
        i32::from(expected.blending),
        "{where_} texture {unit} blending"
    );
    assert_eq!(
        texture.blend_color,
        rgb(expected.blend_color),
        "{where_} texture {unit} blend colour"
    );
    assert_eq!(
        texture.wrapping_s,
        i32::from(expected.wrapping_s),
        "{where_} texture {unit} wrap S"
    );
    assert_eq!(
        texture.wrapping_t,
        i32::from(expected.wrapping_t),
        "{where_} texture {unit} wrap T"
    );
    assert_eq!(
        texture.level_filter,
        i32::from(expected.level_filter),
        "{where_} texture {unit} level filter"
    );
    assert_eq!(
        texture.image_filter,
        i32::from(expected.image_filter),
        "{where_} texture {unit} image filter"
    );

    // The corpus guard behind the one thing the device `Texture2D` drops: it
    // has no texture matrix, so a file that carried one would lose it
    // silently. None does.
    assert!(
        expected.transformable.component.is_none()
            && expected.transformable.general_matrix.is_none(),
        "{where_} texture {unit} carries a texture transform that the device \
         Texture2D would drop"
    );

    let image = texture
        .image
        .unwrap_or_else(|| panic!("{where_} texture {unit} resolved no image"));
    let DecodedObject::ExternalReference(path) =
        graph.get(expected.image).expect("dangling texture image")
    else {
        panic!("{where_} texture {unit} names an inline image, which this corpus has none of");
    };
    assert_eq!(
        &scene.image2d(image).label,
        path,
        "{where_} texture {unit} external image"
    );
}

/// Both decoders, over all three corpus blobs.
#[test]
fn the_device_loader_and_the_analysis_decoder_agree_on_every_corpus_object() {
    let mut combined = Totals::default();
    for (sha256, blob) in corpus() {
        let totals = compare_blob(&sha256, &blob);
        eprintln!("{sha256}: {totals:?}");
        combined.meshes += totals.meshes;
        combined.lights += totals.lights;
        combined.meshes_with_geometry += totals.meshes_with_geometry;
        combined.vertices += totals.vertices;
        combined.indices += totals.indices;
        combined.triangles += totals.triangles;
        combined.submeshes += totals.submeshes;
        combined.submeshes_with_appearance += totals.submeshes_with_appearance;
        combined.textured_submeshes += totals.textured_submeshes;
    }

    // "They agree" is only worth something if they agreed about a lot. These
    // are the corpus facts CLAUDE.md records: `ForestDecors` has 7 static
    // meshes and `pers` has 20, and `Lights` has none.
    assert_eq!(combined.lights, 12, "corpus light count");
    assert_eq!(combined.meshes, 27, "corpus mesh count");
    assert_eq!(
        combined.meshes_with_geometry, 27,
        "every corpus mesh must resolve a vertex buffer"
    );
    assert_eq!(combined.submeshes, 27, "corpus submesh count");
    assert_eq!(
        combined.submeshes_with_appearance, 27,
        "every corpus submesh names an appearance"
    );
    // Four of `pers`'s twenty submeshes share the one appearance that names no
    // texture; the other 23 all resolve an external PNG.
    assert_eq!(combined.textured_submeshes, 23, "corpus textured submeshes");
    assert_eq!(combined.vertices, 1_295, "corpus vertex count");
    assert_eq!(combined.indices, 1_485, "corpus strip index count");
    assert_eq!(combined.triangles, 769, "corpus triangle count");
}
