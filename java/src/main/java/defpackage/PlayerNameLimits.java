package defpackage;

/**
 * Limits of the player-name editor.
 *
 * <p>The editor lays the alphabet out as a fixed-width grid, so navigation moves
 * by one column or one row width, and the stored name is capped at the record
 * size the save format reserves.</p>
 */
public final class PlayerNameLimits {
    private PlayerNameLimits() {
    }

    /** Characters a player name may hold. */
    public static final int MAX_NAME_LENGTH = 8;

    /** Columns in the on-screen alphabet grid; vertical moves step by this. */
    public static final int GLYPH_GRID_COLUMNS = 5;
}
