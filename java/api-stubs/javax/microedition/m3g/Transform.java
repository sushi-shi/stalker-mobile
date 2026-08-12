package javax.microedition.m3g;
public class Transform {
    public Transform() {}
    public Transform(Transform other) {}
    public void setIdentity() {}
    public void set(Transform other) {}
    public void set(float[] matrix) {}
    public void get(float[] matrix) {}
    public void invert() {}
    public void transpose() {}
    public void postMultiply(Transform other) {}
    public void postTranslate(float x, float y, float z) {}
    public void postScale(float x, float y, float z) {}
    public void postRotate(float angle, float x, float y, float z) {}
    public void transform(float[] vectors) {}
}
