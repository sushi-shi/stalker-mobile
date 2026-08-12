package javax.microedition.m3g;
public class Camera extends Node {
    // Recording stub. JSR-184 rejects any non-positive argument to
    // setPerspective (Nokia's own m3gcore checks
    // `fovy <= 0 || fovy >= 180 || aspectRatio <= 0 || clipNear <= 0 || clipFar <= 0`),
    // so recovered call sites must be checked against the values the original
    // bytecode actually computes rather than assumed to be well formed. The
    // stub records instead of validating so a test can assert the arguments.
    public static float lastFieldOfView;
    public static float lastAspect;
    public static float lastNear;
    public static float lastFar;
    public static int perspectiveCallCount;

    public static void resetProjectionRecording() {
        lastFieldOfView = 0.0f;
        lastAspect = 0.0f;
        lastNear = 0.0f;
        lastFar = 0.0f;
        perspectiveCallCount = 0;
    }

    public void setPerspective(float fieldOfView, float aspect, float near, float far) {
        lastFieldOfView = fieldOfView;
        lastAspect = aspect;
        lastNear = near;
        lastFar = far;
        perspectiveCallCount++;
    }
    public void setParallel(float height, float aspect, float near, float far) {}
    public int getProjection(float[] parameters) { return 0; }
    public Object3D duplicate() {
        Camera copy = new Camera();
        copyNodeInto(copy);
        return copy;
    }
}
