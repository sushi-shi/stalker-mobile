package defpackage;

/**
 * Synchronous resource operations performed by {@link LoadingScreen}.
 *
 * <p>The activation context selects one of these codes through
 * {@code resourceActionByActivationContext}, and
 * {@code performSynchronousResourceAction} switches on it. Codes with no arm in
 * that switch are handled elsewhere or are no-ops in this build, so only the
 * five with recovered behavior are named.</p>
 */
public final class ResourceAction {
    private ResourceAction() {
    }

    /** Persist the sound and vibration settings record. */
    public static final byte SAVE_SETTINGS = 4;

    /** Persist the player profile records. */
    public static final byte SAVE_PLAYER_PROFILES = 5;

    /** Drop the transient image slot to reclaim heap. */
    public static final byte RELEASE_TRANSIENT_IMAGE = 8;

    /** Reset world state and start a new game. */
    public static final byte START_NEW_GAME = 11;

    /** Load the saved game and open the world-map travel screen. */
    public static final byte LOAD_SAVED_GAME = 12;
}
