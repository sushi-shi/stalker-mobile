package defpackage;

/**
 * Audio track index passed to {@link AudioManager#play(int)}.
 *
 * <p>The index selects an entry of {@code AudioManager}'s player array, which is
 * filled from the archive's {@code /0.mid} and {@code /1..5} audio resources.
 * The Russian N70 baseline ships exactly six tracks and uses exactly these six
 * indices, so every value here is pinned by a call site rather than inferred.</p>
 *
 * <p><b>The track set is per-build content, not a lineage invariant.</b> Only the
 * N70/6111/6230i tier ships six tracks. Nokia 6630 ships twelve and fires
 * {@link #WEAPON_SWITCH}'s index for every weapon; Samsung Z140V ships three and
 * fires {@link #RIFLE_FIRE} for every weapon; the 7370/E50/E60/E61 tier ships
 * three and plays nothing at all when a weapon is fired. See
 * {@code docs/VARIATION.md}. Do not treat these names as valid outside the
 * six-track tier.</p>
 */
public final class SoundId {
    private SoundId() {
    }

    /** Menu music; started by {@code MainMenuContext.SHOW_WITH_MUSIC}. */
    public static final int MENU_MUSIC = 0;

    /**
     * Fired for the AK-47, Groza and Enfield slots by {@code fireWeapon}.
     *
     * <p>{@code applyDamage} plays this same index for the player-hit cue, so
     * the track is shared between two distinct events. That sharing is in the
     * original bytecode and is not an artifact of this reconstruction.</p>
     */
    public static final int RIFLE_FIRE = 1;

    /** Reload; played once, halfway through the reload animation. */
    public static final int WEAPON_RELOAD = 2;

    /** Weapon switch; played once, halfway through the switch animation. */
    public static final int WEAPON_SWITCH = 3;

    /** Fort-12 pistol fire; the only slot with its own firing track. */
    public static final int PISTOL_FIRE = 4;

    /** Footstep; played on the walk cycle while the player is moving. */
    public static final int FOOTSTEP = 5;

    /** Number of audio tracks the six-track builds package. */
    public static final int COUNT = 6;
}
