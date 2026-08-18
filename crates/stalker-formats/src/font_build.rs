//! Building a complete bitmap font out of recovered pixels.
//!
//! The recovered 9-pixel font has no cell for the letters Belarusian,
//! Ukrainian and Polish need. Rather than bolting patches onto a recovered
//! atlas, this module cuts a *whole new face* for each language: every cell is
//! either copied verbatim out of a recovered atlas or drawn from recovered
//! pixels by one of [`DERIVATIONS`], and the result is a `d`-pack font like
//! any other, with its own atlas, its own metric tables and its own code page.
//!
//! Two rules make the result reviewable.
//!
//! *Marks are lifted, never redrawn.* A diacritic is the set of pixels an
//! accented recovered cell has that its base does not ([`Mark::between`]), and
//! it is laid down at exactly the offsets it occupies in the donor. The
//! recovered acute deliberately sits right of centre, and re-centring it on its
//! own bounding box reads as broken beside every recovered accent next to it,
//! so [`Mark`] carries donor offsets and nothing else.
//!
//! *The basic page keeps its indices.* The recovered drawing code addresses
//! some cells by raw index rather than through the code page:
//! `drawUnsignedInteger` uses the digit value itself as the glyph index, and
//! `drawGlyphRangeWithDecimalPoint` hard-codes cell 63 as the decimal
//! separator. Both live inside the [`BASE_PAGE_CELLS`] prefix every recovered
//! page shares, so a generated face keeps that prefix whole and in place and
//! only appends beyond it.

use std::collections::BTreeMap;
use std::fmt;
use std::io::{Read as _, Write as _};

use flate2::write::ZlibEncoder;
use flate2::{Compression, Crc};

use crate::data_pack::{BitmapFont, DataPack, SpriteTable, TextTable};
use crate::text::{CodePage, BASIC_GLYPHS, NEWLINE_GLYPH, SPACE_GLYPH};
use crate::PackedPng;

/// The prefix of every recovered page that a generated face keeps intact.
///
/// The recovered code reaches cells 0-9 (the digits) and cell 63 (the decimal
/// separator) by raw index, so those readings cannot move. Every recovered
/// page — Russian, English and Czech alike — shares this span as its basic
/// region, which is why one constant covers all three.
pub const BASE_PAGE_CELLS: usize = BASIC_GLYPHS.len();

/// The width the generated atlas packs its cells into.
///
/// `glyph_x` is an `i8`, so a cell's left edge must stay below 128; packing to
/// exactly that keeps the atlas as square as a 9-pixel band allows.
const ATLAS_WIDTH: usize = 128;

/// The highest cell index a text run can address.
///
/// Glyph indices travel as bytes and are read back as `i8`. `BitmapFont`'s
/// wrapped-glyph mask turns any index at or below -13 back into its unsigned
/// byte, so bytes 128..=243 still address a cell, while 244..=253 fall through
/// to the fallback width and 254/255 are the newline and space sentinels.
const MAX_CELLS: usize = 244;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FontError {
    /// The atlas is not the 1-bit indexed PNG every recovered font ships.
    UnsupportedAtlas(String),
    /// The two faces of one pack disagree, so they cannot share a cell table.
    FacesDisagree(&'static str),
    /// A recovered cell the derivation reads is not on the donor's page.
    MissingDonor(char),
    /// Two cells that have to be differenced are not the same size.
    MarkShape { accented: char, base: char },
    /// A mark would land on a pixel the letter already inks, which means the
    /// donor offsets no longer suit this base.
    MarkCollision { character: char, x: usize, y: usize },
    /// A mark would land outside the cell it is laid on.
    MarkOutside { character: char, x: usize, y: usize },
    /// The face has no cell for a character it was asked to draw, and no
    /// recipe to build one.
    Uncovered(char),
    /// The face grew past the cells a glyph index can address.
    TooManyCells(usize),
    /// A generated text table grew past the signed 16-bit offsets the `d`
    /// format stores.
    TextTooLong(usize),
    /// A recovered text run uses a cell whose reading the face does not carry.
    UnreadableGlyph(u8),
}

impl fmt::Display for FontError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedAtlas(what) => write!(formatter, "unsupported font atlas: {what}"),
            Self::FacesDisagree(what) => {
                write!(formatter, "the faces of one pack disagree on {what}")
            }
            Self::MissingDonor(character) => {
                write!(formatter, "the donor page cannot draw {character:?}")
            }
            Self::MarkShape { accented, base } => write!(
                formatter,
                "{accented:?} and {base:?} are different sizes, so no mark can be differenced out"
            ),
            Self::MarkCollision { character, x, y } => write!(
                formatter,
                "the mark for {character:?} lands on inked pixel ({x}, {y})"
            ),
            Self::MarkOutside { character, x, y } => write!(
                formatter,
                "the mark for {character:?} lands outside the cell at ({x}, {y})"
            ),
            Self::Uncovered(character) => write!(
                formatter,
                "no recovered cell and no recipe draws {character:?}"
            ),
            Self::TooManyCells(count) => write!(
                formatter,
                "{count} cells is past the {MAX_CELLS} a glyph index can address"
            ),
            Self::TextTooLong(length) => write!(
                formatter,
                "{length} glyph bytes is past the 32767 a `d` text offset can hold"
            ),
            Self::UnreadableGlyph(glyph) => {
                write!(
                    formatter,
                    "the generated face has no cell for glyph {glyph}"
                )
            }
        }
    }
}

impl std::error::Error for FontError {}

// ---------------------------------------------------------------------------
// The 1-bit atlas
// ---------------------------------------------------------------------------

