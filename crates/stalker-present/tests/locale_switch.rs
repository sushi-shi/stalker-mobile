//! Corpus evidence for the recovered language selector.
//!
//! The original had no such switch: a build was one language, its text stored
//! in that build's `d` pack as glyph indices into that build's own font atlas.
//! The play bundle carries all three recovered packs, and picking one swaps
//! the text table and the font faces together while everything else - sprite
//! and composite tables, HUD images, the packed `g2d` stream - stays the
//! running build's.
//!
//! These tests drive that through real archives and assert on *pixels*, not on
//! the tag the flow is holding. A selector that records a choice and draws the
//! same screen is exactly the gate this repository has been caught shipping
//! before.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;

use stalker_present::pack::ChromePack;
use stalker_present::screens::{
    ChromeAction, ChromeInput, ChromeScreen, MainMenuChrome, PlayChrome,
};
use stalker_present::surface::Surface;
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

/// The `d` packs the cutter reads, parsed once.
fn donors() -> Option<&'static stalker_content::FontDonors> {
    static DONORS: OnceLock<Option<stalker_content::FontDonors>> = OnceLock::new();
    DONORS
        .get_or_init(|| {
            for archive in stalker_content::FONT_DONOR_ARCHIVES {
                member(archive, "d")?;
            }
            Some(
                stalker_content::FontDonors::read(&|archive| member(archive, "d"))
                    .expect("the recovered donor packs parse"),
            )
        })
        .as_ref()
}

/// One language's generated `d` pack, cut once and kept.
///
/// Cutting them here rather than reading a written bundle keeps the test on
/// the code the exporter calls: `stalker-play-export` builds these packs with
/// this very function and writes the bytes it returns.
fn generated_pack(tag: &str) -> Option<Vec<u8>> {
    static PACKS: OnceLock<Option<BTreeMap<&'static str, Vec<u8>>>> = OnceLock::new();
    PACKS
        .get_or_init(|| {
            let donors = donors()?;
            let mut packs = BTreeMap::new();
            for locale in stalker_content::FONT_LOCALES.iter().filter(|l| l.generated) {
                let pack = stalker_content::generate_font_pack(locale, donors)
                    .unwrap_or_else(|error| panic!("{}: {error}", locale.tag));
                packs.insert(locale.tag, pack.bytes);
            }
            Some(packs)
        })
        .as_ref()?
        .get(tag)
        .cloned()
}

/// The play bundle as `stalker-play-export` writes it: the baseline build's
/// own members, the other two recovered languages' `d` packs, and a generated
/// pack for every language the original never shipped.
///
/// `stalker-play-export` performs this same mapping when it writes the
/// bundle, so a test that resolves the members this way is exercising the
/// shipped layout rather than inventing one.
fn bundle_asset(name: &str) -> Option<Vec<u8>> {
    if let Some(locale) = stalker_content::FONT_LOCALES
        .iter()
        .find(|locale| locale.generated && locale.data_pack == name)
    {
        return generated_pack(locale.tag);
    }
    match name {
        "locales/en/d" => member("nokia-6630_en.jar", "d"),
        "locales/cz/d" => member("nokia-n70_cz.jar", "d"),
        other => member("nokia-n70_ru.jar", other),
    }
}

fn pack() -> Option<ChromePack> {
    // The archives are intentionally not distributed; skip without them.
    bundle_asset("d")?;
    ChromePack::load(&bundle_asset).ok()
}

fn settings_pixels(pack: &ChromePack, flow: &PlayChrome) -> Vec<u8> {
    let ChromeScreen::Settings(settings) = &flow.screen else {
        panic!("expected the settings screen, got {:?}", flow.screen);
    };
    let mut surface = Surface::new(FAITHFUL_LOGICAL_WIDTH, FAITHFUL_LOGICAL_HEIGHT);
    surface.begin_frame();
    settings.render(&mut surface, pack, flow.settings, 0);
    surface.rgba().to_vec()
}

