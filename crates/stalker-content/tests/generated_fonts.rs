//! Gates on the generated font faces.
//!
//! The faces are cut from `_originals` at build time and never committed, so
//! these gates skip when the archives are absent, exactly like the other
//! corpus-backed tests in this crate. What they hold is:
//!
//!   * every character of every language's own text draws from a real cell in
//!     that language's own face, with no fallback anywhere;
//!   * the marks are the recovered ones at the recovered offsets, which is the
//!     pin against re-centring a diacritic on its own bounding box;
//!   * a face carries its own language's letters and no other language's.
//!
//! The fourth gate — that the generated Russian, English and Czech faces
//! render every recovered text slot pixel for pixel like the recovered face —
//! needs a rasterizer and therefore lives in `stalker-present`.

use std::collections::BTreeSet;
use std::path::PathBuf;

use stalker_content::{
    font_locale, generate_font_pack, generate_font_packs, FontDonors, FONT_DONOR_ARCHIVES,
    FONT_LOCALES,
};
use stalker_formats::font_build::{Donor, GlyphDonor, GlyphOrigin, Mark, MarkKind};
use stalker_formats::text::GlyphPage;

/// The `d` member of one recovered archive.
fn data_pack(archive: &str) -> Option<Vec<u8>> {
    let originals = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_originals");
    let bytes = std::fs::read(originals.join(archive)).ok()?;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).ok()?;
    let mut entry = zip.by_name("d").ok()?;
    let mut data = Vec::new();
    std::io::Read::read_to_end(&mut entry, &mut data).ok()?;
    Some(data)
}

fn donors() -> Option<FontDonors> {
    // The original archives are intentionally not distributed.
    for archive in FONT_DONOR_ARCHIVES {
        data_pack(archive)?;
    }
    Some(FontDonors::read(&data_pack).expect("the recovered donor packs parse"))
}

/// Gate 2: every character of every language's own text has a real cell.
///
/// "No fallback" is the sharp half. `BitmapFont` draws nothing for an index it
/// has no cell for and still advances by the fallback width, so a face missing
/// a letter does not fail loudly - it silently prints a hole. Encoding through
/// the generated page therefore has to succeed for every slot, and the index it
/// returns has to be inside the cell table.
#[test]
fn every_language_draws_its_own_text_without_a_single_fallback() {
    let Some(donors) = donors() else {
        return;
    };
    for pack in generate_font_packs(&donors).expect("every face cuts") {
        let font = &pack.font;
        let slots = pack.pack.text.entry_count();
        assert_eq!(slots, 395, "{}: slot count", pack.locale.tag);
        let mut drawn = 0;
        for slot in 0..slots {
            for &glyph in pack.pack.text.entry(slot).expect("slot present") {
                if glyph == 0xFF || glyph == 0xFE {
                    continue;
                }
                assert!(
                    (glyph as usize) < font.glyph_count(),
                    "{} slot {slot} uses glyph {glyph}, past the {} cells the face has",
                    pack.locale.tag,
                    font.glyph_count()
                );
                drawn += 1;
            }
        }
        assert!(
            drawn > 10_000,
            "{} draws only {drawn} glyphs, so the table is not the shipped one",
            pack.locale.tag
        );
    }
}

/// The same gate one level up: the catalog text itself encodes.
#[test]
fn every_catalog_character_encodes_through_its_own_face() {
    let Some(donors) = donors() else {
        return;
    };
    for locale in &FONT_LOCALES {
        let pack = generate_font_pack(locale, &donors).expect("the face cuts");
        for slot in 0..pack.pack.text.entry_count() {
            let entry = pack.pack.text.entry(slot).expect("slot present");
            let text: String = entry
                .iter()
                .map(|&glyph| match glyph {
                    0xFF => ' ',
                    0xFE => '\n',
                    other => *pack
                        .font
                        .page()
                        .iter()
                        .find(|(_, &index)| index == other)
                        .map(|(character, _)| character)
                        .unwrap_or(&'\u{fffd}'),
                })
                .collect();
            assert!(
                !text.contains('\u{fffd}'),
                "{} slot {slot} holds a glyph the face's own page cannot read",
                locale.tag
            );
            assert_eq!(
                pack.font.encode(&text),
                Ok(entry.to_vec()),
                "{} slot {slot} does not re-encode",
                locale.tag
            );
        }
    }
}