/// A decoded font atlas.
///
/// Every recovered face ships the same PNG shape: one-bit indexed colour, a
/// two-entry palette, a `tRNS` marking entry 0 transparent, and unfiltered
/// rows. The palette is the *only* thing the two faces of one pack differ in,
/// so it is carried through unchanged rather than re-derived.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontAtlas {
    pub width: usize,
    pub height: usize,
    /// Row-major ink flags: palette entry 1 is ink, entry 0 the transparent one.
    pub ink: Vec<bool>,
    /// The `PLTE` payload, without its CRC.
    pub palette: Vec<u8>,
    /// The `tRNS` payload, without its CRC.
    pub transparency: Vec<u8>,
}

fn payload<'a>(chunk: &'a Option<Vec<u8>>, name: &'static str) -> Result<&'a [u8], FontError> {
    let chunk = chunk
        .as_deref()
        .ok_or_else(|| FontError::UnsupportedAtlas(format!("no {name} chunk")))?;
    chunk
        .len()
        .checked_sub(4)
        .map(|end| &chunk[..end])
        .ok_or_else(|| FontError::UnsupportedAtlas(format!("{name} chunk is shorter than its CRC")))
}

fn with_crc(kind: &[u8; 4], body: Vec<u8>) -> Vec<u8> {
    let mut crc = Crc::new();
    crc.update(kind);
    crc.update(&body);
    let mut chunk = body;
    chunk.extend_from_slice(&crc.sum().to_be_bytes());
    chunk
}

impl FontAtlas {
    /// Decodes the packed atlas of one recovered face.
    pub fn decode(packed: &PackedPng) -> Result<Self, FontError> {
        let header = payload(&packed.chunks_with_crc[0], "IHDR")?;
        if header.len() != 13 {
            return Err(FontError::UnsupportedAtlas(format!(
                "IHDR is {} bytes, not 13",
                header.len()
            )));
        }
        let width = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
        let height = u32::from_be_bytes([header[4], header[5], header[6], header[7]]) as usize;
        let (depth, colour, compression, filter, interlace) =
            (header[8], header[9], header[10], header[11], header[12]);
        if (depth, colour, compression, filter, interlace) != (1, 3, 0, 0, 0) {
            return Err(FontError::UnsupportedAtlas(format!(
                "depth {depth}, colour type {colour}, compression {compression}, \
                 filter {filter}, interlace {interlace}"
            )));
        }
        if width == 0 || height == 0 {
            return Err(FontError::UnsupportedAtlas("zero-sized atlas".to_owned()));
        }
        let palette = payload(&packed.chunks_with_crc[1], "PLTE")?.to_vec();
        let transparency = payload(&packed.chunks_with_crc[2], "tRNS")?.to_vec();
        let data = payload(&packed.chunks_with_crc[3], "IDAT")?;
        let mut raw = Vec::new();
        flate2::read::ZlibDecoder::new(data)
            .read_to_end(&mut raw)
            .map_err(|error| FontError::UnsupportedAtlas(format!("IDAT: {error}")))?;
        let stride = width.div_ceil(8);
        if raw.len() != (stride + 1) * height {
            return Err(FontError::UnsupportedAtlas(format!(
                "IDAT holds {} bytes, not the {} a {width}x{height} 1-bit image needs",
                raw.len(),
                (stride + 1) * height
            )));
        }
        let mut ink = Vec::with_capacity(width * height);
        for y in 0..height {
            let row = &raw[y * (stride + 1)..(y + 1) * (stride + 1)];
            if row[0] != 0 {
                return Err(FontError::UnsupportedAtlas(format!(
                    "row {y} uses PNG filter {}; the recovered atlases are unfiltered",
                    row[0]
                )));
            }
            for x in 0..width {
                ink.push((row[1 + (x >> 3)] >> (7 - (x & 7))) & 1 == 1);
            }
        }
        Ok(Self {
            width,
            height,
            ink,
            palette,
            transparency,
        })
    }

    /// Re-packs the atlas into the `d` pack's chunk form, with fresh CRCs.
    pub fn encode(&self) -> PackedPng {
        let mut header = Vec::with_capacity(13);
        header.extend_from_slice(&(self.width as u32).to_be_bytes());
        header.extend_from_slice(&(self.height as u32).to_be_bytes());
        header.extend_from_slice(&[1, 3, 0, 0, 0]);
        let stride = self.width.div_ceil(8);
        let mut raw = Vec::with_capacity((stride + 1) * self.height);
        for y in 0..self.height {
            raw.push(0);
            let start = raw.len();
            raw.resize(start + stride, 0);
            for x in 0..self.width {
                if self.ink[y * self.width + x] {
                    raw[start + (x >> 3)] |= 1 << (7 - (x & 7));
                }
            }
        }
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
        encoder
            .write_all(&raw)
            .expect("writing to a Vec cannot fail");
        let data = encoder.finish().expect("writing to a Vec cannot fail");
        PackedPng {
            chunks_with_crc: [
                Some(with_crc(b"IHDR", header)),
                Some(with_crc(b"PLTE", self.palette.clone())),
                Some(with_crc(b"tRNS", self.transparency.clone())),
                Some(with_crc(b"IDAT", data)),
            ],
        }
    }

    fn pixel(&self, x: usize, y: usize) -> bool {
        x < self.width && y < self.height && self.ink[y * self.width + x]
    }
}

// ---------------------------------------------------------------------------
// Cells and marks
// ---------------------------------------------------------------------------

/// One atlas cell: the `width x height` rectangle the renderer blits.
///
/// The cell is the whole rectangle, not a tightened glyph. Recovered cells
/// overlap one another in the shipped atlases, and a cell copied whole renders
/// identically wherever it is laid down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlyphCell {
    pub width: usize,
    pub height: usize,
    pub ink: Vec<bool>,
}

