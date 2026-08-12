package defpackage;

/**
 * Which list an {@link ItemCarousel} is showing.
 *
 * <p>This is the carousel's own mode, separate from {@link InventoryContext}:
 * the inventory controller picks a screen, and that screen then sets this to
 * choose the backing item array and the layout for each side of the panel.</p>
 *
 * <p>Recovered from the assignments in {@code EquipmentScreen},
 * {@code ItemTransferScreen}, and {@code TradeScreen} together with the array
 * selection in {@code ItemCarousel.drawItems}.</p>
 */
public final class CarouselContext {
    private CarouselContext() {
    }

    /**
     * Equipment screen. Shows {@code GameState.inventoryItemIds} and is the
     * only context that also draws the equipped-item overlay.
     */
    public static final byte EQUIPMENT = 1;

    /** Transfer screen, player side; shows {@code GameState.inventoryItemIds}. */
    public static final byte TRANSFER_PLAYER = 3;

    /** Transfer screen, container side; shows {@code GameState.pickupItemIds}. */
    public static final byte TRANSFER_PICKUP = 4;

    /** Trade screen, player side; shows {@code GameState.inventoryItemIds}. */
    public static final byte TRADE_PLAYER = 5;

    /** Trade screen, merchant side; shows {@code GameState.merchantItemIds}. */
    public static final byte TRADE_MERCHANT = 6;
}
