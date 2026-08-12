package defpackage;

/**
 * Weapon selection index held in {@code GameState.currentWeaponSlot}.
 *
 * <p>Each slot identifies which weapon the player is holding, and reload picks
 * the matching magazine item. Slot 0 is the pistol, which takes no magazine and
 * is therefore skipped by {@code reloadWeapon}. Slot 3 is the only weapon with
 * a telescopic sight, which is why it is the sole slot that responds to the
 * zoom key.</p>
 */
public final class WeaponSlot {
    private WeaponSlot() {
    }

    /** Fort-12 pistol; has no magazine item and cannot be reloaded. */
    public static final byte PISTOL = 0;

    /** AK-47; reloads from {@link ItemId#AKS_74U_MAGAZINE}. */
    public static final byte AK_47 = 1;

    /** OC-14 "Groza"; reloads from {@link ItemId#GROZA_OC_14_MAGAZINE}. */
    public static final byte GROZA_OC_14 = 2;

    /**
     * Enfield L85S; reloads from {@link ItemId#ENFIELD_L85S_MAGAZINE} and is the
     * only slot whose built-in telescopic sight enables the zoom toggle.
     */
    public static final byte ENFIELD_L85S = 3;

    /** Number of weapon slots. */
    public static final int COUNT = 4;
}
