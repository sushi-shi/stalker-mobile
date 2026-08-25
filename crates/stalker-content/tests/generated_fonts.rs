//! Gates on the generated font faces.
//!
//! The faces are cut from `_originals` at build time and never committed, so
//! these gates skip when the archives are absent, exactly like the other
//! corpus-backed tests in this crate.
//!
//! Every gate here walks the language tree rather than a list of languages.
//! That is deliberate and it is the point of the design: a language added to
//! the tree is held to these same rules without an edit here, and a gate that
//! named its languages would be one more place to forget.
//!
//! What they hold is:
//!
//!   * every character of every language's own text draws from a real cell in
//!     that language's own face, with no fallback anywhere;
//!   * the marks are the recovered ones at the recovered offsets, which is the
//!     pin against re-centring a diacritic on its own bounding box;
//!   * a face carries its own language's letters and no other language's.
//!
//! The fourth gate — that a recovered language's generated face renders every
//! recovered text slot pixel for pixel like the recovered face — needs a
//! rasterizer and therefore lives in `stalker-present`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use stalker_content::{
    generate_font_pack, language_characters, AuthoredLanguages, FontDonors, GeneratedFontPack,
    Language, ACCENT_DONOR_ARCHIVE, ACCENT_DONOR_PAGE,
};
use stalker_formats::font_build::{
    Donor, GeneratedFont, GlyphDonor, GlyphOrigin, Mark, MarkKind, Recipe, BASE_PAGE_CELLS,
    DERIVATIONS,
};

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

/// The authored tree plus the donor packs it asks for, or nothing when the
/// original archives are absent — resources not fetched (`just bootstrap`).
fn tree() -> Option<(AuthoredLanguages, FontDonors)> {
    let authored = AuthoredLanguages::shipped().expect("the authored language tree reads");
    let archives = FontDonors::required_archives(authored.set());
    for archive in &archives {
        data_pack(archive)?;
    }
    let donors = FontDonors::read(&archives, &data_pack).expect("the donor packs parse");
    Some((authored, donors))
}

/// Every language's finished face, cut once.
fn faces(authored: &AuthoredLanguages, donors: &FontDonors) -> Vec<GeneratedFontPack> {
    authored
        .set()
        .iter()
        .map(|language| {
            let catalog = authored
                .catalog(&language.tag)
                .unwrap_or_else(|error| panic!("{}: {error}", language.tag));
            generate_font_pack(language, catalog.as_ref(), donors, authored.pages())
                .unwrap_or_else(|error| panic!("{}: {error}", language.tag))
        })
        .collect()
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
    let Some((authored, donors)) = tree() else {
        return;
    };
    for pack in faces(&authored, &donors) {
        let font = &pack.font;
        let slots = pack.pack.text.entry_count();
        assert_eq!(slots, 395, "{}: slot count", pack.tag);
        let mut drawn = 0;
        for slot in 0..slots {
            for &glyph in pack.pack.text.entry(slot).expect("slot present") {
                if glyph == 0xFF || glyph == 0xFE {
                    continue;
                }
                assert!(
                    (glyph as usize) < font.glyph_count(),
                    "{} slot {slot} uses glyph {glyph}, past the {} cells the face has",
                    pack.tag,
                    font.glyph_count()
                );
                drawn += 1;
            }
        }
        assert!(
            drawn > 10_000,
            "{} draws only {drawn} glyphs, so the table is not the shipped one",
            pack.tag
        );
    }
}

/// The same gate one level up: the shipped table itself re-encodes.
#[test]
fn every_shipped_slot_re_encodes_through_its_own_face() {
    let Some((authored, donors)) = tree() else {
        return;
    };
    for pack in faces(&authored, &donors) {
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
                pack.tag
            );
            assert_eq!(
                pack.font.encode(&text),
                Ok(entry.to_vec()),
                "{} slot {slot} does not re-encode",
                pack.tag
            );
        }
    }
}

