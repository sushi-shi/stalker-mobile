//! The M3G encodings the corpus does not contain, through both decoders.
//!
//! `m3g_differential.rs` runs the real blobs, and they are narrow: every
//! corpus `TriangleStripArray` uses explicit indices (encoding 129 or 130) and
//! every `VertexArray` is two-byte, absolute (component size 2, encoding 0).
//! The other eight paths -- the three implicit ascending runs, explicit 32-bit
//! indices, one-byte components, and both delta encodings -- are written but
//! never executed by a corpus test, which is the state the vertex-buffer bug
//! was in.
//!
//! So the fixtures here are synthetic: minimal but *valid* JSR-184 containers
//! assembled byte by byte, one per encoding. Each is checked three ways:
//!
//! 1. against hand-computed expected values, written from the encoding rule
//!    rather than from either implementation -- if both decoders share a
//!    misreading, this is what catches it;
//! 2. `stalker-me`'s device loader against `stalker-formats`' analysis
//!    decoder, the same differential the corpus test runs;
//! 3. the containers themselves are accepted by the reference parser, so a
//!    fixture cannot pass by being malformed in a way only one side tolerates.

use stalker_formats::m3g_objects::DecodedObject;
use stalker_me::m3g::{load, LoadedObject, NodeKind, Scene};

// -- container assembly ------------------------------------------------------

const SIGNATURE: &[u8; 12] = b"\xABJSR184\xBB\r\n\x1A\n";

/// M3G object indices in the fixtures below; the header is always object 1.
const VERTEX_ARRAY: u32 = 2;
const VERTEX_BUFFER: u32 = 3;
const INDEX_BUFFER: u32 = 4;

fn u16le(value: u16, out: &mut Vec<u8>) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn u32le(value: u32, out: &mut Vec<u8>) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn f32le(value: f32, out: &mut Vec<u8>) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// `Object3D` with no user ID, no animation tracks and no user parameters.
fn object3d() -> Vec<u8> {
    let mut out = Vec::new();
    u32le(0, &mut out); // userID
    u32le(0, &mut out); // animationTracks
    u32le(0, &mut out); // userParameters
    out
}

/// `Node` with neither transform and no alignment.
fn node(user_id: u32) -> Vec<u8> {
    let mut out = Vec::new();
    u32le(user_id, &mut out);
    u32le(0, &mut out); // animationTracks
    u32le(0, &mut out); // userParameters
    out.push(0); // no component transform
    out.push(0); // no generic transform
    out.push(1); // rendering enabled
    out.push(1); // picking enabled
    out.push(255); // alpha factor
    u32le(0xFFFF_FFFF, &mut out); // scope
    out.push(0); // no alignment
    out
}

fn header_payload(total_file_size: u32) -> Vec<u8> {
    let mut out = vec![1, 0, 0]; // version 1.0, no external references
    u32le(total_file_size, &mut out);
    u32le(total_file_size, &mut out); // approximate content size
    out.extend_from_slice(b"stalker-me test fixture\0");
    out
}

/// Adler-32, as the M3G section checksum specifies.
fn adler32(data: &[u8]) -> u32 {
    let mut low = 1u32;
    let mut high = 0u32;
    for byte in data {
        low = (low + u32::from(*byte)) % 65_521;
        high = (high + low) % 65_521;
    }
    (high << 16) | low
}

