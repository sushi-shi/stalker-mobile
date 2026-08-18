//! Glyph-index text decoding and the code-page tables text is read through.
//!
//! The original has no character encoding: it blits atlas cells, so a text
//! slot is a run of glyph indices into that build's bitmap font. Each shipped
//! language therefore carries its own *code page* — the reading of every atlas
//! cell — and the pages are not extensions of one another.
//!
//! Those readings are recovered knowledge, but which of them a language uses
//! is not, so the tables travel as data rather than as variants of an enum
//! here: [`CodePage`] parses and writes them, the content tree carries one
//! file per table, and a language's manifest names the table it is read
//! through. Nothing in this crate decides which tables exist.

use std::fmt::Write as _;

/// Glyphs 0-77 of the Russian and English atlases, which ship byte-identical
/// font data. The compact font deliberately reuses lowercase `o` for digit `0`
/// and lowercase `s` for digit `5`, so those decimal digits have no distinct
/// glyph.
///
/// This is *not* a universal prefix: the Czech atlas interleaves its accented
/// letters into the alphabet from glyph 10 onwards and shares only the digits,
/// which is why it is read through a table of its own.
pub const BASIC_GLYPHS_TEXT: &str =
    "o1234s6789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnpqrtuvwxyz=:.,!?+-#/\\'\"()$%&";

/// [`BASIC_GLYPHS_TEXT`] as the byte table the decoder indexes. The two are
/// one owner and one derived view, never two literals to keep in step.
pub const BASIC_GLYPHS: &[u8; 78] = match BASIC_GLYPHS_TEXT.as_bytes().first_chunk::<78>() {
    Some(page) => page,
    None => panic!("the basic page has exactly 78 cells"),
};

/// The glyph index that stands for a newline inside a recovered text slot.
pub const NEWLINE_GLYPH: u8 = 0xFE;
/// The glyph index that stands for a space inside a recovered text slot.
pub const SPACE_GLYPH: u8 = 0xFF;

/// One atlas's reading table: which character each cell draws.
///
/// This is the form a code page travels in: a file in the content tree, read
/// by [`CodePage::parse`]. Nothing enumerates the tables that exist — a
/// language's manifest names the one its build's atlas is read through, and
/// the tree is what decides whether that table is there.
///
/// A cell's *primary* reading is what a decode reports for it. A cell may
/// carry further readings — the Cyrillic letters that share a Latin cell, and
/// the digits two runs both draw — and those are aliases: they spell, but
/// they never come back out of a decode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodePage {
    primary: Vec<char>,
    aliases: Vec<(u8, char)>,
}

impl CodePage {
    /// Builds a table from the primary run, in cell order, and the further
    /// readings some of those cells carry.
    pub fn new(primary: Vec<char>, aliases: Vec<(u8, char)>) -> Self {
        Self { primary, aliases }
    }

    /// The primary reading of every cell, in cell order.
    pub fn primary(&self) -> &[char] {
        &self.primary
    }

    /// The further readings, as `(cell, character)`.
    pub fn aliases(&self) -> &[(u8, char)] {
        &self.aliases
    }

