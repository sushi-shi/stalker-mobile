package javax.microedition.lcdui;
public final class Font {
    public static Font getFont(int face, int style, int size) { return new Font(); }
    public int getHeight() { return 12; }
    public int stringWidth(String value) { return value == null ? 0 : value.length(); }
}
