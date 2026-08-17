//! Glyph-index text decoding and the recovered font code pages.
//!
//! The original has no character encoding: it blits atlas cells, so a text
//! slot is a run of glyph indices into that build's bitmap font. Each shipped
//! language therefore carries its own *code page* — the reading of every atlas
//! cell — and the pages are not extensions of one another. [`GlyphPage`] owns
//! those readings so decoding, encoding, and coverage audits all consult one
//! table instead of re-deriving the alphabet locally.

use std::fmt::Write as _;

/// Glyphs 0-77 of the Russian and English atlases, which ship byte-identical
/// font data. The compact font deliberately reuses lowercase `o` for digit `0`
/// and lowercase `s` for digit `5`, so those decimal digits have no distinct
/// glyph.
///
/// This is *not* a universal prefix: the Czech atlas interleaves its accented
/// letters into the alphabet from glyph 10 onwards and shares only the digits,
/// which is why [`GlyphPage::Czech`] carries a page of its own.
pub const BASIC_GLYPHS_TEXT: &str =
    "o1234s6789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnpqrtuvwxyz=:.,!?+-#/\\'\"()$%&";

/// [`BASIC_GLYPHS_TEXT`] as the byte table the decoder indexes. The two are
/// one owner and one derived view, never two literals to keep in step.
pub const BASIC_GLYPHS: &[u8; 78] = match BASIC_GLYPHS_TEXT.as_bytes().first_chunk::<78>() {
    Some(page) => page,
    None => panic!("the basic page has exactly 78 cells"),
};

/// Glyphs 78-117 of the Russian atlas, in index order: the Cyrillic letters
/// with no Latin-shaped cell to share. The asymmetry is real — uppercase `П`
/// needs its own glyph while lowercase `п` reuses Latin `n`, and lowercase `т`
/// needs its own while uppercase `Т` reuses Latin `T`.
pub const RUSSIAN_EXTRA_GLYPHS: &str = "БГДЁЖЗИЙЛПФЦЧЩЪЫЬЭЮЯбгдёжзийлтфцчщъыьэюя";

/// The Cyrillic readings of the Latin-shaped cells, as `(glyph, character)`.
/// The Russian build spells these letters with the very same atlas cells the
/// English build uses for Latin, which is why the two builds ship a
/// byte-identical font.
pub const RUSSIAN_HOMOGLYPHS: &[(u8, char)] = &[
    (0, 'о'),
    (10, 'А'),
    (11, 'В'),
    (12, 'С'),
    (14, 'Е'),
    (17, 'Н'),
    (20, 'К'),
    (22, 'М'),
    (24, 'О'),
    (25, 'Р'),
    (29, 'Т'),
    (32, 'Ш'),
    (33, 'Х'),
    (34, 'У'),
    (36, 'а'),
    (37, 'в'),
    (38, 'с'),
    (40, 'е'),
    (43, 'н'),
    (46, 'к'),
    (48, 'м'),
    (49, 'п'),
    (50, 'р'),
    (56, 'ш'),
    (57, 'х'),
    (58, 'у'),
];

/// Glyphs 0-107 of the Czech atlas, in index order.
///
/// Recovered by reading the atlas bitmaps of `nokia-n70_cz.jar` and confirmed
/// by decoding that build's whole 395-slot table into fluent Czech. Unlike the
/// Russian page this is not `BASIC_GLYPHS` plus an appendix: the accented
/// letters sit in alphabetical position (`A Á B C Č …`), so every cell from
/// glyph 10 onwards reads differently from the Russian and English atlases.
/// Only the digits and the trailing punctuation coincide. The atlas ships one
/// further cell, glyph 108, which no text slot of any Czech build references.
pub const CZECH_GLYPHS: &str = concat!(
    "o1234s6789",
    "AÁBCČDĎEÉĚFGHIÍJKLMNŇOÓPQRŘSŠTŤUÚŮVWXYÝZŽ",
    "aábcčdďeéěfghiíjklmnňópqrřštťuúůvwxyýzž",
    // The trailing punctuation matches the basic page cell for cell,
    // including the last two: cell 106 is the unused mark and cell 107 is the
    // percent sign the stat lines spell with (see `BASIC_PAGE_OVERRIDES`).
    "=:.,!?+-#/\\'\"()$&%",
);

/// The decimal digits the compact fonts have no cell of their own for: every
/// recovered page draws `0` with the `o` cell and `5` with the `s` cell.
const SHARED_DIGITS: &[(u8, char)] = &[(0, '0'), (5, '5')];

/// The two basic-page cells whose [`BASIC_GLYPHS`] label is not the reviewed
/// reading.
///
/// Glyph 77's atlas bitmap is a percent sign — a dot, a rising diagonal, a
/// dot — and every recovered stat line spells percent with it
/// (`Защита от пуль(%): 10`, `Proti kulkám(%): 25`). [`BASIC_GLYPHS`] labels
/// it `&` and keeps that label, because `_reference/localization/` is
/// hash-pinned to the byte-for-byte output of [`decode_lossy`]; the reviewed
/// reading lives here instead, where the encoder needs it.
///
/// Glyph 76 is the 3x3 mark above the baseline that no text slot of any
/// surviving build references, so its `%` was only ever the label standing
/// next to the wrong one. It takes the `&` the corrected cell gives up. Both
/// are labels on a drawn shape rather than claims about intent.
const BASIC_PAGE_OVERRIDES: &[(u8, char)] = &[(76, '&'), (77, '%')];

