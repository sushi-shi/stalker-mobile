//! Transliterated from `java/src/main/java/defpackage/BitmapFont.java`
//! (original `h.class` in `Stalker_ru_nokn70.jar`).
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.

use stalker_jvm::math::{iadd, idiv, imul, isub};
use stalker_jvm::{
    java_array_get, java_array_len, java_array_mut, java_array_ref, DataInputStream, JavaError,
    JavaResult,
};

/// The static fields of `BitmapFont` that the `/d` parse populates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BitmapFontState {
    pub text_offsets: Option<Vec<i16>>,
    pub text_glyphs: Option<Vec<i8>>,
    /// `new byte[2][]` -- two slots, each unallocated until its font loads.
    pub glyph_source_x: [Option<Vec<i8>>; 2],
    pub glyph_source_y: [Option<Vec<i8>>; 2],
    pub glyph_widths: [Option<Vec<i8>>; 2],
    pub font_heights: [i8; 2],
    pub fallback_glyph_widths: [i8; 2],
    pub glyph_spacing: [i8; 2],
    /// `Image[2]`, represented by the reconstructed source PNG for each live
    /// image. `None` is Java null and `Some` is the sole loaded-state owner;
    /// keeping a second boolean mirror here previously allowed the two to
    /// disagree.
    pub font_atlas_png: [Option<Vec<u8>>; 2],
    /// `private static final int[] anchorShiftCounts = {31, 1, 0}`, indexed by
    /// the anchor bits in `anchorOffsetByShift`.
    pub anchor_shift_counts: [i32; 3],
    pub positive_digit_sprite_ids: Option<Vec<i16>>,
    pub negative_digit_sprite_ids: Option<Vec<i16>>,
}

// clippy suggests deriving this; kept explicit so each slot's initial state
// mirrors the Java field declarations one for one, which is what a reviewer
// checks against `BitmapFont.java`.
#[allow(clippy::derivable_impls)]
impl Default for BitmapFontState {
    fn default() -> Self {
        Self {
            text_offsets: None,
            text_glyphs: None,
            glyph_source_x: [None, None],
            glyph_source_y: [None, None],
            glyph_widths: [None, None],
            font_heights: [0; 2],
            fallback_glyph_widths: [0; 2],
            glyph_spacing: [0; 2],
            font_atlas_png: [None, None],
            anchor_shift_counts: [31, 1, 0],
            positive_digit_sprite_ids: None,
            negative_digit_sprite_ids: None,
        }
    }
}

/// `readShortArray(DataInputStream, int)`.
fn read_short_array(input: &mut DataInputStream<'_>, count: i32) -> JavaResult<Vec<i16>> {
    let mut values = vec![0i16; java_array_len(count)?];
    for slot in values.iter_mut() {
        *slot = input.read_short()?;
    }
    Ok(values)
}

/// `readByteArray(DataInputStream, int)`.
///
/// The original calls `input.read(bytes)` once and ignores the returned count,
/// so a short read leaves trailing zeroes rather than raising an error. Kept
/// bytecode-faithful; a strict reader would use `readFully`.
fn read_byte_array(input: &mut DataInputStream<'_>, count: i32) -> JavaResult<Vec<i8>> {
    let mut bytes = vec![0i8; java_array_len(count)?];
    input.read(&mut bytes)?;
    Ok(bytes)
}

/// `loadTextTable(DataInputStream)`.
pub fn load_text_table(
    state: &mut BitmapFontState,
    input: &mut DataInputStream<'_>,
) -> JavaResult<()> {
    let offset_count = input.read_unsigned_short()?;
    state.text_offsets = Some(read_short_array(input, offset_count)?);
    let glyph_count = input.read_unsigned_short()?;
    state.text_glyphs = Some(read_byte_array(input, glyph_count)?);
    Ok(())
}

/// `loadFont(DataInputStream, int)`.
///
/// The `fontAtlases[fontIndex] == null` guard is a stream contract, not an
/// optimisation: an already-loaded slot consumes no bytes, so calling this
/// twice for one index while walking the sequential pack would desynchronise
/// every later read.
pub fn load_font(
    state: &mut BitmapFontState,
    input: &mut DataInputStream<'_>,
    font_index: i32,
) -> JavaResult<()> {
    // The guard is the first Java array access and therefore rejects an
    // invalid signed index before consuming any stream bytes.
    if java_array_ref(&state.font_atlas_png, font_index)?.is_some() {
        return Ok(());
    }
    let glyph_count = input.read_unsigned_byte()?;
    // Java evaluates every array-assignment RHS before aastore/bastore performs
    // its bounds check. The initial guard makes the index valid on this path,
    // but retaining the order keeps partial stream/state behavior exact.
    let source_x = read_byte_array(input, glyph_count)?;
    *java_array_mut(&mut state.glyph_source_x, font_index)? = Some(source_x);
    let source_y = read_byte_array(input, glyph_count)?;
    *java_array_mut(&mut state.glyph_source_y, font_index)? = Some(source_y);
    let widths = read_byte_array(input, glyph_count)?;
    *java_array_mut(&mut state.glyph_widths, font_index)? = Some(widths);
    let height = input.read_byte()?;
    *java_array_mut(&mut state.font_heights, font_index)? = height;
    let fallback_width = input.read_byte()?;
    *java_array_mut(&mut state.fallback_glyph_widths, font_index)? = fallback_width;
    let spacing = input.read_byte()?;
    *java_array_mut(&mut state.glyph_spacing, font_index)? = spacing;
    let atlas = decode_packed_font_atlas(input)?;
    *java_array_mut(&mut state.font_atlas_png, font_index)? = Some(atlas);
    Ok(())
}

/// `copyPngChunk(DataInputStream, DataOutputStream, int)`.
///
/// A stored length of -1 means the chunk is absent and nothing is emitted --
/// which is why a rebuilt atlas can legitimately lack `PLTE` or `tRNS`.
fn copy_png_chunk(
    input: &mut DataInputStream<'_>,
    output: &mut stalker_jvm::DataOutputStream,
    chunk_type: i32,
) -> JavaResult<()> {
    let payload_length = input.read_short()?;
    if payload_length == -1 {
        return Ok(());
    }
    let payload_and_crc_length = iadd(
        i32::from(payload_length),
        crate::platform_util::png::CHUNK_TYPE_BYTES as i32,
    );
    let mut payload_and_crc = vec![0i8; java_array_len(payload_and_crc_length)?];
    input.read(&mut payload_and_crc)?;
    output.write_int(payload_length as i32);
    output.write_int(chunk_type);
    output.write(&payload_and_crc);
    Ok(())
}

