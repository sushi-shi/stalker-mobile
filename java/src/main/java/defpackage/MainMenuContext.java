package defpackage;

/**
 * Activation contexts accepted by {@link MainMenuScreen}.
 *
 * <p>The byte passed with the screen is both a route and an action selector:
 * some values install the menu, others perform a lifecycle action and refuse
 * the transition by returning {@code false}. Recovered from the switch in
 * {@code MainMenuScreen.activate}.</p>
 */
public final class MainMenuContext {
    private MainMenuContext() {
    }

    /** Refuses activation without side effects. */
    public static final byte REJECT = 0;

    /** Installs the menu and starts the menu music track. */
    public static final byte SHOW_WITH_MUSIC = 1;

    /** Destroys the MIDlet and notifies the platform. */
    public static final byte EXIT_APPLICATION = 10;

    /** Returns to gameplay instead of showing the menu. */
    public static final byte RESUME_GAMEPLAY = 14;

    /**
     * Opens the publisher site and destroys the MIDlet.
     *
     * <p>The N70 bytecode deliberately falls through into
     * {@link #RESUME_GAMEPLAY}; other audited M3G and Mascot builds break
     * instead. Preserve the fall-through when composing lineages.</p>
     */
    public static final byte OPEN_SITE_THEN_EXIT = 15;

    /** Disables sound, persists settings, and resyncs the settings screen. */
    public static final byte DISABLE_SOUND = 16;
}
