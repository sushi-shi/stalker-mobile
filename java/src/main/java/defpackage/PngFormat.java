package defpackage;

/**
 * PNG stream constants used to rebuild the packed font and sprite atlases.
 *
 * <p>The {@code d} data pack stores atlases with their PNG signature and
 * trailer stripped. {@code BitmapFont.decodePackedFontAtlas} reconstructs a
 * loadable stream by writing the signature, copying the surviving chunks in
 * order, and appending a fixed {@code IEND}.</p>
 *
 * <p>Chunk types are the four ASCII bytes packed big-endian into an int, which
 * is how the original compares them. The same reconstruction is implemented in
 * the Rust extractor, so these values are the shared contract between the two.</p>
 */
public final class PngFormat {
    private PngFormat() {
    }

    /** First four signature bytes: 0x89 'P' 'N' 'G'. */
    public static final int SIGNATURE_HIGH = -1991225785;

    /** Last four signature bytes: CR LF SUB LF. */
    public static final int SIGNATURE_LOW = 218765834;

    /** {@code IHDR} - image header. */
    public static final int CHUNK_IHDR = 1229472850;

    /** {@code PLTE} - palette. */
    public static final int CHUNK_PLTE = 1347179589;

    /** {@code tRNS} - palette transparency. */
    public static final int CHUNK_TRNS = 1951551059;

    /** {@code IDAT} - compressed image data. */
    public static final int CHUNK_IDAT = 1229209940;

    /** {@code IEND} - end of stream. */
    public static final int CHUNK_IEND = 1229278788;

    /** Precomputed CRC of the empty {@code IEND} chunk. */
    public static final int IEND_CRC = -1371381630;

    /** Bytes of chunk type that follow the length and precede the payload. */
    public static final int CHUNK_TYPE_BYTES = 4;
}
