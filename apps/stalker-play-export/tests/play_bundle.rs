//! Corpus evidence for the play packaging profile.
//!
//! The profile's rule is that the bundle carries exactly the archive members
//! the engine reads to run the game. That is two claims and both need
//! proving: nothing the engine needs is missing (or the site ships a page
//! that cannot start), and nothing else is present (or the site ships the
//! research corpus and the 2007 program under a different name).

use std::io::Read;
use std::path::PathBuf;

use stalker_play_export::{build_bundle, is_runtime_member, BASELINE_ARCHIVE};

fn originals() -> Option<PathBuf> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_originals");
    path.join(BASELINE_ARCHIVE).is_file().then_some(path)
}

fn members(bundle: &[u8]) -> Vec<String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bundle.to_vec())).unwrap();
    (0..zip.len())
        .map(|index| zip.by_index(index).unwrap().name().to_owned())
        .collect()
}

/// The bundle runs the game: the browser's own import path, the presentation
/// pack, and a real campaign built on the level the recovered new-game flow
/// opens.
#[test]
fn the_bundle_boots_a_campaign_in_l0s0() {
    let Some(originals) = originals() else {
        return; // original archives are intentionally not distributed
    };
    let built = build_bundle(&originals).expect("the bundle builds");
    let content = std::sync::Arc::new(
        stalker_content::ContentDatabase::import_jar(&built.bytes).expect("the bundle imports"),
    );
    assert_eq!(
        content.level_ids().count(),
        17,
        "every recovered level ships"
    );
    stalker_present::pack::ChromePack::from_content(&content).expect("the chrome pack loads");

    let level = stalker_engine::locations::new_game_level();
    assert_eq!(
        level.as_str(),
        "levels/l0",
        "l0s0 is where a campaign opens"
    );
    assert_eq!(built.manifest.new_game_level, level.as_str());
    let mut session = stalker_engine::GameSession::new(
        std::sync::Arc::clone(&content),
        stalker_engine::GameConfig::default(),
    )
    .expect("the session starts");
    session
        .load_level(&level)
        .expect("l0 loads from the bundle");
    let snapshot = session.snapshot();
    assert!(
        snapshot.gameplay.is_some(),
        "a fresh campaign has a live world"
    );
}

/// The bundle is game data. The 2007 Java program and the MIDlet manifest
/// stay in the research corpus, and that is most of what the profile drops.
#[test]
fn the_bundle_leaves_the_original_program_behind() {
    let Some(originals) = originals() else {
        return; // original archives are intentionally not distributed
    };
    let built = build_bundle(&originals).expect("the bundle builds");
    let members = members(&built.bytes);
    assert!(
        !members
            .iter()
            .any(|name| name.ends_with(".class") || name.to_uppercase().starts_with("META-INF/")),
        "the bundle must not ship the original program"
    );
    assert!(
        built
            .dropped
            .iter()
            .filter(|name| name.ends_with(".class"))
            .count()
            >= 30,
        "the baseline archive's classes must be among the dropped members: {:?}",
        built.dropped
    );
    // Every dropped member is one the allowlist refuses, not an accident.
    for name in &built.dropped {
        assert!(
            !is_runtime_member(name),
            "{name} was dropped but is allowed"
        );
    }
    // And every member that shipped is one the allowlist admits, or one of
    // the language packs the profile adds on purpose: the two extra recovered
    // languages, and the generated font resource of each language the original
    // never shipped.
    let locale_packs: Vec<&str> = stalker_content::FONT_LOCALES
        .iter()
        .map(|locale| locale.data_pack)
        .collect();
    for name in &members {
        assert!(
            is_runtime_member(name) || locale_packs.contains(&name.as_str()),
            "{name} shipped but is neither a runtime member nor a locale pack"
        );
    }
}

/// The three recovered languages ride along as their build's `d` pack,
/// byte-exact, and each is the pack the provenance ledger names.
#[test]
fn the_bundle_carries_every_recovered_language_verbatim() {
    let Some(originals) = originals() else {
        return; // original archives are intentionally not distributed
    };
    let built = build_bundle(&originals).expect("the bundle builds");
    let tags: Vec<&str> = built
        .manifest
        .locales
        .iter()
        .map(|locale| locale.tag.as_str())
        .collect();
    assert_eq!(tags, ["ru", "en", "cz"]);

    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(built.bytes.clone())).unwrap();
    for locale in &built.manifest.locales {
        let mut entry = zip
            .by_name(&locale.data_pack)
            .unwrap_or_else(|_| panic!("the bundle carries {}", locale.data_pack));
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes.len(), locale.bytes, "{} size", locale.tag);
        assert_eq!(
            stalker_play_export::digest(&bytes),
            locale.sha256,
            "{} digest",
            locale.tag
        );
        // The pack the source archive actually ships, unaltered.
        let source = std::fs::read(originals.join(&locale.source_archive)).unwrap();
        let mut source_zip = zip::ZipArchive::new(std::io::Cursor::new(source)).unwrap();
        let mut original = Vec::new();
        source_zip
            .by_name("d")
            .unwrap()
            .read_to_end(&mut original)
            .unwrap();
        assert_eq!(
            bytes, original,
            "{} must ship its build's `d` verbatim",
            locale.tag
        );
    }
}

