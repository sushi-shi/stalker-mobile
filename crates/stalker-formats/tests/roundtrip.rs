//! Byte-exact re-encoding of every unique blob the catalog holds for a format
//! `stalker-formats` parses.
//!
//! `write(parse(blob)) == blob` is a much stronger claim than "it parses": a
//! parser that quietly discards a field, a padding bit, or a redundant length
//! still parses, but it cannot reproduce the file. Every assertion here is over
//! the complete set of unique blobs selected from `_reference/resources.sqlite3`
//! by SHA-256, not over a hand-picked fixture.

use std::collections::BTreeSet;
use std::fmt::Write as _;

fn blobs(kind: &str) -> Vec<(String, Vec<u8>)> {
    let database = rusqlite::Connection::open("../../_reference/resources.sqlite3").unwrap();
    let mut statement = database
        .prepare("SELECT sha256, data FROM resources WHERE kind=?1 ORDER BY sha256")
        .unwrap();
    let rows = statement
        .query_map([kind], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert!(!rows.is_empty(), "catalog has no {kind} resources");
    rows
}

/// Names every catalog kind and how many unique blobs it holds, split into the
/// kinds `stalker-formats` re-encodes and the kinds it deliberately does not
/// parse. A new resource kind, or a change in a count, has to be accounted for
/// here before the round-trip claim can be restated.
#[test]
fn the_round_trip_claim_covers_every_format_this_crate_parses() {
    let database = rusqlite::Connection::open("../../_reference/resources.sqlite3").unwrap();
    let mut statement = database
        .prepare("SELECT kind, COUNT(*) FROM resources GROUP BY kind ORDER BY kind")
        .unwrap();
    let counts = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? as usize))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();

    let covered = [
        ("animation/mascot-mtra", 3),
        ("audio/mmf", 3),
        ("custom/data", 37),
        ("custom/g2d", 10),
        ("custom/level", 34),
        ("custom/objects", 2),
        ("custom/z1", 63),
        ("image/bmp", 6),
        ("model/m3g", 3),
        ("model/mascot-mbac", 164),
    ];
    // Third-party container formats with no parser in this crate. `image/png`
    // is ordinary PNG, not the reduced packed form `g2d` and `d` embed.
    let unparsed = [
        ("audio/amr", 5),
        ("audio/midi", 21),
        ("image/png", 254),
        ("metadata/manifest", 10),
        ("unknown/extensionless", 1),
    ];

    let mut expected = covered
        .iter()
        .chain(&unparsed)
        .map(|(kind, count)| ((*kind).to_string(), *count))
        .collect::<Vec<_>>();
    expected.sort();
    assert_eq!(counts, expected, "catalog kinds or counts moved");
    assert_eq!(
        counts.iter().map(|(_, count)| count).sum::<usize>(),
        616,
        "unique blob total"
    );
    assert_eq!(
        covered.iter().map(|(_, count)| count).sum::<usize>(),
        325,
        "blobs the round-trip suite re-encodes"
    );
}

/// Describes the first divergence and the size change, so a regression report
/// names an offset instead of "vectors differ".
fn delta(original: &[u8], written: &[u8]) -> String {
    let mut report = String::new();
    writeln!(
        report,
        "original {} bytes, rewritten {} bytes",
        original.len(),
        written.len()
    )
    .unwrap();
    match original
        .iter()
        .zip(written)
        .position(|(left, right)| left != right)
    {
        Some(offset) => {
            let end = (offset + 16).min(original.len().min(written.len()));
            writeln!(
                report,
                "first difference at 0x{offset:x}: original {:02x?} rewritten {:02x?}",
                &original[offset..end],
                &written[offset..end]
            )
            .unwrap();
        }
        None => writeln!(report, "shared prefix identical; lengths differ").unwrap(),
    }
    report
}

fn assert_identical(label: &str, sha256: &str, original: &[u8], written: &[u8]) {
    assert!(
        original == written,
        "{label} {sha256} did not round-trip\n{}",
        delta(original, written)
    );
}

#[test]
fn every_unique_z1_mesh_round_trips_byte_exactly() {
    let blobs = blobs("custom/z1");
    assert_eq!(blobs.len(), 63);
    for (sha256, blob) in &blobs {
        let mesh = stalker_formats::z1::parse(blob).unwrap();
        assert_identical("z1", sha256, blob, &stalker_formats::z1::write(&mesh));
    }
}

