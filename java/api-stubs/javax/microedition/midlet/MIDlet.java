package javax.microedition.midlet;
public abstract class MIDlet {
    private static int notifyDestroyedCount;
    private static int platformRequestCount;
    public abstract void startApp() throws MIDletStateChangeException;
    public abstract void pauseApp();
    public abstract void destroyApp(boolean unconditional) throws MIDletStateChangeException;
    public final String getAppProperty(String key) {
        return System.getProperty("midlet." + key);
    }
    public final boolean platformRequest(String url) {
        platformRequestCount++;
        return false;
    }
    public final void notifyDestroyed() { notifyDestroyedCount++; }
    public static void resetRecording() {
        notifyDestroyedCount = 0;
        platformRequestCount = 0;
    }
    public static int recordedNotifyDestroyedCount() { return notifyDestroyedCount; }
    public static int recordedPlatformRequestCount() { return platformRequestCount; }
}
