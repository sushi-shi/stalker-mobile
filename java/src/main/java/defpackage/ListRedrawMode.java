package defpackage;

/**
 * Dirty-region mode used by {@link ListMenuScreen} when repainting.
 *
 * <p>Recovered from the render switch: the full mode repaints the frame and
 * resets the clip to the whole canvas, while the rows-only mode limits the clip
 * to the list content so the frame is not redrawn.</p>
 */
public final class ListRedrawMode {
    private ListRedrawMode() {
    }

    /** Repaint the frame and all rows across the whole canvas. */
    public static final byte FULL = 4;

    /** Repaint only the list rows inside the content clip. */
    public static final byte ROWS_ONLY = 5;
}
