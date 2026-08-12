package defpackage;

/**
 * Slots in {@code ResourceManager.images}, the resident image table.
 *
 * <p>Images are loaded on demand from {@code /i<slot>.png} and released when a
 * screen no longer needs them, which is how the build keeps its heap inside the
 * device limit. Names come from the loaders that group them: the startup splash
 * is dropped as soon as the main menu appears, and the three UI slots are shared
 * by the menu and inventory screens.</p>
 */
public final class ImageSlot {
    private ImageSlot() {
    }

    /** Startup splash; released once the main menu is installed. */
    public static final int SPLASH = 0;

    /** Loaded with the initial UI set but not by the inventory set. */
    public static final int MENU_ONLY = 2;

    /** Shared UI atlas loaded by both the initial and inventory sets. */
    public static final int UI_FIRST = 10;

    /** Second shared UI atlas. */
    public static final int UI_SECOND = 11;

    /** Third shared UI atlas. */
    public static final int UI_THIRD = 12;

    /** Size of the resident image table. */
    public static final int COUNT = 13;
}