/// Every language the original never shipped rides along as a generated font
/// resource, and every one of them loads out of the finished bundle.
///
/// The recovered atlas has no cell for the letters these three need, so the
/// pack is cut at build time rather than copied. What this holds is the part a
/// member list cannot see: the bytes that shipped are the bytes the cutter
/// produced, they parse, and `ChromePack` loads them through the same path a
/// recovered pack goes through.
#[test]
fn the_bundle_carries_a_generated_font_for_every_language_the_original_lacked() {
    let Some(originals) = originals() else {
        return; // original archives are intentionally not distributed
    };
    let built = build_bundle(&originals).expect("the bundle builds");
    let tags: Vec<&str> = built
        .manifest
        .fonts
        .iter()
        .map(|font| font.tag.as_str())
        .collect();
    assert_eq!(tags, ["be", "pl", "uk"]);

    let content =
        stalker_content::ContentDatabase::import_jar(&built.bytes).expect("the bundle imports");
    let mut chrome =
        stalker_present::pack::ChromePack::from_content(&content).expect("the chrome pack loads");
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(built.bytes.clone())).unwrap();
    for font in &built.manifest.fonts {
        let mut entry = zip
            .by_name(&font.data_pack)
            .unwrap_or_else(|_| panic!("the bundle carries {}", font.data_pack));
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes.len(), font.bytes, "{} size", font.tag);
        assert_eq!(
            stalker_play_export::digest(&bytes),
            font.sha256,
            "{} digest",
            font.tag
        );
        // A generated face is new artwork over recovered pixels, so both
        // counts have to be real: cells that draw something, and among them
        // the letters no recovered atlas has.
        assert!(
            font.glyphs > 78,
            "{} has only {} cells",
            font.tag,
            font.glyphs
        );
        assert!(
            font.new_artwork > 0 && font.new_artwork < font.glyphs,
            "{}: {} of {} cells are new artwork",
            font.tag,
            font.new_artwork,
            font.glyphs
        );
        chrome
            .set_locale_from_content(&content, &font.tag)
            .unwrap_or_else(|error| panic!("{} does not load: {error}", font.tag));
        assert_eq!(chrome.locale().tag, font.tag);
        assert_eq!(
            chrome.data.text.entry_count(),
            stalker_content::N70_TEXT_SLOT_COUNT
        );
    }
}

/// The payload stays honest about its size.
///
/// A ceiling rather than a golden number: the point is that the profile does
/// not quietly grow into a second copy of the research corpus. As of this
/// commit the bundle is 339,866 bytes - 132 members, of which three are the
/// recovered locale packs and three the generated font resources.
#[test]
fn the_bundle_stays_within_its_size_budget() {
    /// Half a megabyte. The baseline archive alone is 345,588 bytes, and the
    /// bundle is smaller than that while carrying six languages rather than
    /// one: leaving the 2007 program behind pays for the other five.
    const CEILING: usize = 512 * 1024;

    let Some(originals) = originals() else {
        return; // original archives are intentionally not distributed
    };
    let built = build_bundle(&originals).expect("the bundle builds");
    assert!(
        built.bytes.len() < CEILING,
        "the play bundle is {} bytes, over the {CEILING}-byte budget",
        built.bytes.len()
    );
    let baseline = std::fs::metadata(originals.join(BASELINE_ARCHIVE))
        .unwrap()
        .len() as usize;
    assert!(
        built.bytes.len() < baseline,
        "the bundle ({} bytes) must be smaller than the single-language \
         archive it is built from ({baseline} bytes) even carrying six \
         languages. If a new language pushes it over, the honest fix is to \
         drop what the engine does not read - not to raise this bound",
        built.bytes.len()
    );
}

/// The build is reproducible: two runs produce the same bytes.
#[test]
fn the_bundle_is_reproducible() {
    let Some(originals) = originals() else {
        return; // original archives are intentionally not distributed
    };
    let first = build_bundle(&originals).expect("the bundle builds");
    let second = build_bundle(&originals).expect("the bundle builds");
    assert_eq!(
        stalker_play_export::digest(&first.bytes),
        stalker_play_export::digest(&second.bytes)
    );
}
