//! Corpus evidence for the recovered language selector.
//!
//! The original had no such switch: a build was one language, its text stored
//! in that build's `d` pack as glyph indices into that build's own font atlas.
//! The play bundle carries a pack per language the authored tree holds, and
//! picking one swaps the text table and the font faces together while
//! everything else - sprite and composite tables, HUD images, the packed `g2d`
//! stream - stays the running build's.
//!
//! No language is named here. Which languages exist is a fact about the
//! authored tree, so every gate below walks it: a language added to the tree
//! is held to these same rules without an edit here, and one removed stops
//! being held to them because it is gone rather than because a list was
//! updated.
//!
//! These tests drive that through real archives and assert on *pixels*, not on
//! the tag the flow is holding. A selector that records a choice and draws the
//! same screen is exactly the gate this repository has been caught shipping
//! before.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;

use stalker_content::{AuthoredLanguages, CodePages, FontDonors, Language, LanguageSet};
use stalker_present::pack::ChromePack;
use stalker_present::screens::{
    information_context, ChromeAction, ChromeInput, ChromeScreen, InformationChrome,
    MainMenuChrome, PlayChrome, LANGUAGE_ROW_INDEX,
};
use stalker_present::sprites::{composite_id, composite_width, draw_composite};
use stalker_present::surface::Surface;
use stalker_present::text::{measure_glyphs, text_glyphs_signed};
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

/// The authored language tree, read once. It is the one owner of which
/// languages exist, so every gate below reads its languages out of here.
fn tree() -> &'static AuthoredLanguages {
    static TREE: OnceLock<AuthoredLanguages> = OnceLock::new();
    TREE.get_or_init(|| AuthoredLanguages::shipped().expect("the authored language tree reads"))
}

/// The language the shipped tree is built from: its pack is the bundle's root
/// `d` and every non-language member comes out of its archive.
fn baseline() -> &'static Language {
    tree()
        .set()
        .baseline()
        .expect("the tree names a content baseline")
}

/// The `d` packs the cutter reads, parsed once.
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

/// One language's `d` pack: the one its own build shipped, or the face the
/// exporter cuts for a language the original never had.
///
/// Cutting it here rather than reading a written bundle keeps the test on the
/// code the exporter calls: `stalker-play-export` builds these packs with this
/// very function and writes the bytes it returns.
fn language_pack(language: &Language, donors: &FontDonors) -> (Vec<u8>, Language) {
    if language.is_generated() {
        let catalog = tree()
            .catalog(&language.tag)
            .unwrap_or_else(|error| panic!("{}: {error}", language.tag));
        let generated =
            stalker_content::generate_font_pack(language, catalog.as_ref(), donors, tree().pages())
                .unwrap_or_else(|error| panic!("{}: {error}", language.tag));
        let shipped = stalker_content::with_generated_font_page(language, &generated.font);
        (generated.bytes, shipped)
    } else {
        let archive = language
            .text_archive()
            .expect("recovered words name the build they came from");
        let raw = member(archive, "d").expect("the donors read, so the archive is here");
        let parsed = stalker_formats::data_pack::parse(&raw).expect("the recovered pack parses");
        let corrected = stalker_content::apply_text_overrides(language, &parsed)
            .unwrap_or_else(|error| panic!("{}: {error}", language.tag));
        (
            stalker_formats::data_pack::write(&corrected),
            language.clone(),
        )
    }
}

/// The language-shaped members of the play bundle, built once.
///
/// `stalker-play-export::build_tree_from` performs exactly this mapping when
/// it writes the bundle - every language's pack and manifest, plus the reading
/// tables the manifests resolve against - so a test that resolves the members
/// this way is exercising the shipped layout rather than inventing one.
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
                let (pack, shipped) = language_pack(language, donors);
                members.insert(
                    CodePages::member(&shipped.font.page_name),
                    shipped.font.page.write().into_bytes(),
                );
                members.insert(shipped.pack.clone(), pack);
                members.insert(
                    shipped.manifest_member(),
                    stalker_content::shipped_manifest(&shipped).into_bytes(),
                );
            }
            Some(members)
        })
        .as_ref()
}

/// The play bundle as `stalker-play-export` writes it: the language members
/// above, and everything else out of the baseline build's own archive.
fn bundle_asset(name: &str) -> Option<Vec<u8>> {
    if let Some(bytes) = bundle()?.get(name) {
        return Some(bytes.clone());
    }
    member(baseline().source_archive(), name)
}

fn pack() -> Option<ChromePack> {
    // The archives are intentionally not distributed; skip without them.
    bundle_asset("d")?;
    let members = bundle()?;
    let names: Vec<&str> = members.keys().map(String::as_str).collect();
    let languages =
        LanguageSet::discover(names.iter().copied(), &|name| members.get(name).cloned()).ok()?;
    ChromePack::load(&bundle_asset, languages).ok()
}

/// A flow seeded the way both hosts seed one at construction: the languages
/// the content offers, and the language the freshly loaded pack is holding.
///
/// The flow opens with neither, on purpose - the content tree is the one owner
/// of which languages exist - so a test that skipped this would be driving a
/// screen with no language row on it at all.
fn seeded_flow(pack: &ChromePack) -> PlayChrome {
    let mut flow = PlayChrome::new();
    flow.set_languages(pack.languages().tags());
    flow.set_locale(pack.locale_tag());
    flow
}

