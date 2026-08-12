package javax.microedition.m3g;
public class Mesh extends Node {
    public VertexBuffer vertices;
    public IndexBuffer[] submeshes;
    public Appearance[] appearances;

    public Mesh(VertexBuffer vertices, IndexBuffer submesh, Appearance appearance) {
        this(vertices, new IndexBuffer[]{submesh}, new Appearance[]{appearance});
    }
    public Mesh(VertexBuffer vertices, IndexBuffer[] submeshes, Appearance[] appearances) {
        this.vertices = vertices;
        this.submeshes = submeshes == null ? new IndexBuffer[0] : submeshes;
        this.appearances = appearances == null
                ? new Appearance[this.submeshes.length] : appearances;
    }
    Mesh() { this.submeshes = new IndexBuffer[0]; this.appearances = new Appearance[0]; }

    public VertexBuffer getVertexBuffer() { return vertices; }
    public IndexBuffer getIndexBuffer(int index) { return submeshes[index]; }
    public Appearance getAppearance(int index) { return appearances[index]; }
    public void setAppearance(int index, Appearance appearance) { appearances[index] = appearance; }
    public int getSubmeshCount() { return submeshes.length; }

    /** JSR-184: the arrays are copied, the objects they name are shared. */
    public Object3D duplicate() {
        Mesh copy = new Mesh();
        copyNodeInto(copy);
        copy.vertices = this.vertices;
        copy.submeshes = new IndexBuffer[this.submeshes.length];
        System.arraycopy(this.submeshes, 0, copy.submeshes, 0, this.submeshes.length);
        copy.appearances = new Appearance[this.appearances.length];
        System.arraycopy(this.appearances, 0, copy.appearances, 0, this.appearances.length);
        return copy;
    }
}
