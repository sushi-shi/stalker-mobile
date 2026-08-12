package org.stalkermobile.preserved;

/**
 * Reviewed gameplay constants that differ between M3G/Mascot build families.
 *
 * <p>The values are recovered from original {@code g} bytecode. Profiles are
 * selected by the archive manifest; gameplay code must not branch on a device
 * name. This is preservation terminology, not an original Qplaze class.</p>
 */
public final class BalanceProfile {
    private static final short[] M3G_HOSTILE_DAMAGE = {3, 7, 9, 15};
    private static final byte[] M3G_HOSTILE_HIT_PERCENT = {60, 40, 50, 60};
    private static final short[] M3G_ENEMY_EXPERIENCE = {
        1, 3, 0, 0, 5, 7, 10, 8, 10, 12, 0, 14, 16
    };

    private static final short[] MASCOT_HOSTILE_DAMAGE = {5, 10, 13, 20};
    private static final byte[] MASCOT_HOSTILE_HIT_PERCENT = {30, 40, 50, 60};
    private static final short[] MASCOT_ENEMY_EXPERIENCE = {
        2, 5, 0, 0, 8, 11, 15, 12, 16, 19, 0, 22, 24
    };

    public static final BalanceProfile M3G = new BalanceProfile(
        "m3g", 50, 110, 60,
        M3G_HOSTILE_DAMAGE, M3G_HOSTILE_HIT_PERCENT, M3G_ENEMY_EXPERIENCE
    );

    /** Czech N70 alone swaps the item-113 and item-114 weight lookup values. */
    public static final BalanceProfile M3G_CZECH_N70 = new BalanceProfile(
        "m3g-czech-n70", 110, 50, 60,
        M3G_HOSTILE_DAMAGE, M3G_HOSTILE_HIT_PERCENT, M3G_ENEMY_EXPERIENCE
    );

    public static final BalanceProfile MASCOT = new BalanceProfile(
        "mascot", 50, 110, 30,
        MASCOT_HOSTILE_DAMAGE, MASCOT_HOSTILE_HIT_PERCENT,
        MASCOT_ENEMY_EXPERIENCE
    );

    private final String id;
    private final short sevaFlakJacketWeightTenths;
    private final short stalkerOverallsWeightTenths;
    private final byte pistolAccuracyPercent;
    private final short[] hostileDamageByWeaponType;
    private final byte[] hostileHitPercentByWeaponType;
    private final short[] enemyExperienceByVariant;

    private BalanceProfile(
        String id,
        int sevaFlakJacketWeightTenths,
        int stalkerOverallsWeightTenths,
        int pistolAccuracyPercent,
        short[] hostileDamageByWeaponType,
        byte[] hostileHitPercentByWeaponType,
        short[] enemyExperienceByVariant
    ) {
        this.id = id;
        this.sevaFlakJacketWeightTenths = (short) sevaFlakJacketWeightTenths;
        this.stalkerOverallsWeightTenths = (short) stalkerOverallsWeightTenths;
        this.pistolAccuracyPercent = (byte) pistolAccuracyPercent;
        this.hostileDamageByWeaponType = hostileDamageByWeaponType;
        this.hostileHitPercentByWeaponType = hostileHitPercentByWeaponType;
        this.enemyExperienceByVariant = enemyExperienceByVariant;
    }

    public String id() {
        return id;
    }

    /** Resolves the stable ID stored in {@code java/reconstruction/builds.toml}. */
    public static BalanceProfile fromId(String id) {
        if (M3G.id.equals(id)) {
            return M3G;
        }
        if (M3G_CZECH_N70.id.equals(id)) {
            return M3G_CZECH_N70;
        }
        if (MASCOT.id.equals(id)) {
            return MASCOT;
        }
        throw new IllegalArgumentException("unknown balance profile: " + id);
    }

    public short itemWeightTenths(ItemType itemType, short commonWeightTenths) {
        if (itemType == ItemType.SEVA_FLAK_JACKET) {
            return sevaFlakJacketWeightTenths;
        }
        if (itemType == ItemType.STALKER_OVERALLS) {
            return stalkerOverallsWeightTenths;
        }
        return commonWeightTenths;
    }

    public short hostileDamage(int weaponType) {
        return hostileDamageByWeaponType[weaponType];
    }

    public byte hostileHitPercent(int weaponType) {
        return hostileHitPercentByWeaponType[weaponType];
    }

    public byte pistolAccuracyPercent() {
        return pistolAccuracyPercent;
    }

    public short enemyExperience(int enemyVariant) {
        return enemyExperienceByVariant[enemyVariant];
    }
}
