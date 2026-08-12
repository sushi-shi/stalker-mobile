package defpackage;

/**
 * Trade and carry-weight arithmetic recovered from {@code GameState}.
 *
 * <p>A signed item ID encodes the direction of a transaction: a positive ID is
 * the player giving the item up, a negative ID is the player taking it on. The
 * magnitude is the item ID, so both money and weight are applied with
 * {@code PlatformUtil.absInt} to select the row and the sign to choose the
 * direction.</p>
 *
 * <p><b>Note for the Rust port.</b> The original stores the same balance data
 * three times: {@code itemPrice} and {@code tryApplyTradeMoneyDelta} each hold
 * a full price table, and {@code itemWeightTenths} and
 * {@code tryApplyItemWeightDelta} each hold a full weight table. The
 * reimplementation should keep one table per quantity and derive the deltas,
 * rather than reproducing the duplication.</p>
 */
public final class TradeRules {
    private TradeRules() {
    }

    /**
     * Selling returns this percentage of an item's price, so the player
     * recovers half of what the item costs to buy.
     */
    public static final short SELL_PERCENT = 50;

    /** Buying charges the full price; the sign makes it a debit. */
    public static final short BUY_PERCENT = -100;

    /** Divisor applied after scaling a price by one of the percentages above. */
    public static final int PERCENT_SCALE = 100;
}
