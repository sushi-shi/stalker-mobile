package javax.microedition.m3g;
public class Sprite3D extends Node {
    public boolean scaled;
    public Image2D image;
    public Appearance appearance;
    public int cropX;
    public int cropY;
    public int cropWidth;
    public int cropHeight;

    public Sprite3D(boolean scaled, Image2D image, Appearance appearance) {
        this.scaled = scaled;
        this.image = image;
        this.appearance = appearance;
    }
    /** Test-only convenience: the recovered code never builds a bare sprite. */
    public Sprite3D() {}
    public void setCrop(int x, int y, int width, int height) {
        cropX = x; cropY = y; cropWidth = width; cropHeight = height;
    }
    public Object3D duplicate() {
        Sprite3D copy = new Sprite3D(scaled, image, appearance);
        copyNodeInto(copy);
        copy.cropX = cropX; copy.cropY = cropY;
        copy.cropWidth = cropWidth; copy.cropHeight = cropHeight;
        return copy;
    }
}