#[test]
fn every_unique_object_table_round_trips_byte_exactly() {
    let blobs = blobs("custom/objects");
    assert_eq!(blobs.len(), 2);
    for (sha256, blob) in &blobs {
        let table = stalker_formats::objects::parse(blob).unwrap();
        assert_identical(
            "objects",
            sha256,
            blob,
            &stalker_formats::objects::write(&table),
        );
    }
}

#[test]
fn every_unique_level_round_trips_byte_exactly() {
    let blobs = blobs("custom/level");
    assert_eq!(blobs.len(), 34);
    for (sha256, blob) in &blobs {
        let level = stalker_formats::level::parse(blob).unwrap();
        assert_identical(
            "level",
            sha256,
            blob,
            &stalker_formats::level::write(&level),
        );
    }
}

#[test]
fn every_unique_g2d_pack_round_trips_byte_exactly() {
    let blobs = blobs("custom/g2d");
    assert_eq!(blobs.len(), 10);
    let mut packed_images = 0usize;
    for (sha256, blob) in &blobs {
        let pack = stalker_formats::g2d::parse(blob).unwrap();
        packed_images += pack.images.len();
        assert_identical("g2d", sha256, blob, &stalker_formats::g2d::write(&pack));
    }
    // The packed-PNG chunk table is only reachable through `g2d` and `d`, so
    // its coverage is stated here rather than as a separate resource kind.
    assert!(packed_images >= 10, "{packed_images} packed images");
}

#[test]
fn every_unique_data_pack_round_trips_byte_exactly() {
    let blobs = blobs("custom/data");
    assert_eq!(blobs.len(), 37);
    let mut font_counts = BTreeSet::new();
    for (sha256, blob) in &blobs {
        let pack = stalker_formats::data_pack::parse(blob).unwrap();
        font_counts.insert(pack.fonts.len());
        assert_identical(
            "data pack",
            sha256,
            blob,
            &stalker_formats::data_pack::write(&pack),
        );
    }
    // Both known layouts must be exercised: the two-font default and the
    // Motorola L6 single-font branch.
    assert_eq!(font_counts, BTreeSet::from([1, 2]));
}

#[test]
fn every_unique_mascot_model_round_trips_byte_exactly() {
    let blobs = blobs("model/mascot-mbac");
    assert_eq!(blobs.len(), 164);
    let mut padding = BTreeSet::new();
    let mut chunk_widths = BTreeSet::new();
    let mut axis_codes = 0usize;
    for (sha256, blob) in &blobs {
        let model = stalker_formats::mascot::parse_model(blob).unwrap();
        padding.insert((
            model.vertex_padding,
            model.normal_padding,
            model.polygon_padding,
        ));
        for chunk in &model.vertex_chunks {
            chunk_widths.insert(chunk.component_bits);
        }
        axis_codes += model
            .normal_codes
            .iter()
            .filter(|code| matches!(code, stalker_formats::mascot::NormalCode::Axis(_)))
            .count();
        assert_identical(
            "MBAC",
            sha256,
            blob,
            &stalker_formats::mascot::write_model(&model),
        );
    }
    // Every packed block ends on a zero-filled partial byte in this corpus, but
    // the value is read back from the file rather than assumed.
    assert_eq!(padding, BTreeSet::from([(0, 0, 0)]));
    assert!(!chunk_widths.is_empty());
    assert!(
        axis_codes > 0,
        "no axis normal escapes seen; the ambiguity guard would be untested"
    );
}

#[test]
fn every_unique_mascot_action_table_round_trips_byte_exactly() {
    let blobs = blobs("animation/mascot-mtra");
    assert_eq!(blobs.len(), 3);
    for (sha256, blob) in &blobs {
        let table = stalker_formats::mascot::parse_action_table(blob).unwrap();
        assert_identical(
            "MTRA",
            sha256,
            blob,
            &stalker_formats::mascot::write_action_table(&table),
        );
    }
}

