package defpackage;

/**
 * Stable semantic names for serialized item IDs shared by the M3G and Mascot
 * implementations.
 *
 * <p>IDs 101-103 and 107-126 are supported by the English text table and
 * inventory/equipment call sites. Record 104 is blank, but its dedicated
 * inventory composite depicts a flashlight. Records 105-106 remain
 * deliberately unresolved.</p>
 */
public enum ItemType {
    FIELD_FIRST_AID_KIT(101),
    MILITARY_FIRST_AID_KIT(102),
    ANTI_RADIATION_COMPLEX(103),
    FLASHLIGHT(104),
    UNRESOLVED_105(105),
    UNRESOLVED_106(106),
    AKS_74U_MAGAZINE(107),
    GROZA_OC_14_MAGAZINE(108),
    ENFIELD_L85S_MAGAZINE(109),
    LEATHER_JACKET(110),
    CHAIN_ARMOR_JACKET(111),
    MERCENARY_OVERALLS(112),
    SEVA_FLAK_JACKET(113),
    STALKER_OVERALLS(114),
    ECOLOGIST_SSP_99(115),
    FORT_12_PISTOL(116),
    AK_47(117),
    GROZA_OC_14(118),
    ENFIELD_L85S(119),
    JELLYFISH(120),
    FIREBALL(121),
    CRYSTAL(122),
    FLASH(123),
    MOONLIGHT(124),
    BATTERY(125),
    HOLLOW(126);

    private final short rawId;

    ItemType(int rawId) {
        this.rawId = (short) rawId;
    }

    /** Returns the exact ID used by original save data and runtime arrays. */
    public short rawId() {
        return rawId;
    }

    /** Returns the reviewed item type, or {@code null} outside this range. */
    public static ItemType fromRawIdOrNull(short rawId) {
        for (ItemType itemType : values()) {
            if (itemType.rawId == rawId) {
                return itemType;
            }
        }
        return null;
    }
}
