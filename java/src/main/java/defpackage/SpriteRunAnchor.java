package defpackage;

/**
 * Anchor codes accepted by {@code BitmapFont.drawSpriteRun}.
 *
 * <p>These are LCDUI anchor bit combinations. The run is laid out left to right
 * from the given point, centred on it, or right to left ending at it, which is
 * what the three recovered cases select.</p>
 */
public final class SpriteRunAnchor {
    private SpriteRunAnchor() {
    }

    /** Centre the run horizontally on the supplied x. */
    public static final int HORIZONTAL_CENTER = 3;

    /** Lay the run out rightwards from the supplied x. */
    public static final int LEFT = 6;

    /** Lay the run out leftwards, ending at the supplied x. */
    public static final int RIGHT = 10;
}
