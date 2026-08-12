package javax.microedition.lcdui;
import java.io.IOException;
// Recording stub. Images are identified by the name or size they were created
// from, so a recorded `drawImage` names *which* image was drawn rather than an
// unstable object identity.
public final class Image {
    private final String label;
    private final int width;
    private final int height;

    private Image(String label, int width, int height) {
        this.label = label;
        this.width = width;
        this.height = height;
    }

    /** Test hook: a stable name for a recorded draw call. */
    public static String identify(Image image) {
        return image == null ? "null" : image.label;
    }

    public static Image createImage(String name) throws IOException {
        return new Image(name, 1, 1);
    }
    // The length alone is not a name: the N70 `/d` pack's two font atlases are
    // both 491 bytes -- font 0 orange, font 1 grey, same glyph table, different
    // palette -- so `bytes:491` named both and a recorded glyph draw could not
    // say which one it meant. The label carries a CRC-32 of the exact bytes the
    // call was handed as well.
    //
    // Content is the only discriminator available: the label has to be
    // derivable from these three arguments alone, and it has to be stable
    // across scenarios and across the two implementations. `stalker-me`'s
    // `byte_array_label` is the other half; the two must change together.
    public static Image createImage(byte[] data, int offset, int length) {
        java.util.zip.CRC32 checksum = new java.util.zip.CRC32();
        checksum.update(data, offset, length);
        return new Image("bytes:" + length + ":" + hex8(checksum.getValue()), 1, 1);
    }
    /** Eight lowercase hex digits, zero-padded. */
    private static String hex8(long value) {
        String digits = Long.toHexString(value & 0xFFFFFFFFL);
        StringBuffer padded = new StringBuffer();
        for (int index = digits.length(); index < 8; index++) {
            padded.append('0');
        }
        return padded.append(digits).toString();
    }
    public static Image createImage(int width, int height) {
        return new Image("blank:" + width + "x" + height, width, height);
    }
    public static Image createImage(Image source) {
        return new Image("copy:" + identify(source), source.width, source.height);
    }
    public static Image createRGBImage(int[] rgb, int width, int height, boolean alpha) {
        return new Image("rgb:" + width + "x" + height, width, height);
    }
    public Graphics getGraphics() { return new Graphics(); }
    public int getWidth() { return width; }
    public int getHeight() { return height; }
}