/// `FramedScreen` content bounds and the list row pitch, as `screens.rs` lays
/// them out.
const CONTENT_X: usize = 35;
const CONTENT_WIDTH: usize = 105;
const CONTENT_Y: usize = 45;
const LIST_ROW_HEIGHT: usize = 21;
const LINE_HEIGHT: usize = 15;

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
    let top = CONTENT_Y + LIST_ROW_HEIGHT * stalker_present::screens::LANGUAGE_ROW + 3;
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
    /// harmless where the split is used - the label reads the same in every
    /// language, so only the value can make two bands differ.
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
    let top = CONTENT_Y + LIST_ROW_HEIGHT * stalker_present::screens::LANGUAGE_ROW + 3;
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
/// `128` per channel, summing to `384`, and `127` in the Czech pack - while
/// the framed background's brightest texture inside these columns sums to
/// `97`, so `> 200` admits every drawn glyph and no background. And the
/// columns start past the animated cursor, which is a 9-pixel sprite that
/// would otherwise set the extent of whichever row happens to be selected.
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
    let mut flow = PlayChrome::new(false);
    let mut dialogue = stalker_present::hud::DialogueChromeState::default();
    open_settings(&mut flow, pack);
    for _ in 0..stalker_present::screens::LANGUAGE_ROW {
        flow.handle_input(ChromeInput::Down, None, Some(pack), &mut dialogue, 0);
    }
    settings_pixels(pack, &flow)
}

