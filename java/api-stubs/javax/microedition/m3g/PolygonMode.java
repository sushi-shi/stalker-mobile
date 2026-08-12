package javax.microedition.m3g;
public class PolygonMode extends Object3D {
    public static final int CULL_BACK = 160;
    public static final int CULL_FRONT = 161;
    public static final int CULL_NONE = 162;
    public static final int SHADE_FLAT = 164;
    public static final int SHADE_SMOOTH = 165;
    public static final int WINDING_CCW = 168;
    public static final int WINDING_CW = 169;
    public int culling = CULL_BACK;
    public int shading = SHADE_SMOOTH;
    public int winding = WINDING_CCW;
    public boolean twoSidedLightingEnabled;
    public boolean localCameraLightingEnabled;
    public boolean perspectiveCorrectionEnabled;
    public void setCulling(int mode) { this.culling = mode; }
    public void setWinding(int mode) { this.winding = mode; }
    public void setShading(int mode) { this.shading = mode; }
    public void setTwoSidedLightingEnable(boolean enabled) { this.twoSidedLightingEnabled = enabled; }
    public void setPerspectiveCorrectionEnable(boolean enabled) { this.perspectiveCorrectionEnabled = enabled; }
}