#[test]
fn every_unique_indexed_bitmap_round_trips_byte_exactly() {
    let blobs = blobs("image/bmp");
    assert_eq!(blobs.len(), 6);
    let mut trailing = BTreeSet::new();
    for (sha256, blob) in &blobs {
        let bitmap = stalker_formats::mascot::parse_bitmap(blob).unwrap();
        trailing.insert(bitmap.trailing.clone());
        assert_identical(
            "BMP",
            sha256,
            blob,
            &stalker_formats::mascot::write_bitmap(&bitmap),
        );
        // The decoded texture stays the public view; it is derived from the
        // structural form rather than parsed separately.
        assert_eq!(
            bitmap.to_texture().unwrap(),
            stalker_formats::mascot::parse_texture(blob).unwrap()
        );
    }
    assert_eq!(trailing.len(), 1, "trailing bytes differ across atlases");
    assert_eq!(
        trailing.into_iter().next().unwrap().len(),
        2,
        "every Mascot atlas stores two bytes after its raster"
    );
}

#[test]
fn every_unique_smaf_file_round_trips_byte_exactly() {
    let blobs = blobs("audio/mmf");
    assert_eq!(blobs.len(), 3);
    for (sha256, blob) in &blobs {
        let file = stalker_formats::smaf::parse(blob).unwrap();
        for track in &file.tracks {
            // The re-encode path depends on there being one setup and one
            // sequence chunk per track; anything else falls back to raw bytes
            // and would prove nothing.
            for id in [b"Mtsu", b"Mtsq"] {
                assert!(
                    track
                        .subchunks
                        .iter()
                        .filter(|chunk| &chunk.id == id)
                        .count()
                        <= 1,
                    "{sha256} track {} repeats {}",
                    track.number,
                    String::from_utf8_lossy(id)
                );
            }
            assert!(
                track.subchunks.iter().any(|chunk| &chunk.id == b"Mtsq"),
                "{sha256} track {} has no sequence to re-encode",
                track.number
            );
        }
        let written = stalker_formats::smaf::write(&file);
        assert_identical("SMAF", sha256, blob, &written);
        // The writer recomputes the CRC, so a byte-exact result also proves the
        // stored value is the one the payload implies.
        assert_eq!(
            stalker_formats::smaf::crc16(&blob[..blob.len() - file.trailer.len() - 2]),
            file.stored_crc16,
            "{sha256} CRC"
        );
    }
}

#[test]
fn every_unique_m3g_container_round_trips_byte_exactly() {
    let blobs = blobs("model/m3g");
    assert_eq!(blobs.len(), 3);
    let mut compressions = BTreeSet::new();
    let mut raw_types = BTreeSet::new();
    let mut object_total = 0usize;
    for (sha256, blob) in &blobs {
        let file = stalker_formats::m3g::parse(blob).unwrap();

        // 1. Container level. Deflate is not canonical, so the stored payload
        //    is preserved verbatim; the declared lengths and Adler-32 trailer
        //    are still re-derived and checked against the file's own values.
        assert_identical("M3G", sha256, blob, &stalker_formats::m3g::write(&file));
        for section in &file.sections {
            compressions.insert(section.compression);
            assert_eq!(
                section.total_length as usize,
                13 + section.compressed_payload.len(),
                "{sha256} section length at 0x{:x}",
                section.file_offset
            );
            let mut checked = Vec::with_capacity(section.total_length as usize - 4);
            checked.push(match section.compression {
                stalker_formats::m3g::Compression::Uncompressed => 0,
                stalker_formats::m3g::Compression::Zlib => 1,
            });
            checked.extend_from_slice(&section.total_length.to_le_bytes());
            checked.extend_from_slice(&section.uncompressed_length.to_le_bytes());
            checked.extend_from_slice(&section.compressed_payload);
            assert_eq!(
                stalker_formats::m3g::section_checksum(&checked),
                section.stored_checksum,
                "{sha256} Adler-32 at 0x{:x}",
                section.file_offset
            );

            // 2. Uncompressed payload level. This is where object framing is
            //    actually proved, because it is reconstructed from the parsed
            //    object list rather than copied.
            let uncompressed = section.uncompressed_payload().unwrap();
            assert_eq!(
                uncompressed.len(),
                section.uncompressed_length as usize,
                "{sha256} declared uncompressed length"
            );
            assert_identical(
                "M3G section payload",
                sha256,
                &uncompressed,
                &section.write_objects(),
            );
        }

        // 3. Object level. Every payload is rebuilt from its decoded form.
        let graph = stalker_formats::m3g_objects::decode(&file).unwrap();
        let payloads = file
            .sections
            .iter()
            .flat_map(|section| &section.objects)
            .collect::<Vec<_>>();
        assert_eq!(graph.objects.len(), payloads.len());
        object_total += payloads.len();
        for (index, (decoded, object)) in graph.objects.iter().zip(payloads).enumerate() {
            if let stalker_formats::m3g_objects::DecodedObject::Raw(object_type, _) = decoded {
                raw_types.insert(*object_type);
            }
            assert_identical(
                &format!("M3G object {index} ({})", object.object_type.name()),
                sha256,
                &object.payload,
                &stalker_formats::m3g_objects::encode(decoded),
            );
        }
    }
    assert_eq!(
        compressions,
        BTreeSet::from([
            stalker_formats::m3g::Compression::Uncompressed,
            stalker_formats::m3g::Compression::Zlib,
        ]),
        "both section compression schemes must be exercised"
    );
    assert_eq!(
        raw_types,
        BTreeSet::from([
            stalker_formats::m3g::ObjectType::Background,
            stalker_formats::m3g::ObjectType::Camera,
        ]),
        "undecoded object types must keep their payloads"
    );
    assert_eq!(object_total, 284);
}