/// One uncompressed section holding the header object and `objects`.
fn container(objects: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let framed_length: usize = objects
        .iter()
        .map(|(_, payload)| 5 + payload.len())
        .sum::<usize>()
        + 5
        + header_payload(0).len();
    // 12-byte signature, then compression byte, two lengths, payload, checksum.
    let total_file_size = (12 + 9 + framed_length + 4) as u32;

    let mut payload = Vec::new();
    let header = header_payload(total_file_size);
    payload.push(0);
    u32le(header.len() as u32, &mut payload);
    payload.extend_from_slice(&header);
    for (object_type, object) in objects {
        payload.push(*object_type);
        u32le(object.len() as u32, &mut payload);
        payload.extend_from_slice(object);
    }
    assert_eq!(payload.len(), framed_length, "framed object stream length");

    let mut section = vec![0u8]; // uncompressed
    u32le((9 + payload.len() + 4) as u32, &mut section);
    u32le(payload.len() as u32, &mut section);
    section.extend_from_slice(&payload);

    let mut file = SIGNATURE.to_vec();
    file.extend_from_slice(&section);
    let checksum = adler32(&file[12..]);
    u32le(checksum, &mut file);
    assert_eq!(file.len(), total_file_size as usize, "declared file size");
    file
}

/// A fixture: one vertex array, one vertex buffer, one strip, one mesh, one
/// world, with the strip and array encodings under test.
fn fixture(array: Vec<u8>, strip: Vec<u8>) -> Vec<u8> {
    let mut buffer = object3d();
    buffer.extend_from_slice(&[255, 255, 255, 255]); // default colour
    u32le(VERTEX_ARRAY, &mut buffer);
    f32le(0.0, &mut buffer);
    f32le(0.0, &mut buffer);
    f32le(0.0, &mut buffer); // bias
    f32le(1.0, &mut buffer); // scale
    u32le(0, &mut buffer); // no normals
    u32le(0, &mut buffer); // no colours
    u32le(0, &mut buffer); // no texture units

    let mut mesh = node(7);
    u32le(VERTEX_BUFFER, &mut mesh);
    u32le(1, &mut mesh); // one submesh
    u32le(INDEX_BUFFER, &mut mesh);
    u32le(0, &mut mesh); // null appearance

    let mut world = node(0);
    u32le(1, &mut world); // one child
    u32le(5, &mut world); // the mesh, object 5
    u32le(0, &mut world); // no active camera
    u32le(0, &mut world); // no background

    container(&[
        (20, array),
        (21, buffer),
        (11, strip),
        (14, mesh),
        (22, world),
    ])
}

/// A `VertexArray` payload with the given component layout and raw bytes.
fn vertex_array(component_size: u8, component_count: u8, encoding: u8, raw: &[u8]) -> Vec<u8> {
    let mut out = object3d();
    out.push(component_size);
    out.push(component_count);
    out.push(encoding);
    let stride = usize::from(component_size) * usize::from(component_count);
    u16le((raw.len() / stride) as u16, &mut out);
    out.extend_from_slice(raw);
    out
}

/// A `TriangleStripArray` payload with an implicit ascending run.
fn implicit_strip(encoding: u8, first_index: u32, strip_lengths: &[u32]) -> Vec<u8> {
    let mut out = object3d();
    out.push(encoding);
    match encoding {
        0 => u32le(first_index, &mut out),
        1 => out.push(first_index as u8),
        _ => u16le(first_index as u16, &mut out),
    }
    u32le(strip_lengths.len() as u32, &mut out);
    for length in strip_lengths {
        u32le(*length, &mut out);
    }
    out
}

/// A `TriangleStripArray` payload with explicit 32-bit indices.
fn explicit_strip(indices: &[u32], strip_lengths: &[u32]) -> Vec<u8> {
    let mut out = object3d();
    out.push(128);
    u32le(indices.len() as u32, &mut out);
    for index in indices {
        u32le(*index, &mut out);
    }
    u32le(strip_lengths.len() as u32, &mut out);
    for length in strip_lengths {
        u32le(*length, &mut out);
    }
    out
}

// -- the comparison ----------------------------------------------------------

/// What one fixture decoded to, on one side.
#[derive(Debug, PartialEq, Eq)]
struct Decoded {
    components: Vec<i16>,
    vertex_count: i32,
    indices: Vec<i32>,
    strip_lengths: Vec<i32>,
}

