package javax.microedition.m3g;
public class Appearance extends Object3D {
    public int layer;
    public Material material;
    public CompositingMode compositingMode;
    public PolygonMode polygonMode;
    public Texture2D[] textures = new Texture2D[2];

    public void setMaterial(Material material) { this.material = material; }
    public void setTexture(int unit, Texture2D texture) { this.textures[unit] = texture; }
    public void setPolygonMode(PolygonMode polygonMode) { this.polygonMode = polygonMode; }
    public void setCompositingMode(CompositingMode mode) { this.compositingMode = mode; }
    public Texture2D getTexture(int unit) { return liveScene ? textures[unit] : null; }
}
