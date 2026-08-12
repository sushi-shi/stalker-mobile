package defpackage;

/**
 * Activation contexts accepted by {@link ConfirmationDialog}.
 *
 * <p>Each context selects one question plus its yes/no destinations from the
 * dialog's prompt and destination tables. The names below are the decoded
 * English question strings those tables address.</p>
 */
public final class ConfirmationContext {
    private ConfirmationContext() {
    }

    /** Unused slot; routes back to the main menu alias. */
    public static final byte NONE = 0;

    /** "start new game?" */
    public static final byte START_NEW_GAME = 1;

    /** "leave the game?" */
    public static final byte LEAVE_THE_GAME = 2;

    /** "leave application?" */
    public static final byte LEAVE_APPLICATION = 3;

    /** "enable sound?" - shown once at startup when sound is still unset. */
    public static final byte ENABLE_SOUND = 4;

    /** "rewrite?" - shown before overwriting an occupied save slot. */
    public static final byte REWRITE_SAVE = 5;
}