    /// Every `(glyph, character)` pair this table can draw: the primary run in
    /// index order, then the aliases.
    pub fn readings(&self) -> impl Iterator<Item = (u8, char)> + '_ {
        self.primary
            .iter()
            .enumerate()
            .map(|(index, &character)| (index as u8, character))
            .chain(self.aliases.iter().copied())
    }

    /// The number of atlas cells this table reads.
    pub fn glyph_count(&self) -> usize {
        self.primary.len()
    }

    /// The character glyph `index` draws, or `None` when this table has no
    /// reading for it. Cells with two readings report the primary one.
    pub fn character(&self, index: u8) -> Option<char> {
        self.primary.get(index as usize).copied()
    }

    /// The glyph index that draws `character`, with the recovered sentinels
    /// answered for space and newline.
    pub fn glyph(&self, character: char) -> Option<u8> {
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
    /// table cannot draw. Callers must not silently substitute: a language the
    /// atlas cannot spell has to be answered with artwork or a different
    /// table, never with a stripped-down approximation.
    pub fn encode(&self, text: &str) -> Result<Vec<u8>, char> {
        text.chars()
            .map(|character| self.glyph(character).ok_or(character))
            .collect()
    }

    /// Parses a reading table.
    ///
    /// One `<cell>\t<character>` per line, `#` comments and blank lines
    /// ignored. A cell's first line is its primary reading and the primary
    /// run must be contiguous from cell 0; a later line for the same cell is
    /// a further reading. It refuses rather than guessing: a table with a
    /// hole in it would silently shift every cell after the hole.
    pub fn parse(source: &str) -> Result<Self, CodePageError> {
        let mut primary = Vec::new();
        let mut aliases = Vec::new();
        for (index, line) in source.lines().enumerate() {
            let number = index + 1;
            let line = line.trim_end();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (cell, reading) = line
                .split_once(|character: char| character.is_whitespace())
                .ok_or(CodePageError::Line(number))?;
            let cell: usize = cell.parse().map_err(|_| CodePageError::Cell(number))?;
            let reading = reading.trim();
            let mut characters = reading.chars();
            let (Some(character), None) = (characters.next(), characters.next()) else {
                return Err(CodePageError::Reading(number));
            };
            match cell.cmp(&primary.len()) {
                std::cmp::Ordering::Equal => primary.push(character),
                std::cmp::Ordering::Less => aliases.push((
                    u8::try_from(cell).map_err(|_| CodePageError::Cell(number))?,
                    character,
                )),
                std::cmp::Ordering::Greater => {
                    return Err(CodePageError::Gap {
                        line: number,
                        cell,
                        expected: primary.len(),
                    })
                }
            }
        }
        if primary.len() > usize::from(u8::MAX) {
            return Err(CodePageError::TooManyCells(primary.len()));
        }
        Ok(Self { primary, aliases })
    }

    /// Writes the table back in the form [`CodePage::parse`] reads.
    pub fn write(&self) -> String {
        let mut out = String::new();
        for (glyph, character) in self.readings() {
            let _ = writeln!(out, "{glyph}\t{character}");
        }
        out
    }

    /// The characters of `text` this table cannot draw, deduplicated and in
    /// first-appearance order.
    pub fn uncovered(&self, text: &str) -> Vec<char> {
        let mut missing = Vec::new();
        for character in text.chars() {
            if self.glyph(character).is_none() && !missing.contains(&character) {
                missing.push(character);
            }
        }
        missing
    }
}

/// What is wrong with a reading table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodePageError {
    /// A line is neither a comment nor a `<cell> <character>` pair.
    Line(usize),
    /// The cell is not a number.
    Cell(usize),
    /// The reading is not exactly one character.
    Reading(usize),
    /// The primary run skips a cell, which would shift every cell after it.
    Gap {
        line: usize,
        cell: usize,
        expected: usize,
    },
    /// More cells than a glyph index can address.
    TooManyCells(usize),
}

impl std::fmt::Display for CodePageError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Line(line) => write!(formatter, "line {line} is not `<cell> <character>`"),
            Self::Cell(line) => write!(formatter, "line {line} has no cell number"),
            Self::Reading(line) => write!(formatter, "line {line} reads more than one character"),
            Self::Gap {
                line,
                cell,
                expected,
            } => write!(
                formatter,
                "line {line} opens cell {cell} while cell {expected} is still unread"
            ),
            Self::TooManyCells(cells) => {
                write!(
                    formatter,
                    "{cells} cells is more than a glyph index addresses"
                )
            }
        }
    }
}

impl std::error::Error for CodePageError {}

/// The reading tables recovered from the corpus, as this crate ships them.
///
/// The exporter copies them into the tree the game runs on, so the runtime
/// reads the same files rather than a compiled-in copy of them. Which tables
/// are here is a directory listing, not a list in code.
pub fn recovered_pages_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("pages")
}

