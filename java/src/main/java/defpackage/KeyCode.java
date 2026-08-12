package defpackage;

/**
 * Raw device key codes delivered by LCDUI {@code Canvas.keyPressed}.
 *
 * <p>Negative values are the Nokia Series 60 navigation and soft keys; positive
 * values are the ITU-T keypad in ASCII. {@code InputState.setRawKeyPressed}
 * switches on these directly, which is why they are compile-time constants
 * rather than an enum.</p>
 *
 * <p>These codes are device policy, not a property of the game: other lineages
 * remap them, and the E61 build rotates the navigation cluster for landscape.
 * A port should treat this class as the N70 profile.</p>
 */
public final class KeyCode {
    private KeyCode() {
    }

    /** Navigation up. */
    public static final int NAV_UP = -1;

    /** Navigation down. */
    public static final int NAV_DOWN = -2;

    /** Navigation left. */
    public static final int NAV_LEFT = -3;

    /** Navigation right. */
    public static final int NAV_RIGHT = -4;

    /** Centre select key, used as fire during gameplay. */
    public static final int NAV_FIRE = -5;

    /** Left soft key. */
    public static final int SOFT_LEFT = -6;

    /** Right soft key. */
    public static final int SOFT_RIGHT = -7;

    /** {@code #} key; toggles the telescopic sight. */
    public static final int POUND = 35;

    /** {@code *} key. */
    public static final int STAR = 42;

    /** Digit keys 0-9 in ASCII order. */
    public static final int DIGIT_0 = 48;
    public static final int DIGIT_1 = 49;
    public static final int DIGIT_2 = 50;
    public static final int DIGIT_3 = 51;
    public static final int DIGIT_4 = 52;
    public static final int DIGIT_5 = 53;
    public static final int DIGIT_6 = 54;
    public static final int DIGIT_7 = 55;
    public static final int DIGIT_8 = 56;
    public static final int DIGIT_9 = 57;
}
