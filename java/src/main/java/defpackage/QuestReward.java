package defpackage;

/**
 * Experience and money awarded for quests, missions, kills, and pickups.
 *
 * <p>Each constant is named for the event that grants it, recovered from the
 * awarding branch: dialogue rewards from {@code GameState.advanceDialogue},
 * mission rewards from {@code commitMapTravelSelection} keyed by the
 * {@link MapLocation} the player completed, kill rewards from
 * {@code recordEnemyDefeat} keyed by {@link EnemyVariant}, and pickup values
 * from {@code activateInventoryItem} keyed by the {@code ItemId.MONEY_*} item.</p>
 *
 * <p>These are balance figures and differ between the M3G and Mascot lineages;
 * see {@code java/src/test/java/org/stalkermobile/preserved/BalanceProfile.java}.</p>
 */
public final class QuestReward {
    private QuestReward() {
    }

    // --- dialogue outcomes --------------------------------------------------

    /** Accepting Fence's radio bargain. */
    public static final short FENCE_RADIO_DEAL_XP = 70;

    /** Delivering the CD to Hose. */
    public static final short HOSE_CD_DELIVERY_MONEY = 2000;

    /** Completing Manikovskiy's assignment. */
    public static final short MANIKOVSKIY_ASSIGNMENT_XP = 400;

    // --- mission completion, keyed by the completed map location ------------

    /** "Kill bandits on the forest road." */
    public static final short MISSION_FOREST_ROAD_XP = 20;

    /** "Find stalker in sewerage." */
    public static final short MISSION_SEWERAGE_STALKER_XP = 90;

    /** "Find artifact on bandits' base." */
    public static final short MISSION_BANDIT_BASE_XP = 40;

    /** "Find commander in bandits' den." */
    public static final short MISSION_BANDIT_DEN_XP = 110;

    /** "Cope with bandits." */
    public static final short MISSION_COPE_BANDITS_XP = 25;

    /** "Find battery." */
    public static final short MISSION_BATTERY_XP = 155;

    /** "Liquidate scientist Manikovskiy." */
    public static final short MISSION_LIQUIDATE_MANIKOVSKIY_XP = 250;

    /** "Arrive to exit point." */
    public static final short MISSION_EXIT_POINT_XP = 32;

    /** "Cope with Belomor's friends." */
    public static final short MISSION_BELOMOR_FRIENDS_XP = 135;

    /** "Find CD in sewerage." */
    public static final short MISSION_SEWERAGE_CD_XP = 330;

    /** "Go to the shelter of second group." */
    public static final short MISSION_SECOND_GROUP_SHELTER_XP = 375;

    // --- enemy kills, keyed by variant --------------------------------------

    /** {@link EnemyVariant#BANDIT_TIER_0}. */
    public static final short KILL_BANDIT_TIER_0_XP = 1;

    /** {@link EnemyVariant#BANDIT_TIER_1}. */
    public static final short KILL_BANDIT_TIER_1_XP = 3;

    /** {@link EnemyVariant#KILLER_TIER_1}. */
    public static final short KILL_KILLER_TIER_1_XP = 5;

    /** {@link EnemyVariant#KILLER_TIER_2}. */
    public static final short KILL_KILLER_TIER_2_XP = 7;

    /** {@link EnemyVariant#KILLER_TIER_3} and {@link EnemyVariant#STALKER_TIER_2}. */
    public static final short KILL_TIER_10_XP = 10;

    /** {@link EnemyVariant#STALKER_TIER_1}. */
    public static final short KILL_STALKER_TIER_1_XP = 8;

    /** {@link EnemyVariant#STALKER_TIER_3}. */
    public static final short KILL_STALKER_TIER_3_XP = 12;

    /** {@link EnemyVariant#SOLDIER_TIER_2}. */
    public static final short KILL_SOLDIER_TIER_2_XP = 14;

    /** {@link EnemyVariant#SOLDIER_TIER_3}. */
    public static final short KILL_SOLDIER_TIER_3_XP = 16;

    /**
     * Variants 2, 3, and 10 award nothing. That is recovered behavior, kept so a
     * port does not silently grant experience the original withheld.
     */
    public static final short KILL_NO_REWARD_XP = 0;

    // --- money pickups, keyed by item ---------------------------------------

    public static final short PICKUP_MONEY_25 = 25;
    public static final short PICKUP_MONEY_50 = 50;
    public static final short PICKUP_MONEY_75 = 75;
    public static final short PICKUP_MONEY_100 = 100;
    public static final short PICKUP_MONEY_250 = 250;
    public static final short PICKUP_MONEY_500 = 500;
    public static final short PICKUP_MONEY_1000 = 1000;
    public static final short PICKUP_MONEY_2000 = 2000;
    public static final short PICKUP_MONEY_5000 = 5000;
}