impl GlyphCell {
    pub fn blank(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            ink: vec![false; width * height],
        }
    }

    pub fn pixel(&self, x: usize, y: usize) -> bool {
        x < self.width && y < self.height && self.ink[y * self.width + x]
    }

    fn set(&mut self, x: usize, y: usize) {
        self.ink[y * self.width + x] = true;
    }

    /// The pixels this cell has that `base` does not, in row-major order.
    fn difference(&self, base: &Self) -> Vec<(usize, usize)> {
        let mut pixels = Vec::new();
        for y in 0..self.height {
            for x in 0..self.width {
                if self.pixel(x, y) && !base.pixel(x, y) {
                    pixels.push((x, y));
                }
            }
        }
        pixels
    }

    /// The cell reflected left to right.
    fn mirrored(&self) -> Self {
        let mut mirrored = Self::blank(self.width, self.height);
        for y in 0..self.height {
            for x in 0..self.width {
                if self.pixel(x, y) {
                    mirrored.set(self.width - 1 - x, y);
                }
            }
        }
        mirrored
    }

    /// The cell in one that is a column wider, shifted right to leave the new
    /// column empty. The recovered `L` and `l` put their stem in column 0, so
    /// a stroke through it needs room made on the left.
    fn widened_left(&self) -> Self {
        let mut widened = Self::blank(self.width + 1, self.height);
        for y in 0..self.height {
            for x in 0..self.width {
                if self.pixel(x, y) {
                    widened.set(x + 1, y);
                }
            }
        }
        widened
    }

    /// The cell with `pixels` inked, refusing to overwrite the letter.
    fn inked(&self, character: char, pixels: &[(usize, usize)]) -> Result<Self, FontError> {
        let mut marked = self.clone();
        for &(x, y) in pixels {
            if x >= self.width || y >= self.height {
                return Err(FontError::MarkOutside { character, x, y });
            }
            if marked.pixel(x, y) {
                return Err(FontError::MarkCollision { character, x, y });
            }
            marked.set(x, y);
        }
        Ok(marked)
    }

    /// The rightmost inked column of `row`, if any.
    fn rightmost_ink(&self, row: usize) -> Option<usize> {
        (0..self.width).rev().find(|&x| self.pixel(x, row))
    }
}

/// A diacritic lifted out of a recovered pair by differencing.
///
/// The offsets are the donor's own. They are never re-centred: the recovered
/// acute sits at columns 2-3 of both the 4-wide lowercase and the 5-wide
/// uppercase cell, which is right of centre on purpose, and centring it on its
/// bounding box drags it to columns 1-2 where it reads as broken beside every
/// recovered accent next to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    pub pixels: Vec<(usize, usize)>,
}

impl Mark {
    /// The pixels `accented` has and `base` does not, at the donor's offsets.
    pub fn between(donor: &GlyphDonor, accented: char, base: char) -> Result<Self, FontError> {
        let accented_cell = donor.cell(accented)?;
        let base_cell = donor.cell(base)?;
        if accented_cell.width != base_cell.width || accented_cell.height != base_cell.height {
            return Err(FontError::MarkShape { accented, base });
        }
        Ok(Self {
            pixels: accented_cell.difference(base_cell),
        })
    }

    /// The columns the mark spans, as `(first, last)`.
    pub fn columns(&self) -> Option<(usize, usize)> {
        let first = self.pixels.iter().map(|&(x, _)| x).min()?;
        let last = self.pixels.iter().map(|&(x, _)| x).max()?;
        Some((first, last))
    }

    /// The rows the mark spans, as `(first, last)`.
    pub fn rows(&self) -> Option<(usize, usize)> {
        let first = self.pixels.iter().map(|&(_, y)| y).min()?;
        let last = self.pixels.iter().map(|&(_, y)| y).max()?;
        Some((first, last))
    }
}

// ---------------------------------------------------------------------------
// Donors
// ---------------------------------------------------------------------------

/// Which recovered pack a recipe reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Donor {
    /// The pack the face is cut from: the Russian atlas for the Cyrillic and
    /// Polish faces, the English one for English, the Czech one for Czech.
    Base,
    /// The Czech pack, which is where the acute and the caron are recovered
    /// from and where `Ó`/`ó` already exist.
    Czech,
}

/// A recovered `d` pack read as a source of glyph pixels.
///
/// Both faces of a pack share one cell table and one bitmap; they differ only
/// in palette. That is asserted rather than assumed, because a pack whose
/// faces disagreed could not be represented by one generated cell table.
#[derive(Debug, Clone)]
pub struct GlyphDonor {
    page: CodePage,
    cells: Vec<GlyphCell>,
    /// `(PLTE, tRNS)` per face, in pack order.
    palettes: Vec<(Vec<u8>, Vec<u8>)>,
    height: i8,
    fallback_width: i8,
    spacing: i8,
}