/// A round trip proves nothing if the writer could be `|blob| blob.to_vec()`.
/// Each case below perturbs one parsed field and requires the output to move,
/// including fields that carry no semantic name yet.
mod defect_injection {
    use super::blobs;

    #[test]
    fn z1_writer_depends_on_every_parsed_run() {
        let (_, blob) = blobs("custom/z1").remove(0);
        let mesh = stalker_formats::z1::parse(&blob).unwrap();
        assert_eq!(stalker_formats::z1::write(&mesh), blob);

        let mut damaged = mesh.clone();
        damaged.header ^= 1;
        assert_ne!(stalker_formats::z1::write(&damaged), blob);

        let mut damaged = mesh.clone();
        damaged.texcoord_scale ^= 1;
        assert_ne!(stalker_formats::z1::write(&damaged), blob);

        let mut damaged = mesh.clone();
        damaged.triangles.pop();
        assert_ne!(stalker_formats::z1::write(&damaged), blob);

        let mut damaged = mesh;
        damaged.materials[0].flags ^= 1;
        assert_ne!(stalker_formats::z1::write(&damaged), blob);
    }

    #[test]
    fn level_writer_depends_on_unnamed_fields() {
        let (_, blob) = blobs("custom/level").remove(0);
        let level = stalker_formats::level::parse(&blob).unwrap();
        assert_eq!(stalker_formats::level::write(&level), blob);

        let mut damaged = level.clone();
        damaged.header.field_a_1_based ^= 1;
        assert_ne!(stalker_formats::level::write(&damaged), blob);

        let mut damaged = level.clone();
        damaged.sections[0].header.raw_i32_5_to_7[2] ^= 1;
        assert_ne!(stalker_formats::level::write(&damaged), blob);

        let mut damaged = level;
        damaged.sections[0].indices.push(0);
        assert_ne!(stalker_formats::level::write(&damaged), blob);
    }

    #[test]
    fn mascot_model_writer_depends_on_the_packed_encoding() {
        let (_, blob) = blobs("model/mascot-mbac").remove(0);
        let model = stalker_formats::mascot::parse_model(&blob).unwrap();
        assert_eq!(stalker_formats::mascot::write_model(&model), blob);

        let mut damaged = model.clone();
        damaged.vertices[0][0] ^= 1;
        assert_ne!(stalker_formats::mascot::write_model(&damaged), blob);

        // The chunk layout is retained state, not a derived value: changing it
        // alone must change the bytes.
        let mut damaged = model.clone();
        damaged.vertex_chunks[0].component_bits = 16;
        assert_ne!(stalker_formats::mascot::write_model(&damaged), blob);

        let mut damaged = model.clone();
        damaged.normal_codes[0] = stalker_formats::mascot::NormalCode::Axis(0);
        assert_ne!(stalker_formats::mascot::write_model(&damaged), blob);

        let mut damaged = model.clone();
        damaged.polygon_padding = 1;
        assert_ne!(stalker_formats::mascot::write_model(&damaged), blob);

        let mut damaged = model.clone();
        damaged.footer[19] ^= 1;
        assert_ne!(stalker_formats::mascot::write_model(&damaged), blob);

        let mut damaged = model;
        if let Some(bits) = damaged.textured_polygon_bits.as_mut() {
            bits.texcoord += 1;
            assert_ne!(stalker_formats::mascot::write_model(&damaged), blob);
        }
    }

