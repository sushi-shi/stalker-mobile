package javax.microedition.m3g;
public class Background extends Object3D {
    public int color;
    public Image2D image;
    public boolean colorClearEnabled = true;
    public void setColor(int color) { this.color = color; }
    public void setImage(Image2D image) { this.image = image; }
    public void setImageMode(int modeX, int modeY) {}
    public void setCrop(int x, int y, int width, int height) {}
    public void setColorClearEnable(boolean enabled) { this.colorClearEnabled = enabled; }
}
