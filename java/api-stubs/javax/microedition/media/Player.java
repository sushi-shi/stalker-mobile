package javax.microedition.media;
public class Player {
    private final int player;
    public Player() { this(-1); }
    public Player(int player) { this.player = player; }
    public void realize() { Manager.record("realize " + player); }
    public void prefetch() { Manager.record("prefetch " + player); }
    public void start() { Manager.record("start " + player); }
    public void stop() { Manager.record("stop " + player); }
    public long setMediaTime(long time) {
        Manager.record("mediaTime " + player + " " + time);
        return time;
    }
    // Returns a working control rather than null so the recovered audio setup
    // can run end to end under test; the stub still performs no playback.
    public Object getControl(String type) {
        return new javax.microedition.media.control.VolumeControl() {
            public int setLevel(int level) {
                Manager.record("volume " + player + " " + level);
                return level;
            }
        };
    }
}
