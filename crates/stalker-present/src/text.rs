//! The recovered bitmap-font engine (`BitmapFont`), shared by every host.
//!
//! Glyph masking, advances, anchors, wrapping, and number formatting follow
//! the reviewed named Java with its preserved defects (the `<= -13` wrapped
//! glyph mask, the tight-measure spacing subtraction, index-zero exclusion in
//! reverse searches). Drawing lands on the shared [`Surface`], so native and
//! browser text pixels cannot drift apart. The glyph-run *projection* used by
//! DOM-side renderers (source rectangles plus advances) lives here too.

use serde::Serialize;
use stalker_formats::data_pack::TextTable;

use crate::surface::{ChromeImage, Surface};

/// One decoded font face: the recovered metric tables plus its decoded atlas.
#[derive(Debug, Clone)]
pub struct FontFace {
    pub atlas: ChromeImage,
    pub glyph_x: Vec<i8>,
    pub glyph_y: Vec<i8>,
    pub glyph_width: Vec<i8>,
    pub height: i8,
    pub fallback_width: i8,
    pub spacing: i8,
}

impl FontFace {
    pub fn height(&self) -> i32 {
        i32::from(self.height)
    }
}

/// Sentinel glyph values inside text entries.
pub const SPACE_GLYPH: i32 = -1;
pub const NEWLINE_GLYPH: i32 = -2;

/// `BitmapFont`'s wrapped-glyph mask, preserved defect included: indices at
/// or below -13 address the high glyph range through the unsigned byte value.
fn mask_glyph(glyph: i32) -> i32 {
    if glyph <= -13 {
        glyph & 0xff
    } else {
        glyph
    }
}

/// `glyphAdvance`: glyph width (or the fallback width for negatives) plus the
/// font's spacing.
pub fn glyph_advance(font: &FontFace, glyph: i32) -> i32 {
    let glyph = mask_glyph(glyph);
    let width = if glyph < 0 || glyph as usize >= font.glyph_width.len() {
        i32::from(font.fallback_width)
    } else {
        i32::from(font.glyph_width[glyph as usize])
    };
    width + i32::from(font.spacing)
}

/// `drawGlyph`: draws one glyph at the pen and returns its advance. Negative
/// glyphs draw nothing but still advance.
fn draw_glyph(surface: &mut Surface, font: &FontFace, glyph: i32, x: i32, y: i32) -> i32 {
    let masked = mask_glyph(glyph);
    if masked >= 0 && (masked as usize) < font.glyph_width.len() {
        let index = masked as usize;
        surface.draw_region(
            &font.atlas,
            i32::from(font.glyph_x[index]),
            i32::from(font.glyph_y[index]),
            i32::from(font.glyph_width[index]),
            font.height(),
            0,
            x,
            y,
            20,
        );
    }
    glyph_advance(font, glyph)
}

/// `measureGlyphRange`: the sum of advances.
pub fn measure_glyphs(font: &FontFace, glyphs: &[i8]) -> i32 {
    glyphs
        .iter()
        .map(|&glyph| glyph_advance(font, i32::from(glyph)))
        .sum()
}

/// `measureTightGlyphRange`: the advance sum minus one trailing spacing.
fn measure_glyphs_tight(font: &FontFace, glyphs: &[i8]) -> i32 {
    measure_glyphs(font, glyphs) - i32::from(font.spacing)
}

/// `measureGlyphRangeWithCellSpacing`: advance plus one extra pixel per cell.
pub fn measure_glyphs_with_cell_spacing(font: &FontFace, glyphs: &[i8]) -> i32 {
    glyphs
        .iter()
        .map(|&glyph| glyph_advance(font, i32::from(glyph)) + 1)
        .sum()
}

/// The glyphs of one ledger slot, as signed indices.
pub fn text_glyphs(table: &TextTable, text_id: usize) -> &[u8] {
    table.entry(text_id).unwrap_or(&[])
}

fn glyphs_signed(table: &TextTable, text_id: usize) -> Vec<i8> {
    text_glyphs(table, text_id)
        .iter()
        .map(|&byte| byte as i8)
        .collect()
}

/// `textLength`.
pub fn text_length(table: &TextTable, text_id: usize) -> i32 {
    text_glyphs(table, text_id).len() as i32
}

