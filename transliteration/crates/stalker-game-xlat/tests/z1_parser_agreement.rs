//! The two Z1 readers must agree on every mesh in the corpus.
//!
//! There are deliberately two. `stalker_formats::z1` is the **analysis** path:
//! it decodes the container for the catalog, the museum and the deterministic
//! renderer, and it round-trips byte for byte. `Z1MeshLoader` is the **game**
//! path: a transliteration of what the MIDlet does with the same bytes, which
//! carries the game's own quirks -- the 100-entry texture-pass cache, the
//! sprite sentinels, the shared `PolygonMode`, the `0.1` base scale.
//!
//! Neither replaces the other, so this checks that the facts they both recover
//! are the same facts, for all 63 unique `.z1` blobs in `_originals/`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use stalker_game_xlat::world_runtime::Runtime;
use stalker_game_xlat::world_state::World;
use stalker_game_xlat::z1_mesh_loader::{initialize_texture_cache, load_z1_mesh};
use stalker_platform::{JarResourceSource, ResourceSource};

fn originals() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../originals")
}

/// A cheap content key. The catalog uses SHA-256; the bytes themselves are a
/// fine key here and avoid pulling in a hash dependency for a test.
type BlobKey = Vec<u8>;

#[test]
// Axis loops index a `[i8; 3]` against a flat `Vec<i16>` at the same offset;
// zipping them would obscure the stride the game path actually uses.
#[allow(clippy::needless_range_loop)]
fn both_z1_readers_agree_on_every_corpus_mesh() {
    let directory = originals();
    let Ok(entries) = std::fs::read_dir(&directory) else {
        eprintln!("skipping: {} is not present", directory.display());
        return;
    };
    let mut archives: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|extension| extension == "jar"))
        .collect();
    archives.sort();
    assert!(!archives.is_empty(), "no archives to read");

    // One representative occurrence per unique blob, so a mesh shipped by
    // twenty builds is checked once -- against the build it came from, because
    // its textures have to resolve in the same archive.
    let mut unique: BTreeMap<BlobKey, (PathBuf, String)> = BTreeMap::new();
    for archive in &archives {
        let Ok(source) = JarResourceSource::open(archive) else {
            continue;
        };
        for name in source.entries() {
            if !name.to_ascii_lowercase().ends_with(".z1") {
                continue;
            }
            let Some(blob) = source.open(&format!("/{name}")) else {
                continue;
            };
            unique
                .entry(blob.to_vec())
                .or_insert_with(|| (archive.clone(), name.clone()));
        }
    }
    assert_eq!(unique.len(), 63, "the corpus has 63 unique Z1 meshes");

    for (blob, (archive, name)) in &unique {
        let source = JarResourceSource::open(archive).expect("the archive opened once already");
        let analysis = stalker_formats::z1::parse(blob)
            .unwrap_or_else(|error| panic!("{name}: analysis parse failed: {error}"));

        let mut runtime = Runtime::new(&source);
        initialize_texture_cache(&mut runtime.z1);
        let mut world = World::default();
        let mesh = load_z1_mesh(&mut runtime, &mut world, &format!("/{name}"))
            .unwrap_or_else(|error| panic!("{name}: game parse failed: {error:?}"));

        // -- materials -------------------------------------------------------
        let submeshes = world.scene.get(mesh).submeshes.len();
        assert_eq!(
            submeshes,
            analysis.materials.len(),
            "{name}: one submesh per material"
        );

        for (index, material) in analysis.materials.iter().enumerate() {
            let appearance = world
                .scene
                .mesh_appearance(mesh, index)
                .unwrap_or_else(|| panic!("{name}: submesh {index} has no appearance"));
            let entry = world.scene.appearance(appearance);

            // The texture the game bound is the one the analysis parser named.
            let bound = entry.textures[0]
                .and_then(|texture| world.scene.texture2d(texture).image)
                .map(|image| world.scene.image2d(image).label.clone());
            if material.texture.is_empty() {
                assert_eq!(bound, None, "{name}: submesh {index} names no texture");
            } else {
                assert_eq!(
                    bound.as_deref(),
                    Some(format!("/{}", material.texture).as_str()),
                    "{name}: submesh {index} texture"
                );
            }

            let compositing = entry
                .compositing_mode
                .map(|id| *world.scene.compositing_mode(id))
                .expect("every submesh gets a CompositingMode");
            if material.alpha_threshold_percent == 0 {
                // The zero-threshold arm sets a white emissive instead.
                let emissive = entry
                    .material
                    .map(|id| world.scene.material(id).emissive_color)
                    .expect("every submesh gets a Material");
                assert_eq!(emissive, 16_777_215, "{name}: submesh {index} emissive");
                assert_eq!(compositing.alpha_threshold, 0.0);
            } else {
                assert_eq!(
                    compositing.alpha_threshold,
                    material.alpha_threshold_percent as f32 / 100.0,
                    "{name}: submesh {index} alpha threshold"
                );
            }
            if material.blending_mode != 0 {
                assert_eq!(
                    compositing.blending, material.blending_mode as i32,
                    "{name}: submesh {index} blending"
                );
            }

            // Flag 1 is CULL_NONE plus two-sided lighting, and the polygon mode
            // is shared: material 0 decides culling for every submesh.
            let polygon = entry
                .polygon_mode
                .map(|id| *world.scene.polygon_mode(id))
                .expect("every submesh gets a PolygonMode");
            let expected_culling = if analysis.materials[0].flags == 1 {
                stalker_me::m3g::polygon::CULL_NONE
            } else {
                stalker_me::m3g::polygon::CULL_BACK
            };
            assert_eq!(polygon.culling, expected_culling, "{name}: culling");
            assert_eq!(
                polygon.two_sided_lighting_enabled,
                analysis.materials.iter().any(|entry| entry.flags == 1),
                "{name}: two-sided lighting"
            );
            assert!(polygon.perspective_correction_enabled);
        }

        // -- source arrays ---------------------------------------------------
        assert_eq!(
            runtime.z1.source_position_count as usize,
            analysis.positions.len(),
            "{name}: position count"
        );
        let source_positions = runtime.z1.source_positions.as_ref().unwrap();
        for (index, position) in analysis.positions.iter().enumerate() {
            for axis in 0..3 {
                assert_eq!(
                    source_positions[index * 3 + axis],
                    position[axis] as i16,
                    "{name}: position {index} axis {axis}"
                );
            }
        }
        let source_normals = runtime.z1.source_normals.as_ref().unwrap();
        assert_eq!(
            source_normals.len(),
            analysis.normals.len() * 3,
            "{name}: normal count"
        );
        for (index, normal) in analysis.normals.iter().enumerate() {
            for axis in 0..3 {
                assert_eq!(
                    source_normals[index * 3 + axis],
                    normal[axis] as i16,
                    "{name}: normal {index} axis {axis}"
                );
            }
        }
        // The game applies the container's bias while reading; the analysis
        // parser keeps the two apart.
        let source_tex_coords = runtime.z1.source_tex_coords.as_ref().unwrap();
        assert_eq!(
            source_tex_coords.len(),
            analysis.texcoords.len() * 2,
            "{name}: texcoord count"
        );
        for (index, texcoord) in analysis.texcoords.iter().enumerate() {
            assert_eq!(
                source_tex_coords[index * 2],
                (texcoord[0] as i32 + analysis.texcoord_bias[0]) as i16,
                "{name}: texcoord {index} u"
            );
            assert_eq!(
                source_tex_coords[index * 2 + 1],
                (texcoord[1] as i32 + analysis.texcoord_bias[1]) as i16,
                "{name}: texcoord {index} v"
            );
        }

        // -- expanded geometry -----------------------------------------------
        let node = world.scene.get(mesh);
        let buffer = node
            .vertex_buffer
            .map(|id| world.scene.vertex_buffer(id).clone())
            .expect("the mesh has a vertex buffer");
        let positions = world.scene.vertex_array(
            buffer
                .positions
                .as_ref()
                .expect("positions are always set")
                .array,
        );
        let normals = world
            .scene
            .vertex_array(buffer.normals.expect("normals are always set"));
        let texcoords = world.scene.vertex_array(
            buffer.tex_coords[0]
                .as_ref()
                .expect("unit 0 is always set")
                .array,
        );
        assert_eq!(
            positions.vertex_count as usize,
            analysis.triangles.len() * 3,
            "{name}: expanded vertex count"
        );
        for (triangle_index, triangle) in analysis.triangles.iter().enumerate() {
            for corner in 0..3usize {
                let vertex = triangle_index * 3 + corner;
                let position_index = triangle.position_indices[corner] as usize;
                let normal_index = triangle.normal_indices[corner] as usize;
                let texcoord_index = triangle.texcoord_indices[corner] as usize;
                for axis in 0..3 {
                    assert_eq!(
                        positions.components[vertex * 3 + axis],
                        analysis.positions[position_index][axis] as i16,
                        "{name}: expanded position {vertex} axis {axis}"
                    );
                    assert_eq!(
                        normals.components[vertex * 3 + axis],
                        analysis.normals[normal_index][axis] as i16,
                        "{name}: expanded normal {vertex} axis {axis}"
                    );
                }
                assert_eq!(
                    texcoords.components[vertex * 2],
                    (analysis.texcoords[texcoord_index][0] as i32 + analysis.texcoord_bias[0])
                        as i16,
                    "{name}: expanded texcoord {vertex} u"
                );
                assert_eq!(
                    texcoords.components[vertex * 2 + 1],
                    (analysis.texcoords[texcoord_index][1] as i32 + analysis.texcoord_bias[1])
                        as i16,
                    "{name}: expanded texcoord {vertex} v"
                );
            }
        }
        assert_eq!(
            buffer.tex_coords[0].as_ref().expect("unit 0").scale,
            analysis.texcoord_scale as f32 / 1_000_000.0,
            "{name}: texcoord scale"
        );

        // -- submesh index buffers -------------------------------------------
        for (submesh_index, _) in analysis.materials.iter().enumerate() {
            let index_buffer = world.scene.get(mesh).submeshes[submesh_index]
                .index_buffer
                .expect("every submesh gets a TriangleStripArray");
            let strip = world.scene.index_buffer(index_buffer);
            let mut expected_indices = Vec::new();
            let mut expected_strip_lengths = Vec::new();
            for (triangle_index, triangle) in analysis.triangles.iter().enumerate() {
                if triangle.material_index as usize == submesh_index {
                    expected_indices.push(triangle_index as i32 * 3);
                    expected_indices.push(triangle_index as i32 * 3 + 1);
                    expected_indices.push(triangle_index as i32 * 3 + 2);
                    expected_strip_lengths.push(triangle.strip_length as i32);
                }
            }
            assert_eq!(
                strip.indices, expected_indices,
                "{name}: submesh {submesh_index} indices"
            );
            assert_eq!(
                strip.strip_lengths, expected_strip_lengths,
                "{name}: submesh {submesh_index} strip lengths"
            );
            // The corpus-wide guard: every strip is length three.
            assert!(
                expected_strip_lengths.iter().all(|length| *length == 3),
                "{name}: submesh {submesh_index} has a strip that is not length three"
            );
        }

        // The base scale the game applies before any placement multiplies it.
        assert_eq!(
            world.scene.get(mesh).scale,
            [0.1, 0.1, 0.1],
            "{name}: scale"
        );
    }
}
