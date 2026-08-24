//! The safety gate on the generated font faces.
//!
//! `stalker-content` cuts a whole new font resource per language, the
//! recovered ones included. The property that makes that safe rather than
//! reckless is this: the generated face of a *recovered* language draws every
//! recovered text slot pixel for pixel like the recovered face it replaces.
//! A new atlas may lay its cells out wherever it likes and number them however
//! it likes, but what reaches the screen has to be the same picture.
//!
//! It is proved rather than asserted, and it is proved through the live path -
//! `ChromePack::set_locale` loads the generated pack exactly as it loads a
//! recovered one, and the comparison is over rasterized pixels rather than
//! over metric tables that only imply pixels.
//!
//! Which languages are recovered is a fact about the authored tree, so both
//! gates walk it and neither names one. A recovered build added to the tree is
//! held to this rule without an edit here.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;

use stalker_content::{
    generate_font_pack, AuthoredLanguages, CodePages, FontDonors, GeneratedFontPack, Language,
};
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

/// The authored language tree: the one owner of which languages exist.
fn tree() -> &'static AuthoredLanguages {
    static TREE: OnceLock<AuthoredLanguages> = OnceLock::new();
    TREE.get_or_init(|| AuthoredLanguages::shipped().expect("the authored language tree reads"))
}

/// The language the shipped tree is built from.
fn baseline() -> &'static Language {
    tree()
        .set()
        .baseline()
        .expect("the tree names a content baseline")
}

/// The recovered `d` packs the cutter reads, or nothing when the original
/// archives are absent - they are intentionally not distributed.
fn donors() -> Option<&'static FontDonors> {
    static DONORS: OnceLock<Option<FontDonors>> = OnceLock::new();
    DONORS
        .get_or_init(|| {
            let archives = FontDonors::required_archives(tree().set());
            for archive in &archives {
                member(archive, "d")?;
            }
            Some(
                FontDonors::read(&archives, &|archive| member(archive, "d"))
                    .expect("the recovered donor packs parse"),
            )
        })
        .as_ref()
}

/// The language-shaped members of the play bundle, built once: every
/// language's pack and manifest, plus the reading tables the manifests resolve
/// against. This is the mapping `stalker-play-export::build_tree_from`
/// performs when it writes the bundle.
fn bundle() -> Option<&'static BTreeMap<String, Vec<u8>>> {
    static BUNDLE: OnceLock<Option<BTreeMap<String, Vec<u8>>>> = OnceLock::new();
    BUNDLE
        .get_or_init(|| {
            let authored = tree();
            let donors = donors()?;
            let mut members = BTreeMap::new();
            for (name, page) in authored.pages().iter() {
                members.insert(CodePages::member(name), page.write().into_bytes());
            }
            for language in authored.set().iter() {
                let pack = if language.is_generated() {
                    cut(language, donors).bytes
                } else {
                    let archive = language
                        .text_archive()
                        .expect("recovered words name the build they came from");
                    member(archive, "d").expect("the donors read, so the archive is here")
                };
                members.insert(language.pack.clone(), pack);
                members.insert(
                    language.manifest_member(),
                    stalker_content::shipped_manifest(language).into_bytes(),
                );
            }
            Some(members)
        })
        .as_ref()
}

/// One language's face, cut through the very function the exporter calls.
fn cut(language: &Language, donors: &FontDonors) -> GeneratedFontPack {
    let catalog = tree()
        .catalog(&language.tag)
        .unwrap_or_else(|error| panic!("{}: {error}", language.tag));
    generate_font_pack(language, catalog.as_ref(), donors, tree().pages())
        .unwrap_or_else(|error| panic!("{}: {error}", language.tag))
}

/// The play bundle: the language members above, and everything else out of the
/// baseline build's own archive.
fn bundle_asset(name: &str) -> Option<Vec<u8>> {
    if let Some(bytes) = bundle()?.get(name) {
        return Some(bytes.clone());
    }
    member(baseline().source_archive(), name)
}

/// The bundle with one language's `d` pack replaced by its generated one.
fn with_generated(pack_member: String, generated: Vec<u8>) -> impl Fn(&str) -> Option<Vec<u8>> {
    move |name: &str| {
        if name == pack_member {
            Some(generated.clone())
        } else {
            bundle_asset(name)
        }
    }
}