/// `measureTextWithCellSpacing`.
pub fn measure_text_with_cell_spacing(table: &TextTable, font: &FontFace, text_id: usize) -> i32 {
    measure_glyphs_with_cell_spacing(font, &glyphs_signed(table, text_id))
}

/// `anchorOffsetByShift` with the original `{31, 1, 0}` shift table.
fn anchor_offset_by_shift(anchor_component: i32, extent: i32) -> i32 {
    const SHIFTS: [u32; 3] = [31, 1, 0];
    let shift = SHIFTS[(anchor_component as usize).min(2)];
    -(((extent as u32) >> shift) as i32)
}

/// `drawGlyphRange` with the packed anchor: bits 0..1 horizontal
/// (1 = centered, 2 = right on the tight measure), bits 2.. vertical.
pub fn draw_glyph_run(
    surface: &mut Surface,
    font: &FontFace,
    glyphs: &[i8],
    mut x: i32,
    mut y: i32,
    anchor: i32,
) {
    if anchor & 3 != 0 {
        x += anchor_offset_by_shift(anchor & 3, measure_glyphs_tight(font, glyphs));
    }
    if anchor > 3 {
        y += anchor_offset_by_shift(anchor >> 2, font.height());
    }
    for &glyph in glyphs {
        x += draw_glyph(surface, font, i32::from(glyph), x, y);
    }
}

/// `drawText`.
pub fn draw_text(
    surface: &mut Surface,
    table: &TextTable,
    font: &FontFace,
    text_id: usize,
    x: i32,
    y: i32,
    anchor: i32,
) {
    draw_glyph_run(surface, font, &glyphs_signed(table, text_id), x, y, anchor);
}

/// `encodeUnsignedDecimalDigits` + `drawUnsignedInteger`: digit glyph indices
/// are the digits themselves.
pub fn unsigned_decimal_glyphs(value: i32) -> Vec<i8> {
    let mut digits = Vec::new();
    let mut remaining = value.max(0);
    loop {
        digits.push((remaining % 10) as i8);
        remaining /= 10;
        if remaining == 0 {
            break;
        }
    }
    digits.reverse();
    digits
}

/// `drawUnsignedInteger`.
pub fn draw_unsigned_integer(
    surface: &mut Surface,
    font: &FontFace,
    value: i32,
    x: i32,
    y: i32,
    anchor: i32,
) {
    draw_glyph_run(surface, font, &unsigned_decimal_glyphs(value), x, y, anchor);
}

/// The glyphs of one ledger slot as the signed indices the drawing layer
/// consumes (`BitmapFont.copyTextGlyphs`).
pub fn text_glyphs_signed(table: &TextTable, text_id: usize) -> Vec<i8> {
    glyphs_signed(table, text_id)
}

/// `concatGlyphs(byte[], byte[])`.
pub fn concat_glyphs(left: &[i8], right: &[i8]) -> Vec<i8> {
    let mut joined = Vec::with_capacity(left.len() + right.len());
    joined.extend_from_slice(left);
    joined.extend_from_slice(right);
    joined
}

/// `GlyphFormat.DECIMAL_POINT_GLYPH`.
pub const DECIMAL_POINT_GLYPH: i8 = -1;

/// `tenthsDecimalGlyphs(int)`: "whole point tenth" with the recovered -1
/// separator sentinel. The single-digit case is written the long way round in
/// the original — the digit is copied forward and a leading zero written —
/// producing `0.d`; longer runs only shift the last digit right by one.
pub fn tenths_decimal_glyphs(tenths: i32) -> Vec<i8> {
    let digits = unsigned_decimal_glyphs(tenths);
    let digit_count = digits.len();
    if digit_count == 1 {
        vec![0, DECIMAL_POINT_GLYPH, digits[0]]
    } else {
        let mut glyphs = Vec::with_capacity(digit_count + 1);
        glyphs.extend_from_slice(&digits[..digit_count - 1]);
        glyphs.push(DECIMAL_POINT_GLYPH);
        glyphs.push(digits[digit_count - 1]);
        glyphs
    }
}

