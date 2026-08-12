package defpackage;

/**
 * Enemy variant IDs stored per spawn slot in
 * {@code CharacterModelFactory.enemyVariantIdBySlot}.
 *
 * <p>A variant selects both a faction body texture and a weapon mesh, so the
 * thirteen IDs are a faction crossed with a weapon tier. Recovered from
 * {@code applyEnemyBodyTexture}, which picks the texture by ID range, and
 * {@code attachEnemyWeaponModel}, which maps the same ID onto one of the three
 * weapon meshes {@link CharacterNodeId#ENEMY_WEAPON_FIRST}-24 and records the
 * matching weapon type.</p>
 *
 * <ul>
 *   <li>0-3 wear {@code pbandit.png}; 0 is the only tier-0 variant.</li>
 *   <li>4-6 wear {@code pkiller.png}.</li>
 *   <li>7-9 wear {@code pstalker.png}.</li>
 *   <li>10-12 wear {@code psoldier.png}.</li>
 * </ul>
 *
 * <p>Each variant also carries a fixed experience award in
 * {@code GameState.recordEnemyDefeat}. Variants 2, 3, and 10 deliberately award
 * nothing; that is recovered behavior, not a gap.</p>
 *
 * <p><b>This faction mapping is a content policy, not a lineage invariant.</b>
 * Only eight of the twenty M3G builds ship all four skins; the other twelve
 * package and reference {@code pstalker.png} alone and draw every enemy with
 * one texture. The split cuts across language, device and canvas size -- the
 * Nokia 7370 ships a four-faction Russian build beside single-skin Czech and
 * English builds. See {@code java/reconstruction/content/enemy-skins.toml}; a
 * port must select the tier per build rather than assuming this one.</p>
 */
public final class EnemyVariant {
    private EnemyVariant() {
    }

    /** Bandit with the tier-0 weapon; awards 1 experience point. */
    public static final byte BANDIT_TIER_0 = 0;

    /** Bandit with the tier-1 weapon; awards 3 experience points. */
    public static final byte BANDIT_TIER_1 = 1;

    /** Bandit with the tier-2 weapon; awards no experience. */
    public static final byte BANDIT_TIER_2 = 2;

    /** Bandit with the tier-3 weapon; awards no experience. */
    public static final byte BANDIT_TIER_3 = 3;

    /** Killer with the tier-1 weapon; awards 5 experience points. */
    public static final byte KILLER_TIER_1 = 4;

    /** Killer with the tier-2 weapon; awards 7 experience points. */
    public static final byte KILLER_TIER_2 = 5;

    /** Killer with the tier-3 weapon; awards 10 experience points. */
    public static final byte KILLER_TIER_3 = 6;

    /** Stalker with the tier-1 weapon; awards 8 experience points. */
    public static final byte STALKER_TIER_1 = 7;

    /** Stalker with the tier-2 weapon; awards 10 experience points. */
    public static final byte STALKER_TIER_2 = 8;

    /** Stalker with the tier-3 weapon; awards 12 experience points. */
    public static final byte STALKER_TIER_3 = 9;

    /** Soldier with the tier-1 weapon; awards no experience. */
    public static final byte SOLDIER_TIER_1 = 10;

    /** Soldier with the tier-2 weapon; awards 14 experience points. */
    public static final byte SOLDIER_TIER_2 = 11;

    /** Soldier with the tier-3 weapon; awards 16 experience points. */
    public static final byte SOLDIER_TIER_3 = 12;

    /** First bandit variant; the texture ranges are contiguous from here. */
    public static final byte BANDIT_FIRST = 0;

    /** First killer variant. */
    public static final byte KILLER_FIRST = 4;

    /** First stalker variant. */
    public static final byte STALKER_FIRST = 7;

    /** First soldier variant. */
    public static final byte SOLDIER_FIRST = 10;

    /** Exclusive upper bound of the recovered variant range. */
    public static final byte COUNT = 13;

    /** Returns the faction body texture the variant is skinned with. */
    public static String bodyTextureName(byte variantId) {
        if (variantId >= BANDIT_FIRST && variantId < KILLER_FIRST) {
            return "pbandit.png";
        }
        if (variantId >= KILLER_FIRST && variantId < STALKER_FIRST) {
            return "pkiller.png";
        }
        if (variantId >= STALKER_FIRST && variantId < SOLDIER_FIRST) {
            return "pstalker.png";
        }
        return "psoldier.png";
    }
}