impl GlyphDonor {
    /// Decodes the cells of `pack`, read through `page`.
    pub fn new(pack: &DataPack, page: &CodePage) -> Result<Self, FontError> {
        let first = pack
            .fonts
            .first()
            .ok_or(FontError::FacesDisagree("an empty pack has no faces"))?;
        let atlas = FontAtlas::decode(&first.atlas)?;
        let mut palettes = Vec::with_capacity(pack.fonts.len());
        for font in &pack.fonts {
            if (&font.glyph_x, &font.glyph_y, &font.glyph_width)
                != (&first.glyph_x, &first.glyph_y, &first.glyph_width)
            {
                return Err(FontError::FacesDisagree("their cell tables"));
            }
            if (font.height, font.fallback_width, font.spacing)
                != (first.height, first.fallback_width, first.spacing)
            {
                return Err(FontError::FacesDisagree("their metrics"));
            }
            let face = FontAtlas::decode(&font.atlas)?;
            if (face.width, face.height, &face.ink) != (atlas.width, atlas.height, &atlas.ink) {
                return Err(FontError::FacesDisagree("their atlas bitmaps"));
            }
            palettes.push((face.palette, face.transparency));
        }
        let height = usize::try_from(first.height)
            .map_err(|_| FontError::UnsupportedAtlas("negative cell height".to_owned()))?;
        let mut cells = Vec::with_capacity(first.glyph_x.len());
        for (index, ((&x, &y), &width)) in first
            .glyph_x
            .iter()
            .zip(&first.glyph_y)
            .zip(&first.glyph_width)
            .enumerate()
        {
            let (x, y, width) = match (
                usize::try_from(x),
                usize::try_from(y),
                usize::try_from(width),
            ) {
                (Ok(x), Ok(y), Ok(width)) => (x, y, width),
                _ => {
                    return Err(FontError::UnsupportedAtlas(format!(
                        "cell {index} has a negative position or width"
                    )))
                }
            };
            if x + width > atlas.width || y + height > atlas.height {
                return Err(FontError::UnsupportedAtlas(format!(
                    "cell {index} reaches outside the {}x{} atlas",
                    atlas.width, atlas.height
                )));
            }
            let mut cell = GlyphCell::blank(width, height);
            for row in 0..height {
                for column in 0..width {
                    if atlas.pixel(x + column, y + row) {
                        cell.set(column, row);
                    }
                }
            }
            cells.push(cell);
        }
        Ok(Self {
            page: page.clone(),
            cells,
            palettes,
            height: first.height,
            fallback_width: first.fallback_width,
            spacing: first.spacing,
        })
    }

    pub fn page(&self) -> &CodePage {
        &self.page
    }

    pub fn glyph_count(&self) -> usize {
        self.cells.len()
    }

    /// The cell at `index`, which need not have a reading on this page.
    pub fn cell_at(&self, index: usize) -> Option<&GlyphCell> {
        self.cells.get(index)
    }

    /// The cell this donor's page draws `character` with.
    pub fn cell(&self, character: char) -> Result<&GlyphCell, FontError> {
        let glyph = self
            .page
            .glyph(character)
            .filter(|&glyph| (glyph as usize) < self.cells.len())
            .ok_or(FontError::MissingDonor(character))?;
        Ok(&self.cells[glyph as usize])
    }
}

// ---------------------------------------------------------------------------
// The derivation table
// ---------------------------------------------------------------------------

/// The diacritics the derivation lifts, each named by the recovered pair it is
/// differenced out of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkKind {
    /// `Й` − `И`.
    BreveUpper,
    /// `й` − `и`.
    BreveLower,
    /// `Ё` − `Е`.
    DiaeresisUpper,
    /// `ё` − `е`.
    DiaeresisLower,
    /// `Á` − `A`, from the Czech pack.
    AcuteUpper,
    /// `á` − `a`, from the Czech pack.
    AcuteLower,
    /// `Ž` − `Z`, from the Czech pack. Used only to locate the Polish dot.
    CaronUpper,
    /// `ž` − `z`, from the Czech pack.
    CaronLower,
}

impl MarkKind {
    /// The recovered pair this mark is differenced out of.
    pub fn donor_pair(self) -> (Donor, char, char) {
        match self {
            Self::BreveUpper => (Donor::Base, 'Й', 'И'),
            Self::BreveLower => (Donor::Base, 'й', 'и'),
            Self::DiaeresisUpper => (Donor::Base, 'Ё', 'Е'),
            Self::DiaeresisLower => (Donor::Base, 'ё', 'е'),
            Self::AcuteUpper => (Donor::Czech, 'Á', 'A'),
            Self::AcuteLower => (Donor::Czech, 'á', 'a'),
            Self::CaronUpper => (Donor::Czech, 'Ž', 'Z'),
            Self::CaronLower => (Donor::Czech, 'ž', 'z'),
        }
    }
}

/// How one letter no recovered atlas draws is built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recipe {
    /// The very cell a recovered page already draws, reached by remap. `І`
    /// and `і` are the recovered Latin `I` and `i`; `Ó` and `ó` are the Czech
    /// page's own. None of the four is new artwork.
    Recovered(Donor, char),
    /// A base cell with a lifted mark laid over it at the donor's offsets.
    Marked(char, MarkKind),
    /// A base cell reflected left to right. `Э` mirrored is `Є`.
    Mirrored(char),
    /// A base cell with one pixel added at its rightmost column, on `row`.
    /// This is `ґ`, which is `г` with the hook turned up.
    RightHook(char, usize),
    /// A base cell moved one column right in a cell one wider, then the given
    /// pixels inked. This is `Ł`/`ł`: the stroke needs a column made for it.
    Widened(char, &'static [(usize, usize)]),
    /// A base cell plus one pixel in the descender row, directly under the
    /// rightmost inked column of the last body row. This is the ogonek.
    Ogonek(char),
    /// A base cell plus a single dot at the caron's middle column, on the
    /// caron's row nearest the letter. This is the Polish overdot.
    Overdot(char, MarkKind),
    /// A bar in the middle column of a three-wide cell with a dot either side.
    /// The recovered `I` and `i` are single-pixel bars with nowhere to put two
    /// dots, so `Ї` and `ї` are the one pair drawn from rules rather than from
    /// a base cell. `bar_top` is the bar's first row; the dots sit one row
    /// above it and the bar runs to the last body row.
    DottedBar { bar_top: usize },
}