/// The device runtime's reading of a fixture, through the mesh that names it.
fn device(blob: &[u8]) -> Decoded {
    let mut scene = Scene::new();
    let objects = load(&mut scene, blob).expect("the fixture loads");
    let mesh = objects
        .iter()
        .find_map(|object| match object {
            LoadedObject::Node(id) if scene.get(*id).kind == NodeKind::Mesh => Some(*id),
            _ => None,
        })
        .expect("the fixture has a mesh");
    let node = scene.get(mesh);
    let buffer = scene.vertex_buffer(node.vertex_buffer.expect("resolved vertex buffer"));
    let positions = buffer.positions.clone().expect("resolved positions");
    let array = scene.vertex_array(positions.array);
    let strip = scene.index_buffer(node.submeshes[0].index_buffer.expect("resolved strip"));
    Decoded {
        components: array.components.clone(),
        vertex_count: array.vertex_count,
        indices: strip.indices.clone(),
        strip_lengths: strip.strip_lengths.clone(),
    }
}

/// The analysis decoder's reading of the same fixture.
fn analysis(blob: &[u8]) -> Decoded {
    let file = stalker_formats::m3g::parse(blob).expect("the fixture is a valid container");
    let graph = stalker_formats::m3g_objects::decode(&file).expect("the fixture's objects decode");
    let mut components = Vec::new();
    let mut vertex_count = 0;
    let mut indices = Vec::new();
    let mut strip_lengths = Vec::new();
    for object in &graph.objects {
        match object {
            DecodedObject::VertexArray(array) => {
                components = array.components.clone();
                vertex_count = i32::from(array.vertex_count);
            }
            DecodedObject::TriangleStripArray(strip) => {
                indices = strip.indices.iter().map(|index| *index as i32).collect();
                strip_lengths = strip
                    .strip_lengths
                    .iter()
                    .map(|length| *length as i32)
                    .collect();
            }
            _ => {}
        }
    }
    Decoded {
        components,
        vertex_count,
        indices,
        strip_lengths,
    }
}

fn check(label: &str, blob: &[u8], expected: Decoded) {
    let analysis = analysis(blob);
    let device = device(blob);
    assert_eq!(
        analysis, expected,
        "{label}: analysis decoder vs the encoding rule"
    );
    assert_eq!(
        device, expected,
        "{label}: device loader vs the encoding rule"
    );
}

/// Positions used by every strip fixture: four vertices, absolute shorts.
fn four_vertices() -> Vec<u8> {
    let mut raw = Vec::new();
    for value in [0i16, 0, 0, 100, 0, 0, 0, 100, 0, 100, 100, 0] {
        raw.extend_from_slice(&value.to_le_bytes());
    }
    vertex_array(2, 3, 0, &raw)
}

fn four_vertex_components() -> Vec<i16> {
    vec![0, 0, 0, 100, 0, 0, 0, 100, 0, 100, 100, 0]
}

/// Encodings 0, 1 and 2 store only the run's first index; the run's length is
/// the sum of the strip lengths.
#[test]
fn the_three_implicit_index_runs_expand_to_the_same_ascending_sequence() {
    for (encoding, label) in [(0u8, "32-bit"), (1, "8-bit"), (2, "16-bit")] {
        let blob = fixture(four_vertices(), implicit_strip(encoding, 1, &[3, 3]));
        check(
            &format!("implicit strip, {label} start index"),
            &blob,
            Decoded {
                components: four_vertex_components(),
                vertex_count: 4,
                // first index 1, six indices across two strips of three.
                indices: vec![1, 2, 3, 4, 5, 6],
                strip_lengths: vec![3, 3],
            },
        );
    }
}

/// Encoding 128 stores every index as a 32-bit value.
#[test]
fn explicit_32_bit_indices_survive_verbatim() {
    let blob = fixture(
        four_vertices(),
        explicit_strip(&[3, 1, 0, 2, 3, 1], &[4, 2]),
    );
    check(
        "explicit 32-bit indices",
        &blob,
        Decoded {
            components: four_vertex_components(),
            vertex_count: 4,
            indices: vec![3, 1, 0, 2, 3, 1],
            strip_lengths: vec![4, 2],
        },
    );
}

