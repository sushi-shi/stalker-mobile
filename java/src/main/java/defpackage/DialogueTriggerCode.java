package defpackage;

/**
 * Interaction codes stored per world entity and dispatched by
 * {@code GameState.dispatchWorldEntityInteraction}.
 *
 * <p>One byte-range overloads five different behaviors, so the ranges matter as
 * much as the individual values:</p>
 *
 * <ul>
 *   <li>{@code 0} - the entity is inert.</li>
 *   <li>{@code 1}-{@code 3} - open the merchant screen with one of three
 *       progressively larger stock lists.</li>
 *   <li>{@code 4}-{@code 21} - the code <em>is</em> a {@link DialogueSpeaker}
 *       ID and starts that conversation. The range coincides exactly with
 *       {@code DialogueSpeaker.FIRST} through {@code DialogueSpeaker.LAST}.</li>
 *   <li>{@code 25}, {@code 26}, and {@code 50}-{@code 58} - scripted pickups
 *       and quest awards with fixed item lists.</li>
 *   <li>{@code 100} and anything above {@code 126} - the code <em>is</em> an
 *       item ID and is granted directly.</li>
 *   <li>any other value - the code is a single item ID offered as a pickup.</li>
 * </ul>
 *
 * <p>Recovered from the dispatch order in {@code dispatchWorldEntityInteraction};
 * every constant here is a value that method compares against.</p>
 */
public final class DialogueTriggerCode {
    private DialogueTriggerCode() {
    }

    /** Entity has no interaction; the dispatcher returns immediately. */
    public static final short NONE = 0;

    /** Merchant carrying six item lines. */
    public static final short MERCHANT_BASIC = 1;

    /** Merchant carrying ten item lines. */
    public static final short MERCHANT_STANDARD = 2;

    /** Merchant carrying the full thirteen item lines. */
    public static final short MERCHANT_FULL = 3;

    /**
     * Highest merchant code. Values above this and at or below
     * {@link #SPEAKER_RANGE_LAST} are dialogue speaker IDs.
     */
    public static final short MERCHANT_LAST = 3;

    /** First code that is interpreted as a {@link DialogueSpeaker} ID. */
    public static final short SPEAKER_RANGE_FIRST = DialogueSpeaker.FIRST;

    /** Last code that is interpreted as a {@link DialogueSpeaker} ID. */
    public static final short SPEAKER_RANGE_LAST = DialogueSpeaker.LAST;

    /** Offers the Hollow artifact together with an AKS-74U magazine. */
    public static final short PICKUP_HOLLOW_AND_MAGAZINE = 25;

    /** Awards quest items 127 and 140 without opening a screen. */
    public static final short AWARD_QUEST_ITEMS_127_140 = 26;

    /** First scripted world-event code. */
    public static final short SCRIPTED_FIRST = 50;

    /** Unlocks the world map and offers pickup item 131. */
    public static final short UNLOCK_MAP_AND_PICKUP_131 = 50;

    /** Awards quest items 140 and 128 without opening a screen. */
    public static final short AWARD_QUEST_ITEMS_140_128 = 51;

    /** Awards quest item 127 and offers the Flash artifact. */
    public static final short AWARD_127_AND_PICKUP_FLASH = 52;

    /** Offers a military first-aid kit. */
    public static final short PICKUP_MILITARY_FIRST_AID_KIT = 53;

    /** Offers an OC-14 "Groza". */
    public static final short PICKUP_GROZA_OC_14 = 54;

    /** Offers a field first-aid kit. */
    public static final short PICKUP_FIELD_FIRST_AID_KIT = 55;

    /** Unlocks the world map and offers a Battery plus a military first-aid kit. */
    public static final short UNLOCK_MAP_AND_PICKUP_BATTERY = 56;

    /** Offers an AK-47. */
    public static final short PICKUP_AK_47 = 57;

    /** Unlocks the world map with no pickup. */
    public static final short UNLOCK_MAP_ONLY = 58;

    /** Last scripted world-event code. */
    public static final short SCRIPTED_LAST = 58;

    /**
     * Codes strictly above this bound are granted directly as item IDs, as is
     * the single special case {@link ItemId#MAP_UNLOCK}.
     */
    public static final short DIRECT_ITEM_GRANT_ABOVE = 126;

    /** True when the code selects a conversation rather than an item or event. */
    public static boolean isSpeaker(short code) {
        return code >= SPEAKER_RANGE_FIRST && code <= SPEAKER_RANGE_LAST;
    }

    /** True when the code is itself an item ID granted without a pickup screen. */
    public static boolean isDirectItemGrant(short code) {
        return code > DIRECT_ITEM_GRANT_ABOVE || code == ItemId.MAP_UNLOCK;
    }

    /** True when the code selects one of the scripted world events. */
    public static boolean isScriptedEvent(short code) {
        return code >= SCRIPTED_FIRST && code <= SCRIPTED_LAST;
    }
}
