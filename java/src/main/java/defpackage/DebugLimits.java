package defpackage;

/**
 * Capacities of the developer debug overlay.
 *
 * <p>The registry grows in fixed blocks and each debugger keeps a small ring of
 * text lines. Only the 6630 and K300 builds ship the overlay at all.</p>
 */
public final class DebugLimits {
    private DebugLimits() {
    }

    /** Debuggers added per registry growth step, and the initial capacity. */
    public static final int REGISTRY_BLOCK = 10;

    /** Text lines retained per debugger. */
    public static final int MAX_LINES = 10;
}