/// `decodePackedFontAtlas(DataInputStream)`, up to `Image.createImage`.
///
/// Returns the reconstructed PNG bytes. The original hands them to
/// `Image.createImage`; decoding is the device runtime's job, not the parser's.
fn decode_packed_font_atlas(input: &mut DataInputStream<'_>) -> JavaResult<Vec<u8>> {
    let mut output = stalker_jvm::DataOutputStream::new();
    output.write_int(crate::platform_util::png::SIGNATURE_HIGH);
    output.write_int(crate::platform_util::png::SIGNATURE_LOW);
    copy_png_chunk(input, &mut output, crate::platform_util::png::IHDR)?;
    copy_png_chunk(input, &mut output, crate::platform_util::png::PLTE)?;
    copy_png_chunk(input, &mut output, crate::platform_util::png::TRNS)?;
    copy_png_chunk(input, &mut output, crate::platform_util::png::IDAT)?;
    output.write_int(0);
    output.write_int(crate::platform_util::png::IEND);
    output.write_int(crate::platform_util::png::IEND_CRC);
    // System.gc() -- Java requests collection before Image.createImage; Rust
    // has no collector. Validate at this exact boundary before `load_font`
    // publishes the atlas field: Java's Image.createImage can throw here, and
    // deferring decode to the native presenter would expose invalid bytes as a
    // non-null atlas for the rest of bootstrap.
    let bytes = output.into_bytes();
    let mut validation_store = stalker_me::lcdui::ImageStore::new();
    validation_store.create_from_byte_array(&bytes)?;
    Ok(bytes)
}

/// `initializeNumberSpriteIds()`.
pub fn initialize_number_sprite_ids(state: &mut BitmapFontState) {
    let mut positive = vec![0i16; glyph_format::MAX_DECIMAL_DIGITS];
    for (digit, slot) in positive.iter_mut().enumerate() {
        *slot = 94 + digit as i16;
    }
    state.positive_digit_sprite_ids = Some(positive);

    let mut negative = vec![0i16; glyph_format::MAX_DECIMAL_DIGITS];
    for (digit, slot) in negative.iter_mut().enumerate() {
        *slot = 146 + digit as i16;
    }
    state.negative_digit_sprite_ids = Some(negative);
}

/// `GlyphFormat` constants, as recovered.
pub mod glyph_format {
    /// `GlyphFormat.DECIMAL_BASE`.
    pub const DECIMAL_BASE: i32 = 10;
    /// A glyph index at or below this is a wrapped/control glyph.
    pub const WRAPPED_GLYPH_THRESHOLD: i32 = -13;
    /// Applied to a wrapped glyph index.
    ///
    /// **This branch is defective in the shipped build.** Masking a negative
    /// index with `0xFF` yields 243..=255, but this build's width table has
    /// only 118 entries, so the very next lookup is out of range and the
    /// original throws. The path is unreachable with real text records -- no
    /// corpus record contains a glyph at or below -13 -- so the defect is
    /// dormant rather than observable. Reproduced as written.
    pub const GLYPH_INDEX_MASK: i32 = 0xFF;
    pub const DECIMAL_POINT_GLYPH: i8 = -1;
    pub const ANCHOR_HORIZONTAL_MASK: i32 = 3;
    pub const ANCHOR_VERTICAL_SHIFT: i32 = 2;
    /// `GlyphFormat.ANCHOR_RIGHT_BIT` / `ANCHOR_BOTTOM_BIT`.
    pub const ANCHOR_RIGHT_BIT: i32 = 8;
    pub const ANCHOR_BOTTOM_BIT: i32 = 32;
    /// `GlyphFormat.MAX_DECIMAL_DIGITS`.
    pub const MAX_DECIMAL_DIGITS: usize = 10;
}

/// `glyphAdvance(int, int)` -- glyph width plus the font's inter-glyph spacing.
///
/// A glyph index at or below `WRAPPED_GLYPH_THRESHOLD` is masked with
/// `GLYPH_INDEX_MASK` (`0xFF`), which pushes it past the end of this build's
/// 118-entry width table -- see the constant. An index in -12..=-1 falls back
/// to the font's default width, which is the only negative path real data
/// takes.
pub fn glyph_advance(
    state: &BitmapFontState,
    font_index: i32,
    glyph_index: i32,
) -> JavaResult<i32> {
    let mut glyph_index = glyph_index;
    if glyph_index <= glyph_format::WRAPPED_GLYPH_THRESHOLD {
        glyph_index &= glyph_format::GLYPH_INDEX_MASK;
    }
    let width = if glyph_index < 0 {
        i32::from(java_array_get(&state.fallback_glyph_widths, font_index)?)
    } else {
        let widths = java_array_ref(&state.glyph_widths, font_index)?
            .as_ref()
            .ok_or(JavaError::NullPointer)?;
        i32::from(java_array_get(widths, glyph_index)?)
    };
    let spacing = i32::from(java_array_get(&state.glyph_spacing, font_index)?);
    Ok(iadd(width, spacing))
}

/// `measureGlyphRange(int, byte[], int, int)`.
pub fn measure_glyph_range(
    state: &BitmapFontState,
    font_index: i32,
    glyphs: &[i8],
    first: i32,
    last: i32,
) -> JavaResult<i32> {
    let mut width = 0i32;
    let mut glyph_slot = first;
    while glyph_slot < last {
        let glyph = java_array_get(glyphs, glyph_slot)?;
        width = iadd(width, glyph_advance(state, font_index, i32::from(glyph))?);
        glyph_slot = iadd(glyph_slot, 1);
    }
    Ok(width)
}

/// `textLength(int)` -- the glyph count of one string-table entry.
pub fn text_length(state: &BitmapFontState, text_id: i32) -> JavaResult<i32> {
    let offsets = state.text_offsets.as_ref().ok_or(JavaError::NullPointer)?;
    // Java evaluates the left operand of the subtraction first.
    let end = java_array_get(offsets, iadd(text_id, 1))?;
    let start = java_array_get(offsets, text_id)?;
    Ok(isub(i32::from(end), i32::from(start)))
}

/// `textGlyphAt(int, int)`.
pub fn text_glyph_at(state: &BitmapFontState, text_id: i32, offset: i32) -> JavaResult<i8> {
    // Java evaluates the result-array reference before the index expression,
    // whose first operation reads textOffsets[textId].
    let glyphs = state.text_glyphs.as_ref().ok_or(JavaError::NullPointer)?;
    let offsets = state.text_offsets.as_ref().ok_or(JavaError::NullPointer)?;
    let text_start = java_array_get(offsets, text_id)? as i32;
    java_array_get(glyphs, iadd(text_start, offset))
}