fn settings_pixels(pack: &ChromePack, flow: &PlayChrome) -> Vec<u8> {
    let language_row = flow.language_row().is_some();
    let ChromeScreen::Settings(settings) = &flow.screen else {
        panic!("expected the settings screen, got {:?}", flow.screen);
    };
    let mut surface = Surface::new(FAITHFUL_LOGICAL_WIDTH, FAITHFUL_LOGICAL_HEIGHT);
    surface.begin_frame();
    settings.render(
        &mut surface,
        pack,
        flow.settings,
        false,
        language_row,
        false,
        false,
        0,
    );
    surface.rgba().to_vec()
}

/// `FramedScreen` content bounds and the list row pitch, as `screens.rs` lays
/// them out.
const CONTENT_X: usize = 35;
const CONTENT_WIDTH: usize = 105;
const CONTENT_Y: usize = 45;
const LIST_ROW_HEIGHT: usize = 21;
const LINE_HEIGHT: usize = 15;
const SOUND_ROW_INDEX: usize = 1;

/// The first column the row's own text can occupy.
///
/// The selected row draws the animated cursor sprite to the left of the list
/// text, at columns 47 to 55, and it is 9 pixels tall - taller than the small
/// capitals the rows are spelled in. Measuring from the list text's own column
/// instead is what keeps a count of "the row drew something" from being
/// satisfied by the cursor alone.
const ROW_TEXT_X: usize = 58;

/// Lit pixels in one half of the language row's own band.
///
/// The whole screen is opaque - the recovered settings paint fills it black
/// first - so counting alpha measures nothing. What separates drawn glyphs
/// from the framed background is brightness, and splitting the band in two
/// separates the row's label (drawn left) from its value (drawn right), so
/// each can be required independently. An earlier version counted alpha over
/// the whole band and passed with the label deleted.
fn language_row_glyph_pixels(frame: &[u8], half: Half) -> usize {
    let top = CONTENT_Y + LIST_ROW_HEIGHT * LANGUAGE_ROW_INDEX + 3;
    let (first, last) = half.columns();
    let width = FAITHFUL_LOGICAL_WIDTH as usize;
    (top..top + LINE_HEIGHT)
        .flat_map(|y| (first..last).map(move |x| (y * width + x) * 4))
        .filter(|&offset| {
            let pixel = &frame[offset..offset + 3];
            // The recovered faces are near-white over a dark framed list.
            pixel.iter().map(|&channel| channel as u32).sum::<u32>() > 384
        })
        .count()
}

#[derive(Clone, Copy)]
enum Half {
    Label,
    Value,
}

impl Half {
    /// The columns this half covers. The label starts past the cursor sprite
    /// so that half measures the label and nothing else; the split itself is
    /// the middle of the content box, which the label's tail crosses. That is
    /// harmless where the split is used: label comparisons use the left half,
    /// while code comparisons use the right half.
    fn columns(self) -> (usize, usize) {
        let middle = CONTENT_X + CONTENT_WIDTH / 2;
        match self {
            Self::Label => (ROW_TEXT_X, middle),
            Self::Value => (middle, CONTENT_X + CONTENT_WIDTH),
        }
    }
}

/// The raw pixels of one half of the language row's band.
fn language_row_band(frame: &[u8], half: Half) -> Vec<u8> {
    let top = CONTENT_Y + LIST_ROW_HEIGHT * LANGUAGE_ROW_INDEX + 3;
    let (first, last) = half.columns();
    let width = FAITHFUL_LOGICAL_WIDTH as usize;
    (top..top + LINE_HEIGHT)
        .flat_map(|y| (first * 4..last * 4).map(move |offset| frame[y * width * 4 + offset]))
        .collect()
}

/// Which rows of one settings row's band carry drawn text, counted from the
/// top of that band.
///
/// This is the row's *size*, measured off the pixels: how tall the text in it
/// stands and where it sits. Two thresholds had to be separated to make it
/// mean anything. The recovered value glyphs are drawn in grey - exactly
/// `128` per channel, summing to `384`, and `127` in one of the recovered
/// packs - while the framed background's brightest texture inside these
/// columns sums to `97`, so `> 200` admits every drawn glyph and no
/// background. And the columns start past the animated cursor, which is a
/// 9-pixel sprite that would otherwise set the extent of whichever row happens
/// to be selected.
fn row_text_rows(frame: &[u8], row: usize) -> Vec<usize> {
    let width = FAITHFUL_LOGICAL_WIDTH as usize;
    let top = CONTENT_Y + LIST_ROW_HEIGHT * row + 3;
    (0..LINE_HEIGHT)
        .filter(|offset| {
            (ROW_TEXT_X..CONTENT_X + CONTENT_WIDTH + 1).any(|x| {
                let at = ((top + offset) * width + x) * 4;
                frame[at..at + 3].iter().map(|&c| c as u32).sum::<u32>() > 200
            })
        })
        .collect()
}

/// The settings screen with the cursor resting on the language row, drawn in
/// whichever language the pack is currently holding.
fn settings_on_language_row(pack: &ChromePack) -> Vec<u8> {
    let mut flow = seeded_flow(pack);
    let mut dialogue = stalker_present::hud::DialogueChromeState::default();
    open_settings(&mut flow, pack);
    let row = flow
        .language_row()
        .expect("the tree offers more than one language, so the row is there");
    for _ in 0..row {
        flow.handle_input(ChromeInput::Down, None, Some(pack), &mut dialogue, 0);
    }
    settings_pixels(pack, &flow)
}