/// The file inside one table's directory.
pub const CODE_PAGE_FILE: &str = "page";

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

    /// Every reading table the tree ships, discovered rather than listed.
    fn tables() -> Vec<(String, CodePage)> {
        let mut tables = Vec::new();
        for entry in std::fs::read_dir(recovered_pages_dir()).expect("the tree is readable") {
            let entry = entry.expect("a readable entry");
            let file = entry.path().join(CODE_PAGE_FILE);
            if !file.is_file() {
                continue;
            }
            let source = std::fs::read_to_string(&file).expect("a readable table");
            let name = entry.file_name().to_string_lossy().into_owned();
            let page = CodePage::parse(&source).unwrap_or_else(|error| panic!("{name}: {error}"));
            tables.push((name, page));
        }
        assert!(!tables.is_empty(), "the tree ships no reading tables");
        tables
    }

    #[test]
    fn decodes_basic_glyphs_and_controls() {
        assert_eq!(
            decode_lossy(&[17, 14, 21, 21, 24, 0xFF, 32, 24, 27, 21, 13, 64]),
            "HELLO WORLD!"
        );
        assert_eq!(decode_lossy(&[78, 0xFE, 77]), "{78}\n&");
    }

    #[test]
    fn every_table_covers_its_whole_atlas_exactly_once() {
        for (name, page) in tables() {
            for index in 0..page.glyph_count() as u8 {
                let character = page
                    .character(index)
                    .unwrap_or_else(|| panic!("{name} glyph {index} has no reading"));
                assert_eq!(
                    page.glyph(character),
                    Some(index),
                    "{name} glyph {index} does not round-trip through {character:?}"
                );
            }
            assert_eq!(page.character(page.glyph_count() as u8), None);
        }
    }

    /// A table is a file, so it has to survive being written back out.
    #[test]
    fn a_table_round_trips_through_its_own_file_form() {
        for (name, page) in tables() {
            assert_eq!(
                CodePage::parse(&page.write()).unwrap(),
                page,
                "{name} does not survive being written back"
            );
        }
    }

    /// The tables are not extensions of one another: that is the whole reason
    /// text has to be read through the table its own build was drawn for.
    #[test]
    fn the_tables_disagree_above_the_digits() {
        let tables = tables();
        for (left_name, left) in &tables {
            for (right_name, right) in &tables {
                if left_name >= right_name {
                    continue;
                }
                assert_ne!(
                    left.primary(),
                    right.primary(),
                    "{left_name} and {right_name} read every cell alike"
                );
            }
        }
    }

    /// Every recovered atlas draws `0` with the `o` cell and `5` with the `s`
    /// cell, because the compact font has no cell of its own for either.
    #[test]
    fn digits_share_their_recovered_cells() {
        for (name, page) in tables() {
            assert_eq!(page.glyph('0'), page.glyph('o'), "{name} digit zero");
            assert_eq!(page.glyph('5'), page.glyph('s'), "{name} digit five");
        }
    }

    #[test]
    fn space_and_newline_use_the_recovered_sentinels() {
        for (name, page) in tables() {
            assert_eq!(page.glyph(' '), Some(SPACE_GLYPH), "{name}");
            assert_eq!(page.glyph('\n'), Some(NEWLINE_GLYPH), "{name}");
        }
    }

    /// Encoding refuses rather than approximating, and reports what is
    /// missing. No recovered atlas was drawn for Polish, so every table has to
    /// say so rather than spell it with lookalikes.
    #[test]
    fn encoding_reports_the_characters_a_table_cannot_draw() {
        for (name, page) in tables() {
            let missing = page.uncovered("Zażółć gęślą jaźń");
            assert!(!missing.is_empty(), "{name} claims to draw Polish");
            assert_eq!(
                page.encode("Zażółć gęślą jaźń"),
                Err(missing[0]),
                "{name} does not refuse at the first character it cannot draw"
            );
        }
    }

    /// A table with a hole in it is refused rather than silently shifting
    /// every cell after the hole.
    #[test]
    fn a_gap_in_the_primary_run_is_refused() {
        let error = CodePage::parse("0\tA\n2\tC\n").unwrap_err();
        assert!(
            matches!(error, CodePageError::Gap { cell: 2, .. }),
            "{error}"
        );
        assert!(CodePage::parse("0\tA\n1\tB\n0\tа\n").is_ok());
        assert!(CodePage::parse("# only a comment\n")
            .unwrap()
            .primary()
            .is_empty());
        assert!(CodePage::parse("0\tAB\n").is_err());
    }
}