/// `copyTextGlyphs(int)`.
pub fn copy_text_glyphs(state: &BitmapFontState, text_id: i32) -> JavaResult<Option<Vec<i8>>> {
    if text_id == -1 {
        return Ok(None);
    }
    let offsets = state.text_offsets.as_ref().ok_or(JavaError::NullPointer)?;
    let start = java_array_get(offsets, text_id)? as i32;
    let end = java_array_get(offsets, iadd(text_id, 1))? as i32;
    let mut copied = vec![0i8; java_array_len(isub(end, start))?];
    for (index, slot) in copied.iter_mut().enumerate() {
        // A zero-length copy never evaluates Java's textGlyphs getstatic.
        let glyphs = state.text_glyphs.as_ref().ok_or(JavaError::NullPointer)?;
        *slot = java_array_get(glyphs, iadd(start, index as i32))?;
    }
    Ok(Some(copied))
}

/// Non-null convenience for production call sites whose Java text ID is a
/// fixed non-negative constant. The retail method itself is
/// [`copy_text_glyphs`], including its observable `-1 -> null` result.
pub fn require_text_glyphs(state: &BitmapFontState, text_id: i32) -> JavaResult<Vec<i8>> {
    copy_text_glyphs(state, text_id)?.ok_or(JavaError::NullPointer)
}

/// How many text records the loaded table holds.
pub fn text_record_count(state: &BitmapFontState) -> i32 {
    state
        .text_offsets
        .as_ref()
        .map(|offsets| offsets.len() as i32 - 1)
        .unwrap_or(0)
}

/// One recorded LCDUI draw call, in `OracleDump` text form.
///
/// The port records draw calls rather than rasterising here for the same reason
/// the retail stub does: what belongs to the game is *what* it draws and where,
/// not how the device fills pixels. The rasteriser is verified separately.
pub type DrawCall = String;

/// The name a recorded draw call gives one of the two font atlases.
///
/// `fontAtlases[i]` was built by `Image.createImage(byte[], 0, length)`, so the
/// label is whatever the recording `Image` stub makes of those bytes -- see
/// [`stalker_me::lcdui::byte_array_label`]. **Both N70 atlases are 491 bytes**,
/// so the label has to distinguish them by content; the length on its own named
/// them both and font 1's grey glyphs resolved to font 0's orange image.
///
/// An unloaded slot is `null`, which is what `Image.identify(null)` returns.
pub fn font_atlas_label(state: &BitmapFontState, font_index: i32) -> JavaResult<String> {
    Ok(java_array_ref(&state.font_atlas_png, font_index)?
        .as_ref()
        .map(|bytes| stalker_me::lcdui::byte_array_label(bytes))
        .unwrap_or_else(|| "null".to_string()))
}

/// `anchorOffsetByShift(int, int)`.
///
/// `anchorShiftCounts` is `{31, 1, 0}`, so shift 0 produces `-(extent >>> 31)`
/// -- zero for any non-negative extent. The table is indexed by the anchor bits
/// directly, which is why index 3 would be out of range; the callers only ever
/// pass 1 or 2.
fn anchor_offset_by_shift(
    state: &BitmapFontState,
    anchor_shift: i32,
    extent: i32,
) -> JavaResult<i32> {
    let shift = java_array_get(&state.anchor_shift_counts, anchor_shift)?;
    Ok(-(((extent as u32) >> shift) as i32))
}

/// `measureTightGlyphRange(int, byte[], int, int)` -- width without the
/// trailing inter-glyph spacing.
fn measure_tight_glyph_range(
    state: &BitmapFontState,
    font_index: i32,
    glyphs: &[i8],
    first: i32,
    last: i32,
) -> JavaResult<i32> {
    let measured = measure_glyph_range(state, font_index, glyphs, first, last)?;
    let spacing = i32::from(java_array_get(&state.glyph_spacing, font_index)?);
    Ok(isub(measured, spacing))
}

/// `drawGlyph(int, int, int, int)` -- emits one `drawRegion` and returns the
/// advance. A negative glyph index draws nothing but still advances.
fn draw_glyph(
    state: &BitmapFontState,
    calls: &mut Vec<DrawCall>,
    font_index: i32,
    glyph_index: i32,
    x: i32,
    y: i32,
) -> JavaResult<i32> {
    let mut glyph_index = glyph_index;
    if glyph_index <= glyph_format::WRAPPED_GLYPH_THRESHOLD {
        glyph_index &= glyph_format::GLYPH_INDEX_MASK;
    }
    if glyph_index >= 0 {
        let atlas = java_array_ref(&state.font_atlas_png, font_index)?
            .as_ref()
            .map(|bytes| stalker_me::lcdui::byte_array_label(bytes));
        let source_x = java_array_ref(&state.glyph_source_x, font_index)?
            .as_ref()
            .ok_or(JavaError::NullPointer)?;
        let source_x = java_array_get(source_x, glyph_index)?;
        let source_y = java_array_ref(&state.glyph_source_y, font_index)?
            .as_ref()
            .ok_or(JavaError::NullPointer)?;
        let source_y = java_array_get(source_y, glyph_index)?;
        let widths = java_array_ref(&state.glyph_widths, font_index)?
            .as_ref()
            .ok_or(JavaError::NullPointer)?;
        let width = java_array_get(widths, glyph_index)?;
        let height = java_array_get(&state.font_heights, font_index)?;
        // Java evaluates all arguments before `drawRegion` rejects a null image.
        let atlas = atlas.ok_or(JavaError::NullPointer)?;
        calls.push(format!(
            "drawRegion {} {} {} {} {} 0 {} {} 20",
            atlas, source_x, source_y, width, height, x, y,
        ));
    }
    glyph_advance(state, font_index, glyph_index)
}

/// `drawGlyphRange(int, byte[], int, int, int, int, int)`.
///
/// Seven parameters plus the state and the call sink. Kept as a flat parameter
/// list rather than grouped into a struct so the signature still reads against
/// the Java it is transliterated from.
#[allow(clippy::too_many_arguments)]
pub fn draw_glyph_range(
    state: &BitmapFontState,
    calls: &mut Vec<DrawCall>,
    font_index: i32,
    glyphs: &[i8],
    first: i32,
    last: i32,
    x: i32,
    y: i32,
    anchor: i32,
) -> JavaResult<()> {
    let mut x = x;
    let mut y = y;
    if (anchor & glyph_format::ANCHOR_HORIZONTAL_MASK) != 0 {
        x = iadd(
            x,
            anchor_offset_by_shift(
                state,
                anchor & glyph_format::ANCHOR_HORIZONTAL_MASK,
                measure_tight_glyph_range(state, font_index, glyphs, first, last)?,
            )?,
        );
    }
    if anchor > glyph_format::ANCHOR_HORIZONTAL_MASK {
        y = iadd(
            y,
            anchor_offset_by_shift(
                state,
                ((anchor as u32) >> glyph_format::ANCHOR_VERTICAL_SHIFT) as i32,
                i32::from(java_array_get(&state.font_heights, font_index)?),
            )?,
        );
    }
    let mut glyph_slot = first;
    while glyph_slot < last {
        x = iadd(
            x,
            draw_glyph(
                state,
                calls,
                font_index,
                i32::from(java_array_get(glyphs, glyph_slot)?),
                x,
                y,
            )?,
        );
        glyph_slot = iadd(glyph_slot, 1);
    }
    Ok(())
}