/// The base donor of one language: its archive read through its own table.
fn base_donor(language: &Language, donors: &FontDonors) -> GlyphDonor {
    GlyphDonor::new(
        donors.pack(language.source_archive()).expect("the pack"),
        &language.font.page,
    )
    .expect("the donor decodes")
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
    let Some((authored, donors)) = tree() else {
        return;
    };
    let baseline = authored
        .set()
        .baseline()
        .expect("the tree names a baseline");
    let base = base_donor(baseline, &donors);
    let czech = GlyphDonor::new(
        donors.pack(ACCENT_DONOR_ARCHIVE).expect("the accent donor"),
        authored
            .pages()
            .get(ACCENT_DONOR_PAGE)
            .expect("the accent table"),
    )
    .expect("the accent donor decodes");
    let everything: BTreeSet<char> = DERIVATIONS
        .iter()
        .map(|(character, _)| *character)
        .collect();
    let font = GeneratedFont::cut(
        &stalker_formats::font_build::Donors {
            base: &base,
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
/// mark as it survives onto every derived letter any language actually draws.
#[test]
fn the_marks_are_the_donors_marks_at_the_donors_offsets() {
    let Some((authored, donors)) = tree() else {
        return;
    };
    let baseline = authored
        .set()
        .baseline()
        .expect("the tree names a baseline");
    let czech = GlyphDonor::new(
        donors.pack(ACCENT_DONOR_ARCHIVE).expect("the accent donor"),
        authored
            .pages()
            .get(ACCENT_DONOR_PAGE)
            .expect("the accent table"),
    )
    .expect("the accent donor decodes");
    let _ = baseline;

    // The recovered acute, right of centre in both cells. This is the offset
    // the whole gate exists for, so it is stated outright rather than only
    // differenced.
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

    // Every derived letter every face actually cut, differenced back out of
    // that face and compared with the recovered mark it was lifted from. No
    // language is named: whichever ones the tree holds, their derived letters
    // are all held to the recovered pixels.
    let recipes: BTreeMap<char, Recipe> = DERIVATIONS.iter().copied().collect();
    let mut checked = 0;
    let mut dotted_bars = 0;
    for (language, pack) in authored.set().iter().zip(faces(&authored, &donors)) {
        let base = base_donor(language, &donors);
        let donor_of = |donor: Donor| match donor {
            Donor::Base => &base,
            Donor::Czech => &czech,
        };
        for (&character, &index) in pack.font.page() {
            if !matches!(
                pack.font.origins().get(index as usize),
                Some(GlyphOrigin::Derived(_))
            ) {
                continue;
            }
            match recipes.get(&character).copied() {
                Some(Recipe::Marked(plain_letter, kind)) => {
                    let (donor, accented, plain) = kind.donor_pair();
                    let recovered = Mark::between(donor_of(donor), accented, plain)
                        .expect("the recovered mark");
                    let accented_cell = pack.font.cell_for(character).expect("the derived cell");
                    let base_cell = pack
                        .font
                        .cell_for(plain_letter)
                        .expect("the base cell the mark was laid over");
                    let lifted: Vec<(usize, usize)> = (0..accented_cell.height)
                        .flat_map(|y| (0..accented_cell.width).map(move |x| (x, y)))
                        .filter(|&(x, y)| accented_cell.pixel(x, y) && !base_cell.pixel(x, y))
                        .collect();
                    assert_eq!(
                        lifted, recovered.pixels,
                        "{}: the mark on {character:?} is not the recovered mark on {accented:?}",
                        pack.tag
                    );
                    checked += 1;
                }
                Some(Recipe::DottedBar { bar_top }) => {
                    // The one pair drawn from rules rather than from a base
                    // cell: the recovered `I` and `i` are single-pixel bars
                    // with nowhere to put two dots. The dots still have to sit
                    // on the row the recovered diaeresis of the same case uses.
                    let kind = if character.is_uppercase() {
                        MarkKind::DiaeresisUpper
                    } else {
                        MarkKind::DiaeresisLower
                    };
                    let (donor, accented, plain) = kind.donor_pair();
                    let recovered = Mark::between(donor_of(donor), accented, plain)
                        .expect("the recovered diaeresis");
                    let cell = pack.font.cell_for(character).expect("the dotted bar");
                    assert_eq!(cell.width, 3, "{character:?} needs room for two dots");
                    let dot_rows: BTreeSet<usize> = (0..cell.height)
                        .filter(|&y| cell.pixel(0, y) || cell.pixel(2, y))
                        .collect();
                    let (mark_row, _) = recovered.rows().expect("the diaeresis has rows");
                    assert_eq!(
                        dot_rows,
                        BTreeSet::from([mark_row]),
                        "{}: {character:?}'s dots are not on the recovered diaeresis row",
                        pack.tag
                    );
                    assert_eq!(
                        mark_row + 1,
                        bar_top,
                        "{}: {character:?}'s bar does not start under its dots",
                        pack.tag
                    );
                    let stem: Vec<bool> =
                        (bar_top..cell.height).map(|y| cell.pixel(1, y)).collect();
                    assert!(
                        stem.iter().any(|&inked| inked),
                        "{}: {character:?} draws no bar",
                        pack.tag
                    );
                    dotted_bars += 1;
                    checked += 1;
                }
                Some(_) | None => {}
            }
        }
    }
    assert!(
        checked > 0,
        "no face drew a derived letter, so this gate proved nothing"
    );
    assert!(
        dotted_bars > 0,
        "no face drew a dotted bar, so its rule proved nothing"
    );
    // The caron is lifted only to locate an overdot, so its own geometry is
    // pinned here rather than through a derived letter.
    let caron_upper = Mark::between(&czech, 'Ž', 'Z').expect("the uppercase caron");
    let caron_lower = Mark::between(&czech, 'ž', 'z').expect("the lowercase caron");
    assert_eq!(caron_upper.columns(), Some((1, 3)));
    assert_eq!(caron_upper.rows(), Some((0, 1)));
    assert_eq!(caron_lower.columns(), Some((0, 2)));
    assert_eq!(caron_lower.rows(), Some((1, 2)));
    assert_eq!(MarkKind::CaronUpper.donor_pair(), (Donor::Czech, 'Ž', 'Z'));
}

/// Gate 4: a face carries its own language's letters and no other's.
///
/// The rule is exact rather than a list of letters: a face draws the basic run
/// — kept whole because the recovered drawing code reaches some of its cells by
/// raw index — plus exactly the characters that language's own text uses, and
/// nothing else. Stated that way it holds for a language nobody has thought of
/// yet, and it fails the moment a face reaches for the union of what an atlas
/// happens to hold.
#[test]
fn each_face_holds_its_own_language_and_not_another() {
    let Some((authored, donors)) = tree() else {
        return;
    };
    for language in authored.set().iter() {
        let catalog = authored.catalog(&language.tag).expect("the catalog parses");
        let pack = generate_font_pack(language, catalog.as_ref(), &donors, authored.pages())
            .expect("the face cuts");
        let own = language_characters(language, catalog.as_ref(), &donors)
            .expect("the language's own characters");
        let donor = base_donor(language, &donors);
        // Every reading of the basic run, aliases included: the digits `0`
        // and `5` have no cell of their own and are read off the `o` and `s`
        // cells, so a face that keeps the run keeps them too.
        let basic: BTreeSet<char> = language
            .font
            .page
            .readings()
            .filter(|&(glyph, _)| (glyph as usize) < BASE_PAGE_CELLS)
            .map(|(_, character)| character)
            .collect();

        for character in pack.font.page().keys() {
            assert!(
                own.contains(character) || basic.contains(character),
                "{} carries {character:?}, which is neither its own text nor the basic run",
                language.tag
            );
        }
        for character in &own {
            assert!(
                pack.font.page().contains_key(character),
                "{} does not draw {character:?}, which its own text spells with",
                language.tag
            );
        }

        // The basic run stays whole and in place, because the recovered
        // drawing code reaches some cells by raw index rather than through the
        // page: `drawUnsignedInteger` uses the digit value itself, and
        // `drawGlyphRangeWithDecimalPoint` hard-codes cell 63 as the separator
        // (`bitmap_font.rs` draws glyph 63 for `DECIMAL_POINT_GLYPH`). Both
        // live inside the prefix, so a face that reindexed it would print
        // letters where the HUD wants numbers.
        for glyph in 0..BASE_PAGE_CELLS {
            assert_eq!(
                pack.font.origins()[glyph],
                GlyphOrigin::Recovered {
                    donor: Donor::Base,
                    glyph: glyph as u8
                },
                "{} moved basic-page cell {glyph}",
                language.tag
            );
            assert_eq!(
                pack.font.cell(glyph),
                donor.cell_at(glyph),
                "{} redrew basic-page cell {glyph}",
                language.tag
            );
        }
        for digit in 0..10usize {
            assert_eq!(
                pack.font.cell(digit),
                donor.cell_at(digit),
                "{}: digit cell {digit} moved",
                language.tag
            );
        }
        assert_eq!(
            pack.font.cell(63),
            donor.cell_at(63),
            "{}: the decimal separator cell moved",
            language.tag
        );
    }
}