/// Help is authored as binding/description rows rather than one legacy phone
/// paragraph. Every locale must draw both faces: yellow face 0 for keys and
/// regular face 1 for the localized explanation, with enough rows to scroll.
#[test]
fn keyboard_help_draws_highlighted_keys_in_every_language() {
    let Some(mut pack) = pack() else {
        return; // original archives are intentionally not distributed
    };
    for language in tree().set().iter() {
        pack.set_locale(&language.tag, &bundle_asset)
            .unwrap_or_else(|error| panic!("{}: {error}", language.tag));
        let mut help = InformationChrome::open(information_context::HELP);
        let mut first = Surface::new(FAITHFUL_LOGICAL_WIDTH, FAITHFUL_LOGICAL_HEIGHT);
        first.begin_frame();
        help.render(&mut first, &pack);
        let mut bare_frame = Surface::new(FAITHFUL_LOGICAL_WIDTH, FAITHFUL_LOGICAL_HEIGHT);
        bare_frame.begin_frame();
        bare_frame.set_color(0);
        bare_frame.fill_rect(
            0,
            0,
            FAITHFUL_LOGICAL_WIDTH as i32,
            FAITHFUL_LOGICAL_HEIGHT as i32,
        );
        draw_composite(&mut bare_frame, &pack, composite_id::CONTENT_FRAME, 0, 0);
        for y in CONTENT_Y..CONTENT_Y + 125 {
            for x in 135..CONTENT_X + CONTENT_WIDTH {
                assert_eq!(
                    first.pixel(x as u32, y as u32),
                    bare_frame.pixel(x as u32, y as u32),
                    "{} Help text escaped its five-pixel right inset at ({x}, {y})",
                    language.tag
                );
            }
        }
        let content = first
            .rgba()
            .chunks_exact(4)
            .enumerate()
            .filter_map(|(index, pixel)| {
                let x = index % FAITHFUL_LOGICAL_WIDTH as usize;
                let y = index / FAITHFUL_LOGICAL_WIDTH as usize;
                ((CONTENT_X..CONTENT_X + CONTENT_WIDTH).contains(&x)
                    && (CONTENT_Y..CONTENT_Y + 125).contains(&y))
                .then_some(pixel)
            });
        let pixels: Vec<&[u8]> = content.collect();
        assert!(
            pixels
                .iter()
                .any(|pixel| pixel[0] > 100 && pixel[1] > 100 && pixel[2] < 90),
            "{} Help has no yellow key pixels",
            language.tag
        );
        assert!(
            pixels.iter().any(|pixel| {
                pixel[0] > 100
                    && pixel[1] > 100
                    && pixel[2] > 100
                    && pixel[0].abs_diff(pixel[1]) < 30
                    && pixel[1].abs_diff(pixel[2]) < 30
            }),
            "{} Help has no regular description pixels",
            language.tag
        );

        help.key_pressed(ChromeInput::Down, &pack);
        let mut scrolled = Surface::new(FAITHFUL_LOGICAL_WIDTH, FAITHFUL_LOGICAL_HEIGHT);
        scrolled.begin_frame();
        help.render(&mut scrolled, &pack);
        assert_ne!(
            first.rgba(),
            scrolled.rgba(),
            "{} Help did not expose its remaining bindings by scrolling",
            language.tag
        );
    }
}

fn open_settings(flow: &mut PlayChrome, pack: &ChromePack) {
    let mut dialogue = stalker_present::hud::DialogueChromeState::default();
    // Past the recovered ENABLE_SOUND confirmation, into the menu, down to
    // the settings row, and in.
    flow.set_settings(false, true, false, false, true, false);
    for _ in 0..8 {
        if matches!(flow.screen, ChromeScreen::Settings(_)) {
            return;
        }
        if let ChromeScreen::MainMenu(menu) = &flow.screen {
            if menu.selected_index(false) == settings_row() {
                flow.handle_input(ChromeInput::Fire, None, Some(pack), &mut dialogue, 0);
                continue;
            }
            flow.handle_input(ChromeInput::Right, None, Some(pack), &mut dialogue, 0);
            continue;
        }
        flow.handle_input(ChromeInput::Fire, None, Some(pack), &mut dialogue, 0);
    }
    panic!("the settings screen is unreachable from the recovered menu");
}

/// The main-menu row that opens settings: text 23 sits after "Loading" in the
/// with-load variant and directly after "New game" without it.
fn settings_row() -> usize {
    2
}