fn loaded() -> ChromePack {
    ChromePack::load(&bundle_asset, tree().set().clone()).expect("the archive loads")
}

/// Every recovered text slot, drawn by both faces of both packs.
///
/// Wrapping is compared first and separately. It runs entirely off the metric
/// tables, so a face whose advances drifted would break lines somewhere else
/// and the pixel comparison alone would report a wall of differences without
/// saying why.
fn assert_slots_render_identically(
    tag: &str,
    recovered: &ChromePack,
    generated: &ChromePack,
    overridden: &std::collections::BTreeSet<usize>,
) {
    assert_eq!(
        recovered.data.text.entry_count(),
        generated.data.text.entry_count(),
        "{tag}: slot count"
    );
    assert_eq!(
        recovered.data.text.entry_count(),
        stalker_content::N70_TEXT_SLOT_COUNT,
        "{tag}: the pack does not hold the whole recovered table"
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
            // An authored override replaces the recovered slot on purpose;
            // the play-tree override gate holds those slots to their
            // authored value, so this identity claim covers the rest.
            if overridden.contains(&slot) {
                continue;
            }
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

/// Gate 1, exhaustively: every recovered slot, in every recovered language the
/// tree holds.
#[test]
fn the_generated_faces_redraw_every_recovered_slot_identically() {
    let Some(donors) = donors() else {
        return; // original archives are intentionally not distributed
    };
    let mut checked = 0;
    for language in tree()
        .set()
        .iter()
        .filter(|language| language.is_recovered())
    {
        let tag = language.tag.as_str();
        let generated = cut(language, donors);
        assert_eq!(
            generated.font.new_artwork(),
            0,
            "{tag} is a recovered language and needs no artwork"
        );

        let mut recovered_pack = loaded();
        recovered_pack
            .set_locale(tag, &bundle_asset)
            .expect("the recovered pack loads");
        let mut generated_pack = loaded();
        generated_pack
            .set_locale(
                tag,
                &with_generated(language.pack.clone(), generated.bytes.clone()),
            )
            .expect("the generated pack loads through the very same path");

        // The claim is only worth making because the two really are different
        // resources: a different atlas, laid out differently, with a different
        // cell table behind it.
        assert_ne!(
            generated_pack.data.fonts[0].atlas, recovered_pack.data.fonts[0].atlas,
            "{tag}: the generated pack shipped the recovered atlas, so this gate proves nothing"
        );
        let overridden = language
            .text
            .overrides
            .iter()
            .map(|correction| correction.slot)
            .collect();
        assert_slots_render_identically(tag, &recovered_pack, &generated_pack, &overridden);
        checked += 1;
    }
    assert!(
        checked > 0,
        "the tree holds no recovered language, so this gate proved nothing"
    );
}

/// The same claim on a real screen, through the flow the player drives.
#[test]
fn the_generated_faces_redraw_the_recovered_menu_identically() {
    let Some(donors) = donors() else {
        return; // original archives are intentionally not distributed
    };
    let mut checked = 0;
    for language in tree()
        .set()
        .iter()
        .filter(|language| language.is_recovered())
    {
        let tag = language.tag.as_str();
        let generated = cut(language, donors);
        // The frame and the atlas it was drawn from: the atlas is carried out
        // so the comparison below can be shown to be between two different
        // resources rather than between a pack and itself.
        let frame = |asset: &dyn Fn(&str) -> Option<Vec<u8>>| {
            let mut pack = loaded();
            pack.set_locale(tag, asset).expect("the pack loads");
            let mut surface = Surface::new(FAITHFUL_LOGICAL_WIDTH, FAITHFUL_LOGICAL_HEIGHT);
            surface.begin_frame();
            MainMenuChrome::new().render(&mut surface, &pack, true);
            (surface.rgba().to_vec(), pack.data.fonts[0].atlas.to_png())
        };
        let (recovered, recovered_atlas) = frame(&bundle_asset);
        let (rebuilt, rebuilt_atlas) = frame(&with_generated(
            language.pack.clone(),
            generated.bytes.clone(),
        ));
        assert_ne!(
            rebuilt_atlas, recovered_atlas,
            "{tag}: the generated pack shipped the recovered atlas, so this gate proves nothing"
        );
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
        checked += 1;
    }
    assert!(
        checked > 0,
        "the tree holds no recovered language, so this gate proved nothing"
    );
}
