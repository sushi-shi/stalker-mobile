package defpackage;

/**
 * Constants of the custom {@code z1} geometry format and its JSR-184 loader.
 *
 * <p>Geometry is stored as flat short arrays: three components per vector and
 * three vertices per triangle, so most index arithmetic in
 * {@code Z1MeshLoader.loadZ1Mesh} is a multiple of three. Vertex components are
 * 16-bit, which is the component size handed to {@code VertexArray}.</p>
 *
 * <p>{@code createSprite} overloads its argument: non-negative values index the
 * object registry, while two negative sentinels select built-in effect sprites
 * with their own texture, blend mode, and alpha cutoff.</p>
 */
public final class Z1Format {
    private Z1Format() {
    }

    /**
     * Texture cache slots. This is device policy: N70 and E61 keep 100 entries
     * while English 6630 keeps 50, so a port must treat it as configuration
     * rather than a constant of the format.
     */
    public static final int TEXTURE_CACHE_CAPACITY = 100;

    /** Components in a position, normal, or scale vector. */
    public static final int COMPONENTS_PER_VECTOR = 3;

    /** Vertices per triangle; strips in this corpus are always length three. */
    public static final int VERTICES_PER_TRIANGLE = 3;

    /** Bytes per vertex component, matching the 16-bit source arrays. */
    public static final int VERTEX_COMPONENT_BYTES = 2;

    /**
     * Blood splatter effect sprite. Uses {@code blood.png} with
     * {@code CompositingMode.ALPHA} and a fully opaque alpha cutoff.
     */
    public static final int SPRITE_BLOOD = -100;

    /**
     * Muzzle flash effect sprite. Uses the runtime image held by
     * {@code Hud.muzzleFlashImage} with {@code CompositingMode.ALPHA_ADD} and a
     * 0.6 alpha cutoff, and it is the only sprite whose size is not measured
     * from its texture.
     */
    public static final int SPRITE_MUZZLE_FLASH = -101;

    /**
     * Arguments greater than this are object registry indices; the two values
     * at or below it are the effect sentinels above.
     */
    public static final int SPRITE_SENTINEL_MAX = -100;
}
