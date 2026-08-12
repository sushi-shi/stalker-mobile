package javax.microedition.media;
import java.io.InputStream;
public final class Manager {
    private static StringBuffer recording = new StringBuffer();
    private static int nextPlayer;
    public static void resetRecording() {
        recording = new StringBuffer();
        nextPlayer = 0;
    }
    public static void clearRecording() { recording = new StringBuffer(); }
    public static String recordedCalls() { return recording.toString(); }
    public static void record(String call) { recording.append(call).append(';'); }
    public static Player createPlayer(InputStream stream, String type) {
        int player = nextPlayer++;
        record("create " + player + " " + type);
        return new Player(player);
    }
}
