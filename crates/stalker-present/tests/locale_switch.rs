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

use std::path::PathBuf;

use stalker_present::pack::ChromePack;
use stalker_present::screens::{
    ChromeAction, ChromeInput, ChromeScreen, MainMenuChrome, PlayChrome,
};
use stalker_present::surface::Surface;
use stalker_present::{FAITHFUL_LOGICAL_HEIGHT, FAITHFUL_LOGICAL_WIDTH};

/// The recovered archives, resolved as the play bundle names them: the
/// baseline build's own members plus the other two languages' `d` packs.
///
/// `stalker-play-export` performs this same mapping when it writes the
/// bundle, so a test that resolves the members this way is exercising the
/// shipped layout rather than inventing one.
fn bundle_asset(name: &str) -> Option<Vec<u8>> {
    let originals = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_originals");
    let (archive, member) = match name {
        "locales/en/d" => ("nokia-6630_en.jar", "d"),
        "locales/cz/d" => ("nokia-n70_cz.jar", "d"),
        other => ("nokia-n70_ru.jar", other),
    };
    let bytes = std::fs::read(originals.join(archive)).ok()?;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).ok()?;
    let mut entry = zip.by_name(member).ok()?;
    let mut data = Vec::new();
    std::io::Read::read_to_end(&mut entry, &mut data).ok()?;
    Some(data)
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

/// Lit pixels in one half of the language row's own band.
///
/// The whole screen is opaque - the recovered settings paint fills it black
/// first - so counting alpha measures nothing. What separates drawn glyphs
/// from the framed background is brightness, and splitting the band in two
/// separates the row's label (drawn left) from its value (drawn right), so
/// each can be required independently. An earlier version counted alpha over
/// the whole band and passed with the label deleted.
fn language_row_glyph_pixels(frame: &[u8], half: Half) -> usize {
    const CONTENT_X: usize = 35;
    const CONTENT_WIDTH: usize = 105;
    const CONTENT_Y: usize = 45;
    const LIST_ROW_HEIGHT: usize = 21;
    const LINE_HEIGHT: usize = 15;
    let top = CONTENT_Y + LIST_ROW_HEIGHT * stalker_present::screens::LANGUAGE_ROW + 3;
    let middle = CONTENT_X + CONTENT_WIDTH / 2;
    let (first, last) = match half {
        Half::Label => (CONTENT_X, middle),
        Half::Value => (middle, CONTENT_X + CONTENT_WIDTH),
    };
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

/// The raw pixels of one half of the language row's band.
fn language_row_band(frame: &[u8], half: Half) -> Vec<u8> {
    const CONTENT_X: usize = 35;
    const CONTENT_WIDTH: usize = 105;
    const CONTENT_Y: usize = 45;
    const LIST_ROW_HEIGHT: usize = 21;
    const LINE_HEIGHT: usize = 15;
    let top = CONTENT_Y + LIST_ROW_HEIGHT * stalker_present::screens::LANGUAGE_ROW + 3;
    let middle = CONTENT_X + CONTENT_WIDTH / 2;
    let (first, last) = match half {
        Half::Label => (CONTENT_X, middle),
        Half::Value => (middle, CONTENT_X + CONTENT_WIDTH),
    };
    let width = FAITHFUL_LOGICAL_WIDTH as usize;
    (top..top + LINE_HEIGHT)
        .flat_map(|y| (first * 4..last * 4).map(move |offset| frame[y * width * 4 + offset]))
        .collect()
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

/// The language row cycles the recovered languages and asks the host to load
/// each one, and the row's own value changes with it.
#[test]
fn the_language_row_cycles_and_asks_the_host_to_load() {
    let Some(mut pack) = pack() else {
        return; // original archives are intentionally not distributed
    };
    let mut flow = PlayChrome::new(false);
    let mut dialogue = stalker_present::hud::DialogueChromeState::default();
    open_settings(&mut flow, &pack);

    // Walk the cursor to the language row: the recovered two rows first.
    for _ in 0..stalker_present::screens::LANGUAGE_ROW {
        flow.handle_input(ChromeInput::Down, None, Some(&pack), &mut dialogue, 0);
    }
    let ChromeScreen::Settings(settings) = &flow.screen else {
        panic!("expected the settings screen");
    };
    assert_eq!(settings.selected, stalker_present::screens::LANGUAGE_ROW);

    // One full cycle: every recovered language once, in order, back to the
    // start, with a host load asked for at every step.
    let mut seen = vec![flow.locale()];
    let mut frames = vec![settings_pixels(&pack, &flow)];
    for _ in 0..stalker_content::RECOVERED_LOCALES.len() {
        let actions = flow.handle_input(ChromeInput::Fire, None, Some(&pack), &mut dialogue, 0);
        let tag = match actions.as_slice() {
            [ChromeAction::SelectLocale { tag }] => *tag,
            other => panic!("the language row must ask the host to load, got {other:?}"),
        };
        pack.set_locale(tag, &bundle_asset).unwrap();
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
    // it has: the framed list already lights pixels on that side, so a count
    // cannot tell `RU` from an empty row, but `RU`, `EN` and `CZ` cannot all
    // paint the same pixels.
    let value_half = |frame: &Vec<u8>| language_row_band(frame, Half::Value);
    for (index, frame) in frames
        .iter()
        .enumerate()
        .take(stalker_content::RECOVERED_LOCALES.len())
    {
        for (other_index, other) in frames
            .iter()
            .enumerate()
            .take(stalker_content::RECOVERED_LOCALES.len())
            .skip(index + 1)
        {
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
    let expected: Vec<&str> = stalker_content::RECOVERED_LOCALES
        .iter()
        .map(|locale| locale.tag)
        .chain(std::iter::once(stalker_content::RECOVERED_LOCALES[0].tag))
        .collect();
    assert_eq!(
        seen, expected,
        "the row must cycle every recovered language"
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
    for locale in stalker_content::RECOVERED_LOCALES {
        pack.set_locale(locale.tag, &bundle_asset).unwrap();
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

/// The language row's own label and value are drawable in every recovered
/// font, which is why they are ASCII.
#[test]
fn the_language_row_is_spellable_in_every_recovered_font() {
    let Some(mut pack) = pack() else {
        return; // original archives are intentionally not distributed
    };
    for locale in stalker_content::RECOVERED_LOCALES {
        pack.set_locale(locale.tag, &bundle_asset).unwrap();
        for text in ["LANGUAGE", locale.code] {
            let glyphs = pack
                .encode(text)
                .unwrap_or_else(|missing| panic!("{}: cannot draw {missing:?}", locale.tag));
            assert_eq!(glyphs.len(), text.chars().count());
        }
        // Every other recovered language's code has to be drawable too: the
        // row shows the *next* code before the host has swapped the font.
        for other in stalker_content::RECOVERED_LOCALES {
            assert!(
                pack.encode(other.code).is_ok(),
                "{} cannot spell {}",
                locale.tag,
                other.code
            );
        }
    }
}

/// A host that cannot load the asked-for language puts the row back.
///
/// The native `--jar` route carries only its own build's language, so this is
/// the ordinary case there rather than an edge one. A row left showing `EN`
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
    // Polish is a shipped language now - the bundle carries a generated font
    // resource for it - but these recovered archives are not the bundle, so
    // the member is simply absent and the error has to say which one.
    let error = pack.set_locale("pl", &bundle_asset).unwrap_err();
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