/// Every letter the recovered atlases cannot draw, and how it is built.
///
/// The order is the order a generated face appends them in, so it is also the
/// atlas layout order.
pub const DERIVATIONS: &[(char, Recipe)] = &[
    // Belarusian. `І` and `і` need no artwork at all.
    ('Ў', Recipe::Marked('У', MarkKind::BreveUpper)),
    ('ў', Recipe::Marked('у', MarkKind::BreveLower)),
    ('І', Recipe::Recovered(Donor::Base, 'I')),
    ('і', Recipe::Recovered(Donor::Base, 'i')),
    // Ukrainian.
    ('Є', Recipe::Mirrored('Э')),
    ('є', Recipe::Mirrored('э')),
    // Lowercase only. Uppercase `Ґ` appears in no catalog, and the obvious
    // symmetry does not work: `г` leaves row 2 empty above its bar so the hook
    // has room, while `Г`'s bar *is* row 2 and the hook would land on it. No
    // reviewed uppercase artwork exists, so there is no recipe rather than a
    // guessed one; `every_recipe_draws` keeps the table honest about that.
    ('ґ', Recipe::RightHook('г', 2)),
    ('Ї', Recipe::DottedBar { bar_top: 2 }),
    ('ї', Recipe::DottedBar { bar_top: 3 }),
    // Polish.
    ('Ą', Recipe::Ogonek('A')),
    ('ą', Recipe::Ogonek('a')),
    ('Ć', Recipe::Marked('C', MarkKind::AcuteUpper)),
    ('ć', Recipe::Marked('c', MarkKind::AcuteLower)),
    ('Ę', Recipe::Ogonek('E')),
    ('ę', Recipe::Ogonek('e')),
    ('Ł', Recipe::Widened('L', &[(0, 5), (2, 3)])),
    ('ł', Recipe::Widened('l', &[(0, 5), (2, 4)])),
    ('Ń', Recipe::Marked('N', MarkKind::AcuteUpper)),
    ('ń', Recipe::Marked('n', MarkKind::AcuteLower)),
    ('Ó', Recipe::Recovered(Donor::Czech, 'Ó')),
    ('ó', Recipe::Recovered(Donor::Czech, 'ó')),
    ('Ś', Recipe::Marked('S', MarkKind::AcuteUpper)),
    ('ś', Recipe::Marked('s', MarkKind::AcuteLower)),
    ('Ź', Recipe::Marked('Z', MarkKind::AcuteUpper)),
    ('ź', Recipe::Marked('z', MarkKind::AcuteLower)),
    ('Ż', Recipe::Overdot('Z', MarkKind::CaronUpper)),
    ('ż', Recipe::Overdot('z', MarkKind::CaronLower)),
];

/// The recipe for `character`, if the derivation has one.
pub fn recipe(character: char) -> Option<Recipe> {
    DERIVATIONS
        .iter()
        .find(|(letter, _)| *letter == character)
        .map(|(_, recipe)| *recipe)
}

// ---------------------------------------------------------------------------
// Building a face
// ---------------------------------------------------------------------------

/// Where one generated cell's pixels come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlyphOrigin {
    /// Copied unchanged out of a recovered atlas.
    Recovered { donor: Donor, glyph: u8 },
    /// New artwork, cut from recovered pixels by a [`Recipe`].
    Derived(char),
}

/// A finished font resource: one cell table, its code page, and the palettes
/// of every face the donor pack shipped.
#[derive(Debug, Clone)]
pub struct GeneratedFont {
    cells: Vec<GlyphCell>,
    origins: Vec<GlyphOrigin>,
    page: BTreeMap<char, u8>,
    /// The index each already-copied recovered cell landed on, so a second
    /// reading of the same cell aliases it instead of copying it again.
    copied: BTreeMap<(Donor, u8), u8>,
    palettes: Vec<(Vec<u8>, Vec<u8>)>,
    height: i8,
    fallback_width: i8,
    spacing: i8,
}

/// The two recovered packs a face is cut from.
pub struct Donors<'a> {
    /// The pack the face's own alphabet comes from.
    pub base: &'a GlyphDonor,
    /// The Czech pack: the acute and caron donor, and where `Ó`/`ó` live.
    pub czech: &'a GlyphDonor,
}

impl Donors<'_> {
    fn donor(&self, donor: Donor) -> &GlyphDonor {
        match donor {
            Donor::Base => self.base,
            Donor::Czech => self.czech,
        }
    }
}

impl GeneratedFont {
    /// Cuts a face that draws `characters` and nothing else beyond the basic
    /// page.
    ///
    /// The basic page comes first, whole and in its recovered order, so the
    /// cells the drawing code addresses by raw index keep their meaning. Then
    /// come the further recovered cells this language needs, in the base
    /// page's own index order, and last the derived letters in [`DERIVATIONS`]
    /// order. Every reading the base page has for a copied cell is carried
    /// over, which is what keeps the Cyrillic homoglyphs sharing their Latin
    /// cells.
    pub fn cut(
        donors: &Donors<'_>,
        characters: &std::collections::BTreeSet<char>,
    ) -> Result<Self, FontError> {
        let base = donors.base;
        let mut font = Self {
            cells: Vec::new(),
            origins: Vec::new(),
            page: BTreeMap::new(),
            copied: BTreeMap::new(),
            palettes: base.palettes.clone(),
            height: base.height,
            fallback_width: base.fallback_width,
            spacing: base.spacing,
        };

        // Which base-page cells this face keeps: the whole basic prefix, plus
        // every further cell one of `characters` is read from.
        let mut wanted: Vec<bool> = (0..base.cells.len())
            .map(|index| index < BASE_PAGE_CELLS)
            .collect();
        for &character in characters {
            if let Some(glyph) = base.page.glyph(character) {
                if let Some(slot) = wanted.get_mut(glyph as usize) {
                    *slot = true;
                }
            }
        }
        for (index, keep) in wanted.iter().enumerate() {
            if !keep {
                continue;
            }
            font.push_recovered(base, Donor::Base, index as u8)?;
        }

        // The derived letters, in table order, but only the ones this language
        // asks for.
        for &(character, recipe) in DERIVATIONS {
            if !characters.contains(&character) || font.page.contains_key(&character) {
                continue;
            }
            font.push_derived(donors, character, recipe)?;
        }

        if let Some(&missing) = characters
            .iter()
            .find(|character| !font.page.contains_key(character) && !is_sentinel(**character))
        {
            return Err(FontError::Uncovered(missing));
        }
        Ok(font)
    }