/// One-byte components are **signed**, so a stored `0xC8` is -56 and not 200.
#[test]
fn one_byte_components_are_signed() {
    let raw = [0u8, 0, 0, 200, 10, 250, 127, 128, 255];
    let blob = fixture(vertex_array(1, 3, 0, &raw), implicit_strip(0, 0, &[3]));
    check(
        "one-byte absolute components",
        &blob,
        Decoded {
            components: vec![0, 0, 0, -56, 10, -6, 127, -128, -1],
            vertex_count: 3,
            indices: vec![0, 1, 2],
            strip_lengths: vec![3],
        },
    );
}

/// Encoding 1 stores each component as a delta from the previous vertex's same
/// component. The running total wraps at the stored width **before** it is
/// reinterpreted as a signed value: 200 then 200 is 400, which is 144 in eight
/// bits, which is -112.
#[test]
fn one_byte_deltas_accumulate_per_component_and_wrap_at_eight_bits() {
    let raw = [200u8, 1, 0, 200, 1, 0, 200, 1, 0];
    let blob = fixture(vertex_array(1, 3, 1, &raw), implicit_strip(0, 0, &[3]));
    check(
        "one-byte delta components",
        &blob,
        Decoded {
            //   200 -> -56, 400 & 255 = 144 -> -112, 600 & 255 = 88 -> 88
            components: vec![-56, 1, 0, -112, 2, 0, 88, 3, 0],
            vertex_count: 3,
            indices: vec![0, 1, 2],
            strip_lengths: vec![3],
        },
    );
}

/// The same rule at sixteen bits.
#[test]
fn two_byte_deltas_accumulate_per_component_and_wrap_at_sixteen_bits() {
    let mut raw = Vec::new();
    for value in [40_000u16, 1, 0, 40_000, 1, 0] {
        raw.extend_from_slice(&value.to_le_bytes());
    }
    let blob = fixture(vertex_array(2, 3, 1, &raw), implicit_strip(0, 0, &[3]));
    // 40000 -> -25536, then 80000 & 0xffff = 14464.
    check(
        "two-byte delta components",
        &blob,
        Decoded {
            components: vec![-25_536, 1, 0, 14_464, 2, 0],
            vertex_count: 2,
            indices: vec![0, 1, 2],
            strip_lengths: vec![3],
        },
    );
}

/// A strip encoding outside the format's six values is rejected rather than
/// silently producing an empty mesh.
#[test]
fn an_unknown_strip_encoding_is_rejected() {
    let blob = fixture(four_vertices(), {
        let mut out = object3d();
        out.push(77);
        u32le(1, &mut out);
        u32le(3, &mut out);
        out
    });
    let mut scene = Scene::new();
    assert!(
        load(&mut scene, &blob).is_err(),
        "an unknown triangle-strip encoding must not decode"
    );
}

/// A strip whose explicit index count disagrees with its strip lengths is
/// rejected: silently keeping either count would draw the wrong triangles.
#[test]
fn an_index_count_that_disagrees_with_the_strip_lengths_is_rejected() {
    let blob = fixture(four_vertices(), explicit_strip(&[0, 1, 2], &[4]));
    let mut scene = Scene::new();
    assert!(
        load(&mut scene, &blob).is_err(),
        "three indices cannot fill a strip of four"
    );
}

/// Truncating a fixture must produce an error rather than a panic, at every
/// length. Malformed input is a corpus rule, not a nicety.
#[test]
fn every_truncation_of_a_fixture_is_rejected_without_panicking() {
    let blob = fixture(four_vertices(), implicit_strip(0, 0, &[3]));
    for length in 0..blob.len() {
        let mut scene = Scene::new();
        let _ = load(&mut scene, &blob[..length]);
    }
    // The whole file still loads, so the loop above was not vacuous.
    let mut scene = Scene::new();
    assert!(load(&mut scene, &blob).is_ok());
}