/// Every recipe in the table draws, including the ones no catalog reaches.
///
/// A face carries only its own language, so most languages exercise only part
/// of the derivation table and a broken entry could sit there unbuilt for as
/// long as no catalog happened to spell with it. This cuts one face that asks
/// for every derived letter at once, which is the only place the unreached
/// entries are ever built. It caught exactly that: an uppercase `Ґ` added by
/// symmetry with `ґ` put its hook on row 2, where `Г`'s bar already is.
#[test]
fn every_recipe_draws() {
    let Some(donors) = donors() else {
        return;
    };
    let russian = GlyphDonor::new(
        donors.pack("nokia-n70_ru.jar").expect("the Russian pack"),
        GlyphPage::Russian,
    )
    .expect("the Russian donor decodes");
    let czech = GlyphDonor::new(
        donors.pack("nokia-n70_cz.jar").expect("the Czech pack"),
        GlyphPage::Czech,
    )
    .expect("the Czech donor decodes");
    let everything: BTreeSet<char> = stalker_formats::font_build::DERIVATIONS
        .iter()
        .map(|(character, _)| *character)
        .collect();
    let font = stalker_formats::font_build::GeneratedFont::cut(
        &stalker_formats::font_build::Donors {
            base: &russian,
            czech: &czech,
        },
        &everything,
    )
    .expect("every recipe in the table draws");
    for character in &everything {
        let cell = font
            .cell_for(*character)
            .unwrap_or_else(|| panic!("{character:?} has no cell"));
        assert!(
            cell.ink.iter().any(|&inked| inked),
            "{character:?} draws an empty cell"
        );
    }
}

/// Gate 3: the marks are the recovered ones, at the recovered offsets.
///
/// The recovered acute deliberately sits right of centre - columns 2-3 of both
/// the 4-wide lowercase and the 5-wide uppercase cell. Re-centring it on its
/// own bounding box drags it to columns 1-2, where it reads as broken beside
/// every recovered accent next to it. That mistake has been made once already,
/// so this pins the offsets from both ends: the donor's own columns, and the
/// mark as it survives onto a derived letter.
#[test]
fn the_marks_are_the_donors_marks_at_the_donors_offsets() {
    let Some(donors) = donors() else {
        return;
    };
    let russian = GlyphDonor::new(
        donors.pack("nokia-n70_ru.jar").expect("the Russian pack"),
        GlyphPage::Russian,
    )
    .expect("the Russian donor decodes");
    let czech = GlyphDonor::new(
        donors.pack("nokia-n70_cz.jar").expect("the Czech pack"),
        GlyphPage::Czech,
    )
    .expect("the Czech donor decodes");

    let acute_upper = Mark::between(&czech, 'Á', 'A').expect("the uppercase acute");
    let acute_lower = Mark::between(&czech, 'á', 'a').expect("the lowercase acute");
    assert_eq!(
        acute_upper.columns(),
        Some((2, 3)),
        "the uppercase acute sits right of centre; centred it would be columns 1-2"
    );
    assert_eq!(acute_upper.rows(), Some((0, 1)));
    assert_eq!(
        acute_lower.columns(),
        Some((2, 3)),
        "the lowercase acute sits right of centre in its 4-wide cell"
    );
    assert_eq!(acute_lower.rows(), Some((1, 2)));

    let breve_upper = Mark::between(&russian, 'Й', 'И').expect("the uppercase breve");
    let breve_lower = Mark::between(&russian, 'й', 'и').expect("the lowercase breve");
    let diaeresis_upper = Mark::between(&russian, 'Ё', 'Е').expect("the uppercase diaeresis");
    let diaeresis_lower = Mark::between(&russian, 'ё', 'е').expect("the lowercase diaeresis");

    // The mark as it survives onto a derived letter, differenced back out of
    // the generated face.
    let lifted = |tag: &str, accented: char, base: char| {
        let locale = font_locale(tag).expect("a face is cut for this language");
        let pack = generate_font_pack(locale, &donors).expect("the face cuts");
        let accented = pack
            .font
            .cell_for(accented)
            .unwrap_or_else(|| panic!("{tag} draws {accented:?}"))
            .clone();
        let base = pack
            .font
            .cell_for(base)
            .unwrap_or_else(|| panic!("{tag} draws {base:?}"))
            .clone();
        let mut pixels = Vec::new();
        for y in 0..accented.height {
            for x in 0..accented.width {
                if accented.pixel(x, y) && !base.pixel(x, y) {
                    pixels.push((x, y));
                }
            }
        }
        pixels
    };

    assert_eq!(
        lifted("pl", 'ś', 's'),
        acute_lower.pixels,
        "the acute on `ś` is not the acute on `á`"
    );
    assert_eq!(
        lifted("pl", 'Ś', 'S'),
        acute_upper.pixels,
        "the acute on `Ś` is not the acute on `Á`"
    );
    assert_eq!(
        lifted("be", 'ў', 'у'),
        breve_lower.pixels,
        "the breve on `ў` is not the breve on `й`"
    );
    assert_eq!(
        lifted("be", 'Ў', 'У'),
        breve_upper.pixels,
        "the breve on `Ў` is not the breve on `Й`"
    );

    // `Ї` and `ї` are the one pair drawn from rules rather than from a base
    // cell, because the recovered `I` and `i` are single-pixel bars with
    // nowhere to put two dots. Their dots still have to sit on the row the
    // recovered diaeresis uses, and their bar has to be the recovered bar.
    let uk = generate_font_pack(font_locale("uk").expect("uk"), &donors).expect("the uk face cuts");
    for (dotted, plain, diaeresis) in [('Ї', 'І', &diaeresis_upper), ('ї', 'і', &diaeresis_lower)]
    {
        let cell = uk.font.cell_for(dotted).expect("the dotted bar");
        let bar = uk.font.cell_for(plain).expect("the recovered bar");
        assert_eq!(cell.width, 3, "{dotted:?} needs room for two dots");
        let dot_rows: BTreeSet<usize> = (0..cell.height)
            .filter(|&y| cell.pixel(0, y) || cell.pixel(2, y))
            .collect();
        let (mark_row, _) = diaeresis.rows().expect("the diaeresis has rows");
        assert_eq!(
            dot_rows,
            BTreeSet::from([mark_row]),
            "{dotted:?}'s dots are not on the recovered diaeresis row"
        );
        let stem: Vec<bool> = (0..cell.height).map(|y| cell.pixel(1, y)).collect();
        let recovered: Vec<bool> = (0..bar.height).map(|y| bar.pixel(0, y)).collect();
        assert_eq!(
            stem, recovered,
            "{dotted:?}'s bar is not the recovered {plain:?} bar"
        );
    }

    // The caron is lifted only to locate the Polish overdot, so what it pins
    // is the dot: the caron's middle column, on the caron's row nearest the
    // letter.
    let caron_upper = Mark::between(&czech, 'Ž', 'Z').expect("the uppercase caron");
    let caron_lower = Mark::between(&czech, 'ž', 'z').expect("the lowercase caron");
    assert_eq!(caron_upper.columns(), Some((1, 3)));
    assert_eq!(caron_upper.rows(), Some((0, 1)));
    assert_eq!(caron_lower.columns(), Some((0, 2)));
    assert_eq!(caron_lower.rows(), Some((1, 2)));
    assert_eq!(lifted("pl", 'Ż', 'Z'), [(2, 1)]);
    assert_eq!(lifted("pl", 'ż', 'z'), [(1, 2)]);
    assert_eq!(MarkKind::CaronUpper.donor_pair(), (Donor::Czech, 'Ž', 'Z'));
}