/// Each recovered pack changes the *recovered text* on screen.
///
/// The main menu is the subject on purpose: every word on it comes from the
/// recovered text table drawn in the recovered font, and nothing on it is a
/// modern addition. An earlier version of this test rendered the settings
/// screen instead and passed with the pack swap removed entirely, because the
/// added language code changed on its own - a selector that records a choice
/// and translates nothing would have shipped.
#[test]
fn every_recovered_language_redraws_the_recovered_text() {
    let Some(mut pack) = pack() else {
        return; // original archives are intentionally not distributed
    };
    let mut frames: Vec<(String, Vec<u8>)> = Vec::new();
    let mut labels: Vec<(String, Vec<u8>)> = Vec::new();
    // Both views of the fonts, side by side: the decoded drawing form and the
    // parsed pack the metric and atlas accessors read. A swap that moved one
    // and not the other shipped once already - the browser gate caught
    // `font_atlas_png` still serving the archive's own atlas after a language
    // change.
    let mut views: Vec<(String, Vec<u8>, Vec<u8>)> = Vec::new();
    for language in tree()
        .set()
        .iter()
        .filter(|language| language.is_recovered())
    {
        pack.set_locale(&language.tag, &bundle_asset)
            .unwrap_or_else(|error| panic!("{}: {error}", language.tag));
        assert_eq!(pack.locale_tag(), language.tag);
        let mut surface = Surface::new(FAITHFUL_LOGICAL_WIDTH, FAITHFUL_LOGICAL_HEIGHT);
        surface.begin_frame();
        MainMenuChrome::new().render(&mut surface, &pack, false);
        frames.push((language.tag.clone(), surface.rgba().to_vec()));
        // Slot 42 is the recovered "sounds" label: a different word in every
        // recovered build, spelled out of a different code page.
        labels.push((
            language.tag.clone(),
            pack.data.text.entry(42).expect("slot 42").to_vec(),
        ));
        // The atlas on the pack has to be the atlas of the build this language
        // says its pixels come from. Stated that way it holds for whichever
        // builds the tree carries, and it is the general form of the fact that
        // used to be written down as a pair of tags.
        let own = stalker_formats::data_pack::parse(
            &member(language.source_archive(), "d")
                .expect("the donors read, so the archive is here"),
        )
        .expect("the recovered pack parses");
        assert_eq!(
            pack.data.fonts[0].atlas, own.fonts[0].atlas,
            "{} draws another build's atlas",
            language.tag
        );
        views.push((
            language.tag.clone(),
            pack.fonts[0].atlas.rgba.clone(),
            pack.data.fonts[0].atlas.to_png(),
        ));
        assert_eq!(
            pack.data.fonts[0].glyph_width.len(),
            pack.fonts[0].glyph_width.len(),
            "{}: the two font views disagree on the glyph count",
            language.tag
        );
    }
    assert!(
        frames.len() > 1,
        "the tree carries fewer than two recovered languages, so nothing here \
         is being compared"
    );
    let distinct = |what: &str, values: &[(String, Vec<u8>)]| {
        for (index, (tag, value)) in values.iter().enumerate() {
            for (other_tag, other) in &values[index + 1..] {
                assert_ne!(
                    value, other,
                    "{tag} and {other_tag} share the same {what}, so the \
                     selector is not reaching it"
                );
            }
        }
    };
    distinct("main menu", &frames);
    distinct("recovered text", &labels);
    // Some pairs of recovered builds ship byte-identical atlases and some do
    // not; which pairs is content rather than policy. What both views have to
    // agree on is *which* - a decoded face that moved while the parsed pack
    // stayed behind is exactly the shipped defect, and it shows up here as the
    // two views disagreeing about a pair.
    for (index, (tag, decoded, raw)) in views.iter().enumerate() {
        for (other_tag, other_decoded, other_raw) in views.iter().skip(index + 1) {
            assert_eq!(
                decoded == other_decoded,
                raw == other_raw,
                "{tag} and {other_tag}: the decoded faces and the parsed pack \
                 disagree about whether the two builds ship the same atlas"
            );
        }
    }
    assert!(
        views.iter().any(|(_, decoded, _)| decoded != &views[0].1),
        "every recovered build ships the same atlas, so a pack that borrowed \
         another build's would be invisible here"
    );
}

/// A fresh profile opens on the language the tree names, in pixels.
///
/// The player asked for a language other than the baseline; the baseline stays
/// the code and content baseline. Those are separate facts and this holds both
/// apart. The tag alone would prove neither, because the flow can name a
/// language its pack never loaded - that is the exact disagreement
/// `a_failed_load_leaves_the_row_where_the_pack_is` exists to catch - so the
/// subject here is the drawn menu, every word of which is recovered text in
/// the recovered font.
#[test]
fn a_fresh_profile_opens_on_the_language_the_tree_names() {
    let Some(mut pack) = pack() else {
        return; // original archives are intentionally not distributed
    };
    let menu = |pack: &ChromePack| {
        let mut surface = Surface::new(FAITHFUL_LOGICAL_WIDTH, FAITHFUL_LOGICAL_HEIGHT);
        surface.begin_frame();
        MainMenuChrome::new().render(&mut surface, pack, false);
        surface.rgba().to_vec()
    };
    let set = tree().set();
    let default = set
        .default_language()
        .expect("a tree with languages in it opens in one of them");
    // The pack a host has just loaded holds the bundle's root `d`, which is
    // the tree's baseline; the host then moves it to whatever language the
    // tree opens on. That pair is what a player actually meets, and the
    // bundle above is built on the same fact.
    assert_eq!(
        baseline().pack,
        "d",
        "the baseline's pack is the archive's own `d`"
    );
    assert!(
        baseline().is_recovered(),
        "the baseline is a recovered build"
    );
    assert_eq!(
        pack.locale_tag(),
        baseline().tag,
        "the root `d` is the baseline pack"
    );
    let mut flow = seeded_flow(&pack);
    assert_eq!(flow.locale(), baseline().tag);

    // The rest of what both hosts do: move the pack to the tree's default and
    // put the row where the pack is.
    pack.set_locale(&default.tag, &bundle_asset)
        .unwrap_or_else(|error| panic!("{}: {error}", default.tag));
    flow.set_locale(pack.locale_tag());
    assert_eq!(flow.locale(), default.tag);
    let opened = menu(&pack);

    // The claim is only worth making because the packs draw different menus.
    // The neighbour in the cycle is whichever language the tree puts next, so
    // this is a comparison the tree can never make vacuous while it holds more
    // than one language.
    let neighbour = set
        .next_after(&default.tag)
        .expect("the cycle closes over the tree");
    assert_ne!(
        neighbour.tag, default.tag,
        "the tree holds one language, so a selector cannot be tested at all"
    );
    pack.set_locale(&neighbour.tag, &bundle_asset)
        .unwrap_or_else(|error| panic!("{}: {error}", neighbour.tag));
    assert_ne!(
        opened,
        menu(&pack),
        "the two packs draw the same menu, so this test cannot tell them apart"
    );
    pack.set_locale(&default.tag, &bundle_asset)
        .unwrap_or_else(|error| panic!("{}: {error}", default.tag));
    assert_eq!(
        opened,
        menu(&pack),
        "a fresh profile must open on the pixels of the language the tree names"
    );
}

