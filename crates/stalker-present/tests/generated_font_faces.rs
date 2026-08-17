//! The safety gate on the generated font faces.
//!
//! `stalker-content` cuts a whole new font resource per language, the
//! recovered ones included. The property that makes that safe rather than
//! reckless is this: the generated Russian, English and Czech faces draw every
//! recovered text slot pixel for pixel like the recovered face they replace.
//! A new atlas may lay its cells out wherever it likes and number them however
//! it likes, but what reaches the screen has to be the same picture.
//!
//! It is proved rather than asserted, and it is proved through the live path -
//! `ChromePack::set_locale` loads the generated pack exactly as it loads a
//! recovered one, and the comparison is over rasterized pixels rather than
//! over metric tables that only imply pixels.

use std::path::PathBuf;

use stalker_content::{font_locale, generate_font_pack, FontDonors};
use stalker_present::pack::ChromePack;
use stalker_present::screens::MainMenuChrome;
use stalker_present::surface::Surface;
use stalker_present::text::{draw_wrapped_text, wrap_text, FontFace};
use stalker_present::{FAITHFUL_LOGICAL_HEIGHT, FAITHFUL_LOGICAL_WIDTH};

/// One member of one recovered archive.
fn member(archive: &str, name: &str) -> Option<Vec<u8>> {
    let originals = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_originals");
    let bytes = std::fs::read(originals.join(archive)).ok()?;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).ok()?;
    let mut entry = zip.by_name(name).ok()?;
    let mut data = Vec::new();
    std::io::Read::read_to_end(&mut entry, &mut data).ok()?;
    Some(data)
}

/// The recovered archives resolved as the play bundle names them, the same
/// mapping `stalker-play-export` performs when it writes the bundle.
fn bundle_asset(name: &str) -> Option<Vec<u8>> {
    match name {
        "locales/en/d" => member("nokia-6630_en.jar", "d"),
        "locales/cz/d" => member("nokia-n70_cz.jar", "d"),
        other => member("nokia-n70_ru.jar", other),
    }
}

fn donors() -> Option<FontDonors> {
    member("nokia-n70_ru.jar", "d")?;
    member("nokia-6630_en.jar", "d")?;
    member("nokia-n70_cz.jar", "d")?;
    Some(
        FontDonors::read(&|archive| member(archive, "d")).expect("the recovered donor packs parse"),
    )
}

/// The bundle with one language's `d` pack replaced by its generated one.
fn with_generated(tag: &'static str, generated: Vec<u8>) -> impl Fn(&str) -> Option<Vec<u8>> {
    let member_name = stalker_content::recovered_locale(tag)
        .expect("a recovered language")
        .data_pack;
    move |name: &str| {
        if name == member_name {
            Some(generated.clone())
        } else {
            bundle_asset(name)
        }
    }
}

/// Every recovered text slot, drawn by both faces of both packs.
///
/// Wrapping is compared first and separately. It runs entirely off the metric
/// tables, so a face whose advances drifted would break lines somewhere else
/// and the pixel comparison alone would report a wall of differences without
/// saying why.
fn assert_slots_render_identically(tag: &str, recovered: &ChromePack, generated: &ChromePack) {
    assert_eq!(
        recovered.data.text.entry_count(),
        generated.data.text.entry_count(),
        "{tag}: slot count"
    );
    assert_eq!(
        recovered.fonts.len(),
        generated.fonts.len(),
        "{tag}: face count"
    );
    let width = FAITHFUL_LOGICAL_WIDTH as i32;
    for (face, (old, new)) in recovered.fonts.iter().zip(&generated.fonts).enumerate() {
        assert_eq!(
            (old.height, old.fallback_width, old.spacing),
            (new.height, new.fallback_width, new.spacing),
            "{tag} face {face}: the shared metrics moved"
        );
        for slot in 0..recovered.data.text.entry_count() {
            let old_lines = wrap_text(&recovered.data.text, old, slot, width);
            let new_lines = wrap_text(&generated.data.text, new, slot, width);
            assert_eq!(
                old_lines, new_lines,
                "{tag} face {face} slot {slot}: the generated face wraps differently"
            );
            let (old_pixels, new_pixels) = (
                render(&recovered.data.text, old, slot, &old_lines),
                render(&generated.data.text, new, slot, &new_lines),
            );
            // Reported as a count and a first offset rather than as two whole
            // frames: a slot is up to a screenful of RGBA and dumping both
            // buries the one fact worth reading.
            if old_pixels != new_pixels {
                let differing = old_pixels
                    .iter()
                    .zip(&new_pixels)
                    .filter(|(old, new)| old != new)
                    .count();
                let first = old_pixels
                    .iter()
                    .zip(&new_pixels)
                    .position(|(old, new)| old != new)
                    .unwrap_or(0);
                panic!(
                    "{tag} face {face} slot {slot}: the generated face draws \
                     different pixels - {differing} of {} channels differ, \
                     first at byte {first} (pixel {}, {})",
                    old_pixels.len(),
                    (first / 4) % FAITHFUL_LOGICAL_WIDTH as usize,
                    (first / 4) / FAITHFUL_LOGICAL_WIDTH as usize,
                );
            }
        }
    }
}

