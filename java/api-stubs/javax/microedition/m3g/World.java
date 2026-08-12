package javax.microedition.m3g;
public class World extends Group {
    public Camera activeCamera;
    public Background background;
    public void setActiveCamera(Camera camera) { this.activeCamera = camera; }
    public Camera getActiveCamera() { return activeCamera; }
    public void setBackground(Background background) { this.background = background; }
    public Background getBackground() { return background; }

    public Object3D duplicate() {
        World copy = new World();
        copyGroupInto(copy);
        copy.activeCamera = this.activeCamera;
        copy.background = this.background;
        return copy;
    }
}