    fn push_recovered(
        &mut self,
        donor: &GlyphDonor,
        which: Donor,
        glyph: u8,
    ) -> Result<u8, FontError> {
        if let Some(&index) = self.copied.get(&(which, glyph)) {
            return Ok(index);
        }
        let cell = donor
            .cell_at(glyph as usize)
            .ok_or(FontError::UnreadableGlyph(glyph))?
            .clone();
        let index = self.push(
            cell,
            GlyphOrigin::Recovered {
                donor: which,
                glyph,
            },
        )?;
        self.copied.insert((which, glyph), index);
        // Every reading the donor page has for this cell moves with it, which
        // is how a Cyrillic homoglyph keeps sharing its Latin cell.
        for (cell_glyph, reading) in donor.page.readings() {
            if cell_glyph == glyph {
                self.page.entry(reading).or_insert(index);
            }
        }
        Ok(index)
    }

    fn push_derived(
        &mut self,
        donors: &Donors<'_>,
        character: char,
        recipe: Recipe,
    ) -> Result<(), FontError> {
        let cell = match recipe {
            Recipe::Recovered(which, source) => {
                // An already-copied cell is aliased rather than copied twice,
                // which is what makes `І` land on the recovered `I` itself.
                let donor = donors.donor(which);
                let glyph = donor
                    .page
                    .glyph(source)
                    .ok_or(FontError::MissingDonor(source))?;
                let index = self.push_recovered(donor, which, glyph)?;
                self.page.insert(character, index);
                return Ok(());
            }
            Recipe::Marked(base, mark) => {
                let mark = self.mark(donors, mark)?;
                donors.base.cell(base)?.inked(character, &mark.pixels)?
            }
            Recipe::Mirrored(base) => donors.base.cell(base)?.mirrored(),
            Recipe::RightHook(base, row) => {
                let cell = donors.base.cell(base)?;
                let x = cell.width.saturating_sub(1);
                cell.inked(character, &[(x, row)])?
            }
            Recipe::Widened(base, pixels) => donors
                .base
                .cell(base)?
                .widened_left()
                .inked(character, pixels)?,
            Recipe::Ogonek(base) => {
                let cell = donors.base.cell(base)?;
                // The descender row every recovered cell leaves empty, under
                // the rightmost ink of the last body row.
                let body = cell.height.saturating_sub(2);
                let x = cell
                    .rightmost_ink(body)
                    .ok_or(FontError::MissingDonor(base))?;
                cell.inked(character, &[(x, cell.height - 1)])?
            }
            Recipe::Overdot(base, caron) => {
                let mark = self.mark(donors, caron)?;
                let (first, last) = mark.columns().ok_or(FontError::MissingDonor(base))?;
                let (_, nearest) = mark.rows().ok_or(FontError::MissingDonor(base))?;
                donors
                    .base
                    .cell(base)?
                    .inked(character, &[((first + last) / 2, nearest)])?
            }
            Recipe::DottedBar { bar_top } => {
                let height = usize::try_from(self.height).unwrap_or(0);
                let mut cell = GlyphCell::blank(3, height);
                for row in bar_top..height.saturating_sub(1) {
                    cell.set(1, row);
                }
                if bar_top == 0 || height < 2 {
                    return Err(FontError::MarkOutside {
                        character,
                        x: 0,
                        y: bar_top,
                    });
                }
                cell.set(0, bar_top - 1);
                cell.set(2, bar_top - 1);
                cell
            }
        };
        let index = self.push(cell, GlyphOrigin::Derived(character))?;
        self.page.insert(character, index);
        Ok(())
    }

    fn mark(&self, donors: &Donors<'_>, kind: MarkKind) -> Result<Mark, FontError> {
        let (which, accented, base) = kind.donor_pair();
        Mark::between(donors.donor(which), accented, base)
    }

    fn push(&mut self, cell: GlyphCell, origin: GlyphOrigin) -> Result<u8, FontError> {
        let index = self.cells.len();
        if index >= MAX_CELLS {
            return Err(FontError::TooManyCells(index + 1));
        }
        self.cells.push(cell);
        self.origins.push(origin);
        Ok(index as u8)
    }

    /// The number of cells the face draws.
    pub fn glyph_count(&self) -> usize {
        self.cells.len()
    }

    /// Where every cell came from, in index order.
    pub fn origins(&self) -> &[GlyphOrigin] {
        &self.origins
    }

    /// How many cells are new artwork rather than recovered pixels.
    pub fn new_artwork(&self) -> usize {
        self.origins
            .iter()
            .filter(|origin| matches!(origin, GlyphOrigin::Derived(_)))
            .count()
    }

    /// Every character this face draws, with the cell that draws it.
    pub fn page(&self) -> &BTreeMap<char, u8> {
        &self.page
    }