fn render(
    table: &stalker_formats::data_pack::TextTable,
    font: &FontFace,
    slot: usize,
    lines: &[(i32, i32)],
) -> Vec<u8> {
    let height = (lines.len().max(1) as i32 * font.height()).max(1);
    let mut surface = Surface::new(FAITHFUL_LOGICAL_WIDTH, height as u32);
    surface.begin_frame();
    draw_wrapped_text(&mut surface, table, font, slot, 0, 0, 0, lines, 0, -1);
    surface.rgba().to_vec()
}

/// Gate 1, exhaustively: every recovered slot, in every recovered language.
#[test]
fn the_generated_faces_redraw_every_recovered_slot_identically() {
    let Some(donors) = donors() else {
        return; // original archives are intentionally not distributed
    };
    for tag in ["ru", "en", "cz"] {
        let locale = font_locale(tag).expect("a face is cut for this language");
        let generated = generate_font_pack(locale, &donors).expect("the face cuts");
        assert_eq!(
            generated.font.new_artwork(),
            0,
            "{tag} is a recovered language and needs no artwork"
        );

        let mut recovered_pack = ChromePack::load(&bundle_asset).expect("the archive loads");
        recovered_pack
            .set_locale(tag, &bundle_asset)
            .expect("the recovered pack loads");
        let mut generated_pack = ChromePack::load(&bundle_asset).expect("the archive loads");
        generated_pack
            .set_locale(tag, &with_generated(tag, generated.bytes.clone()))
            .expect("the generated pack loads through the very same path");

        // The claim is only worth making because the two really are different
        // resources: a different atlas, laid out differently, with a different
        // cell table behind it.
        assert_ne!(
            generated_pack.data.fonts[0].atlas, recovered_pack.data.fonts[0].atlas,
            "{tag}: the generated pack shipped the recovered atlas, so this gate proves nothing"
        );
        assert_slots_render_identically(tag, &recovered_pack, &generated_pack);
    }
}

/// The same claim on a real screen, through the flow the player drives.
#[test]
fn the_generated_faces_redraw_the_recovered_menu_identically() {
    let Some(donors) = donors() else {
        return; // original archives are intentionally not distributed
    };
    for tag in ["ru", "en", "cz"] {
        let locale = font_locale(tag).expect("a face is cut for this language");
        let generated = generate_font_pack(locale, &donors).expect("the face cuts");
        let frame = |asset: &dyn Fn(&str) -> Option<Vec<u8>>| {
            let mut pack = ChromePack::load(&bundle_asset).expect("the archive loads");
            pack.set_locale(tag, asset).expect("the pack loads");
            let mut surface = Surface::new(FAITHFUL_LOGICAL_WIDTH, FAITHFUL_LOGICAL_HEIGHT);
            surface.begin_frame();
            MainMenuChrome::new(true).render(&mut surface, &pack);
            surface.rgba().to_vec()
        };
        let recovered = frame(&bundle_asset);
        let rebuilt = frame(&with_generated(tag, generated.bytes.clone()));
        assert!(
            recovered.iter().any(|&channel| channel != 0),
            "{tag}: the menu drew nothing, so comparing it proves nothing"
        );
        let differing = recovered
            .iter()
            .zip(&rebuilt)
            .filter(|(old, new)| old != new)
            .count();
        assert_eq!(
            differing, 0,
            "{tag}: the generated face changes {differing} channels of the \
             recovered main menu"
        );
    }
}
