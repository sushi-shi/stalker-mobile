package defpackage;

/**
 * Activation contexts accepted by {@link LoadingScreen}.
 *
 * <p>The context indexes three parallel tables that select the screen mode, the
 * synchronous resource action to perform, and the screen plus context to return
 * to once the action completes. Only the contexts with an action recovered in
 * {@code performSynchronousResourceAction} or a call site in this tree are
 * named; the rest keep their index because their resource-action codes are not
 * yet resolved.</p>
 */
public final class LoadingContext {
    private LoadingContext() {
    }

    /** Startup splash; the only context using the image screen mode. */
    public static final byte STARTUP_SPLASH = 0;

    /** Persists settings, then returns to the main menu. */
    public static final byte SAVE_SETTINGS = 3;

    /** Persists player profiles, then resumes gameplay. */
    public static final byte SAVE_PROFILES_TO_GAMEPLAY = 5;

    /** Persists player profiles, then returns to the settings screen. */
    public static final byte SAVE_PROFILES_TO_SETTINGS = 6;

    /** Resets world state for a new game, then resumes gameplay. */
    public static final byte START_NEW_GAME = 9;

    /** Loads a saved game and opens the world-map travel screen. */
    public static final byte LOAD_SAVED_GAME = 10;

    /** Number of entries in the recovered activation tables. */
    public static final int COUNT = 11;
}
