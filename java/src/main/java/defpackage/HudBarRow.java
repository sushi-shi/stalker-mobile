package defpackage;

/**
 * Rows of the three-pixel HUD bars drawn by {@link Hud}.
 *
 * <p>Health and radiation bars are drawn as three one-pixel rows so the bar has
 * a lighter centre line; the outer rows share one colour and the middle row
 * uses another.</p>
 */
public final class HudBarRow {
    private HudBarRow() {
    }

    /** Top edge row. */
    public static final int TOP = 0;

    /** Highlighted centre row. */
    public static final int CENTER = 1;

    /** Bottom edge row. */
    public static final int BOTTOM = 2;

    /** Rows per bar. */
    public static final int COUNT = 3;
}
