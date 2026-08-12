package defpackage;

/**
 * Animation frames of the list-menu selection cursor.
 *
 * <p>{@code ListMenuScreen} polls a 100 ms {@link IntervalTimer} and maps the
 * expiration count onto consecutive sprite IDs 131-137, resetting the timer on
 * the final frame so the cursor loops.</p>
 */
public final class CursorFrame {
    private CursorFrame() {
    }

    public static final int FRAME_0 = 0;
    public static final int FRAME_1 = 1;
    public static final int FRAME_2 = 2;
    public static final int FRAME_3 = 3;
    public static final int FRAME_4 = 4;
    public static final int FRAME_5 = 5;

    /** Final frame; polling this resets the timer and restarts the loop. */
    public static final int FRAME_LAST = 6;

    /** First sprite ID of the consecutive cursor frame run. */
    public static final int FIRST_SPRITE_ID = 131;
}
