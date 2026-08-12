//! Damaged input must be rejected, never panic.
//!
//! Adding writers meant retaining more structure in the parsed types, and some
//! of that structure is now indexed while decoding. These tests keep the
//! bounded-parsing guarantee honest by truncating and corrupting real corpus
//! blobs and requiring every parser to return rather than unwind.

fn sample(kind: &str) -> Vec<u8> {
    let database = rusqlite::Connection::open("../../_reference/resources.sqlite3").unwrap();
    database
        .query_row(
            "SELECT data FROM resources WHERE kind=?1 ORDER BY sha256 LIMIT 1",
            [kind],
            |row| row.get::<_, Vec<u8>>(0),
        )
        .unwrap()
}

/// Every truncation for a short blob, a stride for a long one, so the suite
/// stays fast without only testing the head of the file.
fn truncations(length: usize) -> Vec<usize> {
    let step = (length / 512).max(1);
    (0..length).step_by(step).chain([length]).collect()
}

fn each_damaged(kind: &str, mut parse: impl FnMut(&[u8])) {
    let blob = sample(kind);
    for length in truncations(blob.len()) {
        parse(&blob[..length]);
    }
    for offset in truncations(blob.len()) {
        if offset >= blob.len() {
            continue;
        }
        let mut damaged = blob.clone();
        damaged[offset] ^= 0xff;
        parse(&damaged);
    }
}

#[test]
fn z1_rejects_damage_without_panicking() {
    each_damaged("custom/z1", |data| {
        if let Ok(mesh) = stalker_formats::z1::parse(data) {
            stalker_formats::z1::write(&mesh);
        }
    });
}

#[test]
fn object_table_rejects_damage_without_panicking() {
    each_damaged("custom/objects", |data| {
        if let Ok(table) = stalker_formats::objects::parse(data) {
            stalker_formats::objects::write(&table);
        }
    });
}

#[test]
fn level_rejects_damage_without_panicking() {
    each_damaged("custom/level", |data| {
        if let Ok(level) = stalker_formats::level::parse(data) {
            stalker_formats::level::write(&level);
        }
    });
}

#[test]
fn g2d_rejects_damage_without_panicking() {
    each_damaged("custom/g2d", |data| {
        if let Ok(pack) = stalker_formats::g2d::parse(data) {
            stalker_formats::g2d::write(&pack);
        }
    });
}

#[test]
fn data_pack_rejects_damage_without_panicking() {
    each_damaged("custom/data", |data| {
        if let Ok(pack) = stalker_formats::data_pack::parse(data) {
            stalker_formats::data_pack::write(&pack);
        }
    });
}

#[test]
fn mascot_model_rejects_damage_without_panicking() {
    each_damaged("model/mascot-mbac", |data| {
        if let Ok(model) = stalker_formats::mascot::parse_model(data) {
            stalker_formats::mascot::write_model(&model);
        }
    });
}

#[test]
fn mascot_action_table_rejects_damage_without_panicking() {
    each_damaged("animation/mascot-mtra", |data| {
        if let Ok(table) = stalker_formats::mascot::parse_action_table(data) {
            stalker_formats::mascot::write_action_table(&table);
        }
    });
}

#[test]
fn bitmap_rejects_damage_without_panicking() {
    each_damaged("image/bmp", |data| {
        if let Ok(bitmap) = stalker_formats::mascot::parse_bitmap(data) {
            let _ = bitmap.to_texture();
            stalker_formats::mascot::write_bitmap(&bitmap);
        }
    });
}

#[test]
fn smaf_rejects_damage_without_panicking() {
    each_damaged("audio/mmf", |data| {
        if let Ok(file) = stalker_formats::smaf::parse(data) {
            stalker_formats::smaf::write(&file);
            let _ = file.to_approximate_smf();
        }
    });
}

#[test]
fn m3g_rejects_damage_without_panicking() {
    each_damaged("model/m3g", |data| {
        if let Ok(file) = stalker_formats::m3g::parse(data) {
            stalker_formats::m3g::write(&file);
            if let Ok(graph) = stalker_formats::m3g_objects::decode(&file) {
                for object in &graph.objects {
                    stalker_formats::m3g_objects::encode(object);
                }
            }
        }
    });
}

/// A decoded bitmap built by hand, rather than parsed, must still not index out
/// of bounds.
#[test]
fn hand_built_bitmap_reports_inconsistent_planes() {
    let bitmap = stalker_formats::mascot::IndexedBitmap {
        declared_file_size: 0,
        reserved: 0,
        raster_offset: 0,
        dib_size: 40,
        width: 8,
        height: 8,
        planes: 1,
        bits_per_pixel: 8,
        compression: 0,
        image_size: 0,
        x_pixels_per_meter: 0,
        y_pixels_per_meter: 0,
        colors_used: 2,
        important_colors: 0,
        palette: Vec::new(),
        gap: Vec::new(),
        raster: Vec::new(),
        trailing: Vec::new(),
    };
    assert!(bitmap.to_texture().is_err());
    stalker_formats::mascot::write_bitmap(&bitmap);
}
