package javax.microedition.lcdui;
import java.util.Vector;
// Recording stub. Comparing *pixels* between the recovered Java and the Rust
// port would need the rasteriser reimplemented twice; comparing the ordered
// sequence of draw calls checks the thing that actually belongs to the game --
// what it draws, where, in what order, with what clip and colour. The
// rasteriser itself is verified separately against its own goldens.
public final class Graphics {
    private static final Vector calls = new Vector();
    private int translateX;
    private int translateY;

    /** Test hook: forgets every recorded call. */
    public static void resetRecording() { calls.removeAllElements(); }

    /** Test hook: the recorded calls, one string per call, in order. */
    public static String[] recordedCalls() {
        String[] out = new String[calls.size()];
        calls.copyInto(out);
        return out;
    }

    private static void record(String call) { calls.addElement(call); }

    public void setClip(int x, int y, int width, int height) {
        record("setClip " + x + " " + y + " " + width + " " + height);
    }
    public void clipRect(int x, int y, int width, int height) {
        record("clipRect " + x + " " + y + " " + width + " " + height);
    }
    public void setColor(int rgb) { record("setColor " + rgb); }
    public void setColor(int red, int green, int blue) {
        record("setColorRGB " + red + " " + green + " " + blue);
    }
    public void setFont(Font font) { record("setFont"); }
    public void setStrokeStyle(int style) { record("setStrokeStyle " + style); }
    public void fillRect(int x, int y, int width, int height) {
        record("fillRect " + x + " " + y + " " + width + " " + height);
    }
    public void drawRect(int x, int y, int width, int height) {
        record("drawRect " + x + " " + y + " " + width + " " + height);
    }
    public void drawLine(int x1, int y1, int x2, int y2) {
        record("drawLine " + x1 + " " + y1 + " " + x2 + " " + y2);
    }
    public void fillTriangle(int x1, int y1, int x2, int y2, int x3, int y3) {
        record("fillTriangle " + x1 + " " + y1 + " " + x2 + " " + y2 + " " + x3 + " " + y3);
    }
    public void drawString(String value, int x, int y, int anchor) {
        record("drawString " + value + " " + x + " " + y + " " + anchor);
    }
    public void drawImage(Image image, int x, int y, int anchor) {
        record("drawImage " + Image.identify(image) + " " + x + " " + y + " " + anchor);
    }
    public void drawRegion(Image source, int x, int y, int width, int height,
            int transform, int destinationX, int destinationY, int anchor) {
        record("drawRegion " + Image.identify(source) + " " + x + " " + y + " "
                + width + " " + height + " " + transform + " " + destinationX + " "
                + destinationY + " " + anchor);
    }
    public void translate(int x, int y) {
        translateX += x;
        translateY += y;
        record("translate " + x + " " + y);
    }
    public int getTranslateX() { return translateX; }
    public int getTranslateY() { return translateY; }
}
