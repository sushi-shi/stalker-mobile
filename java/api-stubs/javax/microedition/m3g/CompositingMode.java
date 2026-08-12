package javax.microedition.m3g;
public class CompositingMode extends Object3D {
    public static final int ALPHA = 64;
    public static final int ALPHA_ADD = 65;
    public static final int MODULATE = 66;
    public static final int MODULATE_X2 = 67;
    public static final int REPLACE = 68;
    public int blending = REPLACE;
    public float alphaThreshold;
    public boolean depthTestEnabled = true;
    public boolean depthWriteEnabled = true;
    public boolean colorWriteEnabled = true;
    public boolean alphaWriteEnabled = true;
    public float depthOffsetFactor;
    public float depthOffsetUnits;
    public void setBlending(int mode) { this.blending = mode; }
    public void setAlphaThreshold(float threshold) { this.alphaThreshold = threshold; }
    public void setDepthTestEnable(boolean enabled) { this.depthTestEnabled = enabled; }
    public void setDepthWriteEnable(boolean enabled) { this.depthWriteEnabled = enabled; }
    public void setColorWriteEnable(boolean enabled) { this.colorWriteEnabled = enabled; }
    public void setAlphaWriteEnable(boolean enabled) { this.alphaWriteEnabled = enabled; }
    public void setDepthOffset(float factor, float units) {
        this.depthOffsetFactor = factor;
        this.depthOffsetUnits = units;
    }
}