    /// The reading table for this finished face.
    ///
    /// A cut face can append characters its donor never had, so its runtime
    /// page is derived from the finished character-to-cell map rather than
    /// inherited from that donor. Multiple readings of one recovered cell
    /// remain aliases of the same primary cell.
    pub fn code_page(&self) -> CodePage {
        let mut readings = vec![Vec::new(); self.cells.len()];
        for (&character, &glyph) in &self.page {
            readings[usize::from(glyph)].push(character);
        }
        let mut primary = Vec::with_capacity(readings.len());
        let mut aliases = Vec::new();
        for (glyph, characters) in readings.into_iter().enumerate() {
            let mut characters = characters.into_iter();
            let first = characters
                .next()
                .expect("every generated cell has a reading");
            primary.push(first);
            aliases.extend(characters.map(|character| (glyph as u8, character)));
        }
        CodePage::new(primary, aliases)
    }

    /// The cell at `index`.
    pub fn cell(&self, index: usize) -> Option<&GlyphCell> {
        self.cells.get(index)
    }

    /// The cell that draws `character`.
    pub fn cell_for(&self, character: char) -> Option<&GlyphCell> {
        self.page
            .get(&character)
            .and_then(|&index| self.cells.get(index as usize))
    }

    /// The glyph index that draws `character`, with the recovered sentinels
    /// answered for space and newline.
    pub fn glyph(&self, character: char) -> Option<u8> {
        match character {
            ' ' => Some(SPACE_GLYPH),
            '\n' => Some(NEWLINE_GLYPH),
            _ => self.page.get(&character).copied(),
        }
    }

    /// Encodes `text` into glyph indices, or reports the first character this
    /// face cannot draw. It never substitutes: a language the face cannot
    /// spell is a defect to fix in the derivation, not to paper over.
    pub fn encode(&self, text: &str) -> Result<Vec<u8>, char> {
        text.chars()
            .map(|character| self.glyph(character).ok_or(character))
            .collect()
    }

    /// Translates a recovered text table into this face's indices.
    ///
    /// Every run is remapped cell by cell through `from`'s reading, so the
    /// same pixels are blitted in the same order; the sentinels pass through
    /// untouched.
    pub fn remap(&self, table: &TextTable, from: &CodePage) -> Result<TextTable, FontError> {
        let mut offsets = Vec::with_capacity(table.offsets.len());
        let mut glyph_indices = Vec::with_capacity(table.glyph_indices.len());
        offsets.push(0i16);
        for slot in 0..table.entry_count() {
            let entry = table.entry(slot).unwrap_or(&[]);
            for &glyph in entry {
                if glyph == SPACE_GLYPH || glyph == NEWLINE_GLYPH {
                    glyph_indices.push(glyph);
                    continue;
                }
                let character = from
                    .character(glyph)
                    .ok_or(FontError::UnreadableGlyph(glyph))?;
                let mapped = self
                    .page
                    .get(&character)
                    .copied()
                    .ok_or(FontError::Uncovered(character))?;
                glyph_indices.push(mapped);
            }
            offsets.push(offset(glyph_indices.len())?);
        }
        Ok(TextTable {
            offsets,
            glyph_indices,
        })
    }

    /// Builds a text table out of one string per slot.
    pub fn text_table(&self, slots: &[String]) -> Result<TextTable, FontError> {
        let mut offsets = Vec::with_capacity(slots.len() + 1);
        let mut glyph_indices = Vec::new();
        offsets.push(0i16);
        for slot in slots {
            let encoded = self.encode(slot).map_err(FontError::Uncovered)?;
            glyph_indices.extend_from_slice(&encoded);
            offsets.push(offset(glyph_indices.len())?);
        }
        Ok(TextTable {
            offsets,
            glyph_indices,
        })
    }

    /// The band height one cell occupies, which is the font's own height.
    fn band(&self) -> usize {
        usize::try_from(self.height).unwrap_or(0).max(1)
    }

    /// Where each cell sits in the generated atlas: packed left to right into
    /// [`ATLAS_WIDTH`] rows, in cell-table order, one `height` band per row.
    /// One owner for the layout, so the atlas and the metric tables cannot
    /// disagree about where a cell is.
    fn placements(&self) -> Vec<(usize, usize)> {
        let height = self.band();
        let mut placements = Vec::with_capacity(self.cells.len());
        let (mut pen_x, mut pen_y) = (0usize, 0usize);
        for cell in &self.cells {
            if pen_x + cell.width > ATLAS_WIDTH {
                pen_x = 0;
                pen_y += height;
            }
            placements.push((pen_x, pen_y));
            pen_x += cell.width;
        }
        placements
    }

    /// The atlas this face packs its cells into, one row per `height` band.
    pub fn atlas(&self, face: usize) -> FontAtlas {
        let (palette, transparency) = self
            .palettes
            .get(face)
            .cloned()
            .unwrap_or_else(|| (Vec::new(), Vec::new()));
        let height = self.band();
        let placements = self.placements();
        let rows = placements.last().map_or(0, |&(_, y)| y) + height;
        let mut atlas = FontAtlas {
            width: ATLAS_WIDTH,
            height: rows,
            ink: vec![false; ATLAS_WIDTH * rows],
            palette,
            transparency,
        };
        for (cell, &(x, y)) in self.cells.iter().zip(&placements) {
            for row in 0..cell.height.min(height) {
                for column in 0..cell.width {
                    if cell.pixel(column, row) {
                        atlas.ink[(y + row) * ATLAS_WIDTH + x + column] = true;
                    }
                }
            }
        }
        atlas
    }

