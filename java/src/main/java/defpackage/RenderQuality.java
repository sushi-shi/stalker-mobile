package defpackage;

/**
 * Adaptive rendering thresholds measured against {@link PlatformUtil#framesPerSecond}.
 *
 * <p>{@code PlatformUtil} recomputes {@code framesPerSecond} once per sampling
 * window, and a small number of sites consult it to drop optional work when the
 * device cannot keep up. This holder exists so those comparisons do not read as
 * bare numbers, and so they are not confused with unrelated constants that
 * happen to share a value.</p>
 */
public final class RenderQuality {
    private RenderQuality() {
    }

    /**
     * Frame rate below which {@code World.updateWeaponRecoilCamera} skips the
     * weapon recoil camera animation and lets the shot settle without a kick.
     *
     * <p>This is an independent quantity that merely happens to equal
     * {@link LevelLimits#MAX_ENEMIES_PER_SECTION}. The two are not related and
     * must not be substituted for one another.</p>
     */
    public static final int MIN_FPS_FOR_WEAPON_RECOIL = 10;
}
