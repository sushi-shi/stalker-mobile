package javax.microedition.m3g;
public class VertexArray extends Object3D {
    public final int vertexCount;
    public final int componentCount;
    public final int componentSize;
    public final short[] components;
    public VertexArray(int vertices, int components, int componentSize) {
        this.vertexCount = vertices;
        this.componentCount = components;
        this.componentSize = componentSize;
        this.components = new short[Math.max(0, vertices) * Math.max(0, components)];
    }
    public void set(int firstVertex, int vertexCount, byte[] values) {
        for (int index = 0; index < values.length; index++) {
            int slot = firstVertex * componentCount + index;
            if (slot >= components.length) { break; }
            components[slot] = values[index];
        }
    }
    public void set(int firstVertex, int vertexCount, short[] values) {
        for (int index = 0; index < values.length; index++) {
            int slot = firstVertex * componentCount + index;
            if (slot >= components.length) { break; }
            components[slot] = values[index];
        }
    }
}
