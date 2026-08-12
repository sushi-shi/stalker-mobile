//! The ported 2D layer, drawn to real pixels from the player's own archive.
//!
//! The chain here is: the JAR's `/d` pack -> the transliterated `BitmapFont`
//! loader -> the recorded draw-call list that the retail-vs-candidate oracle
//! proves equal to the recovered Java -> `replay` -> the software `Graphics`
//! rasteriser -> pixels.
//!
//! Nothing is stubbed and nothing is hand-fed. If this passes, the game's own
//! text rendering reaches a surface.

use std::path::Path;

use stalker_game_xlat::{bitmap_font, resource_manager, Game};
use stalker_jvm::DataInputStream;
use stalker_linux::replay::{replay, ImageRef, ReplayReport};
use stalker_me::lcdui::{Framebuffer, Graphics, ImageId, ImageStore};
use stalker_platform::{JarResourceSource, ResourceSource};

const CANVAS_WIDTH: i32 = 176;
const CANVAS_HEIGHT: i32 = 208;

fn archive() -> Option<JarResourceSource> {
    let path = Path::new("../../../_originals/Stalker_ru_nokn70.jar");
    JarResourceSource::open(path).ok()
}

/// Loads both fonts and the text table exactly as the game's boot path does.
fn load_fonts(source: &JarResourceSource) -> Game {
    let pack = source.open("/d").expect("the archive has a /d data pack");
    let mut game = Game::new();
    game.resource_manager = resource_manager::ResourceManagerState::new();
    let mut input = DataInputStream::new(pack);
    bitmap_font::load_font(&mut game.bitmap_font, &mut input, 0).expect("font 0 loads");
    bitmap_font::load_font(&mut game.bitmap_font, &mut input, 1).expect("font 1 loads");
    bitmap_font::load_text_table(&mut game.bitmap_font, &mut input).expect("the text table loads");
    game
}

/// Decodes each font atlas into the image store, keyed the way the recorded
/// calls name it.
///
/// **Not by byte length.** Both N70 atlases are 491 bytes, so a length key made
/// font 1's grey glyphs resolve to font 0's orange image; the key is the same
/// content-derived label `Image.createImage(byte[], 0, length)` records.
fn atlas_store(game: &Game) -> (ImageStore, Vec<(String, ImageId)>) {
    let mut images = ImageStore::new();
    let mut keys = Vec::new();
    for atlas in game.bitmap_font.font_atlas_png.iter() {
        let Some(bytes) = atlas else { continue };
        let id = images
            .create_from_byte_array(bytes)
            .expect("the reconstructed atlas is a decodable PNG");
        keys.push((stalker_me::lcdui::byte_array_label(bytes), id));
    }
    (images, keys)
}

/// Resolves a recorded reference against [`atlas_store`]'s keys.
fn atlas_resolver(keys: &[(String, ImageId)]) -> impl Fn(&ImageRef) -> Option<ImageId> + '_ {
    move |image: &ImageRef| match image {
        ImageRef::Bytes { .. } => {
            let label = image.label();
            keys.iter()
                .find(|(candidate, _)| *candidate == label)
                .map(|(_, id)| *id)
        }
        _ => None,
    }
}

/// Every glyph the game can draw reaches the surface, and every call in the
/// list is understood.
///
/// The second half is the load-bearing assertion: replaying a recorded string
/// list is only sound if an unknown verb is loud. A silently skipped call
/// would be a missing element on screen that no test could see.
#[test]
fn every_text_record_draws_and_every_call_is_understood() {
    let Some(source) = archive() else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    let game = load_fonts(&source);
    let (images, keys) = atlas_store(&game);
    assert_eq!(keys.len(), 2, "both font atlases decoded");
    // Both are 491 bytes; the recorded name has to tell them apart or every
    // font-1 glyph is drawn from font 0's orange palette.
    assert_ne!(keys[0].0, keys[1].0, "and are named apart");
    assert_ne!(keys[0].1, keys[1].1, "as two separate images");

    let resolve = atlas_resolver(&keys);

    let record_count = bitmap_font::text_record_count(&game.bitmap_font);
    assert!(record_count > 0, "the text table has records");

    let mut surface = Framebuffer::new(CANVAS_WIDTH, CANVAS_HEIGHT);
    let mut total = ReplayReport::default();
    let mut drawn_records = 0;

    for font_index in 0..2i32 {
        for text_id in 0..record_count {
            let mut calls = Vec::new();
            bitmap_font::draw_text(
                &game.bitmap_font,
                &mut calls,
                font_index,
                text_id,
                4,
                (text_id % 12) * 16,
                0,
            )
            .unwrap();
            if calls.is_empty() {
                continue;
            }
            drawn_records += 1;
            let report = {
                let mut graphics = Graphics::new(&mut surface);
                replay(&mut graphics, &images, &resolve, &calls)
            };
            total.executed += report.executed;
            total.unrecognised.extend(report.unrecognised);
            total.malformed.extend(report.malformed);
            total.deferred.extend(report.deferred);
            for image in report.unresolved_images {
                if !total.unresolved_images.contains(&image) {
                    total.unresolved_images.push(image);
                }
            }
        }
    }

    assert!(
        total.unrecognised.is_empty(),
        "the game layer emits calls the host silently drops: {:?}",
        &total.unrecognised[..total.unrecognised.len().min(5)]
    );
    assert!(
        total.malformed.is_empty(),
        "recorded calls the host could not parse: {:?}",
        &total.malformed[..total.malformed.len().min(5)]
    );
    assert!(
        total.unresolved_images.is_empty(),
        "font atlases the resolver could not supply: {:?}",
        total.unresolved_images
    );
    assert!(drawn_records > 100, "only {drawn_records} records drew");
    assert!(total.executed > 1000, "only {} calls ran", total.executed);

    let painted = surface.painted_pixels();
    assert!(painted > 0, "the glyphs reached the surface");
    eprintln!(
        "{drawn_records} records, {} calls, {painted} pixels painted",
        total.executed
    );
}

