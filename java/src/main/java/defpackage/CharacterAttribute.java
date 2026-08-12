package defpackage;

/**
 * Upgradeable character attributes, indexing
 * {@code GameState.attributeUpgradeCounts}.
 *
 * <p>Recovered from {@code GameState.upgradeAttribute} and the character panel
 * projection, which reports the three allocation counts followed by the unspent
 * points and the player level.</p>
 */
public final class CharacterAttribute {
    private CharacterAttribute() {
    }

    /** Weapon accuracy. */
    public static final byte ACCURACY = 0;

    /** Maximum health. */
    public static final byte HEALTH = 1;

    /** Damage resistance. */
    public static final byte ENDURANCE = 2;

    /** Number of upgradeable attributes. */
    public static final int COUNT = 3;
}
