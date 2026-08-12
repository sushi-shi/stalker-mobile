package defpackage;

import javax.microedition.lcdui.Canvas;

/**
 * Normalised action codes delivered to {@code Screen.keyPressed}.
 *
 * <p>{@code GameCanvas.normalizeKeyCode} maps raw key codes onto LCDUI game
 * actions, with one deliberate extension: the two soft keys have no standard
 * game action, so the build assigns them 3 and 4, values MIDP leaves unused.
 * Everything else passes through {@code Canvas.getGameAction}.</p>
 *
 * <p>Gameplay is the exception - {@code GameplayScreen} receives raw key codes
 * through {@link InputState} instead, so these codes only reach menu and
 * inventory screens.</p>
 */
public final class ScreenAction {
    private ScreenAction() {
    }

    /** No action; the list menu treats this as an unmapped key. */
    public static final int NONE = 0;

    /** Standard LCDUI up action. */
    public static final int UP = Canvas.UP;

    /** Standard LCDUI left action. */
    public static final int LEFT = Canvas.LEFT;

    /** Right soft key; a build-specific code outside the LCDUI set. */
    public static final int SOFT_RIGHT = 3;

    /** Left soft key; a build-specific code outside the LCDUI set. */
    public static final int SOFT_LEFT = 4;

    /** Standard LCDUI right action. */
    public static final int RIGHT = Canvas.RIGHT;

    /** Standard LCDUI down action. */
    public static final int DOWN = Canvas.DOWN;

    /** Standard LCDUI fire action, also produced by the centre select key. */
    public static final int FIRE = Canvas.FIRE;
}