/// `drawGlyphRangeWithDecimalPoint`: [`draw_glyph_run`] with one extra
/// branch — the decimal-point sentinel is drawn as glyph **63** (the '.'
/// cell) instead of being treated as an ordinary negative index.
pub fn draw_glyph_run_with_decimal_point(
    surface: &mut Surface,
    font: &FontFace,
    glyphs: &[i8],
    mut x: i32,
    mut y: i32,
    anchor: i32,
) {
    if anchor & 3 != 0 {
        x += anchor_offset_by_shift(anchor & 3, measure_glyphs_tight(font, glyphs));
    }
    if anchor > 3 {
        y += anchor_offset_by_shift(anchor >> 2, font.height());
    }
    for &glyph in glyphs {
        let index = if glyph == DECIMAL_POINT_GLYPH {
            63
        } else {
            i32::from(glyph)
        };
        x += draw_glyph(surface, font, index, x, y);
    }
}

/// One wrapped line: `[start_offset, glyph_count]`, exactly as the original
/// stores `int[]{lineStart, length}` vectors.
pub type WrappedLine = (i32, i32);

fn index_of_text_glyph(table: &TextTable, text_id: usize, glyph: i32, from_offset: i32) -> i32 {
    let glyphs = text_glyphs(table, text_id);
    let mut scan = from_offset.max(0);
    while (scan as usize) < glyphs.len() {
        if i32::from(glyphs[scan as usize] as i8) == glyph {
            return scan;
        }
        scan += 1;
    }
    -1
}

fn measure_text_slice_with_cell_spacing(
    table: &TextTable,
    font: &FontFace,
    text_id: usize,
    first: i32,
    last: i32,
) -> i32 {
    let glyphs = text_glyphs(table, text_id);
    let mut width = 0;
    let mut slot = first;
    while slot < last {
        if let Some(&glyph) = glyphs.get(slot.max(0) as usize) {
            width += glyph_advance(font, i32::from(glyph as i8)) + 1;
        }
        slot += 1;
    }
    width
}

/// `wrapText`: the original greedy space/newline wrap, ported verbatim
/// including its reliance on corpus invariants. A defensive iteration cap
/// guards a malformed table against non-termination without changing corpus
/// behavior.
pub fn wrap_text(
    table: &TextTable,
    font: &FontFace,
    text_id: usize,
    max_width: i32,
) -> Vec<WrappedLine> {
    let length = text_length(table, text_id);
    let mut lines = Vec::new();
    let mut candidate_break = 1;
    let mut line_start = 0;
    let mut forced_break = false;
    let mut break_index;
    let mut guard = 0;
    loop {
        guard += 1;
        if guard > length * 4 + 8 {
            break_index = length;
            break;
        }
        let next_space = index_of_text_glyph(table, text_id, SPACE_GLYPH, candidate_break);
        let next_newline = index_of_text_glyph(table, text_id, NEWLINE_GLYPH, candidate_break);
        break_index = length;
        if next_newline > 0 {
            break_index = next_space.min(next_newline);
        } else if next_space > 0 {
            break_index = next_space;
        }
        if candidate_break == line_start + 1 {
            candidate_break = break_index;
        }
        if forced_break
            || measure_text_slice_with_cell_spacing(
                table,
                font,
                text_id,
                line_start,
                break_index - 1,
            ) > max_width
        {
            lines.push((line_start, candidate_break - line_start));
            line_start = candidate_break;
            candidate_break += 1;
            if forced_break {
                candidate_break = break_index + 1;
            }
            forced_break = false;
        } else {
            candidate_break = break_index + 1;
        }
        if break_index == length {
            break;
        }
        if next_newline > 0 && next_newline < next_space {
            forced_break = true;
        }
    }
    if break_index - line_start > 0 {
        lines.push((line_start, break_index - line_start));
    }
    lines
}

