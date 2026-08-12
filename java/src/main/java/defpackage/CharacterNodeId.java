package defpackage;

/**
 * JSR-184 user IDs addressed inside the shared character model {@code pers.m3g}.
 *
 * <p>Recovered by decoding the shipped model and cross-reading the assembly
 * code in {@link CharacterModelFactory} and {@link World}. The decoded scene
 * confirms the object kind behind each ID: 25, 30, and 31 are meshes and 50 is
 * a light.</p>
 *
 * <p>Original bodies address these nodes through {@code Object3D.find(int)},
 * which takes the user ID stored in the model rather than an array index.</p>
 */
public final class CharacterNodeId {
    private CharacterNodeId() {
    }

    /** First of the twelve character body-part meshes, addressed as 1..12. */
    public static final int BODY_PART_FIRST = 1;

    /** Last of the twelve character body-part meshes. */
    public static final int BODY_PART_LAST = 12;

    /** Number of body-part meshes duplicated into every character group. */
    public static final int BODY_PART_COUNT = 12;

    /**
     * First enemy weapon mesh. {@code attachEnemyWeaponModel} maps an enemy
     * variant onto one of the three meshes 22-24 and records the matching
     * weapon type.
     */
    public static final int ENEMY_WEAPON_FIRST = 22;

    /** Last enemy weapon mesh. */
    public static final int ENEMY_WEAPON_LAST = 24;

    /**
     * Extra mesh appended to the third-person player group after the twelve
     * body parts have been re-skinned, so it keeps its own appearance. It is
     * the only addressed body mesh carrying animation tracks.
     */
    public static final int PLAYER_ATTACHMENT_MESH = 25;

    /**
     * First of four meshes duplicated with rendering disabled and used only for
     * their world transforms. {@code World.updateEnemyTargetMarker} reads
     * {@link #TARGET_ANCHOR_FIRST} for movement directions 0 and 4 and
     * {@link #TARGET_ANCHOR_SECOND} for directions 1, 2, and 3 to place the
     * target marker sprite.
     */
    public static final int TARGET_ANCHOR_FIRST = 30;

    /** Second target-marker anchor mesh. */
    public static final int TARGET_ANCHOR_SECOND = 31;

    /** Exclusive upper bound of the target-anchor mesh range 30-33. */
    public static final int TARGET_ANCHOR_END = 34;

    /**
     * Muzzle-flash light. Duplicated into each enemy group with rendering
     * disabled; the flash sprite is positioned from its world transform while
     * an enemy is inside its firing window.
     */
    public static final int MUZZLE_FLASH_LIGHT = 50;
}