/// `drawText(int, int, int, int, int)`.
pub fn draw_text(
    state: &BitmapFontState,
    calls: &mut Vec<DrawCall>,
    font_index: i32,
    text_id: i32,
    x: i32,
    y: i32,
    anchor: i32,
) -> JavaResult<()> {
    // Java evaluates the static glyph-array argument before either offset.
    let glyphs = state.text_glyphs.as_ref().ok_or(JavaError::NullPointer)?;
    let offsets = state.text_offsets.as_ref().ok_or(JavaError::NullPointer)?;
    let first = i32::from(java_array_get(offsets, text_id)?);
    let last = i32::from(java_array_get(offsets, iadd(text_id, 1))?);
    draw_glyph_range(state, calls, font_index, glyphs, first, last, x, y, anchor)
}

/// `fontHeight(int)`.
pub fn font_height(state: &BitmapFontState, font_index: i32) -> JavaResult<i32> {
    Ok(i32::from(java_array_get(&state.font_heights, font_index)?))
}

/// `measureGlyphRangeWithCellSpacing(int, byte[], int, int)`.
///
/// One pixel of cell spacing is added after *every* glyph including the last,
/// so a measured run is one pixel wider than the glyphs it contains.
pub fn measure_glyph_range_with_cell_spacing(
    state: &BitmapFontState,
    font_index: i32,
    glyphs: &[i8],
    first: i32,
    last: i32,
) -> JavaResult<i32> {
    let mut width = 0i32;
    for slot in first..last {
        let glyph = java_array_get(glyphs, slot)?;
        width = iadd(
            width,
            iadd(glyph_advance(state, font_index, glyph.into())?, 1),
        );
    }
    Ok(width)
}

/// `measureTextWithCellSpacing(int, int)`.
pub fn measure_text_with_cell_spacing(
    state: &BitmapFontState,
    font_index: i32,
    text_id: i32,
) -> JavaResult<i32> {
    // Java evaluates the textGlyphs argument before either offset expression.
    let glyphs = state.text_glyphs.as_ref().ok_or(JavaError::NullPointer)?;
    let offsets = state.text_offsets.as_ref().ok_or(JavaError::NullPointer)?;
    let first = i32::from(java_array_get(offsets, text_id)?);
    let last = i32::from(java_array_get(offsets, iadd(text_id, 1))?);
    measure_glyph_range_with_cell_spacing(state, font_index, glyphs, first, last)
}

/// `encodeUnsignedDecimalDigits(byte[], int)`.
///
/// Two do/while loops: the first counts digits, the second fills them from the
/// end. Zero yields one digit because the count loop always runs once.
///
/// **Not actually unsigned.** Java's `%` truncates toward zero, so a negative
/// value produces negative digit bytes rather than being rejected or made
/// absolute -- and the count loop still terminates because `-5 / 10 == 0`.
pub fn encode_unsigned_decimal_digits(digits: &mut [i8], value: i32) -> i32 {
    let mut digit_count = 0i32;
    let mut count_scan = value;
    loop {
        digit_count += 1;
        let quotient = count_scan / glyph_format::DECIMAL_BASE;
        count_scan = quotient;
        if quotient == 0 {
            break;
        }
    }
    let mut write_index = digit_count;
    let mut remaining = value;
    loop {
        write_index -= 1;
        digits[write_index as usize] = (remaining % glyph_format::DECIMAL_BASE) as i8;
        remaining /= glyph_format::DECIMAL_BASE;
        if write_index <= 0 {
            break;
        }
    }
    digit_count
}

/// `drawUnsignedInteger(int, int, int, int, int)`.
pub fn draw_unsigned_integer(
    state: &BitmapFontState,
    calls: &mut Vec<DrawCall>,
    font_index: i32,
    value: i32,
    x: i32,
    y: i32,
    anchor: i32,
) -> JavaResult<()> {
    let mut digits = [0i8; glyph_format::MAX_DECIMAL_DIGITS];
    let count = encode_unsigned_decimal_digits(&mut digits, value);
    draw_glyph_range(state, calls, font_index, &digits, 0, count, x, y, anchor)
}

#[cfg(test)]
impl BitmapFontState {
    /// A small synthetic font for unit tests: 64 glyphs of predictable width,
    /// and a text table of 512 single-glyph records. Real metrics come from the
    /// `/d` pack and are covered by the oracle scenarios.
    pub(crate) fn synthetic() -> Self {
        let glyphs = 64usize;
        let texts = 512usize;
        let mut state = Self::default();
        for font in 0..2 {
            state.font_heights[font] = 9 + font as i8;
            state.glyph_widths[font] = Some((0..glyphs).map(|g| (g % 7) as i8 + 1).collect());
            state.glyph_source_x[font] = Some((0..glyphs).map(|g| (g % 100) as i8).collect());
            state.glyph_source_y[font] = Some(vec![0i8; glyphs]);
            state.font_atlas_png[font] = Some(vec![0u8; 16]);
        }
        state.text_offsets = Some((0..=texts).map(|t| t as i16).collect());
        state.text_glyphs = Some((0..texts).map(|t| (t % glyphs) as i8).collect());
        state
    }
}

pub fn glyph_width(state: &BitmapFontState, font_index: i32, glyph_index: i32) -> JavaResult<i32> {
    let widths = java_array_ref(&state.glyph_widths, font_index)?
        .as_ref()
        .ok_or(JavaError::NullPointer)?;
    Ok(i32::from(java_array_get(widths, glyph_index)?))
}

/// `indexOfTextGlyph(int, int, int)`.
///
/// Returns an offset *within* the record, or -1 when the glyph is absent.
pub fn index_of_text_glyph(
    state: &BitmapFontState,
    text_id: i32,
    glyph: i32,
    from_offset: i32,
) -> JavaResult<i32> {
    // The first loop initializer reads textOffsets before the condition reads
    // textOffsets again; textGlyphs is not touched until a loop iteration.
    let offsets = state.text_offsets.as_ref().ok_or(JavaError::NullPointer)?;
    let start = i32::from(java_array_get(offsets, text_id)?);
    let end = i32::from(java_array_get(offsets, iadd(text_id, 1))?);
    for scan in iadd(start, from_offset)..end {
        let glyphs = state.text_glyphs.as_ref().ok_or(JavaError::NullPointer)?;
        if i32::from(java_array_get(glyphs, scan)?) == glyph {
            return Ok(isub(scan, start));
        }
    }
    Ok(-1)
}