fn open_settings(flow: &mut PlayChrome, pack: &ChromePack) {
    let mut dialogue = stalker_present::hud::DialogueChromeState::default();
    // Past the recovered ENABLE_SOUND confirmation, into the menu, down to
    // the settings row, and in.
    flow.set_settings(false, true);
    for _ in 0..8 {
        if matches!(flow.screen, ChromeScreen::Settings(_)) {
            return;
        }
        if let ChromeScreen::MainMenu(menu) = &flow.screen {
            if menu.selected == settings_row(flow) {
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
fn settings_row(flow: &PlayChrome) -> usize {
    match &flow.screen {
        ChromeScreen::MainMenu(menu) if menu.with_load => 3,
        _ => 2,
    }
}

/// Each recovered pack changes the *recovered text* on screen.
///
/// The main menu is the subject on purpose: every word on it comes from the
/// recovered text table drawn in the recovered font, and nothing on it is a
/// modern addition. An earlier version of this test rendered the settings
/// screen instead and passed with the pack swap removed entirely, because the
/// added `RU`/`EN`/`CZ` value changed on its own - a selector that records a
/// choice and translates nothing would have shipped.
#[test]
fn every_recovered_language_redraws_the_recovered_text() {
    let Some(mut pack) = pack() else {
        return; // original archives are intentionally not distributed
    };
    let mut frames: Vec<(&str, Vec<u8>)> = Vec::new();
    let mut labels: Vec<(&str, Vec<u8>)> = Vec::new();
    let mut atlases: Vec<(&str, Vec<u8>)> = Vec::new();
    let mut raw_atlases: Vec<(&str, Vec<u8>)> = Vec::new();
    for locale in stalker_content::RECOVERED_LOCALES {
        pack.set_locale(locale.tag, &bundle_asset)
            .unwrap_or_else(|error| panic!("{}: {error}", locale.tag));
        assert_eq!(pack.locale().tag, locale.tag);
        let mut surface = Surface::new(FAITHFUL_LOGICAL_WIDTH, FAITHFUL_LOGICAL_HEIGHT);
        surface.begin_frame();
        MainMenuChrome::new(false).render(&mut surface, &pack);
        frames.push((locale.tag, surface.rgba().to_vec()));
        // Slot 42 is the recovered "sounds" label: three different words in
        // three different code pages.
        labels.push((
            locale.tag,
            pack.data.text.entry(42).expect("slot 42").to_vec(),
        ));
        // Both views of the fonts: the decoded drawing form and the parsed
        // pack the metric and atlas accessors read. A swap that moved one
        // and not the other shipped once already - the browser gate caught
        // `font_atlas_png` still serving the archive's own atlas after a
        // language change.
        atlases.push((locale.tag, pack.fonts[0].atlas.rgba.clone()));
        raw_atlases.push((locale.tag, pack.data.fonts[0].atlas.to_png()));
        assert_eq!(
            pack.data.fonts[0].glyph_width.len(),
            pack.fonts[0].glyph_width.len(),
            "{}: the two font views disagree on the glyph count",
            locale.tag
        );
    }
    let distinct = |what: &str, values: &[(&str, Vec<u8>)]| {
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
    // The Russian and English builds ship a byte-identical atlas - the very
    // fact `GlyphPage` documents - so only Czech can differ here.
    let czech = atlases
        .iter()
        .find(|(tag, _)| *tag == "cz")
        .expect("the Czech pack");
    let russian = atlases
        .iter()
        .find(|(tag, _)| *tag == "ru")
        .expect("the Russian pack");
    assert_ne!(
        czech.1, russian.1,
        "the Czech pack must bring its own font atlas, not borrow the Russian one"
    );
    assert_eq!(
        atlases
            .iter()
            .find(|(tag, _)| *tag == "en")
            .expect("the English pack")
            .1,
        russian.1,
        "the Russian and English builds ship a byte-identical font atlas"
    );
    let raw = |tag: &str| {
        raw_atlases
            .iter()
            .find(|(name, _)| *name == tag)
            .expect("the pack")
            .1
            .clone()
    };
    assert_ne!(
        raw("cz"),
        raw("ru"),
        "the parsed pack must carry the Czech atlas too, not only the decoded \
         faces: `font_atlas_png` and `font_metrics_json` read this one"
    );
    assert_eq!(raw("en"), raw("ru"));
}

/// A fresh profile opens in English, in pixels.
///
/// The player asked for English; the Russian N70 build stays the code and
/// content baseline. Those are separate facts and this holds both apart. The
/// tag alone would prove neither, because the flow can name a language its
/// pack never loaded - that is the exact disagreement
/// `a_failed_load_leaves_the_row_where_the_pack_is` exists to catch - so the
/// subject here is the drawn menu, every word of which is recovered text in
/// the recovered font.
#[test]
fn a_fresh_profile_opens_in_english() {
    let Some(mut pack) = pack() else {
        return; // original archives are intentionally not distributed
    };
    let menu = |pack: &ChromePack| {
        let mut surface = Surface::new(FAITHFUL_LOGICAL_WIDTH, FAITHFUL_LOGICAL_HEIGHT);
        surface.begin_frame();
        MainMenuChrome::new(false).render(&mut surface, pack);
        surface.rgba().to_vec()
    };
    // The pack a host has just loaded holds the bundle's root `d`, which is
    // the Russian baseline; the host then moves it to whatever language the
    // flow opens on. That pair is what a player actually meets.
    let flow = PlayChrome::new(false);
    assert_eq!(pack.locale().tag, "ru", "the root `d` is the Russian pack");
    pack.set_locale(flow.locale(), &bundle_asset)
        .unwrap_or_else(|error| panic!("{}: {error}", flow.locale()));
    let opened = menu(&pack);

    pack.set_locale("en", &bundle_asset).unwrap();
    let english = menu(&pack);
    pack.set_locale("ru", &bundle_asset).unwrap();
    let russian = menu(&pack);
    assert_ne!(
        english, russian,
        "the two packs draw the same menu, so this test cannot tell them apart"
    );
    assert_eq!(
        opened, english,
        "a fresh profile must open on English pixels"
    );
    // And the baseline is where it was: the bundle is still built from the
    // Russian archive, whose pack is still the root `d` this test loaded.
    assert_eq!(
        (
            stalker_content::RECOVERED_LOCALES[0].tag,
            stalker_content::RECOVERED_LOCALES[0].data_pack
        ),
        ("ru", "d")
    );
}

/// The language row is drawn at the size of the rows it sits beside.
///
/// A player reported this one and the picture is unambiguous. Every recovered
/// atlas draws its lowercase run as small capitals - they are the same cells
/// the digits `0` and `5` come from - and every recovered settings row is
/// spelled in it: `звуки` / `sounds` / `zvuk` over `вкл.` / `on` / `zap.`. An
/// uppercase `LANGUAGE` / `RU` reaches for the full-height capital cells
/// instead and stands a pixel taller than both rows above it. Nothing in the
/// model says so - the row's y, its font, its anchor and its column were all
/// already the recovered ones - so the gate has to be on the pixels.
///
/// The band is measured rather than written down: the recovered rows of the
/// recovered languages define it, and the language row has to occupy exactly
/// it in every language the row can reach. The draft languages' own rows
/// cannot serve as a reference - Polish spells slot 42 `dźwięki`, an acute
/// above the band and an ogonek below it - but the language row is ASCII in
/// every face, so it is held to the recovered band there too.
#[test]
fn the_language_row_is_drawn_at_the_size_of_the_rows_beside_it() {
    let Some(mut pack) = pack() else {
        return; // original archives are intentionally not distributed
    };
    // What the recovered rows measure, in every recovered language.
    let mut recovered: Option<Vec<usize>> = None;
    for locale in stalker_content::RECOVERED_LOCALES {
        pack.set_locale(locale.tag, &bundle_asset).unwrap();
        let frame = settings_on_language_row(&pack);
        for row in 0..stalker_present::screens::LANGUAGE_ROW {
            let band = row_text_rows(&frame, row);
            assert!(
                !band.is_empty(),
                "{} row {row} drew nothing, so it cannot say what a row's \
                 size is",
                locale.tag
            );
            assert!(
                band.windows(2).all(|pair| pair[1] == pair[0] + 1),
                "{} row {row} is not one contiguous band of text: {band:?}",
                locale.tag
            );
            match &recovered {
                None => recovered = Some(band),
                Some(expected) => assert_eq!(
                    expected, &band,
                    "{} row {row} disagrees with the recovered rows measured \
                     before it, so there is no single size to hold the \
                     language row to",
                    locale.tag
                ),
            }
        }
    }
    let recovered = recovered.expect("the recovered rows");
    // And the language row, in every language it can be showing.
    for locale in stalker_content::FONT_LOCALES {
        pack.set_locale(locale.tag, &bundle_asset)
            .unwrap_or_else(|error| panic!("{}: {error}", locale.tag));
        let frame = settings_on_language_row(&pack);
        let band = row_text_rows(&frame, stalker_present::screens::LANGUAGE_ROW);
        assert_eq!(
            band, recovered,
            "the language row occupies rows {band:?} of its band in {} while \
             the recovered rows occupy {recovered:?}",
            locale.tag
        );
    }
}

/// The language row cycles every offered language and asks the host to load
/// each one, and the row's own value changes with it.
#[test]
fn the_language_row_cycles_and_asks_the_host_to_load() {
    let Some(mut pack) = pack() else {
        return; // original archives are intentionally not distributed
    };
    let mut flow = PlayChrome::new(false);
    let mut dialogue = stalker_present::hud::DialogueChromeState::default();
    // What both hosts do at construction: the pack loads holding the bundle's
    // root `d`, and is then moved to the language a fresh profile opens on.
    // Skipping it would leave the row naming one language over another
    // language's pixels, which is the very thing the row must never do.
    pack.set_locale(flow.locale(), &bundle_asset).unwrap();
    open_settings(&mut flow, &pack);

    // Walk the cursor to the language row: the recovered two rows first.
    for _ in 0..stalker_present::screens::LANGUAGE_ROW {
        flow.handle_input(ChromeInput::Down, None, Some(&pack), &mut dialogue, 0);
    }
    let ChromeScreen::Settings(settings) = &flow.screen else {
        panic!("expected the settings screen");
    };
    assert_eq!(settings.selected, stalker_present::screens::LANGUAGE_ROW);

    // One full cycle: every offered language once, in order, back to the
    // start, with a host load asked for at every step. The drafts are in the
    // cycle because the player asked for them; the pack the host loads for
    // each is the generated one the bundle carries.
    let offered = stalker_content::FONT_LOCALES.len();
    let mut seen = vec![flow.locale()];
    let mut frames = vec![settings_pixels(&pack, &flow)];
    for _ in 0..offered {
        let actions = flow.handle_input(ChromeInput::Fire, None, Some(&pack), &mut dialogue, 0);
        let tag = match actions.as_slice() {
            [ChromeAction::SelectLocale { tag }] => *tag,
            other => panic!("the language row must ask the host to load, got {other:?}"),
        };
        pack.set_locale(tag, &bundle_asset)
            .unwrap_or_else(|error| panic!("{tag}: {error}"));
        seen.push(tag);
        frames.push(settings_pixels(&pack, &flow));
    }
    // The row itself is drawn, in every language, rather than merely present
    // in the model: its own band of the screen carries ink each time.
    for (index, frame) in frames.iter().enumerate() {
        assert!(
            language_row_glyph_pixels(frame, Half::Label) > 20,
            "the language row's label draws nothing in {} ({} lit pixels)",
            seen[index],
            language_row_glyph_pixels(frame, Half::Label)
        );
    }
    // The value half is checked by what it says rather than by how much ink
    // it has: the label's tail crosses into that half, so a count cannot tell
    // `ru` from an empty row, but no two of the six codes can paint the same
    // pixels.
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
    // offered language exactly once before coming home.
    let start = stalker_content::FONT_LOCALES
        .iter()
        .position(|locale| locale.tag == stalker_content::DEFAULT_LOCALE)
        .expect("the default is an offered language");
    let expected: Vec<&str> = (0..=offered)
        .map(|step| stalker_content::FONT_LOCALES[(start + step) % offered].tag)
        .collect();
    assert_eq!(seen, expected, "the row must cycle every offered language");
    assert_eq!(
        seen[0],
        stalker_content::DEFAULT_LOCALE,
        "a fresh profile opens on the default language"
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

    // The row toggles nothing: the recovered sound and vibration values are
    // exactly where they started.
    assert_eq!(flow.settings, [0, 1]);
}

/// Only the text table and the fonts move; the sprite and composite tables
/// stay the running build's.
///
/// The Czech pack is the sharp case: its `d` carries a *different* sprite
/// table, so a swap that took the whole pack would relayout the screen rather
/// than translate it.
#[test]
fn a_language_change_leaves_the_recovered_layout_alone() {
    let Some(mut pack) = pack() else {
        return; // original archives are intentionally not distributed
    };
    let baseline = pack.data.sprites.clone();
    // The claim is only worth making because the packs genuinely disagree:
    // the Czech build lays its 2D chrome out differently, so a swap that took
    // the whole pack would relayout the screen rather than translate it.
    let czech =
        stalker_formats::data_pack::parse(&bundle_asset("locales/cz/d").expect("the Czech pack"))
            .expect("the Czech pack parses");
    assert_ne!(
        czech.sprites, baseline,
        "the Czech and Russian sprite tables are identical, so this test \
         cannot tell a text swap from a whole-pack swap"
    );
    for locale in stalker_content::FONT_LOCALES {
        pack.set_locale(locale.tag, &bundle_asset)
            .unwrap_or_else(|error| panic!("{}: {error}", locale.tag));
        assert_eq!(
            pack.data.sprites, baseline,
            "{} moved the sprite table, which is layout rather than language",
            locale.tag
        );
        assert_eq!(
            pack.data.text.entry_count(),
            stalker_content::N70_TEXT_SLOT_COUNT,
            "{} changed the slot count",
            locale.tag
        );
    }
}

/// The language row's own label and value are drawable in every face the row
/// can be showing, which is why they are ASCII.
///
/// Encoding is not the whole claim, because a generated face numbers its cells
/// itself: `ChromePack::encode` reaches for the recovered code page, so for a
/// cut face the question is whether the two still agree on the characters this
/// row draws. They do, and for a stated reason - `font_build` keeps the basic
/// page whole and in its recovered order - but the row is where that promise
/// is cashed, so it is checked against the cut face's own page rather than
/// trusted.
#[test]
fn the_language_row_is_spellable_in_every_offered_font() {
    let Some(mut pack) = pack() else {
        return; // original archives are intentionally not distributed
    };
    let donors = donors().expect("the donor packs, since the archives are here");
    // Everything the row can ever be asked to draw: its label, and every
    // offered code - the row shows the *next* code before the host has
    // swapped the face under it.
    let drawn: Vec<&str> = std::iter::once(stalker_present::screens::LANGUAGE_ROW_LABEL)
        .chain(
            stalker_content::FONT_LOCALES
                .iter()
                .map(|locale| locale.code),
        )
        .collect();
    for locale in stalker_content::FONT_LOCALES.iter() {
        pack.set_locale(locale.tag, &bundle_asset)
            .unwrap_or_else(|error| panic!("{}: {error}", locale.tag));
        let cut = locale.generated.then(|| {
            stalker_content::generate_font_pack(locale, donors)
                .unwrap_or_else(|error| panic!("{}: {error}", locale.tag))
        });
        for text in &drawn {
            let glyphs = pack
                .encode(text)
                .unwrap_or_else(|missing| panic!("{}: cannot draw {missing:?}", locale.tag));
            assert_eq!(glyphs.len(), text.chars().count());
            if let Some(cut) = &cut {
                let own = cut
                    .font
                    .encode(text)
                    .unwrap_or_else(|missing| panic!("{}: cannot cut {missing:?}", locale.tag));
                assert_eq!(
                    glyphs,
                    own.iter().map(|&glyph| glyph as i8).collect::<Vec<_>>(),
                    "{}: the recovered page and the cut face disagree on \
                     {text:?}, so the row would draw the wrong cells",
                    locale.tag
                );
            }
        }
    }
}

/// A host that cannot load the asked-for language puts the row back.
///
/// The native `--jar` route carries only its own build's language, so this is
/// the ordinary case there rather than an edge one. A row left showing `en`
/// over Russian pixels is worse than a row that refuses to move.
#[test]
fn a_failed_load_leaves_the_row_where_the_pack_is() {
    let Some(mut pack) = pack() else {
        return; // original archives are intentionally not distributed
    };
    let only_baseline = |name: &str| (name == "d").then(|| bundle_asset("d")).flatten();
    let mut flow = PlayChrome::new(false);
    let mut dialogue = stalker_present::hud::DialogueChromeState::default();
    open_settings(&mut flow, &pack);
    for _ in 0..stalker_present::screens::LANGUAGE_ROW {
        flow.handle_input(ChromeInput::Down, None, Some(&pack), &mut dialogue, 0);
    }
    let actions = flow.handle_input(ChromeInput::Fire, None, Some(&pack), &mut dialogue, 0);
    let [ChromeAction::SelectLocale { tag }] = actions.as_slice() else {
        panic!("the row must ask the host to load: {actions:?}");
    };
    // The host tries and fails, then resyncs the row exactly as the two
    // frontends do.
    assert!(pack.set_locale(tag, &only_baseline).is_err());
    flow.set_locale(pack.locale().tag);
    assert_eq!(
        flow.locale(),
        pack.locale().tag,
        "the row and the pixels must agree after a refused load"
    );
}

/// A bundle without a locale pack says so instead of drawing blanks.
#[test]
fn a_missing_locale_pack_is_an_error_not_a_silent_fallback() {
    let Some(mut pack) = pack() else {
        return; // original archives are intentionally not distributed
    };
    let only_baseline = |name: &str| (name == "d").then(|| bundle_asset("d")).flatten();
    let error = pack.set_locale("cz", &only_baseline).unwrap_err();
    assert!(
        error.to_string().contains("locales/cz/d"),
        "the error must name the absent member: {error}"
    );
    assert_eq!(pack.locale().tag, "ru", "a failed swap changes nothing");
    // Polish is an offered language, and the bundle carries a generated pack
    // for it; a host whose archive does not is the case that matters here,
    // and the error has to name the member it went looking for.
    let error = pack.set_locale("pl", &only_baseline).unwrap_err();
    assert!(
        error.to_string().contains("locales/pl/d"),
        "the error must name the absent member: {error}"
    );
    assert_eq!(pack.locale().tag, "ru", "a failed swap changes nothing");
    let error = pack.set_locale("de", &bundle_asset).unwrap_err();
    assert!(
        error.to_string().contains("not a shipped language"),
        "a language the project cuts no face for is refused by name: {error}"
    );
}
