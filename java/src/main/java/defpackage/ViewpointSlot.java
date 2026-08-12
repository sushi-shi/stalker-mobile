package defpackage;

/**
 * Per-section viewpoint slot ordinals.
 *
 * <p>A section holds up to {@link LevelLimits#MAX_VIEWPOINTS_PER_SECTION}
 * viewpoints, and the runtime keeps one connection slot per viewpoint. These
 * are positional indices into those parallel arrays, not codes.</p>
 */
public final class ViewpointSlot {
    private ViewpointSlot() {
    }

    public static final int SLOT_0 = 0;
    public static final int SLOT_1 = 1;
    public static final int SLOT_2 = 2;
    public static final int SLOT_3 = 3;
    public static final int SLOT_4 = 4;
}