/// `measureTextSliceWithCellSpacing(int, int, int, int)`.
pub fn measure_text_slice_with_cell_spacing(
    state: &BitmapFontState,
    font_index: i32,
    text_id: i32,
    first: i32,
    last: i32,
) -> JavaResult<i32> {
    // Java evaluates the textGlyphs argument before the offset expressions.
    let glyphs = state.text_glyphs.as_ref().ok_or(JavaError::NullPointer)?;
    let offsets = state.text_offsets.as_ref().ok_or(JavaError::NullPointer)?;
    let base = i32::from(java_array_get(offsets, text_id)?);
    measure_glyph_range_with_cell_spacing(
        state,
        font_index,
        glyphs,
        iadd(base, first),
        iadd(base, last),
    )
}

/// One wrapped line: `{start, length}` within the text record.
pub type WrappedLine = [i32; 2];

/// `wrapText(int, int, int)`.
///
/// Greedy wrapping over space (-1) and newline (-2) glyphs.
///
/// **This can loop forever.** `breakIndex` defaults to the record length, but
/// when a newline exists the code takes `min(nextSpace, nextNewline)` -- and
/// `nextSpace` is **-1** when no space follows. A newline with no later space
/// therefore yields `breakIndex == -1`, which never equals the text length, so
/// the terminating check never fires. Every record in the shipped corpus
/// contains a space after any newline, which is why the original survives; the
/// hazard is recorded in `docs/STATUS.md`.
///
/// The port returns `None` in that situation instead of hanging. That is a
/// deliberate, documented divergence: reproducing an infinite loop faithfully
/// would make the test suite unrunnable, and no corpus input reaches it. Every
/// corpus text is checked against retail through the `text-wrap` scenario.
pub fn wrap_text(
    state: &BitmapFontState,
    text_id: i32,
    max_width: i32,
    font_index: i32,
) -> JavaResult<Vec<WrappedLine>> {
    Ok(try_wrap_text(state, text_id, max_width, font_index)?
        .expect("no corpus text reaches the non-terminating case"))
}

/// `wrapText`, returning `None` where the original would not terminate.
pub fn try_wrap_text(
    state: &BitmapFontState,
    text_id: i32,
    max_width: i32,
    font_index: i32,
) -> JavaResult<Option<Vec<WrappedLine>>> {
    let length = text_length(state, text_id)?;
    let mut lines: Vec<WrappedLine> = Vec::new();
    let mut candidate_break = 1i32;
    let mut line_start = 0i32;
    let mut forced_break = false;
    let mut break_index;
    loop {
        let next_space = index_of_text_glyph(state, text_id, -1, candidate_break)?;
        let next_newline = index_of_text_glyph(state, text_id, -2, candidate_break)?;
        break_index = length;
        if next_newline > 0 {
            // `min` with a -1 `nextSpace` is the non-terminating case.
            break_index = next_space.min(next_newline);
        } else if next_space > 0 {
            break_index = next_space;
        }
        if break_index < 0 {
            return Ok(None);
        }
        if candidate_break == iadd(line_start, 1) {
            candidate_break = break_index;
        }
        if forced_break
            || measure_text_slice_with_cell_spacing(
                state,
                font_index,
                text_id,
                line_start,
                isub(break_index, 1),
            )? > max_width
        {
            lines.push([line_start, isub(candidate_break, line_start)]);
            line_start = candidate_break;
            candidate_break = iadd(candidate_break, 1);
            if forced_break {
                candidate_break = iadd(break_index, 1);
            }
            forced_break = false;
        } else {
            candidate_break = iadd(break_index, 1);
        }
        if break_index == length {
            break;
        }
        if next_newline > 0 && next_newline < next_space {
            forced_break = true;
        }
    }
    if isub(break_index, line_start) > 0 {
        lines.push([line_start, isub(break_index, line_start)]);
    }
    Ok(Some(lines))
}

/// `horizontalAnchorOffset(int, int)`.
///
/// Canonical Java's parameter names are backwards: callers pass
/// `(extent, anchor)`. Rust names the values by their actual roles.
fn horizontal_anchor_offset(extent: i32, anchor: i32) -> i32 {
    if (anchor & 1) == 1 {
        return -((extent as u32 >> 1) as i32);
    }
    if (anchor & glyph_format::ANCHOR_RIGHT_BIT) == glyph_format::ANCHOR_RIGHT_BIT {
        return -extent;
    }
    0
}

/// `verticalAnchorOffset(int, int)`, with the same reversed Java parameter
/// names as [`horizontal_anchor_offset`].
fn vertical_anchor_offset(extent: i32, anchor: i32) -> i32 {
    if (anchor & 2) == 2 {
        return -((extent as u32 >> 1) as i32);
    }
    if (anchor & glyph_format::ANCHOR_BOTTOM_BIT) == glyph_format::ANCHOR_BOTTOM_BIT {
        return -extent;
    }
    0
}

/// `drawWrappedLine(int, byte[], int, int, int, int, int)`.
///
/// Unlike `drawGlyphRange`, this measures with **cell spacing** for its
/// horizontal anchor, so a centred wrapped line sits half a pixel-per-glyph
/// further left than a centred unwrapped one.
#[allow(clippy::too_many_arguments)]
pub fn draw_wrapped_line(
    state: &BitmapFontState,
    calls: &mut Vec<DrawCall>,
    font_index: i32,
    glyphs: &[i8],
    first: i32,
    last: i32,
    x: i32,
    y: i32,
    anchor: i32,
) -> JavaResult<()> {
    let mut pen_x = iadd(
        x,
        horizontal_anchor_offset(
            measure_glyph_range_with_cell_spacing(state, font_index, glyphs, first, last)?,
            anchor,
        ),
    );
    let pen_y = iadd(
        y,
        vertical_anchor_offset(font_height(state, font_index)?, anchor),
    );
    for slot in first..last {
        pen_x = iadd(
            pen_x,
            draw_glyph(
                state,
                calls,
                font_index,
                i32::from(java_array_get(glyphs, slot)?),
                pen_x,
                pen_y,
            )?,
        );
    }
    Ok(())
}

/// `drawTextSlice(...)`, reached through `drawTextSliceBridge`.
///
/// The bridge exists only to reorder arguments; the `Graphics` it threads
/// through is genuinely ignored, because drawing reaches
/// `GameCanvas.currentGraphics` inside `drawGlyph`.
#[allow(clippy::too_many_arguments)]
pub fn draw_text_slice(
    state: &BitmapFontState,
    calls: &mut Vec<DrawCall>,
    font_index: i32,
    text_id: i32,
    first: i32,
    last: i32,
    x: i32,
    y: i32,
    anchor: i32,
) -> JavaResult<()> {
    // Java evaluates textGlyphs before the two textOffsets index expressions.
    let glyphs = state.text_glyphs.as_ref().ok_or(JavaError::NullPointer)?;
    let offsets = state.text_offsets.as_ref().ok_or(JavaError::NullPointer)?;
    let base = i32::from(java_array_get(offsets, text_id)?);
    draw_wrapped_line(
        state,
        calls,
        font_index,
        glyphs,
        iadd(base, first),
        iadd(iadd(base, first), last),
        x,
        y,
        anchor,
    )
}

