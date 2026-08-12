package defpackage;

/**
 * Column layout of the serialized level records parsed by {@code World.parseLevel}.
 *
 * <p>The original build stores every level record as a flat {@code float[]} and
 * addresses the columns by index. These constants name those columns so the
 * layout reads as a specification rather than as arithmetic. Each name was
 * recovered from the consuming code, not from the parser alone: the parser only
 * says which columns are fixed-point, while the runtime shows what each one
 * drives.</p>
 *
 * <p><b>Placement order matters.</b> Enemy spawns store X and Z in columns 0 and
 * 1 and the ground height in column 6, which is the M3G X/Z/Y order noted in
 * the level bridge. Do not assume a contiguous XYZ triple.</p>
 */
public final class LevelRecord {
    private LevelRecord() {
    }

    // --- section header (8 columns) ---------------------------------------

    /** Section anchor X, paired with {@link #SECTION_ANCHOR_Z} for 2D distance. */
    public static final int SECTION_ANCHOR_X = 0;

    /** Section anchor Z. */
    public static final int SECTION_ANCHOR_Z = 2;

    /** Packed RGB applied to the section's ambient light. */
    public static final int SECTION_AMBIENT_COLOR = 5;

    /** Ambient intensity, stored as hundredths of the runtime value. */
    public static final int SECTION_AMBIENT_INTENSITY = 6;

    /** Packed RGB used to clear the section background. */
    public static final int SECTION_BACKGROUND_COLOR = 7;

    // --- scenery instance (6 columns) -------------------------------------

    /** Scenery translation X, Y, and Z occupy columns 0-2. */
    public static final int SCENERY_X = 0;
    public static final int SCENERY_Y = 1;
    public static final int SCENERY_Z = 2;

    /** Scenery yaw about the Y axis. */
    public static final int SCENERY_YAW = 3;

    /** Object registry index selecting the model to instantiate. */
    public static final int SCENERY_OBJECT_ID = 4;

    /** Uniform scale applied to the instantiated model. */
    public static final int SCENERY_SCALE = 5;

    // --- light instance (5 columns) ---------------------------------------

    public static final int LIGHT_X = 0;
    public static final int LIGHT_Y = 1;
    public static final int LIGHT_Z = 2;

    /** Light yaw about the Y axis. */
    public static final int LIGHT_YAW = 3;

    /** Object registry index selecting the light definition. */
    public static final int LIGHT_OBJECT_ID = 4;

    // --- oriented prop (8 columns) ----------------------------------------

    public static final int PROP_X = 0;
    public static final int PROP_Y = 1;
    public static final int PROP_Z = 2;

    /** Rotation about X, applied first. */
    public static final int PROP_PITCH = 3;

    /** Rotation about Y, applied last. */
    public static final int PROP_YAW = 4;

    /** Rotation about Z, applied second. */
    public static final int PROP_ROLL = 5;

    /** Object registry index selecting the model. */
    public static final int PROP_OBJECT_ID = 6;

    /** Scale multiplier applied on top of the model's own scale. */
    public static final int PROP_SCALE = 7;

    // --- interactive entity (8 columns) -----------------------------------

    public static final int INTERACTIVE_X = 0;
    public static final int INTERACTIVE_Y = 1;
    public static final int INTERACTIVE_Z = 2;

    /** Interactive yaw about the Y axis. */
    public static final int INTERACTIVE_YAW = 4;

    /** Object registry index selecting the model. */
    public static final int INTERACTIVE_OBJECT_ID = 6;

    /**
     * Live interaction code for this entity, read and written at runtime. Its
     * values are the {@link DialogueTriggerCode} domain, and clearing an
     * interaction writes {@link DialogueTriggerCode#NONE} back into this column.
     */
    public static final int INTERACTIVE_TRIGGER_CODE = 7;

    // --- viewpoint (8 columns) --------------------------------------------

    public static final int VIEWPOINT_X = 0;
    public static final int VIEWPOINT_Y = 1;
    public static final int VIEWPOINT_Z = 2;

    /** Destination section entered through this viewpoint. */
    public static final int VIEWPOINT_DESTINATION_SECTION = 3;

    /** Destination viewpoint within the destination section. */
    public static final int VIEWPOINT_DESTINATION_VIEWPOINT = 4;

    /** Unsigned yaw bound columns 5 and 6. */
    public static final int VIEWPOINT_YAW_BOUND_FIRST = 5;
    public static final int VIEWPOINT_YAW_BOUND_SECOND = 6;

    /**
     * Non-zero when the transition needs an item; the required item ID then
     * follows the record in the stream.
     */
    public static final int VIEWPOINT_REQUIRED_ITEM_FLAG = 7;

    // --- enemy spawn (15 columns) -----------------------------------------

    /** Spawn X. Enemy records store X and Z adjacently, with Y separately. */
    public static final int ENEMY_X = 0;

    /** Spawn Z. */
    public static final int ENEMY_Z = 1;

    /** Ground height the enemy stands at, used as the Y coordinate. */
    public static final int ENEMY_GROUND_Y = 6;

    /** Spawn yaw about the Y axis. */
    public static final int ENEMY_YAW = 7;

    /**
     * One-based index of the connection this spawn belongs to; the runtime
     * compares {@code column - 1} against the current connection.
     */
    public static final int ENEMY_CONNECTION_INDEX = 8;

    /** Object registry index selecting the enemy template. */
    public static final int ENEMY_OBJECT_ID = 14;
}