/// Gate 4: a face carries its own language's letters and no other's.
#[test]
fn each_face_holds_its_own_language_and_not_another() {
    let Some(donors) = donors() else {
        return;
    };
    let page = |tag: &str| {
        let locale = font_locale(tag).expect("a face is cut for this language");
        let pack = generate_font_pack(locale, &donors).expect("the face cuts");
        pack.font.page().keys().copied().collect::<BTreeSet<char>>()
    };
    let belarusian = page("be");
    let ukrainian = page("uk");
    let polish = page("pl");

    for letter in ['Ў', 'ў', 'І', 'і'] {
        assert!(belarusian.contains(&letter), "be must draw {letter:?}");
    }
    for letter in ['Є', 'є', 'Ї', 'ї', 'Ґ', 'ґ'] {
        assert!(
            !belarusian.contains(&letter),
            "be must not carry the Ukrainian {letter:?}"
        );
    }
    // The catalog decides the case, not the alphabet chart: Ukrainian spells
    // its slots with lowercase `є` and `ґ` and with uppercase `Ї`, and never
    // reaches for uppercase `Є` or `Ґ` at all.
    for letter in ['є', 'Ї', 'ї', 'ґ', 'І', 'і'] {
        assert!(ukrainian.contains(&letter), "uk must draw {letter:?}");
    }
    for letter in ['Є', 'Ґ'] {
        assert!(
            !ukrainian.contains(&letter),
            "{letter:?} appears nowhere in the Ukrainian catalog"
        );
    }
    for letter in ['Ў', 'ў'] {
        assert!(
            !ukrainian.contains(&letter),
            "uk must not carry the Belarusian {letter:?}"
        );
    }
    // Letters Russian spells with and neither of these two languages does.
    for letter in ['ы', 'ъ', 'э', 'ё'] {
        assert!(
            !ukrainian.contains(&letter),
            "uk must not carry the Russian {letter:?}"
        );
    }
    for letter in ['щ', 'ъ', 'Щ', 'Ъ'] {
        assert!(
            !belarusian.contains(&letter),
            "be must not carry the Russian {letter:?}"
        );
    }
    // Belarusian spells with `і` where Russian spells with `и`, and the face
    // still carries `и`: the draft catalog leaves exactly one Russianism in
    // slot 234. The character set is the catalog's, warts included, which is
    // the point - a face is cut for the text it has to draw, not for an
    // alphabet chart.
    assert!(belarusian.contains(&'и'));
    // Polish is Latin throughout: no Cyrillic reading may reach its page.
    assert!(
        !polish
            .iter()
            .any(|character| ('\u{0400}'..'\u{0500}').contains(character)),
        "the Polish face carries Cyrillic"
    );
    // The three uppercase accents the Polish catalog never uses stay out, and
    // the six it does use stay in.
    for letter in ['Ć', 'Ę', 'Ń'] {
        assert!(
            !polish.contains(&letter),
            "{letter:?} appears nowhere in the Polish catalog"
        );
    }
    for letter in ['Ą', 'Ł', 'Ś', 'Ź', 'Ż', 'Ó'] {
        assert!(polish.contains(&letter), "pl must draw {letter:?}");
    }
    for letter in ['ą', 'ć', 'ę', 'ł', 'ń', 'ó', 'ś', 'ź', 'ż'] {
        assert!(polish.contains(&letter), "pl must draw {letter:?}");
    }

    // Every face keeps the basic page whole and in place, because the
    // recovered drawing code reaches some cells by raw index rather than
    // through the page: `drawUnsignedInteger` uses the digit value itself, and
    // `drawGlyphRangeWithDecimalPoint` hard-codes cell 63 as the separator
    // (`bitmap_font.rs` draws glyph 63 for `DECIMAL_POINT_GLYPH`). Both live
    // inside the prefix, so a face that reindexed it would print letters where
    // the HUD wants numbers.
    for locale in &FONT_LOCALES {
        let pack = generate_font_pack(locale, &donors).expect("the face cuts");
        let donor = GlyphDonor::new(
            donors.pack(locale.source_archive).expect("the donor pack"),
            locale.page,
        )
        .expect("the donor decodes");
        for digit in 0..10u8 {
            assert_eq!(
                pack.font.cell(digit as usize),
                donor.cell_at(digit as usize),
                "{}: digit cell {digit} moved",
                locale.tag
            );
        }
        assert_eq!(
            pack.font.cell(63),
            donor.cell_at(63),
            "{}: the decimal separator cell moved",
            locale.tag
        );
    }
    for locale in &FONT_LOCALES {
        let pack = generate_font_pack(locale, &donors).expect("the face cuts");
        let donor = GlyphDonor::new(
            donors.pack(locale.source_archive).expect("the donor pack"),
            locale.page,
        )
        .expect("the donor decodes");
        for glyph in 0..stalker_formats::font_build::BASE_PAGE_CELLS {
            assert_eq!(
                pack.font.origins()[glyph],
                GlyphOrigin::Recovered {
                    donor: Donor::Base,
                    glyph: glyph as u8
                },
                "{} moved basic-page cell {glyph}",
                locale.tag
            );
            assert_eq!(
                pack.font.cell(glyph),
                donor.cell_at(glyph),
                "{} redrew basic-page cell {glyph}",
                locale.tag
            );
        }
    }
}

