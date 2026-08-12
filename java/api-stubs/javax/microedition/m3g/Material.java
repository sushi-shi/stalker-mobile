package javax.microedition.m3g;
public class Material extends Object3D {
    public static final int AMBIENT = 1024;
    public static final int DIFFUSE = 2048;
    public static final int EMISSIVE = 4096;
    public static final int SPECULAR = 8192;
    public int ambientColor = 0x00333333;
    public int diffuseColor = 0xFFCCCCCC;
    public int emissiveColor;
    public int specularColor;
    public float shininess;
    public boolean vertexColorTrackingEnabled;
    public void setColor(int target, int color) {
        if (target == AMBIENT) { ambientColor = color; }
        else if (target == DIFFUSE) { diffuseColor = color; }
        else if (target == EMISSIVE) { emissiveColor = color; }
        else if (target == SPECULAR) { specularColor = color; }
    }
    public void setShininess(float shininess) { this.shininess = shininess; }
    public void setVertexColorTrackingEnable(boolean enabled) { this.vertexColorTrackingEnabled = enabled; }
}
