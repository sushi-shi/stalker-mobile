package defpackage;

/**
 * Render mode of {@link LoadingScreen}, chosen by its activation context.
 *
 * <p>Only {@link LoadingContext#STARTUP_SPLASH} uses the splash mode; every
 * other context draws the textual loading state.</p>
 */
public final class LoadingScreenMode {
    private LoadingScreenMode() {
    }

    /** Draw the startup splash image and count paints before advancing. */
    public static final byte SPLASH = 1;

    /** Clear to black, draw the "loading" string, then run the resource action. */
    public static final byte TEXT_LOADING = 2;
}