/// The same text drawn twice is the same pixels: the 2D path is deterministic,
/// which is what makes a whole-frame golden possible later.
#[test]
fn text_rendering_is_reproducible() {
    let Some(source) = archive() else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    let game = load_fonts(&source);
    let (images, keys) = atlas_store(&game);
    let resolve = atlas_resolver(&keys);

    let render_once = |font_index: i32| {
        let mut surface = Framebuffer::new(CANVAS_WIDTH, CANVAS_HEIGHT);
        for text_id in 0..40 {
            let mut calls = Vec::new();
            bitmap_font::draw_text(
                &game.bitmap_font,
                &mut calls,
                font_index,
                text_id,
                4,
                text_id * 5,
                0,
            )
            .unwrap();
            let mut graphics = Graphics::new(&mut surface);
            replay(&mut graphics, &images, &resolve, &calls);
        }
        surface
    };

    let first = render_once(0);
    let second = render_once(0);
    assert_eq!(first.fnv1a64(), second.fnv1a64());
    assert!(first.painted_pixels() > 0, "something was actually drawn");

    // **The 2D pixel baseline.** Everything above this line proves the
    // rasteriser is *deterministic*, which is not the same as correct: a
    // gutted `Graphics` would be deterministically blank and still pass.
    //
    // The draw calls that produce this frame are compared against the
    // recovered Java field for field by the oracle, so what is unverified is
    // only the last step -- turning those calls into pixels. Nothing else in
    // the tree checks it: the five `_reference/render-snapshots/` baselines are
    // all 3D `stalker-render` output and never touch `lcdui::Graphics`.
    //
    // Regenerate deliberately, after looking at the frame, with
    // `--dump-frame`; do not update it to make a change pass.
    assert_eq!(
        first.fnv1a64(),
        0xfdd7_e00f_41dc_8af9,
        "the 2D rasteriser's output changed; render it and look before updating"
    );
    assert_eq!(
        first.painted_pixels(),
        4248,
        "the painted-pixel count changed, so coverage moved rather than colour"
    );

    // **The font-1 baseline.** The same records through the second atlas, which
    // is the grey one. Both atlases are 491 bytes, so while the recorded name
    // was `bytes:491` this frame was byte-identical to the font-0 one above --
    // every glyph came from the orange palette. The coverage is the same (same
    // glyph table, same positions) and only the colour differs, which is
    // exactly what the two assertions below separate.
    let grey = render_once(1);
    assert_eq!(grey.painted_pixels(), first.painted_pixels(), "same glyphs");
    assert_ne!(
        grey.fnv1a64(),
        first.fnv1a64(),
        "font 1 is drawn from font 0's atlas again"
    );
    assert_eq!(
        grey.fnv1a64(),
        0x51a1_578c_82da_fb25,
        "the grey font's output changed; render it and look before updating"
    );
    // Every pixel it paints is grey: the atlas has an unsaturated palette, so a
    // resolver that handed back font 0's image would fail here even if the
    // digest above were somehow updated to match.
    let coloured = grey
        .pixels
        .iter()
        .filter(|pixel| **pixel != 0xFF00_0000)
        .filter(|pixel| {
            let [red, green, blue] = [16u32, 8, 0].map(|shift| (**pixel >> shift) & 0xFF);
            !(red == green && green == blue)
        })
        .count();
    assert_eq!(coloured, 0, "{coloured} of font 1's pixels are not grey");
}

/// Glyphs land where the anchor says, so a reversed axis or a dropped
/// translate would fail here rather than looking merely odd on screen.
#[test]
fn text_lands_where_the_anchor_puts_it() {
    let Some(source) = archive() else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    let game = load_fonts(&source);
    let (images, keys) = atlas_store(&game);
    let resolve = atlas_resolver(&keys);

    // A record with visible glyphs, found rather than assumed.
    let record_count = bitmap_font::text_record_count(&game.bitmap_font);
    let mut chosen = None;
    for text_id in 0..record_count {
        let mut calls = Vec::new();
        bitmap_font::draw_text(&game.bitmap_font, &mut calls, 0, text_id, 0, 0, 0).unwrap();
        if calls.len() >= 4 {
            chosen = Some(text_id);
            break;
        }
    }
    let text_id = chosen.expect("some record draws several glyphs");

    let bounds = |x: i32, y: i32| -> (i32, i32) {
        let mut surface = Framebuffer::new(CANVAS_WIDTH, CANVAS_HEIGHT);
        let mut calls = Vec::new();
        bitmap_font::draw_text(&game.bitmap_font, &mut calls, 0, text_id, x, y, 0).unwrap();
        {
            let mut graphics = Graphics::new(&mut surface);
            replay(&mut graphics, &images, &resolve, &calls);
        }
        let mut left = CANVAS_WIDTH;
        let mut top = CANVAS_HEIGHT;
        for row in 0..CANVAS_HEIGHT {
            for column in 0..CANVAS_WIDTH {
                let index = (row * CANVAS_WIDTH + column) as usize;
                if surface.pixels[index] != 0xFF00_0000 {
                    left = left.min(column);
                    top = top.min(row);
                }
            }
        }
        (left, top)
    };

    let (left_a, top_a) = bounds(10, 20);
    assert!(left_a < CANVAS_WIDTH, "the text drew something");
    let (left_b, top_b) = bounds(30, 60);
    assert_eq!(
        (left_b - left_a, top_b - top_a),
        (20, 40),
        "moving the origin moves the glyphs by the same amount"
    );
}