/// The language row uses the recovered small-cap row geometry without
/// clipping localized marks.
///
/// A player reported this one and the picture is unambiguous. Every recovered
/// atlas draws its lowercase run as small capitals - they are the same cells
/// the digits `0` and `5` come from - and the recovered Sound row is spelled
/// in it, label over value. An uppercase `LANGUAGE` / code reaches for the
/// full-height capital cells instead and stands a pixel taller than Sound.
/// Nothing in the model says so - the row's y, its font, its
/// anchor and its column were all already the recovered ones - so the gate has
/// to be on the pixels.
///
/// The band is measured rather than written down. Recovered languages must
/// match their recovered neighbours exactly. Translations may add a recovered
/// accent or a derived descender (Polish `język` does), but the result must
/// remain one contiguous run inside the same row box.
#[test]
fn the_language_row_is_drawn_at_the_size_of_the_rows_beside_it() {
    let Some(mut pack) = pack() else {
        return; // original archives are intentionally not distributed
    };
    // What the recovered Sound row measures in every recovered language.
    let mut recovered: Option<Vec<usize>> = None;
    let mut measured = 0;
    for language in tree()
        .set()
        .iter()
        .filter(|language| language.is_recovered())
    {
        pack.set_locale(&language.tag, &bundle_asset)
            .unwrap_or_else(|error| panic!("{}: {error}", language.tag));
        let frame = settings_on_language_row(&pack);
        let band = row_text_rows(&frame, SOUND_ROW_INDEX);
        assert!(
            !band.is_empty(),
            "{} Sound row drew nothing, so it cannot say what a row's size is",
            language.tag
        );
        assert!(
            band.windows(2).all(|pair| pair[1] == pair[0] + 1),
            "{} Sound row is not one contiguous band of text: {band:?}",
            language.tag
        );
        match &recovered {
            None => recovered = Some(band),
            Some(expected) => assert_eq!(
                expected, &band,
                "{} Sound disagrees with the recovered row measured before it",
                language.tag
            ),
        }
        measured += 1;
    }
    let recovered = recovered.expect("the recovered Sound row");
    assert!(
        measured > 0,
        "no recovered row was measured, so there is no size to hold anything to"
    );
    // And the language row, in every language it can be showing.
    let mut held = 0;
    for language in tree().set().iter() {
        pack.set_locale(&language.tag, &bundle_asset)
            .unwrap_or_else(|error| panic!("{}: {error}", language.tag));
        let frame = settings_on_language_row(&pack);
        let band = row_text_rows(&frame, LANGUAGE_ROW_INDEX);
        if language.is_recovered() {
            assert_eq!(
                band, recovered,
                "the recovered language row occupies rows {band:?} of its band in {} while \
                 the neighbouring recovered Sound row occupies {recovered:?}",
                language.tag
            );
        } else {
            assert!(!band.is_empty(), "{} draws no language label", language.tag);
            assert!(
                band.windows(2).all(|pair| pair[1] == pair[0] + 1),
                "{} draws a disconnected language label band: {band:?}",
                language.tag
            );
            assert!(
                band.last().is_some_and(|&row| row < LINE_HEIGHT),
                "{} clips its language label outside the row: {band:?}",
                language.tag
            );
        }
        held += 1;
    }
    assert!(held > 0, "the tree offers no language to hold the row to");
}

