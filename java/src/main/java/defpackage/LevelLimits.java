package defpackage;

/**
 * Fixed capacities and record widths of the recovered level format.
 *
 * <p>Every value here is a dimension of an array allocated in {@code World}'s
 * static initializer, so each one is a hard limit the original build compiled
 * in. The record widths are the number of floats per serialized record and
 * match the {@code l0}-{@code l16} layouts documented in
 * {@code docs/FORMATS.md}.</p>
 *
 * <p>Several limits share a numeric value; they are still distinct concepts and
 * must not be collapsed. Sections and enemy-spawn record width are both 15, and
 * enemies, interactives, and clear rewards are all capped at 10.</p>
 */
public final class LevelLimits {
    private LevelLimits() {
    }

    /** Sections (sublevels) a single level may contain. */
    public static final int MAX_SECTIONS = 15;

    /** Scenery, light, and oriented-prop instances per section. */
    public static final int MAX_INSTANCES_PER_SECTION = 32;

    /** Enemy spawns per section, and the size of the runtime enemy slot pool. */
    public static final int MAX_ENEMIES_PER_SECTION = 10;

    /** Interactive entities per section. */
    public static final int MAX_INTERACTIVES_PER_SECTION = 10;

    /** Reward items granted when a section is cleared. */
    public static final int MAX_CLEAR_REWARDS_PER_SECTION = 10;

    /** Viewpoints per section; also the connection slot pool size. */
    public static final int MAX_VIEWPOINTS_PER_SECTION = 5;

    /** Transition paths per section. */
    public static final int MAX_TRANSITION_PATHS_PER_SECTION = 4;

    /** World-map locations, indexing the per-location cleared table. */
    public static final int MAX_LOCATIONS = 17;

    /** Entries in the shared object registry parsed from {@code objects}. */
    public static final int OBJECT_REGISTRY_CAPACITY = 127;

    /** Character attachment and animation-time slots. */
    public static final int CHARACTER_SLOT_CAPACITY = 100;

    /** Floats per serialized scenery instance record. */
    public static final int SCENERY_RECORD_FIELDS = 6;

    /** Floats per serialized light instance record. */
    public static final int LIGHT_RECORD_FIELDS = 5;

    /** Floats per serialized oriented-prop record. */
    public static final int ORIENTED_PROP_RECORD_FIELDS = 8;

    /** Floats per serialized enemy spawn record. */
    public static final int ENEMY_SPAWN_RECORD_FIELDS = 15;

    /** Floats per section header record. */
    public static final int SECTION_HEADER_FIELDS = 8;

    /** Floats per serialized viewpoint record. */
    public static final int VIEWPOINT_RECORD_FIELDS = 8;

    /** Floats per serialized transition path record. */
    public static final int TRANSITION_PATH_RECORD_FIELDS = 5;

    /** Floats per serialized interactive record. */
    public static final int INTERACTIVE_RECORD_FIELDS = 8;

    /** Entries per viewpoint destination pair: target section and viewpoint. */
    public static final int VIEWPOINT_DESTINATION_FIELDS = 2;

    /** Components in a position or scale vector. */
    public static final int VECTOR3_LENGTH = 3;

    /** Elements in a JSR-184 4x4 transform matrix. */
    public static final int TRANSFORM_MATRIX_LENGTH = 16;

    /**
     * Serialized coordinates are stored as integer hundredths, so the parser
     * divides by this scale to recover world units.
     */
    public static final float FIXED_POINT_SCALE = 100.0f;

    // Record field boundaries recovered from World.parseLevel. Each record
    // stores a run of fixed-point coordinates followed by raw byte columns; the
    // constants below mark where that changes.

    /** Section header column read as a single byte rather than a coordinate. */
    public static final int SECTION_HEADER_BYTE_FIELD = 4;

    /** First section header column read as a raw integer (5, 6, and 7). */
    public static final int SECTION_HEADER_RAW_INT_FIRST = 5;

    /** Leading viewpoint columns holding a fixed-point position. */
    public static final int VIEWPOINT_POSITION_FIELDS = 3;

    /** First viewpoint column read as an unsigned byte. */
    public static final int VIEWPOINT_UNSIGNED_FIRST = 5;

    /** Last viewpoint column read as an unsigned byte. */
    public static final int VIEWPOINT_UNSIGNED_LAST = 6;

    /** Viewpoint column whose non-zero value means a required item follows. */
    public static final int VIEWPOINT_REQUIRED_ITEM_FLAG = 7;

    /** Transition path columns 1 and 2 hold fixed-point values; 3 and 4 do not. */
    public static final int TRANSITION_PATH_FIXED_POINT_END = 3;

    /** Scenery columns 0-3 hold a fixed-point transform. */
    public static final int SCENERY_FIXED_POINT_FIELDS = 4;

    /** Scenery column holding the fixed-point scale, after the object ID. */
    public static final int SCENERY_SCALE_FIELD = 5;

    /** Light columns 0-3 hold a fixed-point transform. */
    public static final int LIGHT_FIXED_POINT_FIELDS = 4;

    /** Oriented-prop column holding the object ID rather than a coordinate. */
    public static final int ORIENTED_PROP_OBJECT_ID_FIELD = 6;

    /** Interactive columns 0-5 hold a fixed-point transform. */
    public static final int INTERACTIVE_FIXED_POINT_FIELDS = 6;

    /** Enemy spawn columns 0-7 hold fixed-point placement values. */
    public static final int ENEMY_FIXED_POINT_FIELDS = 8;
}
