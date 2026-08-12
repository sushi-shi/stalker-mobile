package defpackage;

/**
 * Serialized {@code WorldMode} codes as compile-time constants.
 *
 * <p>{@code World.WorldMode} is the typed enum; several call sites still pass
 * the raw serialized short because the original build stores and compares that
 * byte directly. These constants let those sites name the mode without changing
 * the emitted comparison.</p>
 */
public final class WorldModeCode {
    private WorldModeCode() {
    }

    public static final short LOAD_REQUESTED = -2;
    public static final short PLAYING = 2;
    public static final short LOAD_LOCATION = 0;
    public static final short LEGACY_LOAD_ALIAS = 3;
    public static final short DEATH = 4;
    public static final short WORLD_MAP = 5;
    public static final short SUBLEVEL_CONNECTION = 1;
    public static final short DIALOGUE = 9;
    public static final short ENDING = 11;
    public static final short FINALIZE_SUBLEVEL_CONNECTION = 13;
    public static final short OPENING_NARRATIVE = 14;

    /** Written by the new-game reset before any location is loaded. */
    public static final short UNINITIALIZED = -2;
}
