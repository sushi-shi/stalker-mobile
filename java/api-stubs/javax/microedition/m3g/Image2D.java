package javax.microedition.m3g;
import java.io.InputStream;
import javax.microedition.lcdui.Image;
// Recording stub. `Z1MeshLoader.createSprite` reads the bound image's
// dimensions back out and stores them in `World.animatedSpriteFrameWidth`, so
// they have to be the real ones. They are read from the PNG's IHDR rather than
// decoded, which keeps the LCDUI `Image` stub untouched.
public class Image2D extends Object3D {
    public static final int ALPHA = 96;
    public static final int LUMINANCE = 97;
    public static final int LUMINANCE_ALPHA = 98;
    public static final int RGB = 99;
    public static final int RGBA = 100;
    public final int format;
    public final String label;
    private int width;
    private int height;

    public Image2D(int format, Image image) {
        // JSR-184 rejects a null source outright, and the recovered code has
        // one path that can reach here with one: `createSprite` for the muzzle
        // flash before `Hud.loadResources` has run.
        if (image == null) { throw new NullPointerException("Image2D image"); }
        this.format = format;
        this.label = Image.identify(image);
        readPngHeader(this.label);
    }
    public Image2D(int format, int width, int height, byte[] image) {
        this.format = format;
        this.label = "bytes:" + width + "x" + height;
        this.width = width;
        this.height = height;
    }
    /**
     * The image a `Loader` produces for an `ExternalReference`.
     *
     * JSR-184 resolves an external reference by loading the file it names.
     * `Loader.load(byte[], int)` has no resource handle, so the URI is kept as
     * the label -- which is what a texture is keyed on -- and no pixels are
     * read. Nothing in the load path reads an external texture's dimensions.
     */
    Image2D(int format, String label) {
        this.format = format;
        this.label = label;
    }
    private void readPngHeader(String name) {
        if (name == null || !name.startsWith("/")) { return; }
        try {
            InputStream stream = Image2D.class.getResourceAsStream(name);
            if (stream == null) { return; }
            byte[] header = new byte[24];
            int read = 0;
            while (read < header.length) {
                int step = stream.read(header, read, header.length - read);
                if (step < 0) { break; }
                read += step;
            }
            stream.close();
            if (read < 24) { return; }
            this.width = ((header[16] & 0xff) << 24) | ((header[17] & 0xff) << 16)
                    | ((header[18] & 0xff) << 8) | (header[19] & 0xff);
            this.height = ((header[20] & 0xff) << 24) | ((header[21] & 0xff) << 16)
                    | ((header[22] & 0xff) << 8) | (header[23] & 0xff);
        } catch (Exception failure) {
            // A missing or malformed image leaves the dimensions at zero,
            // which is what an unreadable resource would produce anyway.
        }
    }
    public int getWidth() { return width; }
    public int getHeight() { return height; }
}
