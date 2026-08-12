package org.stalkermobile.preserved;

/**
 * Reviewed M3G/Mascot gameplay rules recovered from the obfuscated {@code g} class.
 *
 * <p>This source intentionally contains only members whose semantic mappings are
 * accepted in {@code java/reconstruction/symbols.toml}. The two methods below have
 * matching normalized bytecode shapes in the N70/English 6630 M3G and K300
 * Mascot references. Names are descriptive reconstructions, not claims about
 * Qplaze's original identifiers.</p>
 */
public final class GameState {
    /**
     * Typed replacement for each original four-short armor table.
     *
     * <p>Slots 0-2 are passed in order to the method that updates bullet,
     * radiation, and anomaly protection. Slot 3 is read by the item-price
     * method. English text records 320-325 label the same values and units.</p>
     */
    public static final class ArmorStats {
        private final short bulletDefensePercent;
        private final short radiationDefensePercent;
        private final short anomalyDefensePercent;
        private final short price;

        private ArmorStats(
            int bulletDefensePercent,
            int radiationDefensePercent,
            int anomalyDefensePercent,
            int price
        ) {
            this.bulletDefensePercent = (short) bulletDefensePercent;
            this.radiationDefensePercent = (short) radiationDefensePercent;
            this.anomalyDefensePercent = (short) anomalyDefensePercent;
            this.price = (short) price;
        }

        public short bulletDefensePercent() {
            return bulletDefensePercent;
        }

        public short radiationDefensePercent() {
            return radiationDefensePercent;
        }

        public short anomalyDefensePercent() {
            return anomalyDefensePercent;
        }

        public short price() {
            return price;
        }
    }

    private static final ArmorStats LEATHER_JACKET_STATS = new ArmorStats(
        10,  // bullet defense %
        0,   // radiation defense %
        10,  // anomaly defense %
        200  // price
    );
    private static final ArmorStats CHAIN_ARMOR_JACKET_STATS = new ArmorStats(
        15,  // bullet defense %
        0,   // radiation defense %
        0,   // anomaly defense %
        400  // price
    );
    private static final ArmorStats MERCENARY_OVERALLS_STATS = new ArmorStats(
        25,  // bullet defense %
        5,   // radiation defense %
        5,   // anomaly defense %
        850  // price
    );
    private static final ArmorStats SEVA_FLAK_JACKET_STATS = new ArmorStats(
        45,    // bullet defense %
        20,    // radiation defense %
        30,    // anomaly defense %
        3000   // price
    );
    private static final ArmorStats STALKER_OVERALLS_STATS = new ArmorStats(
        30,    // bullet defense %
        15,    // radiation defense %
        20,    // anomaly defense %
        1200   // price
    );
    private static final ArmorStats ECOLOGIST_SSP_99_STATS = new ArmorStats(
        20,    // bullet defense %
        80,    // radiation defense %
        90,    // anomaly defense %
        4000   // price
    );

    private GameState() {
    }

    /** Returns an item's tenths-scaled contribution to carried weight. */
    public static short itemWeightTenths(ItemType itemType) {
        if (itemType == null) {
            return 0;
        }
        switch (itemType) {
            case FIELD_FIRST_AID_KIT: return 5;
            case MILITARY_FIRST_AID_KIT: return 10;
            case ANTI_RADIATION_COMPLEX: return 3;
            case UNRESOLVED_104: return 4;
            case UNRESOLVED_105: return 12;
            case UNRESOLVED_106: return 3;
            case AKS_74U_MAGAZINE: return 3;
            case GROZA_OC_14_MAGAZINE: return 4;
            case ENFIELD_L85S_MAGAZINE: return 3;
            case LEATHER_JACKET: return 30;
            case CHAIN_ARMOR_JACKET: return 45;
            case MERCENARY_OVERALLS: return 70;
            case SEVA_FLAK_JACKET: return 50;
            case STALKER_OVERALLS: return 110;
            case ECOLOGIST_SSP_99: return 80;
            case FORT_12_PISTOL: return 10;
            case AK_47: return 36;
            case GROZA_OC_14: return 25;
            case ENFIELD_L85S: return 50;
            case JELLYFISH:
            case FIREBALL:
            case CRYSTAL:
            case FLASH:
            case BATTERY:
            case HOLLOW:
                return 5;
            case MOONLIGHT: return 0;
            default: return 0;
        }
    }

    /** Applies the selected build's reviewed content/balance policy. */
    public static short itemWeightTenths(
        ItemType itemType,
        BalanceProfile balanceProfile
    ) {
        return balanceProfile.itemWeightTenths(itemType, itemWeightTenths(itemType));
    }

    /** Raw serialized-ID boundary retained for bytecode/save-format comparison. */
    public static short itemWeightTenths(short rawItemType) {
        return itemWeightTenths(ItemType.fromRawIdOrNull(rawItemType));
    }

    /** Returns an item's buy price; trading code derives the sell price by halving it. */
    public static short itemPrice(ItemType itemType) {
        if (itemType == null) {
            return 0;
        }
        switch (itemType) {
            case FIELD_FIRST_AID_KIT: return 100;
            case MILITARY_FIRST_AID_KIT: return 250;
            case ANTI_RADIATION_COMPLEX: return 250;
            case UNRESOLVED_104: return 50;
            case UNRESOLVED_105: return 350;
            case UNRESOLVED_106: return 0;
            case AKS_74U_MAGAZINE: return 60;
            case GROZA_OC_14_MAGAZINE: return 50;
            case ENFIELD_L85S_MAGAZINE: return 140;
            case LEATHER_JACKET: return LEATHER_JACKET_STATS.price();
            case CHAIN_ARMOR_JACKET: return CHAIN_ARMOR_JACKET_STATS.price();
            case MERCENARY_OVERALLS: return MERCENARY_OVERALLS_STATS.price();
            case SEVA_FLAK_JACKET: return SEVA_FLAK_JACKET_STATS.price();
            case STALKER_OVERALLS: return STALKER_OVERALLS_STATS.price();
            case ECOLOGIST_SSP_99: return ECOLOGIST_SSP_99_STATS.price();
            case FORT_12_PISTOL: return 0;
            case AK_47: return 1500;
            case GROZA_OC_14: return 1000;
            case ENFIELD_L85S: return 2000;
            case JELLYFISH: return 400;
            case FIREBALL: return 500;
            case CRYSTAL: return 750;
            case FLASH: return 450;
            case MOONLIGHT: return 600;
            case BATTERY: return 800;
            case HOLLOW: return 500;
            default: return 0;
        }
    }

    /** Raw serialized-ID boundary retained for bytecode/save-format comparison. */
    public static short itemPrice(short rawItemType) {
        return itemPrice(ItemType.fromRawIdOrNull(rawItemType));
    }

    /** Returns reviewed armor properties, or {@code null} for non-armor items. */
    public static ArmorStats armorStats(ItemType itemType) {
        if (itemType == null) {
            return null;
        }
        switch (itemType) {
            case LEATHER_JACKET: return LEATHER_JACKET_STATS;
            case CHAIN_ARMOR_JACKET: return CHAIN_ARMOR_JACKET_STATS;
            case MERCENARY_OVERALLS: return MERCENARY_OVERALLS_STATS;
            case SEVA_FLAK_JACKET: return SEVA_FLAK_JACKET_STATS;
            case STALKER_OVERALLS: return STALKER_OVERALLS_STATS;
            case ECOLOGIST_SSP_99: return ECOLOGIST_SSP_99_STATS;
            default: return null;
        }
    }
}
