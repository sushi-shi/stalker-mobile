package javax.microedition.m3g;
import javax.microedition.lcdui.Graphics;
public final class Graphics3D {
    public static Graphics3D getInstance() { return new Graphics3D(); }
    public void bindTarget(Graphics graphics) {}
    public void releaseTarget() {}
    public void render(World world) {}
    public void render(Node node, Transform transform) {}
    public void clear(Background background) {}
    public void setCamera(Camera camera, Transform transform) {}
    public int addLight(Light light, Transform transform) { return 0; }
    public void resetLights() {}
}