/// `drawWrappedText`, positionally faithful: `flags` carries the vertical
/// alignment bits (2 = centered, 32 = bottom) and each line draws through the
/// cell-spacing measure anchor path with those same flags.
#[allow(clippy::too_many_arguments)]
pub fn draw_wrapped_text(
    surface: &mut Surface,
    table: &TextTable,
    font: &FontFace,
    text_id: usize,
    x: i32,
    y: i32,
    flags: i32,
    lines: &[WrappedLine],
    first_line: i32,
    last_line: i32,
) {
    let last_line = if last_line == -1 {
        lines.len() as i32
    } else {
        last_line
    };
    let mut pen_y = y;
    if flags & 32 == 32 {
        pen_y -= lines.len() as i32 * font.height();
    } else if flags & 2 == 2 {
        pen_y -= (lines.len() as i32 * font.height()) / 2;
    }
    let mut end = first_line + last_line;
    if end > lines.len() as i32 {
        end = lines.len() as i32;
    }
    let glyphs = glyphs_signed(table, text_id);
    for line in first_line..end {
        let Some(&(start, count)) = lines.get(line.max(0) as usize) else {
            continue;
        };
        let first = start.max(0) as usize;
        let last = (start + count).max(0) as usize;
        let slice = glyphs.get(first..last.min(glyphs.len())).unwrap_or(&[]);
        // `drawWrappedLine`: horizontal offset from the cell-spacing measure,
        // vertical offset from the font height, using the same flag bits.
        let mut line_x = x;
        let mut line_y = pen_y;
        if flags & 1 == 1 {
            line_x -= (measure_glyphs_with_cell_spacing(font, slice) as u32 >> 1) as i32;
        } else if flags & 8 == 8 {
            line_x -= measure_glyphs_with_cell_spacing(font, slice);
        }
        if flags & 2 == 2 {
            line_y -= (font.height() as u32 >> 1) as i32;
        } else if flags & 32 == 32 {
            line_y -= font.height();
        }
        let mut pen = line_x;
        for &glyph in slice {
            pen += draw_glyph(surface, font, i32::from(glyph), pen, line_y);
        }
        pen_y += font.height();
    }
}

// ---------------------------------------------------------------------------
// Glyph-run projection for DOM-side renderers.
// ---------------------------------------------------------------------------

/// One glyph of a recovered text slot: its atlas source rectangle and the
/// advance that follows it. A negative glyph index draws nothing but still
/// advances by the font's fallback width (`BitmapFont.drawGlyph`).
#[derive(Debug, Serialize)]
pub struct GlyphRect {
    pub glyph: i32,
    pub source_x: i32,
    pub source_y: i32,
    pub width: i32,
    pub advance: i32,
}

/// Serializable font metrics for DOM-side text layout.
#[derive(Debug, Serialize)]
pub struct FontMetrics {
    pub height: i32,
    pub spacing: i32,
    pub fallback_width: i32,
    /// The word-break glyph: the first glyph of the intentionally blank
    /// slot 63, exactly as the recovered wrap uses it.
    pub space_glyph: Option<i32>,
}

/// The `dialogue-line-<slot>` / `legacy-text-<slot>` key convention of the
/// 395-slot N70 ledger. The convention is minted by `stalker-content`, which
/// also owns its inverse; this only adapts the borrowed-string call site.
pub fn key_slot(key: &str) -> Option<usize> {
    stalker_content::TextKey::new(key.to_owned())
        .ok()
        .as_ref()
        .and_then(stalker_content::legacy_slot)
}

/// Projects one ledger slot into atlas rectangles and advances through the
/// recovered metric tables of `font`.
pub fn glyph_run(
    table: &TextTable,
    font: &stalker_formats::data_pack::BitmapFont,
    slot: usize,
) -> Vec<GlyphRect> {
    let Some(entry) = table.entry(slot) else {
        return Vec::new();
    };
    entry
        .iter()
        .map(|&raw| {
            let glyph = mask_glyph(i32::from(raw as i8));
            let spacing = i32::from(font.spacing);
            if glyph < 0 || glyph as usize >= font.glyph_width.len() {
                return GlyphRect {
                    glyph,
                    source_x: 0,
                    source_y: 0,
                    width: 0,
                    advance: i32::from(font.fallback_width) + spacing,
                };
            }
            let index = glyph as usize;
            let width = i32::from(font.glyph_width[index]);
            GlyphRect {
                glyph,
                source_x: i32::from(font.glyph_x[index]),
                source_y: i32::from(font.glyph_y[index]),
                width,
                advance: width + spacing,
            }
        })
        .collect()
}