/// `drawWrappedText(int, int, int, int, int, Graphics, int, int, Vector)`.
///
/// `lastLine == -1` means "to the end". The vertical anchor adjustment tests
/// bits of the **fourth** parameter while taking the font height from the
/// fifth -- the same swapped-name pattern as `drawWrappedLine`'s helpers, so
/// the parameter the signature calls `fontIndex` carries the anchor and the one
/// it calls `anchor` carries the font.
#[allow(clippy::too_many_arguments)]
pub fn draw_wrapped_text(
    state: &BitmapFontState,
    calls: &mut Vec<DrawCall>,
    text_id: i32,
    x: i32,
    y: i32,
    anchor: i32,
    font_index: i32,
    first_line: i32,
    last_line: i32,
    lines: &[WrappedLine],
) -> JavaResult<()> {
    let last_line = if last_line == -1 {
        lines.len() as i32
    } else {
        last_line
    };
    let mut pen_y = y;
    if (anchor & glyph_format::ANCHOR_BOTTOM_BIT) == glyph_format::ANCHOR_BOTTOM_BIT {
        pen_y = isub(
            pen_y,
            imul(lines.len() as i32, font_height(state, font_index)?),
        );
    } else if (anchor & 2) == 2 {
        pen_y = isub(
            pen_y,
            idiv(imul(lines.len() as i32, font_height(state, font_index)?), 2)
                .expect("constant divisor"),
        );
    }
    // `firstLine + lastLine`, not `lastLine` -- an offset, clamped to the end.
    let mut end = iadd(first_line, last_line);
    if end > lines.len() as i32 {
        end = lines.len() as i32;
    }
    for line in first_line..end {
        let range = java_array_get(lines, line)?;
        draw_text_slice(
            state, calls, font_index, text_id, range[0], range[1], x, pen_y, anchor,
        )?;
        pen_y = iadd(pen_y, font_height(state, font_index)?);
    }
    Ok(())
}

/// `lastIndexOfGlyph(byte[], byte, int)`.
///
/// **Index zero is excluded** by the original loop condition (`scan > 0`), so a
/// break glyph in the very first slot is never found. Callers treat -1 as "no
/// break here" and fall back to a hard cut.
pub fn last_index_of_glyph(glyphs: &[i8], glyph: i8, from_index: i32) -> JavaResult<i32> {
    let mut scan = from_index;
    while scan > 0 {
        if glyph == java_array_get(glyphs, scan)? {
            return Ok(scan);
        }
        scan = isub(scan, 1);
    }
    Ok(-1)
}

/// `lastIndexOfTextGlyph(int, byte, int)`.
///
/// Same zero-exclusion as above, relative to the record's start.
pub fn last_index_of_text_glyph(
    state: &BitmapFontState,
    text_id: i32,
    glyph: i8,
    from_offset: i32,
) -> JavaResult<i32> {
    let offsets = state.text_offsets.as_ref().ok_or(JavaError::NullPointer)?;
    let start = i32::from(java_array_get(offsets, text_id)?);
    let end = i32::from(java_array_get(offsets, iadd(text_id, 1))?);
    if end <= iadd(start, from_offset) {
        return Ok(-1);
    }
    let mut scan = iadd(start, from_offset);
    while scan > start {
        let glyphs = state.text_glyphs.as_ref().ok_or(JavaError::NullPointer)?;
        if glyph == java_array_get(glyphs, scan)? {
            return Ok(isub(scan, start));
        }
        scan = isub(scan, 1);
    }
    Ok(-1)
}

/// `concatGlyphs(byte[], byte[])`.
pub fn concat_glyphs(left: &[i8], right: &[i8]) -> Vec<i8> {
    let mut joined = Vec::with_capacity(left.len() + right.len());
    joined.extend_from_slice(left);
    joined.extend_from_slice(right);
    joined
}

/// `unsignedDecimalGlyphs(int)`.
pub fn unsigned_decimal_glyphs(value: i32) -> Vec<i8> {
    let mut digits = [0i8; glyph_format::MAX_DECIMAL_DIGITS];
    let count = encode_unsigned_decimal_digits(&mut digits, value);
    digits[..count as usize].to_vec()
}

/// `tenthsDecimalGlyphs(int)`.
///
/// Splits a tenths value into "whole point tenth", inserting
/// `GlyphFormat.DECIMAL_POINT_GLYPH` (-1) as the separator.
///
/// **The single-digit case is written the long way round.** For one digit the
/// run is three glyphs and the original copies the digit *forward* into slot 2,
/// writes the point into slot 1, then zeroes slot 0 -- producing `0.d` -- while
/// every longer run only shifts the last digit right by one. The two branches
/// are not one expression, and a merged version would drop the leading zero.
pub fn tenths_decimal_glyphs(tenths: i32) -> Vec<i8> {
    let mut digits = [0i8; glyph_format::MAX_DECIMAL_DIGITS];
    let digit_count = encode_unsigned_decimal_digits(&mut digits, tenths);
    let length = if digit_count == 1 {
        iadd(digit_count, 2)
    } else {
        iadd(digit_count, 1)
    };
    let mut glyphs = vec![0i8; length as usize];
    glyphs[..digit_count as usize].copy_from_slice(&digits[..digit_count as usize]);
    if digit_count == 1 {
        glyphs[iadd(digit_count, 1) as usize] = glyphs[0];
        glyphs[digit_count as usize] = glyph_format::DECIMAL_POINT_GLYPH;
        glyphs[isub(digit_count, 1) as usize] = 0;
    } else {
        glyphs[digit_count as usize] = glyphs[isub(digit_count, 1) as usize];
        glyphs[isub(digit_count, 1) as usize] = glyph_format::DECIMAL_POINT_GLYPH;
    }
    glyphs
}