/// The per-language shape of the finished resources, as one readable ledger.
#[test]
fn the_generated_faces_have_the_reviewed_shape() {
    let Some(donors) = donors() else {
        return;
    };
    let mut ledger = Vec::new();
    for pack in generate_font_packs(&donors).expect("every face cuts") {
        ledger.push((
            pack.locale.tag,
            pack.font.glyph_count(),
            pack.font.new_artwork(),
            pack.bytes.len(),
        ));
    }
    println!("tag  cells  new artwork  pack bytes");
    for (tag, cells, artwork, bytes) in &ledger {
        println!("{tag:<4} {cells:>5} {artwork:>12} {bytes:>11}");
    }
    for (tag, cells, _, _) in &ledger {
        assert!(
            *cells <= 128,
            "{tag} needs {cells} cells, past the range the corpus exercises"
        );
    }
    // English is the basic page and nothing else: the one shipped language a
    // recovered atlas draws outright.
    let english = ledger.iter().find(|(tag, ..)| *tag == "en").expect("en");
    assert_eq!(
        (english.1, english.2),
        (stalker_formats::font_build::BASE_PAGE_CELLS, 0)
    );
    // The recovered languages need no artwork at all; that is what makes gate
    // 1 provable.
    for tag in ["ru", "en", "cz"] {
        let row = ledger.iter().find(|(name, ..)| *name == tag).expect("row");
        assert_eq!(row.2, 0, "{tag} should need no new artwork");
    }
    for tag in ["be", "uk", "pl"] {
        let row = ledger.iter().find(|(name, ..)| *name == tag).expect("row");
        assert!(row.2 > 0, "{tag} should need new artwork");
    }
}
