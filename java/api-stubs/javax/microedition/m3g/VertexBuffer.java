package javax.microedition.m3g;
// Recording stub. The scale *and the bias* are both kept: an M3G position is a
// 16-bit component whose decoded value is `component * scale + bias`, and a
// buffer that records only the scale collapses its model onto the bias point.
public class VertexBuffer extends Object3D {
    public VertexArray positions;
    public float positionScale = 1.0f;
    public float[] positionBias = new float[3];
    public VertexArray normals;
    public VertexArray colors;
    /** One slot per texturing unit; JSR-184 devices expose one or two. */
    public VertexArray[] texCoords = new VertexArray[2];
    public float[] texCoordScale = new float[2];
    public float[][] texCoordBias = new float[2][];
    public int defaultColor = 0xFFFFFFFF;

    private static float[] copyBias(float[] bias) {
        float[] copy = new float[3];
        if (bias != null) {
            for (int index = 0; index < 3 && index < bias.length; index++) {
                copy[index] = bias[index];
            }
        }
        return copy;
    }

    public void setPositions(VertexArray positions, float scale, float[] bias) {
        this.positions = positions;
        this.positionScale = scale;
        this.positionBias = copyBias(bias);
    }
    public void setNormals(VertexArray normals) { this.normals = normals; }
    public void setColors(VertexArray colors) { this.colors = colors; }
    public void setTexCoords(int unit, VertexArray texCoords, float scale, float[] bias) {
        this.texCoords[unit] = texCoords;
        this.texCoordScale[unit] = scale;
        this.texCoordBias[unit] = copyBias(bias);
    }
    public void setDefaultColor(int color) { this.defaultColor = color; }
}
