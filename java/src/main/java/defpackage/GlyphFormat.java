package defpackage;

/**
 * Encoding details of the packed glyph and text tables.
 *
 * <p>Text is stored as glyph indices rather than characters, so numbers are
 * rendered by converting each decimal digit into a glyph index and the anchor
 * argument packs a horizontal and a vertical component into one int.</p>
 */
public final class GlyphFormat {
    private GlyphFormat() {
    }

    /** Radix used when converting a number into per-digit glyphs. */
    public static final int DECIMAL_BASE = 10;

    /** Sentinel glyph marking the decimal point in a tenths run. */
    public static final int DECIMAL_POINT_GLYPH = -1;

    /**
     * Glyph indices at or below this are wrapped into the unsigned byte range
     * before lookup, which is how the table addresses its high glyphs.
     */
    public static final int WRAPPED_GLYPH_THRESHOLD = -13;

    /** Mask applied to a wrapped glyph index before table lookup. */
    public static final int GLYPH_INDEX_MASK = 0xFF;

    /** Mask selecting the horizontal component of a packed anchor. */
    public static final int ANCHOR_HORIZONTAL_MASK = 3;

    /** Shift selecting the vertical component of a packed anchor. */
    public static final int ANCHOR_VERTICAL_SHIFT = 2;

    /** LCDUI anchor bit selecting a right-aligned horizontal component. */
    public static final int ANCHOR_RIGHT_BIT = 8;

    /** LCDUI anchor bit selecting a bottom-aligned vertical component. */
    public static final int ANCHOR_BOTTOM_BIT = 32;

    /** Maximum digits buffered when formatting a number. */
    public static final int MAX_DECIMAL_DIGITS = 10;
}