/// The language row cycles every offered language and asks the host to load
/// each one, and the row's own value changes with it.
#[test]
fn the_language_row_cycles_and_asks_the_host_to_load() {
    let Some(mut pack) = pack() else {
        return; // original archives are intentionally not distributed
    };
    let set = tree().set();
    let default = set
        .default_language()
        .expect("a tree with languages in it opens in one of them");
    // What both hosts do at construction: the pack loads holding the bundle's
    // root `d`, the flow is given the tree's languages, and the pair is then
    // moved to the language a fresh profile opens on. Skipping it would leave
    // the row naming one language over another language's pixels, which is the
    // very thing the row must never do.
    let mut flow = seeded_flow(&pack);
    let mut dialogue = stalker_present::hud::DialogueChromeState::default();
    pack.set_locale(&default.tag, &bundle_asset)
        .unwrap_or_else(|error| panic!("{}: {error}", default.tag));
    flow.set_locale(pack.locale_tag());
    open_settings(&mut flow, &pack);

    // Walk the cursor to the language row: Fullscreen and Sound first, with no
    // hidden Vibra stop.
    let row = flow
        .language_row()
        .expect("the tree offers more than one language, so the row is there");
    for _ in 0..row {
        flow.handle_input(ChromeInput::Down, None, Some(&pack), &mut dialogue, 0);
    }
    let ChromeScreen::Settings(settings) = &flow.screen else {
        panic!("expected the settings screen");
    };
    assert_eq!(settings.selected, row);
    assert_eq!(
        flow.settings_row_count(),
        row + 2,
        "Aim Assist follows the language row"
    );

    // One full cycle: every offered language once, in order, back to the
    // start, with a host load asked for at every step. The translations are in
    // the cycle because the player asked for them; the pack the host loads for
    // each is the generated one the bundle carries.
    let offered = set.len();
    let mut seen = vec![flow.locale().to_owned()];
    let mut frames = vec![settings_pixels(&pack, &flow)];
    for _ in 0..offered {
        let actions = flow.handle_input(ChromeInput::Fire, None, Some(&pack), &mut dialogue, 0);
        let tag = match actions.as_slice() {
            [ChromeAction::SelectLocale { tag }] => tag.clone(),
            other => panic!("the language row must ask the host to load, got {other:?}"),
        };
        pack.set_locale(&tag, &bundle_asset)
            .unwrap_or_else(|error| panic!("{tag}: {error}"));
        seen.push(tag);
        frames.push(settings_pixels(&pack, &flow));
    }
    // The row itself is drawn in every language, and every non-default label
    // is actually translated rather than retaining the English pixels.
    let default_label = language_row_band(&frames[0], Half::Label);
    for (index, frame) in frames.iter().enumerate() {
        assert!(
            language_row_glyph_pixels(frame, Half::Label) > 20,
            "the language row's label draws nothing in {} ({} lit pixels)",
            seen[index],
            language_row_glyph_pixels(frame, Half::Label)
        );
        let language = set.get(&seen[index]).expect("the cycle stays in the tree");
        if language.tag != default.tag {
            assert_ne!(
                language.settings.language, default.settings.language,
                "{} still authors the default language-row label",
                language.tag
            );
            assert_ne!(
                language_row_band(frame, Half::Label),
                default_label,
                "{} still draws the default language-row label",
                language.tag
            );
        }
    }
    // The value half is checked by what it says rather than by how much ink
    // it has: the label's tail crosses into that half, so a count cannot tell
    // a code from an empty row, but no two of the offered codes can paint the
    // same pixels.
    let value_half = |frame: &Vec<u8>| language_row_band(frame, Half::Value);
    for (index, frame) in frames.iter().enumerate().take(offered) {
        for (other_index, other) in frames.iter().enumerate().take(offered).skip(index + 1) {
            assert_ne!(
                value_half(frame),
                value_half(other),
                "the language row shows the same value for {} and {}",
                seen[index],
                seen[other_index]
            );
        }
    }
    assert_eq!(
        value_half(&frames[0]),
        value_half(frames.last().expect("a full cycle")),
        "the cycle returns to the value it started on"
    );
    // The cycle starts wherever a fresh profile opens and visits every
    // offered language exactly once before coming home, in the order the tree
    // puts them in.
    let mut expected = vec![default.tag.clone()];
    let mut tag = default.tag.clone();
    for _ in 0..offered {
        tag = set
            .next_after(&tag)
            .expect("the cycle closes over the tree")
            .tag
            .clone();
        expected.push(tag.clone());
    }
    assert_eq!(seen, expected, "the row must cycle every offered language");
    assert_eq!(
        seen[0], default.tag,
        "a fresh profile opens on the language the tree names"
    );
    // The first and last frames are the same language, so they must match;
    // every neighbouring pair in between must not.
    assert_eq!(frames.first(), frames.last(), "the cycle returns home");
    for window in frames.windows(2) {
        assert_ne!(
            window[0], window[1],
            "cycling the language row left the screen unchanged"
        );
    }

    // The row toggles nothing: the visible sound value and dormant vibration
    // value are exactly where they started.
    assert_eq!(flow.settings, [0, 1, 0, 0, 1, 0]);
}

/// Only the text table and the fonts move; the sprite and composite tables
/// stay the running build's.
///
/// The claim is only worth making because the recovered builds genuinely
/// disagree about layout: at least one of them lays its 2D chrome out
/// differently from the baseline, so a swap that took the whole pack would
/// relayout the screen rather than translate it. Which build that is, is
/// content; that some build is, is what this looks for first.
#[test]
fn a_language_change_leaves_the_recovered_layout_alone() {
    let Some(mut pack) = pack() else {
        return; // original archives are intentionally not distributed
    };
    let baseline_sprites = pack.data.sprites.clone();
    let mut divergent = 0;
    for language in tree()
        .set()
        .iter()
        .filter(|language| language.is_recovered())
    {
        let other = stalker_formats::data_pack::parse(
            &bundle_asset(&language.pack).expect("every language carries its pack"),
        )
        .expect("the recovered pack parses");
        if other.sprites != baseline_sprites {
            divergent += 1;
        }
    }
    assert!(
        divergent > 0,
        "every recovered build ships the baseline's sprite table, so this test \
         cannot tell a text swap from a whole-pack swap"
    );
    for language in tree().set().iter() {
        pack.set_locale(&language.tag, &bundle_asset)
            .unwrap_or_else(|error| panic!("{}: {error}", language.tag));
        assert_eq!(
            pack.data.sprites, baseline_sprites,
            "{} moved the sprite table, which is layout rather than language",
            language.tag
        );
        assert_eq!(
            pack.data.text.entry_count(),
            stalker_content::N70_TEXT_SLOT_COUNT,
            "{} changed the slot count",
            language.tag
        );
    }
}