    #[test]
    fn bitmap_writer_depends_on_the_palette_and_trailer() {
        let (_, blob) = blobs("image/bmp").remove(0);
        let bitmap = stalker_formats::mascot::parse_bitmap(&blob).unwrap();
        assert_eq!(stalker_formats::mascot::write_bitmap(&bitmap), blob);

        let mut damaged = bitmap.clone();
        damaged.palette[7] ^= 1;
        assert_ne!(stalker_formats::mascot::write_bitmap(&damaged), blob);

        let mut damaged = bitmap.clone();
        damaged.trailing[0] ^= 1;
        assert_ne!(stalker_formats::mascot::write_bitmap(&damaged), blob);

        let mut damaged = bitmap;
        damaged.important_colors ^= 1;
        assert_ne!(stalker_formats::mascot::write_bitmap(&damaged), blob);
    }

    #[test]
    fn smaf_writer_depends_on_decoded_events() {
        let (_, blob) = blobs("audio/mmf").remove(0);
        let file = stalker_formats::smaf::parse(&blob).unwrap();
        assert_eq!(stalker_formats::smaf::write(&file), blob);

        let mut damaged = file.clone();
        damaged.tracks[0].events[0].delta += 1;
        assert_ne!(stalker_formats::smaf::write(&damaged), blob);

        let mut damaged = file.clone();
        damaged.tracks[0].events.pop();
        assert_ne!(stalker_formats::smaf::write(&damaged), blob);

        let mut damaged = file.clone();
        damaged.tracks[0].channel_status[0] ^= 1;
        assert_ne!(stalker_formats::smaf::write(&damaged), blob);

        let mut damaged = file;
        damaged.trailer[0] ^= 1;
        assert_ne!(stalker_formats::smaf::write(&damaged), blob);
    }

    #[test]
    fn m3g_writers_depend_on_decoded_objects() {
        let (_, blob) = blobs("model/m3g").remove(0);
        let file = stalker_formats::m3g::parse(&blob).unwrap();
        assert_eq!(stalker_formats::m3g::write(&file), blob);

        let mut damaged = file.clone();
        damaged.sections[0].stored_checksum ^= 1;
        assert_ne!(stalker_formats::m3g::write(&damaged), blob);

        let graph = stalker_formats::m3g_objects::decode(&file).unwrap();
        let payloads = file
            .sections
            .iter()
            .flat_map(|section| &section.objects)
            .collect::<Vec<_>>();
        let mut checked = 0usize;
        for (decoded, object) in graph.objects.iter().zip(&payloads) {
            let mut damaged = decoded.clone();
            let moved = match &mut damaged {
                stalker_formats::m3g_objects::DecodedObject::Header(header) => {
                    header.approximate_content_size ^= 1;
                    true
                }
                stalker_formats::m3g_objects::DecodedObject::VertexArray(array) => {
                    array.components[0] ^= 1;
                    true
                }
                stalker_formats::m3g_objects::DecodedObject::TriangleStripArray(strip) => {
                    strip.strip_lengths[0] ^= 1;
                    true
                }
                stalker_formats::m3g_objects::DecodedObject::KeyframeSequence(sequence) => {
                    sequence.keyframes[0].time ^= 1;
                    true
                }
                stalker_formats::m3g_objects::DecodedObject::Raw(_, payload) => {
                    payload[0] ^= 1;
                    true
                }
                _ => false,
            };
            if moved {
                checked += 1;
                assert_ne!(
                    stalker_formats::m3g_objects::encode(&damaged),
                    object.payload
                );
            }
        }
        assert!(
            checked > 10,
            "only {checked} object encoders were perturbed"
        );
    }
}
