package defpackage;

/**
 * Sprite and composite record indices in the {@code /d} data pack.
 *
 * <p>The pack holds a flat sprite table (atlas image, source rectangle, and
 * transform per entry) and a composite table that groups sprites into laid-out
 * panels. {@code ResourceManager.drawSprite} takes a sprite index;
 * {@code drawCompositeSprite}, {@code compositePartX/Y}, and
 * {@code compositePartBounds} take a composite index, and the second argument
 * of the part queries selects a part within that composite.</p>
 *
 * <p>Names here come from the call sites, which are the only evidence available
 * without rendering each record: a composite is named for the screen or widget
 * that draws it. Composite <em>contents</em> are not claimed, only their role.
 * Part indices remain positional because the pack stores no part labels.</p>
 */
public final class SpriteId {
    private SpriteId() {
    }

    // --- composites ---------------------------------------------------------

    /** Dialogue screen panel. */
    public static final int DIALOGUE_PANEL = 1;

    /** Shared bar behind the soft keys, bottom HUD, and map location label. */
    public static final int SOFT_KEY_BAR = 7;

    /** Weapon readout drawn alongside the soft keys. */
    public static final int WEAPON_READOUT = 8;

    /** Health and damage overlay. */
    public static final int HEALTH_OVERLAY = 10;

    /** Radiation bar. */
    public static final int RADIATION_BAR = 11;

    /** Bottom HUD strip. */
    public static final int BOTTOM_HUD = 12;

    /** Outline drawn around the selected item in a carousel. */
    public static final int ITEM_SELECTION_OUTLINE = 32;

    /** Dialogue speaker area, drawn with {@link #DIALOGUE_PANEL}. */
    public static final int DIALOGUE_SPEAKER_AREA = 34;

    /** Equipment screen background, reused by the health overlay. */
    public static final int EQUIPMENT_BACKGROUND = 37;

    /** Equipment slot anchors; part indices are the slot positions. */
    public static final int EQUIPMENT_SLOT_PANEL = 38;

    /** World map background. */
    public static final int WORLD_MAP = 39;

    /** World map location markers; part indices are the locations. */
    public static final int MAP_LOCATION_MARKERS = 40;

    /** Character screen panel. */
    public static final int CHARACTER_PANEL = 41;

    /** Character screen statistics rows. */
    public static final int CHARACTER_STAT_ROWS = 42;

    /** Frame used by scrollable content screens and the opening narrative. */
    public static final int CONTENT_FRAME = 43;

    /** Frame used by the list menu; its parts position the row text. */
    public static final int LIST_FRAME = 44;

    /** Item transfer screen panel. */
    public static final int TRANSFER_PANEL = 45;

    /** Item transfer screen counterparty area. */
    public static final int TRANSFER_COUNTERPARTY = 46;

    /** Trade screen panel. */
    public static final int TRADE_PANEL = 47;

    /** Shared inventory panel; parts anchor both item carousels. */
    public static final int INVENTORY_PANEL = 48;

    /** Frame used by the confirmation dialog and the empty scene placeholder. */
    public static final int DIALOG_FRAME = 49;

    /** Transfer and trade weight readout. */
    public static final int TRANSFER_WEIGHT_READOUT = 81;

    /** Item transfer action row. */
    public static final int TRANSFER_ACTION_ROW = 90;

    /** Trade price readout. */
    public static final int TRADE_PRICE_READOUT = 95;

    /**
     * Sentinel returned when an item or sprite has no artwork. Draw and measure
     * helpers check for it before touching the sprite table.
     */
    public static final int MISSING = -2;

    // --- sprites ------------------------------------------------------------

    /** Row marker drawn by framed screens that own a settings or slot list. */
    public static final int SETTINGS_ROW_MARKER = 22;

    /** World map marker for an unvisited location. */
    public static final int MAP_MARKER_UNVISITED = 57;

    /** World map marker for the current location. */
    public static final int MAP_MARKER_CURRENT = 58;

    /** Glyph shown beside a negative character statistic. */
    public static final int STAT_NEGATIVE_GLYPH = 156;

    /** Glyph shown beside a non-negative character statistic. */
    public static final int STAT_POSITIVE_GLYPH = 104;

    /** Aim reticle animation frames read from the packed PNG stream. */
    public static final int AIM_RETICLE_FRAME_COUNT = 3;

    /** Marker animated along the route while map travel is in progress. */
    public static final int MAP_TRAVEL_MARKER = 60;
}