/// Every runtime-authored label is drawable in the face in which it is shown.
///
/// Encoding is not the whole claim, because a generated face numbers its cells
/// itself. The shipped language must therefore point at the finished face's
/// page. The dormant Vibra label remains checked too: hiding the option does
/// not discard the metadata needed to restore it with future touch controls.
/// Sound/Vibra must still encode to the exact legacy runs in slots 42/43.
#[test]
fn runtime_authored_text_is_spellable_in_every_offered_font() {
    let Some(mut pack) = pack() else {
        return; // original archives are intentionally not distributed
    };
    let donors = donors().expect("the donor packs, since the archives are here");
    let mut cut_faces = 0;
    for language in tree().set().iter() {
        pack.set_locale(&language.tag, &bundle_asset)
            .unwrap_or_else(|error| panic!("{}: {error}", language.tag));
        let catalog = tree()
            .catalog(&language.tag)
            .unwrap_or_else(|error| panic!("{}: {error}", language.tag));
        let cut = language.is_generated().then(|| {
            stalker_content::generate_font_pack(language, catalog.as_ref(), donors, tree().pages())
                .unwrap_or_else(|error| panic!("{}: {error}", language.tag))
        });
        cut_faces += usize::from(cut.is_some());
        let drawn: Vec<&str> = language
            .settings
            .iter()
            .chain(std::iter::once(language.code.as_str()))
            .chain(language.help.iter())
            .chain(language.saves.iter())
            .chain(language.inventory.iter())
            .chain(language.dialogue.iter())
            .collect();
        for text in &drawn {
            let glyphs = pack
                .encode(text)
                .unwrap_or_else(|missing| panic!("{}: cannot draw {missing:?}", language.tag));
            assert_eq!(glyphs.len(), text.chars().count());
            if let Some(cut) = &cut {
                let own = cut
                    .font
                    .encode(text)
                    .unwrap_or_else(|missing| panic!("{}: cannot cut {missing:?}", language.tag));
                assert_eq!(
                    glyphs,
                    own.iter().map(|&glyph| glyph as i8).collect::<Vec<_>>(),
                    "{}: the recovered page and the cut face disagree on \
                     {text:?}, so the row would draw the wrong cells",
                    language.tag
                );
            }
        }
        for (label, slot) in [
            (language.settings.sound.as_str(), 42),
            (language.settings.vibration.as_str(), 43),
        ] {
            let authored = pack
                .encode(label)
                .unwrap_or_else(|missing| panic!("{}: cannot draw {missing:?}", language.tag));
            let legacy = pack
                .data
                .text
                .entry(slot)
                .expect("the recovered settings slot")
                .iter()
                .map(|&glyph| glyph as i8)
                .collect::<Vec<_>>();
            assert_eq!(
                authored, legacy,
                "{} settings label {label:?} drifted from legacy slot {slot}",
                language.tag
            );
        }
    }
    assert!(
        cut_faces > 0,
        "no cut face was compared, so the half of this gate that matters ran \
         on nothing"
    );
}

/// Modern Settings labels must fit the recovered list rather than relying on
/// its clip rectangle to hide their endings. Value rows also reserve the
/// space occupied by the recovered on/off glyph at the right edge.
#[test]
fn runtime_authored_labels_fit_their_recovered_slots() {
    let Some(mut pack) = pack() else {
        return; // original archives are intentionally not distributed
    };
    let row_right = (CONTENT_X + CONTENT_WIDTH) as i32;
    let label_x = ROW_TEXT_X as i32;
    for language in tree().set().iter() {
        pack.set_locale(&language.tag, &bundle_asset)
            .unwrap_or_else(|error| panic!("{}: {error}", language.tag));

        let tight_width = |font_index: usize, text: &str| {
            let glyphs = pack
                .encode(text)
                .unwrap_or_else(|missing| panic!("{}: cannot draw {missing:?}", language.tag));
            measure_glyphs(pack.font(font_index), &glyphs)
                - i32::from(pack.font(font_index).spacing)
        };
        let value_width = [61, 62]
            .into_iter()
            .map(|slot| {
                let glyphs = text_glyphs_signed(&pack.data.text, slot);
                measure_glyphs(pack.font(1), &glyphs) - i32::from(pack.font(1).spacing)
            })
            .max()
            .expect("on/off has two recovered spellings");
        let value_left = row_right - value_width;

        for label in [
            language.settings.sound.as_str(),
            language.settings.aim_assist.as_str(),
            language.settings.fullscreen.as_str(),
            language.settings.language.as_str(),
        ] {
            let label_right = label_x + tight_width(0, label);
            assert!(
                label_right + 2 <= value_left,
                "{} Settings value label {label:?} reaches x={label_right}, but the value starts at x={value_left}",
                language.tag
            );
        }
        for label in [
            language.saves.upload_save.as_str(),
            language.saves.download_save.as_str(),
        ] {
            let label_right = label_x + tight_width(0, label);
            assert!(
                label_right <= row_right,
                "{} Settings action label {label:?} reaches x={label_right}, past x={row_right}",
                language.tag
            );
        }
        let use_width = tight_width(0, &language.inventory.use_item);
        let soft_key_x = composite_width(&pack, composite_id::SOFT_KEY_BAR) / 4;
        let soft_key_half = FAITHFUL_LOGICAL_WIDTH as i32 / 2 - soft_key_x;
        assert!(
            use_width <= soft_key_half,
            "{} inventory action {:?} is {use_width}px wide, past the {soft_key_half}px soft-key half",
            language.tag,
            language.inventory.use_item
        );

        // Caption sprites are replaced by these runs. Every locale uses face
        // 0 at the same height; only natural word width varies, within the
        // recovered caption bands.
        assert_eq!(
            pack.font(0).height(),
            9,
            "{} changed the inventory caption height",
            language.tag
        );
        for (label, max_width) in [
            (language.inventory.equipment.as_str(), 55),
            (language.inventory.info.as_str(), 52),
            (language.inventory.search.as_str(), 62),
            (language.inventory.trade.as_str(), 62),
            (language.inventory.character.as_str(), 55),
            (language.inventory.parameters.as_str(), 38),
            (language.inventory.weight.as_str(), 42),
            (language.inventory.price.as_str(), 42),
        ] {
            let width = tight_width(0, label);
            assert!(
                width <= max_width,
                "{} inventory caption {label:?} is {width}px wide, past its {max_width}px band",
                language.tag
            );
        }
    }
}