    /// The metric tables and packed atlas of every face, in pack order.
    pub fn fonts(&self) -> Result<Vec<BitmapFont>, FontError> {
        let (mut glyph_x, mut glyph_y, mut glyph_width) = (Vec::new(), Vec::new(), Vec::new());
        for (cell, (x, y)) in self.cells.iter().zip(self.placements()) {
            match (i8::try_from(x), i8::try_from(y), i8::try_from(cell.width)) {
                (Ok(x), Ok(y), Ok(width)) => {
                    glyph_x.push(x);
                    glyph_y.push(y);
                    glyph_width.push(width);
                }
                _ => {
                    return Err(FontError::UnsupportedAtlas(format!(
                        "a cell at ({x}, {y}) is past the signed metric tables"
                    )))
                }
            }
        }
        Ok((0..self.palettes.len())
            .map(|face| BitmapFont {
                glyph_x: glyph_x.clone(),
                glyph_y: glyph_y.clone(),
                glyph_width: glyph_width.clone(),
                height: self.height,
                fallback_width: self.fallback_width,
                spacing: self.spacing,
                atlas: self.atlas(face).encode(),
            })
            .collect())
    }

    /// A complete `d` pack carrying this face and `text`.
    ///
    /// The sprite and composite tables are empty on purpose. A language pack
    /// is a font and a text table; sprite layout belongs to the running build,
    /// which is why `ChromePack::set_locale` takes only the fonts and the text
    /// out of one. Copying a donor's sprite table in would be both a
    /// duplicate of bytes the bundle already carries and a claim about a
    /// layout this language never had.
    pub fn pack(&self, text: TextTable) -> Result<DataPack, FontError> {
        Ok(DataPack {
            fonts: self.fonts()?,
            text,
            sprites: SpriteTable {
                image_indices: Vec::new(),
                source_x: Vec::new(),
                source_y: Vec::new(),
                width: Vec::new(),
                height: Vec::new(),
                transforms: Vec::new(),
                group_offsets: Vec::new(),
                composition_sprite: Vec::new(),
                composition_x: Vec::new(),
                composition_y: Vec::new(),
            },
        })
    }
}

fn is_sentinel(character: char) -> bool {
    character == ' ' || character == '\n'
}

fn offset(length: usize) -> Result<i16, FontError> {
    i16::try_from(length).map_err(|_| FontError::TextTooLong(length))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(rows: &[&str]) -> GlyphCell {
        let width = rows[0].len();
        let mut cell = GlyphCell::blank(width, rows.len());
        for (y, row) in rows.iter().enumerate() {
            for (x, pixel) in row.chars().enumerate() {
                if pixel == '#' {
                    cell.set(x, y);
                }
            }
        }
        cell
    }

    #[test]
    fn a_mark_is_the_difference_at_the_donors_offsets() {
        let accented = cell(&["..#.", "....", "####"]);
        let base = cell(&["....", "....", "####"]);
        assert_eq!(accented.difference(&base), [(2, 0)]);
    }

    #[test]
    fn mirroring_reverses_columns() {
        assert_eq!(cell(&["#..", ".#."]).mirrored(), cell(&["..#", ".#."]));
    }

    #[test]
    fn widening_makes_room_on_the_left() {
        assert_eq!(
            cell(&["#..", "###"]).widened_left(),
            cell(&[".#..", ".###"])
        );
    }

    #[test]
    fn inking_refuses_to_overwrite_the_letter() {
        let base = cell(&["#..", "..."]);
        assert_eq!(base.inked('x', &[(1, 0)]).unwrap(), cell(&["##.", "..."]));
        assert_eq!(
            base.inked('x', &[(0, 0)]),
            Err(FontError::MarkCollision {
                character: 'x',
                x: 0,
                y: 0
            })
        );
        assert_eq!(
            base.inked('x', &[(3, 0)]),
            Err(FontError::MarkOutside {
                character: 'x',
                x: 3,
                y: 0
            })
        );
    }

    #[test]
    fn the_atlas_round_trips_through_the_packed_form() {
        let atlas = FontAtlas {
            width: 13,
            height: 4,
            ink: (0..13 * 4).map(|index| index % 3 == 0).collect(),
            palette: vec![0xfc, 0xfc, 0xfc, 0xee, 0x9d, 0x31],
            transparency: vec![0x00],
        };
        assert_eq!(FontAtlas::decode(&atlas.encode()).unwrap(), atlas);
    }

    #[test]
    fn a_truncated_atlas_is_rejected_rather_than_panicking() {
        let mut packed = FontAtlas {
            width: 8,
            height: 1,
            ink: vec![true; 8],
            palette: vec![0, 0, 0, 255, 255, 255],
            transparency: vec![0],
        }
        .encode();
        packed.chunks_with_crc[3] = Some(vec![0, 1, 2, 3]);
        assert!(FontAtlas::decode(&packed).is_err());
        packed.chunks_with_crc[0] = None;
        assert!(FontAtlas::decode(&packed).is_err());
    }

    #[test]
    fn every_derivation_names_a_distinct_letter() {
        let mut seen = std::collections::BTreeSet::new();
        for (character, _) in DERIVATIONS {
            assert!(seen.insert(*character), "{character:?} appears twice");
        }
    }

    #[test]
    fn the_lowercase_polish_l_stroke_rises_one_pixel_to_the_right() {
        let recipe = DERIVATIONS
            .iter()
            .find_map(|(character, recipe)| (*character == 'ł').then_some(*recipe))
            .expect("the Polish lowercase l has a derivation");
        assert_eq!(
            recipe,
            Recipe::Widened('l', &[(0, 5), (2, 4)]),
            "the right half stays above the left, but is one pixel below its old row"
        );
    }
}
