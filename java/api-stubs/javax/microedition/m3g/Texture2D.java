package javax.microedition.m3g;
public class Texture2D extends Object3D {
    public static final int FILTER_BASE_LEVEL = 208;
    public static final int FILTER_LINEAR = 209;
    public static final int FILTER_NEAREST = 210;
    public static final int FUNC_ADD = 224;
    public static final int FUNC_BLEND = 225;
    public static final int FUNC_DECAL = 226;
    public static final int FUNC_MODULATE = 227;
    public static final int FUNC_REPLACE = 228;
    public static final int WRAP_CLAMP = 240;
    public static final int WRAP_REPEAT = 241;
    private final Image2D image;
    public int blending = FUNC_MODULATE;
    public int blendColor;
    public int wrappingS = WRAP_REPEAT;
    public int wrappingT = WRAP_REPEAT;
    public int levelFilter = FILTER_BASE_LEVEL;
    public int imageFilter = FILTER_NEAREST;
    public Texture2D(Image2D image) { this.image = image; }
    public void setFiltering(int levelFilter, int imageFilter) {
        this.levelFilter = levelFilter;
        this.imageFilter = imageFilter;
    }
    public void setWrapping(int wrapS, int wrapT) { wrappingS = wrapS; wrappingT = wrapT; }
    public void setBlending(int function) { this.blending = function; }
    public void setTransform(Transform transform) {}
    public void setBlendColor(int color) { this.blendColor = color; }
    public Image2D getImage() { return image; }
}