#[test]
fn letov_aliases_keep_the_baseline_cyrillic_face_in_every_locale() {
    let Some(mut pack) = pack() else {
        return;
    };
    for language in tree().set().iter() {
        pack.set_locale(&language.tag, &bundle_asset)
            .unwrap_or_else(|error| panic!("{}: {error}", language.tag));
        for alias in ["Селиванов", "Махно", "Рябинов", "Летов"] {
            let glyphs = pack
                .encode_baseline(alias)
                .unwrap_or_else(|missing| panic!("{}: cannot draw {missing:?}", language.tag));
            assert_eq!(glyphs.len(), alias.chars().count());
        }
    }
}

/// A host that cannot load the asked-for language puts the row back.
///
/// The native `--jar` route carries only its own build's language, so this is
/// the ordinary case there rather than an edge one. A row naming a language
/// over another language's pixels is worse than a row that refuses to move.
#[test]
fn a_failed_load_leaves_the_row_where_the_pack_is() {
    let Some(mut pack) = pack() else {
        return; // original archives are intentionally not distributed
    };
    let root = baseline().pack.clone();
    let only_baseline = move |name: &str| (root == name).then(|| bundle_asset(&root)).flatten();
    let mut flow = seeded_flow(&pack);
    let mut dialogue = stalker_present::hud::DialogueChromeState::default();
    open_settings(&mut flow, &pack);
    let row = flow
        .language_row()
        .expect("the tree offers more than one language, so the row is there");
    for _ in 0..row {
        flow.handle_input(ChromeInput::Down, None, Some(&pack), &mut dialogue, 0);
    }
    let actions = flow.handle_input(ChromeInput::Fire, None, Some(&pack), &mut dialogue, 0);
    let [ChromeAction::SelectLocale { tag }] = actions.as_slice() else {
        panic!("the row must ask the host to load: {actions:?}");
    };
    // The host tries and fails, then resyncs the row exactly as the two
    // frontends do.
    assert!(pack.set_locale(tag, &only_baseline).is_err());
    let seeded = pack.locale_tag().to_owned();
    flow.set_locale(&seeded);
    assert_eq!(
        flow.locale(),
        pack.locale_tag(),
        "the row and the pixels must agree after a refused load"
    );
}

/// A bundle without a language's pack says so instead of drawing blanks.
#[test]
fn a_missing_locale_pack_is_an_error_not_a_silent_fallback() {
    let Some(mut pack) = pack() else {
        return; // original archives are intentionally not distributed
    };
    let root = baseline().pack.clone();
    let only_baseline = move |name: &str| (root == name).then(|| bundle_asset(&root)).flatten();
    let set = tree().set();
    // A recovered language that is not the one the root `d` already is: its
    // pack is a member of its own, and a host that does not carry it has to
    // be told which member it went looking for.
    let carried = set
        .iter()
        .find(|language| language.is_recovered() && language.pack != baseline().pack)
        .expect("the tree carries a recovered language beside the baseline");
    let error = pack.set_locale(&carried.tag, &only_baseline).unwrap_err();
    assert!(
        error.to_string().contains(&carried.pack),
        "the error must name the absent member: {error}"
    );
    assert_eq!(
        pack.locale_tag(),
        baseline().tag,
        "a failed swap changes nothing"
    );
    // And a translated language, whose pack the bundle generates: a host whose
    // archive does not carry it is the case that matters here, and the error
    // has to name the member it went looking for.
    let generated = set
        .iter()
        .find(|language| language.is_generated())
        .expect("the tree carries a language the original never shipped");
    let error = pack.set_locale(&generated.tag, &only_baseline).unwrap_err();
    assert!(
        error.to_string().contains(&generated.pack),
        "the error must name the absent member: {error}"
    );
    assert_eq!(
        pack.locale_tag(),
        baseline().tag,
        "a failed swap changes nothing"
    );
    // A tag the tree does not hold is refused by name rather than falling back
    // to whatever is resident.
    let absent = "zz";
    assert!(
        set.get(absent).is_none(),
        "the fixture tag must not be a language the tree holds"
    );
    let error = pack.set_locale(absent, &bundle_asset).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("not a language this content offers"),
        "a language the tree does not hold is refused by name: {error}"
    );
    assert_eq!(pack.locale_tag(), baseline().tag);
}
