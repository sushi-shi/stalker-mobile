package defpackage;

/**
 * Activation contexts routed by {@link InventoryController}.
 *
 * <p>The controller owns an eight-entry {@code screensByContext} table and
 * forwards {@code activate(byte)} to the selected child, so the byte passed to
 * {@code Application.showScreen(inventoryController, context)} selects which
 * inventory sub-screen opens. Recovered directly from the constructor's screen
 * table; the four slots holding {@code EmptySceneScreen} are placeholders that
 * the N70 build never routes to.</p>
 */
public final class InventoryContext {
    private InventoryContext() {
    }

    /** Placeholder slot backed by EmptySceneScreen. */
    public static final byte UNUSED_0 = 0;

    /** Placeholder slot backed by EmptySceneScreen. */
    public static final byte UNUSED_1 = 1;

    /** Placeholder slot backed by EmptySceneScreen. */
    public static final byte UNUSED_2 = 2;

    /** Opens {@link EquipmentScreen} for the player's own inventory. */
    public static final byte EQUIPMENT = 3;

    /** Placeholder slot backed by EmptySceneScreen. */
    public static final byte UNUSED_4 = 4;

    /** Opens {@link CharacterScreen} for statistics and point allocation. */
    public static final byte CHARACTER = 5;

    /** Opens {@link ItemTransferScreen} for loot and container pickups. */
    public static final byte ITEM_TRANSFER = 6;

    /** Opens {@link TradeScreen} for merchant buying and selling. */
    public static final byte TRADE = 7;

    /** Number of routable contexts in the recovered screen table. */
    public static final int COUNT = 8;
}
