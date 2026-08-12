package defpackage;

/**
 * Enemy stance selector held in {@code World.enemyMovementDirection}.
 *
 * <p>A stance chooses both the animation window inside the shared 2,800 ms
 * {@code pers.m3g} loop and which target-marker anchor mesh the reticle snaps
 * to. Stances 0 and 4 use {@link CharacterNodeId#TARGET_ANCHOR_FIRST}; stances
 * 1, 2, and 3 use {@link CharacterNodeId#TARGET_ANCHOR_SECOND}.</p>
 *
 * <p>{@code -1} is written when an enemy's movement cycle ends and means no
 * stance is active.</p>
 */
public final class EnemyStance {
    private EnemyStance() {
    }

    /** No active stance; written when a movement cycle expires. */
    public static final byte NONE = -1;

    /** Animation window 300-500 ms. */
    public static final byte STANCE_0 = 0;

    /** Animation window 900-1100 ms. */
    public static final byte STANCE_1 = 1;

    /** Animation window 0-200 ms. */
    public static final byte STANCE_2 = 2;

    /** Animation window 1200-1400 ms. */
    public static final byte STANCE_3 = 3;

    /** Animation window 600-800 ms. */
    public static final byte STANCE_4 = 4;

    /** Number of stances. */
    public static final int COUNT = 5;
}
