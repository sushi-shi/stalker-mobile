package defpackage;

/**
 * Per-speaker conversation phase ordinals.
 *
 * <p>Each speaker owns a {@code <speaker>DialoguePhase} byte in
 * {@link GameState}. Phases advance monotonically as quest state changes and
 * are part of the persisted save record; a speaker's phase selects which text
 * and choice-layout table {@code beginDialogue} installs.</p>
 *
 * <p>The values are ordinals, not codes: phase 3 simply means the fourth stage
 * of that speaker's script. Different speakers reach different maximum phases,
 * and {@code -1} is written when a conversation is exhausted.</p>
 */
public final class DialoguePhase {
    private DialoguePhase() {
    }

    /** Conversation exhausted; written when a speaker has nothing left to say. */
    public static final byte EXHAUSTED = -1;

    public static final byte PHASE_0 = 0;
    public static final byte PHASE_1 = 1;
    public static final byte PHASE_2 = 2;
    public static final byte PHASE_3 = 3;
    public static final byte PHASE_4 = 4;
    public static final byte PHASE_5 = 5;

    /** Highest phase reached by any speaker in this build (Rusty). */
    public static final byte PHASE_6 = 6;
}
