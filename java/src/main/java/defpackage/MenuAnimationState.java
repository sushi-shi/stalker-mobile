package defpackage;

/**
 * Carousel animation state of {@link MainMenuScreen}.
 *
 * <p>Recovered from the render switch, which dispatches to the forward,
 * backward, and stable draw paths. The deferred-construction state builds the
 * loading screen from the retained splash image and then settles to
 * {@link #STABLE}.</p>
 */
public final class MenuAnimationState {
    private MenuAnimationState() {
    }

    /** Scrolling towards the next entry. */
    public static final byte SCROLL_FORWARD = 2;

    /** Scrolling towards the previous entry. */
    public static final byte SCROLL_BACKWARD = 3;

    /** Settled on an entry. */
    public static final byte STABLE = 4;

    /** Constructs the loading screen once, then falls back to {@link #STABLE}. */
    public static final byte DEFERRED_CONSTRUCTION = 5;
}