/// `drawGlyphRangeWithDecimalPoint(int, byte[], int, int, int, int, int)`.
///
/// `drawGlyphRange` with one extra branch: the decimal-point sentinel is drawn
/// as glyph **63** instead of being masked into the high glyph range the way
/// `drawGlyph` would treat any other negative index.
#[allow(clippy::too_many_arguments)]
pub fn draw_glyph_range_with_decimal_point(
    state: &BitmapFontState,
    calls: &mut Vec<DrawCall>,
    font_index: i32,
    glyphs: &[i8],
    first: i32,
    last: i32,
    x: i32,
    y: i32,
    anchor: i32,
) -> JavaResult<()> {
    let mut x = x;
    let mut y = y;
    if (anchor & glyph_format::ANCHOR_HORIZONTAL_MASK) != 0 {
        x = iadd(
            x,
            anchor_offset_by_shift(
                state,
                anchor & glyph_format::ANCHOR_HORIZONTAL_MASK,
                measure_tight_glyph_range(state, font_index, glyphs, first, last)?,
            )?,
        );
    }
    if anchor > glyph_format::ANCHOR_HORIZONTAL_MASK {
        y = iadd(
            y,
            anchor_offset_by_shift(
                state,
                ((anchor as u32) >> glyph_format::ANCHOR_VERTICAL_SHIFT) as i32,
                i32::from(java_array_get(&state.font_heights, font_index)?),
            )?,
        );
    }
    let mut glyph_slot = first;
    while glyph_slot < last {
        // The original branches rather than using a conditional expression;
        // both arms call `drawGlyph` and add its advance.
        let glyph = java_array_get(glyphs, glyph_slot)?;
        if glyph == glyph_format::DECIMAL_POINT_GLYPH {
            x = iadd(x, draw_glyph(state, calls, font_index, 63, x, y)?);
        } else {
            x = iadd(
                x,
                draw_glyph(state, calls, font_index, i32::from(glyph), x, y)?,
            );
        }
        glyph_slot = iadd(glyph_slot, 1);
    }
    Ok(())
}

/// `numberSpriteIds(int, boolean)`.
///
/// Digits as *sprite* ids rather than glyphs -- the amber run the equipment,
/// trade and character panels use for money and statistics. A negative value
/// selects the second ten-sprite set outright, so the sign is carried by the
/// digit artwork and not by a minus glyph.
///
/// The returned run is **one longer than the digits** (two longer with
/// `useAlternateSet`, whose extra leading slot holds the sign sprite). The
/// trailing slot is left zero for the caller to overwrite with its unit
/// marker, which every call site does.
pub fn number_sprite_ids(
    state: &BitmapFontState,
    value: i32,
    use_alternate_set: bool,
) -> JavaResult<Vec<i16>> {
    let mut buffer = [0i16; glyph_format::MAX_DECIMAL_DIGITS];
    let mut index = 9i32;
    let (digit_sprite_ids, sign_sprite_id) = if value < 0 {
        (
            state
                .negative_digit_sprite_ids
                .as_ref()
                .ok_or(JavaError::NullPointer)?,
            158i16,
        )
    } else {
        (
            state
                .positive_digit_sprite_ids
                .as_ref()
                .ok_or(JavaError::NullPointer)?,
            145i16,
        )
    };
    let mut remaining = crate::platform_util::abs_int(value);
    loop {
        let digit_index = index;
        index = isub(digit_index, 1);
        let digit = stalker_jvm::math::irem(remaining, glyph_format::DECIMAL_BASE)?;
        buffer[digit_index as usize] = java_array_get(digit_sprite_ids, digit)?;
        let quotient = idiv(remaining, glyph_format::DECIMAL_BASE).expect("constant divisor");
        remaining = quotient;
        if quotient <= 0 {
            break;
        }
    }
    let digit_count = isub(9, index);
    let length = iadd(digit_count, if use_alternate_set { 2 } else { 1 });
    let mut sprite_ids = vec![0i16; java_array_len(length)?];
    let destination = if use_alternate_set { 1usize } else { 0usize };
    sprite_ids[destination..destination + digit_count as usize]
        .copy_from_slice(&buffer[iadd(index, 1) as usize..(iadd(index, 1) + digit_count) as usize]);
    if use_alternate_set {
        sprite_ids[0] = sign_sprite_id;
    }
    Ok(sprite_ids)
}

/// `drawSpriteRun(short[], int, int, int)`.
///
/// Three physically separate loops, one per `SpriteRunAnchor`, all laying the
/// sprites out edge to edge with **one pixel** between them. The anchor is
/// passed through to every `drawSprite`, so it positions each sprite as well as
/// selecting the run's direction. Returns the height of the run's *first*
/// sprite even for the right-anchored case, which lays out from the last.
///
/// An anchor outside the three cases draws nothing and still returns that
/// height.
#[allow(clippy::too_many_arguments)]
pub fn draw_sprite_run(
    resources: &crate::resource_manager::ResourceManagerState,
    calls: &mut Vec<DrawCall>,
    image_label: &dyn Fn(i8) -> String,
    sprite_ids: &[i16],
    x: i32,
    y: i32,
    anchor: i32,
) -> JavaResult<i32> {
    let mut x = x;
    match anchor {
        sprite_run_anchor::HORIZONTAL_CENTER => {
            let mut total_width = 0i32;
            for sprite_id in sprite_ids {
                total_width = iadd(
                    total_width,
                    crate::resource_manager::sprite_width(resources, *sprite_id as i32)?,
                );
            }
            let mut pen_x = isub(x, idiv(total_width, 2).expect("constant divisor"));
            crate::resource_manager::draw_sprite(
                resources,
                calls,
                image_label,
                i32::from(java_array_get(sprite_ids, 0)?),
                pen_x,
                y,
                anchor,
            )?;
            for slot in 1..sprite_ids.len() {
                let next_pen_x = iadd(
                    iadd(
                        pen_x,
                        crate::resource_manager::sprite_width(
                            resources,
                            i32::from(java_array_get(sprite_ids, slot as i32 - 1)?),
                        )?,
                    ),
                    1,
                );
                pen_x = next_pen_x;
                crate::resource_manager::draw_sprite(
                    resources,
                    calls,
                    image_label,
                    i32::from(java_array_get(sprite_ids, slot as i32)?),
                    next_pen_x,
                    y,
                    anchor,
                )?;
            }
        }
        sprite_run_anchor::LEFT => {
            crate::resource_manager::draw_sprite(
                resources,
                calls,
                image_label,
                i32::from(java_array_get(sprite_ids, 0)?),
                x,
                y,
                anchor,
            )?;
            for slot in 1..sprite_ids.len() {
                let next_pen_x = iadd(
                    iadd(
                        x,
                        crate::resource_manager::sprite_width(
                            resources,
                            i32::from(java_array_get(sprite_ids, slot as i32 - 1)?),
                        )?,
                    ),
                    1,
                );
                x = next_pen_x;
                crate::resource_manager::draw_sprite(
                    resources,
                    calls,
                    image_label,
                    i32::from(java_array_get(sprite_ids, slot as i32)?),
                    next_pen_x,
                    y,
                    anchor,
                )?;
            }
        }
        sprite_run_anchor::RIGHT => {
            crate::resource_manager::draw_sprite(
                resources,
                calls,
                image_label,
                i32::from(java_array_get(sprite_ids, sprite_ids.len() as i32 - 1)?),
                x,
                y,
                anchor,
            )?;
            let mut reverse_slot = isub(sprite_ids.len() as i32, 2);
            while reverse_slot >= 0 {
                let next_pen_x = isub(
                    x,
                    iadd(
                        crate::resource_manager::sprite_width(
                            resources,
                            i32::from(java_array_get(sprite_ids, iadd(reverse_slot, 1))?),
                        )?,
                        1,
                    ),
                );
                x = next_pen_x;
                crate::resource_manager::draw_sprite(
                    resources,
                    calls,
                    image_label,
                    i32::from(java_array_get(sprite_ids, reverse_slot)?),
                    next_pen_x,
                    y,
                    anchor,
                )?;
                reverse_slot = isub(reverse_slot, 1);
            }
        }
        _ => {}
    }
    crate::resource_manager::sprite_height(resources, i32::from(java_array_get(sprite_ids, 0)?))
}