/// The glyph index that stands for a newline inside a recovered text slot.
pub const NEWLINE_GLYPH: u8 = 0xFE;
/// The glyph index that stands for a space inside a recovered text slot.
pub const SPACE_GLYPH: u8 = 0xFF;

/// One recovered font's code page: which character each atlas cell draws.
///
/// A page belongs to a *language*, not to a device: within one language every
/// surviving build decodes to the same table (see
/// `java/reconstruction/content/localization.toml`), while the Russian and
/// Czech builds of the very same handset disagree cell for cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GlyphPage {
    /// The English atlas: the shared basic page and nothing else. English text
    /// never references a glyph above 77.
    English,
    /// The Russian atlas: the basic page read as Cyrillic where a homoglyph
    /// exists, plus the Cyrillic-only cells 78-117.
    Russian,
    /// The Czech atlas: an interleaved Latin alphabet, glyphs 0-107.
    Czech,
}

impl GlyphPage {
    /// The primary reading of each glyph index, in index order, before the
    /// reviewed overrides.
    fn primary(self) -> &'static str {
        match self {
            Self::English | Self::Russian => BASIC_GLYPHS_TEXT,
            Self::Czech => CZECH_GLYPHS,
        }
    }

    /// The reviewed corrections to [`Self::primary`]. The Czech page is
    /// written out here in full, so only the shared basic page needs them.
    fn overrides(self) -> &'static [(u8, char)] {
        match self {
            Self::English | Self::Russian => BASIC_PAGE_OVERRIDES,
            Self::Czech => &[],
        }
    }

    /// The cells this page reads past its primary run.
    fn extra(self) -> &'static str {
        match self {
            Self::Russian => RUSSIAN_EXTRA_GLYPHS,
            Self::English | Self::Czech => "",
        }
    }

    /// The second reading some cells carry beyond their primary one.
    fn homoglyphs(self) -> &'static [(u8, char)] {
        match self {
            Self::Russian => RUSSIAN_HOMOGLYPHS,
            Self::English | Self::Czech => &[],
        }
    }

    /// Every `(glyph, character)` pair this page can draw: the primary run in
    /// index order, then the language-specific cells, then the cells that
    /// carry a second reading.
    pub fn readings(self) -> impl Iterator<Item = (u8, char)> {
        let base = self.primary().chars().count();
        let overrides = self.overrides();
        self.primary()
            .chars()
            .enumerate()
            .map(move |(index, character)| {
                let index = index as u8;
                let reviewed = overrides
                    .iter()
                    .find(|(cell, _)| *cell == index)
                    .map(|(_, reading)| *reading);
                (index, reviewed.unwrap_or(character))
            })
            .chain(
                self.extra()
                    .chars()
                    .enumerate()
                    .map(move |(index, character)| ((base + index) as u8, character)),
            )
            .chain(self.homoglyphs().iter().copied())
            .chain(SHARED_DIGITS.iter().copied())
    }

    /// The number of atlas cells this page reads. The Czech atlas ships one
    /// more cell than this; no recovered text slot references it.
    pub fn glyph_count(self) -> usize {
        match self {
            Self::English => BASIC_GLYPHS.len(),
            Self::Russian => BASIC_GLYPHS.len() + RUSSIAN_EXTRA_GLYPHS.chars().count(),
            Self::Czech => CZECH_GLYPHS.chars().count(),
        }
    }

    /// The character glyph `index` draws, or `None` when this page has no
    /// reading for it. Cells with two readings report the primary one.
    pub fn character(self, index: u8) -> Option<char> {
        self.readings()
            .take(self.glyph_count())
            .find(|(glyph, _)| *glyph == index)
            .map(|(_, character)| character)
    }

    /// The glyph index that draws `character`, or `None` when the recovered
    /// atlas has no cell for it.
    ///
    /// Space and newline are answered with the recovered sentinels so a caller
    /// can encode a whole line without special-casing them.
    pub fn glyph(self, character: char) -> Option<u8> {
        match character {
            ' ' => return Some(SPACE_GLYPH),
            '\n' => return Some(NEWLINE_GLYPH),
            _ => {}
        }
        self.readings()
            .find(|(_, reading)| *reading == character)
            .map(|(glyph, _)| glyph)
    }

    /// Encodes `text` into glyph indices, or reports the first character this
    /// page cannot draw. Callers must not silently substitute: a language the
    /// recovered atlas cannot spell has to be answered with artwork or a
    /// different page, never with a stripped-down approximation.
    pub fn encode(self, text: &str) -> Result<Vec<u8>, char> {
        text.chars()
            .map(|character| self.glyph(character).ok_or(character))
            .collect()
    }

    /// The characters of `text` this page cannot draw, deduplicated and in
    /// first-appearance order.
    pub fn uncovered(self, text: &str) -> Vec<char> {
        let mut missing = Vec::new();
        for character in text.chars() {
            if self.glyph(character).is_none() && !missing.contains(&character) {
                missing.push(character);
            }
        }
        missing
    }
}