/// The serializable metrics of one recovered font, with the wrap's
/// word-break glyph taken from slot 63.
pub fn font_metrics(
    table: &TextTable,
    font: &stalker_formats::data_pack::BitmapFont,
) -> FontMetrics {
    FontMetrics {
        height: i32::from(font.height),
        spacing: i32::from(font.spacing),
        fallback_width: i32::from(font.fallback_width),
        space_glyph: table
            .entry(63)
            .and_then(|entry| entry.first())
            .map(|&glyph| i32::from(glyph as i8)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face() -> FontFace {
        // Four 2px glyphs on a 8x4 opaque-white atlas.
        FontFace {
            atlas: ChromeImage::new(8, 4, vec![255; 8 * 4 * 4]).unwrap(),
            glyph_x: vec![0, 2, 4, 6],
            glyph_y: vec![0, 0, 0, 0],
            glyph_width: vec![2, 2, 2, 2],
            height: 4,
            fallback_width: 3,
            spacing: 1,
        }
    }

    fn table(entries: &[&[i8]]) -> TextTable {
        let mut offsets = vec![0i16];
        let mut glyphs = Vec::new();
        for entry in entries {
            glyphs.extend(entry.iter().map(|&glyph| glyph as u8));
            offsets.push(glyphs.len() as i16);
        }
        TextTable {
            offsets,
            glyph_indices: glyphs,
        }
    }

    #[test]
    fn advances_follow_the_recovered_rules() {
        let font = face();
        assert_eq!(glyph_advance(&font, 0), 3);
        // Negative glyphs above the mask threshold use the fallback width.
        assert_eq!(glyph_advance(&font, -1), 4);
        // The wrapped mask maps -14 (0xf2 = 242) out of range -> fallback.
        assert_eq!(glyph_advance(&font, -14), 4);
        // Cell spacing adds one pixel per glyph.
        assert_eq!(measure_glyphs_with_cell_spacing(&font, &[0, 1]), 8);
    }

    #[test]
    fn anchor_nine_centers_and_bottoms() {
        let font = face();
        let mut surface = Surface::new(16, 8);
        // Two glyphs, tight measure 2+1+2 = 5 -> x -= 2; y -= height 4.
        draw_glyph_run(&mut surface, &font, &[0, 1], 8, 8, 9);
        assert_eq!(surface.pixel(6, 4), [255, 255, 255, 255]);
        assert_eq!(surface.pixel(5, 4), [0, 0, 0, 0]);
        assert_eq!(surface.pixel(6, 3), [0, 0, 0, 0]);
    }

    #[test]
    fn wrap_breaks_on_spaces_within_the_width() {
        let font = face();
        // "ab ab ab" as glyphs with -1 spaces.
        let table = table(&[&[0, 1, -1, 0, 1, -1, 0, 1]]);
        // Each "ab" cell-measures 8; a "ab ab" slice measures 8+5=13... the
        // exact split matters less than stability: the wrap must cover every
        // glyph exactly once, in order.
        let lines = wrap_text(&table, &font, 0, 10);
        assert!(!lines.is_empty());
        let mut covered = 0;
        for &(start, count) in &lines {
            assert_eq!(start, covered);
            covered += count;
        }
        assert_eq!(covered, 8);
        assert!(lines.len() >= 2, "narrow width forces a break: {lines:?}");
    }

    #[test]
    fn wrapped_draw_walks_lines_downward() {
        let font = face();
        let table = table(&[&[0, -2, 1]]);
        let lines = vec![(0, 1), (2, 1)];
        let mut surface = Surface::new(16, 16);
        draw_wrapped_text(&mut surface, &table, &font, 0, 0, 0, 0, &lines, 0, -1);
        assert_eq!(surface.pixel(0, 0), [255, 255, 255, 255]);
        assert_eq!(surface.pixel(0, 4), [255, 255, 255, 255]);
    }

    #[test]
    fn glyph_runs_project_the_atlas_rectangles() {
        let table = table(&[&[1, -1]]);
        let font = stalker_formats::data_pack::BitmapFont {
            glyph_x: vec![0, 2],
            glyph_y: vec![0, 0],
            glyph_width: vec![2, 2],
            height: 4,
            fallback_width: 3,
            spacing: 1,
            atlas: stalker_formats::PackedPng {
                chunks_with_crc: [None, None, None, None],
            },
        };
        let run = glyph_run(&table, &font, 0);
        assert_eq!(run.len(), 2);
        assert_eq!((run[0].source_x, run[0].width, run[0].advance), (2, 2, 3));
        assert_eq!((run[1].width, run[1].advance), (0, 4));
        assert_eq!(key_slot("dialogue-line-144"), Some(144));
        assert_eq!(key_slot("other-144"), None);
    }
}