/// `SpriteRunAnchor` -- the three anchors `drawSpriteRun` switches on.
pub mod sprite_run_anchor {
    /// Centre the run horizontally on the supplied x.
    pub const HORIZONTAL_CENTER: i32 = 3;
    /// Lay the run out rightwards from the supplied x.
    pub const LEFT: i32 = 6;
    /// Lay the run out leftwards, ending at the supplied x.
    pub const RIGHT: i32 = 10;
}

/// `fitEndIndex(int, byte[], int, int)`.
///
/// Retail catches any exception from the fitting loop and returns the last
/// array index. The original bytecode's handler jumps to the method return;
/// an earlier reconstruction incorrectly put the catch back-edge inside the
/// loop and led the port to return `None` for valid wide text.
pub fn fit_end_index(
    state: &BitmapFontState,
    font_index: i32,
    glyphs: &[i8],
    first: i32,
    max_width: i32,
) -> i32 {
    let mut width = 0i32;
    let mut slot = first;
    loop {
        let glyph = match java_array_get(glyphs, slot) {
            Ok(glyph) => glyph,
            Err(_) => return glyphs.len() as i32 - 1,
        };
        let advance = match glyph_advance(state, font_index, i32::from(glyph)) {
            Ok(advance) => advance,
            Err(_) => return glyphs.len() as i32 - 1,
        };
        width = iadd(width, advance);
        if width >= max_width {
            return isub(slot, 1);
        }
        slot = iadd(slot, 1);
    }
}

#[cfg(test)]
mod decimal_tests {
    use super::*;

    #[test]
    fn zero_encodes_as_one_digit() {
        let mut digits = [0i8; glyph_format::MAX_DECIMAL_DIGITS];
        assert_eq!(encode_unsigned_decimal_digits(&mut digits, 0), 1);
        assert_eq!(digits[0], 0);
    }

    #[test]
    fn digits_are_written_most_significant_first() {
        let mut digits = [0i8; glyph_format::MAX_DECIMAL_DIGITS];
        assert_eq!(encode_unsigned_decimal_digits(&mut digits, 4071), 4);
        assert_eq!(&digits[..4], &[4, 0, 7, 1]);
    }

    /// The name says unsigned, the arithmetic is not. Java's `%` truncates
    /// toward zero, so the digits come out negative rather than being rejected.
    #[test]
    fn a_negative_value_yields_negative_digits() {
        let mut digits = [0i8; glyph_format::MAX_DECIMAL_DIGITS];
        assert_eq!(encode_unsigned_decimal_digits(&mut digits, -42), 2);
        assert_eq!(&digits[..2], &[-4, -2]);
    }

    #[test]
    fn the_largest_int_still_fits_the_digit_buffer() {
        let mut digits = [0i8; glyph_format::MAX_DECIMAL_DIGITS];
        assert_eq!(encode_unsigned_decimal_digits(&mut digits, i32::MAX), 10);
        assert_eq!(&digits[..10], &[2, 1, 4, 7, 4, 8, 3, 6, 4, 7]);
    }
}

#[cfg(test)]
mod stream_tests {
    use super::*;

    #[test]
    fn invalid_font_png_fails_before_the_atlas_field_is_published() {
        // Zero glyphs, three metrics, then four absent PNG chunks. The rebuilt
        // signature-plus-IEND stream is not a valid image.
        let data = [0, 9, 4, 1, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff];
        let mut input = DataInputStream::new(&data);
        let mut state = BitmapFontState::default();

        assert!(matches!(
            load_font(&mut state, &mut input, 0),
            Err(JavaError::Io(_))
        ));
        // Earlier Java assignments remain visible, but Image.createImage
        // throws before the final aastore publishes fontAtlases[0].
        assert_eq!(state.glyph_source_x[0], Some(Vec::new()));
        assert_eq!(state.font_heights[0], 9);
        assert!(state.font_atlas_png[0].is_none());
    }
}

#[cfg(test)]
mod inventory_number_tests {
    use super::*;

    /// The tenths run always carries a decimal point, and a single digit gains
    /// a leading zero rather than being shifted.
    #[test]
    fn tenths_split_around_the_decimal_point() {
        assert_eq!(tenths_decimal_glyphs(0), vec![0, -1, 0]);
        assert_eq!(tenths_decimal_glyphs(7), vec![0, -1, 7]);
        assert_eq!(tenths_decimal_glyphs(35), vec![3, -1, 5]);
        assert_eq!(tenths_decimal_glyphs(350), vec![3, 5, -1, 0]);
        assert_eq!(tenths_decimal_glyphs(1234), vec![1, 2, 3, -1, 4]);
    }

    /// A negative value selects the second ten-sprite set outright, and the run
    /// is one longer than its digits so the caller can overwrite the last slot.
    #[test]
    fn a_number_run_reserves_a_trailing_slot() {
        let mut state = BitmapFontState::default();
        initialize_number_sprite_ids(&mut state);

        assert_eq!(number_sprite_ids(&state, 0, false).unwrap(), vec![94, 0]);
        assert_eq!(
            number_sprite_ids(&state, 407, false).unwrap(),
            vec![98, 94, 101, 0]
        );
        // The alternate set adds a leading sign sprite as well.
        assert_eq!(
            number_sprite_ids(&state, 407, true).unwrap(),
            vec![145, 98, 94, 101, 0]
        );
        // Negative: digit sprites 146..=155, sign sprite 158.
        assert_eq!(
            number_sprite_ids(&state, -12, true).unwrap(),
            vec![158, 147, 148, 0]
        );
        assert_eq!(
            number_sprite_ids(&state, -12, false).unwrap(),
            vec![147, 148, 0]
        );
    }
}