/// Decodes the shared basic glyph range and preserves unknown language-specific
/// glyphs as decimal `{NN}` tokens for subsequent code-page mapping.
pub fn decode_lossy(glyphs: &[u8]) -> String {
    let mut output = String::new();
    for &glyph in glyphs {
        match glyph {
            0..=77 => output.push(BASIC_GLYPHS[glyph as usize] as char),
            NEWLINE_GLYPH => output.push('\n'),
            SPACE_GLYPH => output.push(' '),
            unknown => {
                write!(output, "{{{unknown}}}").unwrap();
            }
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_basic_glyphs_and_controls() {
        assert_eq!(
            decode_lossy(&[17, 14, 21, 21, 24, 0xFF, 32, 24, 27, 21, 13, 64]),
            "HELLO WORLD!"
        );
        assert_eq!(decode_lossy(&[78, 0xFE, 77]), "{78}\n&");
    }

    #[test]
    fn every_page_covers_its_whole_atlas_exactly_once() {
        for page in [GlyphPage::English, GlyphPage::Russian, GlyphPage::Czech] {
            for index in 0..page.glyph_count() as u8 {
                let character = page
                    .character(index)
                    .unwrap_or_else(|| panic!("{page:?} glyph {index} has no reading"));
                assert_eq!(
                    page.glyph(character),
                    Some(index),
                    "{page:?} glyph {index} does not round-trip through {character:?}"
                );
            }
            assert_eq!(page.character(page.glyph_count() as u8), None);
        }
    }

    /// The three recovered pages disagree above the digits; only a page-aware
    /// encoder can spell one language with another build's atlas.
    #[test]
    fn the_czech_page_is_not_the_basic_page() {
        assert_eq!(GlyphPage::Czech.glyph('m'), Some(69));
        assert_eq!(GlyphPage::English.glyph('m'), Some(48));
        // "menu", slot 1 of the Czech N70 build, in that build's own indices.
        assert_eq!(GlyphPage::Czech.encode("menu"), Ok(vec![69, 58, 70, 80]));
        // The same word in the English build's indices.
        assert_eq!(GlyphPage::English.encode("menu"), Ok(vec![48, 40, 49, 54]));
    }

    #[test]
    fn digits_and_homoglyphs_share_their_recovered_cells() {
        for page in [GlyphPage::English, GlyphPage::Russian, GlyphPage::Czech] {
            assert_eq!(page.glyph('0'), page.glyph('o'), "{page:?} digit zero");
            assert_eq!(page.glyph('5'), page.glyph('s'), "{page:?} digit five");
        }
        // Slot 1 of `nokia-n70_ru.jar` is `48,40,43,116`: the Russian build
        // spells `меню` with three Latin-shaped cells (`m`, `e`, `h`) and one
        // Cyrillic-only cell. Re-encoding the decoded word must reproduce the
        // recovered bytes.
        assert_eq!(GlyphPage::Russian.encode("меню"), Ok(vec![48, 40, 43, 116]));
        assert_eq!(GlyphPage::Russian.glyph('А'), Some(10));
        assert_eq!(GlyphPage::Russian.glyph('Б'), Some(78));
        // English has no Cyrillic at all.
        assert_eq!(GlyphPage::English.glyph('А'), None);
    }

    #[test]
    fn space_and_newline_use_the_recovered_sentinels() {
        assert_eq!(GlyphPage::Russian.glyph(' '), Some(SPACE_GLYPH));
        assert_eq!(GlyphPage::Czech.glyph('\n'), Some(NEWLINE_GLYPH));
    }

    /// Encoding refuses rather than approximating, and reports what is missing.
    #[test]
    fn encoding_reports_the_character_a_page_cannot_draw() {
        assert_eq!(GlyphPage::Czech.encode("łódź"), Err('ł'));
        assert_eq!(GlyphPage::Russian.encode("ó"), Err('ó'));
        // The Czech atlas draws Polish `ó` — it is the one accent the two
        // alphabets share — and nothing else Polish needs.
        assert_eq!(GlyphPage::Czech.glyph('ó'), Some(72));
        assert_eq!(
            GlyphPage::Czech.uncovered("Zażółć gęślą jaźń"),
            ['ż', 'ł', 'ć', 'ę', 'ś', 'ą', 'ź', 'ń']
        );
        // The Russian atlas draws none of them, `ó` included.
        assert_eq!(
            GlyphPage::Russian.uncovered("Zażółć gęślą jaźń"),
            ['ż', 'ó', 'ł', 'ć', 'ę', 'ś', 'ą', 'ź', 'ń']
        );
    }
}
