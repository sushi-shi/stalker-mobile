package javax.microedition.m3g;
public class TriangleStripArray extends IndexBuffer {
    public final int[] indices;
    public final int[] stripLengths;
    public TriangleStripArray(int firstIndex, int[] stripLengths) {
        int total = 0;
        for (int index = 0; index < stripLengths.length; index++) { total += stripLengths[index]; }
        this.indices = new int[total];
        for (int index = 0; index < total; index++) { this.indices[index] = firstIndex + index; }
        this.stripLengths = stripLengths;
    }
    public TriangleStripArray(int[] indices, int[] stripLengths) {
        this.indices = indices;
        this.stripLengths = stripLengths;
    }
}
