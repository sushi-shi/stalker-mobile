package defpackage;

/**
 * Activation contexts accepted by {@link ListMenuScreen}.
 *
 * <p>The context indexes the static per-menu tables
 * ({@code itemTextIdsByActivationContext} and friends) and selects the title
 * and soft-key labels in {@code promptTextIdsByRoleAndContext}. Recovered from
 * those tables together with the special-cased journal branch in
 * {@code ListMenuScreen.activate}.</p>
 */
public final class ListMenuContext {
    private ListMenuContext() {
    }

    /** Unused slot; the menu tables hold null at this index. */
    public static final byte NONE = 0;

    /** Sound and vibration list titled "settings". */
    public static final byte SETTINGS = 1;

    /** In-game pause list titled "menu". */
    public static final byte PAUSE_MENU = 2;

    /**
     * Mission journal titled "magazine". This context is special-cased: it
     * takes its rows from {@code GameState.availableMapLocationTextIds} and
     * uses the wrapped multi-line row layout.
     */
    public static final byte JOURNAL = 3;

    /** Save-slot list titled "loading"; used by {@link SaveSlotScreen}. */
    public static final byte SAVE_SLOTS = 4;
}
