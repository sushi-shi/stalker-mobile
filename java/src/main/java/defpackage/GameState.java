package defpackage;

/* JADX INFO: renamed from: g */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:g.class */
public final class GameState {
    /** Reviewed replacement for each original four-short armor stat table. */
    public static final class ArmorStats {
        private final short bulletDefensePercent;
        private final short radiationDefensePercent;
        private final short anomalyDefensePercent;
        private final short price;

        private ArmorStats(
                int bulletDefensePercent,
                int radiationDefensePercent,
                int anomalyDefensePercent,
                int price) {
            this.bulletDefensePercent = (short) bulletDefensePercent;
            this.radiationDefensePercent = (short) radiationDefensePercent;
            this.anomalyDefensePercent = (short) anomalyDefensePercent;
            this.price = (short) price;
        }

        public short bulletDefensePercent() {
            return bulletDefensePercent;
        }

        public short radiationDefensePercent() {
            return radiationDefensePercent;
        }

        public short anomalyDefensePercent() {
            return anomalyDefensePercent;
        }

        public short price() {
            return price;
        }
    }

    public static byte previousWeaponSlot;
    public static byte currentWeaponSlot;
    public static byte rustyDialoguePhase;

    /* JADX INFO: renamed from: d, reason: collision with other field name */
    public static byte galoshDialoguePhase;

    /* JADX INFO: renamed from: e, reason: collision with other field name */
    public static byte fenceDialoguePhase;

    /* JADX INFO: renamed from: f, reason: collision with other field name */
    public static byte wonkDialoguePhase;

    /* JADX INFO: renamed from: g, reason: collision with other field name */
    public static byte whistlerDialoguePhase;

    /* JADX INFO: renamed from: h, reason: collision with other field name */
    public static byte cowardDialoguePhase;

    /* JADX INFO: renamed from: i, reason: collision with other field name */
    public static byte moleDialoguePhase;

    /* JADX INFO: renamed from: j, reason: collision with other field name */
    public static byte muzzleDialoguePhase;

    /* JADX INFO: renamed from: k, reason: collision with other field name */
    public static byte parentDialoguePhase;

    /* JADX INFO: renamed from: l, reason: collision with other field name */
    public static byte capDialoguePhase;

    /* JADX INFO: renamed from: m, reason: collision with other field name */
    public static byte manikovskiyDialoguePhase;

    /* JADX INFO: renamed from: n, reason: collision with other field name */
    public static byte gutalinDialoguePhase;

    /* JADX INFO: renamed from: o, reason: collision with other field name */
    public static byte belomorDialoguePhase;

    /* JADX INFO: renamed from: p, reason: collision with other field name */
    public static byte hoseDialoguePhase;

    /* JADX INFO: renamed from: q, reason: collision with other field name */
    public static byte kainazovskiyDialoguePhase;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static boolean weaponZoomActive;

    /* JADX INFO: renamed from: e, reason: collision with other field name */
    public static short currentCarryWeightTenths;

    /* JADX INFO: renamed from: v, reason: collision with other field name */
    public static byte bulletDefensePercent;

    /* JADX INFO: renamed from: w, reason: collision with other field name */
    public static byte radiationDefensePercent;

    /* JADX INFO: renamed from: x, reason: collision with other field name */
    public static byte anomalyDefensePercent;

    /* JADX INFO: renamed from: f, reason: collision with other field name */
    public static short experiencePoints;

    /* JADX INFO: renamed from: g, reason: collision with other field name */
    public static short playerLevel;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    public static boolean antiRadiationProtectionActive;

    /* JADX INFO: renamed from: m, reason: collision with other field name */
    /** Whether the enemy under the crosshair was inside the shot's aim test. */
    private static boolean hostileTargetInCrosshair;

    /* JADX INFO: renamed from: n, reason: collision with other field name */
    /** Prevents the switch/reload midpoint sound from playing more than once. */
    private static boolean weaponTransitionSoundPlayed;

    /* JADX INFO: renamed from: c, reason: collision with other field name */
    public static boolean weaponSwitchAnimationActive;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    public static int weaponSwitchStartedAtWorldMillis;

    /* JADX INFO: renamed from: d, reason: collision with other field name */
    public static boolean weaponReloadAnimationActive;

    /* JADX INFO: renamed from: c, reason: collision with other field name */
    public static int weaponReloadStartedAtWorldMillis;

    /* JADX INFO: renamed from: j, reason: collision with other field name */
    public static short inventoryItemCount;

    /* JADX INFO: renamed from: e, reason: collision with other field name */
    public static boolean mapAvailable;

    /* JADX INFO: renamed from: d, reason: collision with other field name */
    public static int moneyNotificationAmount;

    /* JADX INFO: renamed from: f, reason: collision with other field name */
    public static boolean muzzleFlashPending;

    /* JADX INFO: renamed from: g, reason: collision with other field name */
    public static boolean damageAppliedForCurrentEnemyAction;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static int[] availableMapLocationTextIds;

    /* JADX INFO: renamed from: U, reason: collision with other field name */
    public static byte[] availableMapLocationIds;

    /* JADX INFO: renamed from: y, reason: collision with other field name */
    public static byte availableMapLocationCount;

    /* JADX INFO: renamed from: k, reason: collision with other field name */
    public static short dialogueSpeakerId;

    /* JADX INFO: renamed from: z, reason: collision with other field name */
    public static byte dialogueWorldEntityIndex;

    /* JADX INFO: renamed from: A, reason: collision with other field name */
    public static byte dialogueNodeIndex;

    /* JADX INFO: renamed from: B, reason: collision with other field name */
    public static byte dialogueTextPairIndex;

    /* JADX INFO: renamed from: C, reason: collision with other field name */
    public static byte selectedDialogueChoice;

    /* JADX INFO: renamed from: D, reason: collision with other field name */
    public static byte currentDialogueChoiceCount;

    /* JADX INFO: renamed from: h, reason: collision with other field name */
    public static boolean gaveFirstAidToWhistler;

    /* JADX INFO: renamed from: i, reason: collision with other field name */
    public static boolean dialogueTerminalState;

    /* JADX INFO: renamed from: j, reason: collision with other field name */
    public static boolean choseToKillManikovskiy;

    /* JADX INFO: renamed from: k, reason: collision with other field name */
    public static boolean radioAvailable;

    /* JADX INFO: renamed from: l, reason: collision with other field name */
    public static boolean endingCutsceneActive;
    public static short[] pickupItemIds;

    /* JADX INFO: renamed from: E, reason: collision with other field name */
    public static byte interactionWorldEntityIndex;
    public static short[] merchantItemIds;

    /* JADX INFO: renamed from: a */
    public static final ArmorStats leatherJacketStats =
            new ArmorStats(10, 0, 10, 200);

    /* JADX INFO: renamed from: b */
    public static final ArmorStats chainArmorJacketStats =
            new ArmorStats(15, 0, 0, 400);

    /* JADX INFO: renamed from: c */
    public static final ArmorStats mercenaryOverallsStats =
            new ArmorStats(25, 5, 5, 850);

    /* JADX INFO: renamed from: d */
    public static final ArmorStats sevaFlakJacketStats =
            new ArmorStats(45, 20, 30, 3000);

    /* JADX INFO: renamed from: e */
    public static final ArmorStats stalkerOverallsStats =
            new ArmorStats(30, 15, 20, 1200);

    /* JADX INFO: renamed from: f */
    public static final ArmorStats ecologistSsp99Stats =
            new ArmorStats(20, 80, 90, 4000);
    public static short[] inventoryItemIds = new short[100];
    /** Quest/key items checked when entering gated sublevel connections. */
    public static short[] questItemIds = {-1, -1, -1, -1, -1};
    /** Equipped item IDs: weapon, pistol, armor, then four artifact slots. */
    public static short[] equippedItemIdsBySlot = {-1, -1, -1, -1, -1, -1, -1};

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    /** Ordered location IDs; each index selects text ID {@code 354 + index}. */
    public static final byte[] mapLocationOrder = {
        MapLocation.KILL_BANDITS_FOREST_ROAD_3, MapLocation.FIND_STALKER_IN_SEWERAGE_4, MapLocation.FIND_ARTIFACT_BANDITS_BASE_2, MapLocation.FIND_COMMANDER_BANDITS_DEN_5, MapLocation.GO_TO_STALKERS_CAMP_6, MapLocation.COPE_WITH_BANDITS_8, MapLocation.FIND_BATTERY_7, MapLocation.LIQUIDATE_SCIENTIST_MANIKOVSKIY_10, MapLocation.FIND_SCIENTIST_ASSISTANT_KAINAZOVSKIY_12, MapLocation.ARRIVE_TO_EXIT_POINT_11, MapLocation.COPE_BELOMOR_FRIENDS_13, MapLocation.FIND_CD_IN_SEWERAGE_14, MapLocation.GO_TO_SHELTER_SECOND_15,
    };

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    public static final byte[] rustyDialogueChoiceLayoutPhase0 = {1, 1, 1, 3, 1, 1, 1};
    public static final short[] rustyDialogueTextIdsPhase0 = {78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 90};

    /* JADX INFO: renamed from: c, reason: collision with other field name */
    public static final byte[] rustyDialogueChoiceLayoutPhase1 = {2, 3, 1, 1, 1, 1};
    public static final short[] rustyDialogueTextIdsPhase1 = {91, 92, 93, 94, 95, 96, 97, 98, 99, 100, 101};
    public static final byte[] rustyDialogueChoiceLayoutPhase2 = new byte[0];
    public static final short[] rustyDialogueTextIdsPhase2 = {102};
    public static final byte[] rustyDialogueChoiceLayoutPhase3 = {1, 1, 3, 2, 1, 1, 1, 1};
    public static final short[] rustyDialogueTextIdsPhase3 = {103, 104, 105, 106, 107, 108, 109, 110, -1, 111, -1, 112, 113, 114, 115};
    public static final byte[] rustyDialogueChoiceLayoutPhase4 = new byte[0];
    public static final short[] rustyDialogueTextIdsPhase4 = {116};

    /* JADX INFO: renamed from: g, reason: collision with other field name */
    public static final byte[] rustyDialogueChoiceLayoutPhase5 = {2, 1, 2, 1, 1};
    public static final short[] rustyDialogueTextIdsPhase5 = {117, 118, 119, 120, 121, 122, 123, 124, 125};

    /* JADX INFO: renamed from: h, reason: collision with other field name */
    public static final byte[] rustyDialogueChoiceLayoutPhase6 = new byte[0];
    public static final short[] rustyDialogueTextIdsPhase6 = {126};

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static final byte[][] rustyDialogueChoiceLayoutsByPhase = {rustyDialogueChoiceLayoutPhase0, rustyDialogueChoiceLayoutPhase1, rustyDialogueChoiceLayoutPhase2, rustyDialogueChoiceLayoutPhase3, rustyDialogueChoiceLayoutPhase4, rustyDialogueChoiceLayoutPhase5, rustyDialogueChoiceLayoutPhase6};

    /* JADX INFO: renamed from: i, reason: collision with other field name */
    public static final byte[] galoshDialogueChoiceLayoutPhase0 = {5, 1, 1, 1, 1, 1};
    public static final short[] galoshDialogueTextIdsPhase0 = {127, 128, 129, 130, 131, 132, 133, 134, 153, 154};

    /* JADX INFO: renamed from: j, reason: collision with other field name */
    public static final byte[] galoshDialogueChoiceLayoutPhase1 = {1};
    public static final short[] galoshDialogueTextIdsPhase1 = {155, 156, 157};

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    public static final byte[][] galoshDialogueChoiceLayoutsByPhase = {galoshDialogueChoiceLayoutPhase0, galoshDialogueChoiceLayoutPhase1};

    /* JADX INFO: renamed from: k, reason: collision with other field name */
    public static final byte[] fenceDialogueChoiceLayoutPhase0 = {1, 1, 2, 1, 1};
    public static final short[] fenceDialogueTextIdsPhase0 = {135, 136, 137, 138, 139, 140, 141, 142};

    /* JADX INFO: renamed from: l, reason: collision with other field name */
    public static final byte[] fenceDialogueChoiceLayoutPhase1 = new byte[0];
    public static final short[] fenceDialogueTextIdsPhase1 = {143};

    /* JADX INFO: renamed from: c, reason: collision with other field name */
    public static final byte[][] fenceDialogueChoiceLayoutsByPhase = {fenceDialogueChoiceLayoutPhase0, fenceDialogueChoiceLayoutPhase1};

    /* JADX INFO: renamed from: m, reason: collision with other field name */
    public static final byte[] wonkDialogueChoiceLayoutPhase0 = {1, 1, 1, 1};
    public static final short[] wonkDialogueTextIdsPhase0 = {144, 145, 146, 147, 148, 149, 150, 151, 152};

    /* JADX INFO: renamed from: d, reason: collision with other field name */
    public static final byte[][] wonkDialogueChoiceLayoutsByPhase = {wonkDialogueChoiceLayoutPhase0};

    /* JADX INFO: renamed from: n, reason: collision with other field name */
    public static final byte[] whistlerDialogueChoiceLayoutPhase0 = {1, 2, 1, 1};
    public static final short[] whistlerDialogueTextIdsPhase0 = {158, 159, 160, 161, 162, 163, 164};

    /* JADX INFO: renamed from: e, reason: collision with other field name */
    public static final byte[][] whistlerDialogueChoiceLayoutsByPhase = {whistlerDialogueChoiceLayoutPhase0};

    /* JADX INFO: renamed from: o, reason: collision with other field name */
    public static final byte[] cowardDialogueChoiceLayoutPhase0 = {1, 1};
    public static final short[] cowardDialogueTextIdsPhase0 = {165, 166, 167, 168};

    /* JADX INFO: renamed from: f, reason: collision with other field name */
    public static final byte[][] cowardDialogueChoiceLayoutsByPhase = {cowardDialogueChoiceLayoutPhase0};

    /* JADX INFO: renamed from: p, reason: collision with other field name */
    public static final byte[] moleDialogueChoiceLayoutPhase0 = {3, 4, 1, 1, 1, 1, 1, 1};
    public static final short[] moleDialogueTextIdsPhase0 = {169, 170, 171, 172, 173, 174, 175, 176, 177, 178, -1, 179, 180, 181};

    /* JADX INFO: renamed from: g, reason: collision with other field name */
    public static final byte[][] moleDialogueChoiceLayoutsByPhase = {moleDialogueChoiceLayoutPhase0};

    /* JADX INFO: renamed from: q, reason: collision with other field name */
    public static final byte[] muzzleDialogueChoiceLayoutPhase0 = {3, 1, 1, 1};
    public static final short[] muzzleDialogueTextIdsPhase0 = {182, 183, 184, 185, 186, 187};

    /* JADX INFO: renamed from: r, reason: collision with other field name */
    public static final byte[] muzzleDialogueChoiceLayoutPhase1 = {1};
    public static final short[] muzzleDialogueTextIdsPhase1 = {188, 189, 190};

    /* JADX INFO: renamed from: s, reason: collision with other field name */
    public static final byte[] muzzleDialogueChoiceLayoutPhase2 = new byte[0];
    public static final short[] muzzleDialogueTextIdsPhase2 = {191};

    /* JADX INFO: renamed from: t, reason: collision with other field name */
    public static final byte[] muzzleDialogueChoiceLayoutPhase3 = new byte[0];
    public static final short[] muzzleDialogueTextIdsPhase3 = {192};

    /* JADX INFO: renamed from: h, reason: collision with other field name */
    public static final byte[][] muzzleDialogueChoiceLayoutsByPhase = {muzzleDialogueChoiceLayoutPhase0, muzzleDialogueChoiceLayoutPhase1, muzzleDialogueChoiceLayoutPhase2, muzzleDialogueChoiceLayoutPhase3};

    /* JADX INFO: renamed from: u, reason: collision with other field name */
    public static final byte[] parentDialogueChoiceLayoutPhase0 = {1, 1, 3, 1, 1, 1};
    public static final short[] parentDialogueTextIdsPhase0 = {193, 194, 195, 196, 197, 198, 199, 200, 201, 202, 203};

    /* JADX INFO: renamed from: v, reason: collision with other field name */
    public static final byte[] parentDialogueChoiceLayoutPhase1 = {2, 1, 1};
    public static final short[] parentDialogueTextIdsPhase1 = {204, 205, 206, 207};

    /* JADX INFO: renamed from: w, reason: collision with other field name */
    public static final byte[] parentDialogueChoiceLayoutPhase2 = {3, 1, 1, 1};
    public static final short[] parentDialogueTextIdsPhase2 = {208, 209, 210, 211, 212, 394};

    /* JADX INFO: renamed from: x, reason: collision with other field name */
    public static final byte[] parentDialogueChoiceLayoutPhase3 = new byte[0];
    public static final short[] parentDialogueTextIdsPhase3 = {213};

    /* JADX INFO: renamed from: y, reason: collision with other field name */
    public static final byte[] parentDialogueChoiceLayoutPhase4 = {1, 1};
    public static final short[] parentDialogueTextIdsPhase4 = {214, 215, 216, 217};

    /* JADX INFO: renamed from: i, reason: collision with other field name */
    public static final byte[][] parentDialogueChoiceLayoutsByPhase = {parentDialogueChoiceLayoutPhase0, parentDialogueChoiceLayoutPhase1, parentDialogueChoiceLayoutPhase2, parentDialogueChoiceLayoutPhase3, parentDialogueChoiceLayoutPhase4};

    /* JADX INFO: renamed from: z, reason: collision with other field name */
    public static final byte[] capDialogueChoiceLayoutPhase0 = {1, 1, 1};
    public static final short[] capDialogueTextIdsPhase0 = {218, 219, 220, 221, 222, 223};

    /* JADX INFO: renamed from: j, reason: collision with other field name */
    public static final byte[][] capDialogueChoiceLayoutsByPhase = {capDialogueChoiceLayoutPhase0};

    /* JADX INFO: renamed from: A, reason: collision with other field name */
    public static final byte[] manikovskiyDialogueChoiceLayoutPhase0 = {2, 1, 1};
    public static final short[] manikovskiyDialogueTextIdsPhase0 = {224, 225, -1, 226, 227};

    /* JADX INFO: renamed from: k, reason: collision with other field name */
    public static final byte[][] manikovskiyDialogueChoiceLayoutsByPhase = {manikovskiyDialogueChoiceLayoutPhase0};

    /* JADX INFO: renamed from: B, reason: collision with other field name */
    public static final byte[] gutalinDialogueChoiceLayoutPhase0 = {2, 1, 1};
    public static final short[] gutalinDialogueTextIdsPhase0 = {228, 229, 230, 231, 232};

    /* JADX INFO: renamed from: C, reason: collision with other field name */
    public static final byte[] gutalinDialogueChoiceLayoutPhase1 = new byte[0];
    public static final short[] gutalinDialogueTextIdsPhase1 = {233};

    /* JADX INFO: renamed from: l, reason: collision with other field name */
    public static final byte[][] gutalinDialogueChoiceLayoutsByPhase = {gutalinDialogueChoiceLayoutPhase0, gutalinDialogueChoiceLayoutPhase1};

    /* JADX INFO: renamed from: D, reason: collision with other field name */
    public static final byte[] belomorDialogueChoiceLayoutPhase0 = {1, 1, 1, 2, 1, 1};
    public static final short[] belomorDialogueTextIdsPhase0 = {234, 235, 236, 237, 238, 239, 240, 241, -1, 242, -1};

    /* JADX INFO: renamed from: E, reason: collision with other field name */
    public static final byte[] belomorDialogueChoiceLayoutPhase1 = new byte[0];
    public static final short[] belomorDialogueTextIdsPhase1 = {248};

    /* JADX INFO: renamed from: F, reason: collision with other field name */
    public static final byte[] belomorDialogueChoiceLayoutPhase2 = {1, 1};
    public static final short[] belomorDialogueTextIdsPhase2 = {243, 244, 245, 246};

    /* JADX INFO: renamed from: G, reason: collision with other field name */
    public static final byte[] belomorDialogueChoiceLayoutPhase3 = new byte[0];
    public static final short[] belomorDialogueTextIdsPhase3 = {247};

    /* JADX INFO: renamed from: m, reason: collision with other field name */
    public static final byte[][] belomorDialogueChoiceLayoutsByPhase = {belomorDialogueChoiceLayoutPhase0, belomorDialogueChoiceLayoutPhase1, belomorDialogueChoiceLayoutPhase2, belomorDialogueChoiceLayoutPhase3};

    /* JADX INFO: renamed from: H, reason: collision with other field name */
    public static final byte[] hoseDialogueChoiceLayoutPhase0 = {1, 2, 1, 1};
    public static final short[] hoseDialogueTextIdsPhase0 = {249, 250, 251, 252, 253, 254, 255};

    /* JADX INFO: renamed from: I, reason: collision with other field name */
    public static final byte[] hoseDialogueChoiceLayoutPhase1 = {1};
    public static final short[] hoseDialogueTextIdsPhase1 = {256, 257};

    /* JADX INFO: renamed from: J, reason: collision with other field name */
    public static final byte[] hoseDialogueChoiceLayoutPhase2 = {1};
    public static final short[] hoseDialogueTextIdsPhase2 = {258, 259, 260};

    /* JADX INFO: renamed from: n, reason: collision with other field name */
    public static final byte[][] hoseDialogueChoiceLayoutsByPhase = {hoseDialogueChoiceLayoutPhase0, hoseDialogueChoiceLayoutPhase1, hoseDialogueChoiceLayoutPhase2};

    /* JADX INFO: renamed from: K, reason: collision with other field name */
    public static final byte[] kainazovskiyDialogueChoiceLayoutPhase0 = {1, 2, 1, 1, 1, 1, 1};
    public static final short[] kainazovskiyDialogueTextIdsPhase0 = {261, 262, 263, 264, -1, 265, 266, 267, 268, 269, 270, 271};

    /* JADX INFO: renamed from: L, reason: collision with other field name */
    public static final byte[] kainazovskiyDialogueChoiceLayoutPhase1 = {1, 1};
    public static final short[] kainazovskiyDialogueTextIdsPhase1 = {272, 273, 274, 275};

    /* JADX INFO: renamed from: M, reason: collision with other field name */
    public static final byte[] kainazovskiyDialogueChoiceLayoutPhase2 = {1};
    public static final short[] kainazovskiyDialogueTextIdsPhase2 = {289, 290};

    /* JADX INFO: renamed from: o, reason: collision with other field name */
    public static final byte[][] kainazovskiyDialogueChoiceLayoutsByPhase = {kainazovskiyDialogueChoiceLayoutPhase0, kainazovskiyDialogueChoiceLayoutPhase1, kainazovskiyDialogueChoiceLayoutPhase2};

    /* JADX INFO: renamed from: r, reason: collision with other field name */
    public static byte koboldDialoguePhase = 1;

    /* JADX INFO: renamed from: N, reason: collision with other field name */
    public static final byte[] koboldDialogueChoiceLayoutPhase0 = {1, 1};
    public static final short[] koboldDialogueTextIdsPhase0 = {276, 277, 278, 279};

    /* JADX INFO: renamed from: O, reason: collision with other field name */
    public static final byte[] koboldDialogueChoiceLayoutPhase1 = {1, 1, 1, 1};
    public static final short[] koboldDialogueTextIdsPhase1 = {280, 281, 282, 283, 284, 285, 286, 287};

    /* JADX INFO: renamed from: P, reason: collision with other field name */
    public static final byte[] koboldDialogueChoiceLayoutPhase2 = new byte[0];
    public static final short[] koboldDialogueTextIdsPhase2 = {288};

    /* JADX INFO: renamed from: p, reason: collision with other field name */
    public static final byte[][] koboldDialogueChoiceLayoutsByPhase = {koboldDialogueChoiceLayoutPhase0, koboldDialogueChoiceLayoutPhase1, koboldDialogueChoiceLayoutPhase2};

    /* JADX INFO: renamed from: s, reason: collision with other field name */
    public static byte ghostDialoguePhase = 0;

    /* JADX INFO: renamed from: Q, reason: collision with other field name */
    public static final byte[] ghostDialogueChoiceLayoutPhase0 = {1, 1, 1, 1, 1};
    public static final short[] ghostDialogueTextIdsPhase0 = {291, 292, 293, 294, 295, 296, 297, 298, 299, 300};

    /* JADX INFO: renamed from: q, reason: collision with other field name */
    public static final byte[][] ghostDialogueChoiceLayoutsByPhase = {ghostDialogueChoiceLayoutPhase0};

    /* JADX INFO: renamed from: t, reason: collision with other field name */
    public static byte radioDialoguePhase = 0;

    /* JADX INFO: renamed from: R, reason: collision with other field name */
    public static final byte[] radioDialogueChoiceLayoutPhase0 = {1};
    public static final short[] radioDialogueTextIdsPhase0 = {301, 302, 303};

    /* JADX INFO: renamed from: S, reason: collision with other field name */
    public static final byte[] radioDialogueChoiceLayoutPhase1 = {1, 1};
    public static final short[] radioDialogueTextIdsPhase1 = {304, 305, 306, 307, 308};

    /* JADX INFO: renamed from: r, reason: collision with other field name */
    public static final byte[][] radioDialogueChoiceLayoutsByPhase = {radioDialogueChoiceLayoutPhase0, radioDialogueChoiceLayoutPhase1};

    /* JADX INFO: renamed from: a */
    public static short maximumHealth = 100;

    /* JADX INFO: renamed from: b */
    public static short maximumCarryWeightTenths = 350;

    /* JADX INFO: renamed from: c */
    public static short currentHealth = maximumHealth;

    /* JADX INFO: renamed from: d, reason: collision with other field name */
    public static short moneyBalance = 0;
    /** Ammunition for weapon slots 0=pistol, 1=AK, 2=Groza, and 3=Enfield. */
    public static short[] weaponAmmoBySlot = new short[WeaponSlot.COUNT];

    /* JADX INFO: renamed from: u, reason: collision with other field name */
    public static byte weaponAccuracyPercent = 50;

    /* JADX INFO: renamed from: T, reason: collision with other field name */
    /** Upgrade counts in accuracy, maximum-health, carry-capacity order. */
    public static byte[] attributeUpgradeCounts = new byte[CharacterAttribute.COUNT];

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static int antiRadiationProtectionRemaining = 20000;

    /* JADX INFO: renamed from: h, reason: collision with other field name */
    public static short weaponSwitchDurationMillis = 1000;

    /* JADX INFO: renamed from: i, reason: collision with other field name */
    public static short weaponReloadDurationMillis = 1000;
    /**
     * Dialogue text pairs: index {@code 2 * dialogueTextPairIndex} is spoken
     * text; following odd entries are choice text IDs, with -1 meaning absent.
     */
    public static short[] dialogueTextIds = null;

    /* JADX INFO: renamed from: V, reason: collision with other field name */
    /**
     * Compact dialogue layout. At dialogueNodeIndex the first byte is the
     * choice count; following bytes are per-choice continuation spans.
     */
    public static byte[] dialogueChoiceLayout = null;

    private static void resetDialoguePhases() {
        parentDialoguePhase = (byte) 0;
        rustyDialoguePhase = (byte) 0;
        cowardDialoguePhase = (byte) 0;
        whistlerDialoguePhase = (byte) 0;
        wonkDialoguePhase = (byte) 0;
        fenceDialoguePhase = (byte) 0;
        galoshDialoguePhase = (byte) 0;
        hoseDialoguePhase = (byte) 0;
        radioDialoguePhase = (byte) 0;
        ghostDialoguePhase = (byte) 0;
        kainazovskiyDialoguePhase = (byte) 0;
        moleDialoguePhase = (byte) 0;
        muzzleDialoguePhase = (byte) 0;
        capDialoguePhase = (byte) 0;
        manikovskiyDialoguePhase = (byte) 0;
        gutalinDialoguePhase = (byte) 0;
        belomorDialoguePhase = (byte) 0;
        koboldDialoguePhase = (byte) 1;
    }

    /* JADX INFO: renamed from: a */
    public static void resetForNewGame() {
        short value2 = 0;
        while (true) {
            short value3 = value2;
            if (value3 >= 100) {
                break;
            }
            inventoryItemIds[value3] = -1;
            if (value3 < equippedItemIdsBySlot.length) {
                equippedItemIdsBySlot[value3] = -1;
            }
            value2 = (short) (value3 + 1);
        }
        resetDialoguePhases();
        weaponAmmoBySlot[0] = 12;
        byte scan2 = 1;
        while (true) {
            byte index3 = scan2;
            if (index3 >= weaponAmmoBySlot.length) {
                radioAvailable = false;
                playerLevel = (short) 1;
                experiencePoints = (short) 0;
                attributeUpgradeCounts = new byte[CharacterAttribute.COUNT];
                maximumHealth = (short) 100;
                currentHealth = maximumHealth;
                maximumCarryWeightTenths = (short) 350;
                currentCarryWeightTenths = (short) 0;
                moneyBalance = (short) 0;
                weaponAccuracyPercent = (byte) 50;
                anomalyDefensePercent = (byte) 0;
                radiationDefensePercent = (byte) 0;
                bulletDefensePercent = (byte) 0;
                gaveFirstAidToWhistler = false;
                choseToKillManikovskiy = false;
                maximumCarryWeightTenths = (short) 350;
                inventoryItemIds = new short[100];
                equippedItemIdsBySlot = new short[]{-1, -1, -1, -1, -1, -1, -1};
                questItemIds = new short[]{-1, -1, -1, -1, -1};
                inventoryItemCount = (short) 0;
                addInventoryItem(ItemId.FORT_12_PISTOL);
                activateInventoryItem(ItemId.FORT_12_PISTOL);
                return;
            }
            weaponAmmoBySlot[index3] = 0;
            scan2 = (byte) (index3 + 1);
        }
    }

    public static void clearInteractionIndicator() {
        Hud.interactionLockVisible = false;
    }

    /* JADX INFO: renamed from: a */
    public static void upgradeAttribute(byte attributeIndex) {
        if (attributeUpgradeCounts[0] + attributeUpgradeCounts[1] + attributeUpgradeCounts[2] >= playerLevel) {
            return;
        }
        switch (attributeIndex) {
            case CharacterAttribute.ACCURACY:
                weaponAccuracyPercent = (byte) (weaponAccuracyPercent + ((weaponAccuracyPercent * 10) / 100));
                break;
            case CharacterAttribute.HEALTH:
                maximumHealth = (short) (maximumHealth + 10);
                break;
            case CharacterAttribute.ENDURANCE:
                maximumCarryWeightTenths = (short) (maximumCarryWeightTenths + 50);
                break;
        }
        byte[] upgradeCounts = attributeUpgradeCounts;
        upgradeCounts[attributeIndex] = (byte) (upgradeCounts[attributeIndex] + 1);
    }

    /** Returns the item's tenths-scaled contribution to carried weight. */
    public static short itemWeightTenths(ItemType itemType) {
        if (itemType == null) {
            return 0;
        }
        switch (itemType) {
            case FIELD_FIRST_AID_KIT: return 5;
            case MILITARY_FIRST_AID_KIT: return 10;
            case ANTI_RADIATION_COMPLEX: return 3;
            case UNRESOLVED_104: return 4;
            case UNRESOLVED_105: return 12;
            case UNRESOLVED_106: return 3;
            case AKS_74U_MAGAZINE: return 3;
            case GROZA_OC_14_MAGAZINE: return 4;
            case ENFIELD_L85S_MAGAZINE: return 3;
            case LEATHER_JACKET: return 30;
            case CHAIN_ARMOR_JACKET: return 45;
            case MERCENARY_OVERALLS: return 70;
            case SEVA_FLAK_JACKET: return 50;
            case STALKER_OVERALLS: return 110;
            case ECOLOGIST_SSP_99: return 80;
            case FORT_12_PISTOL: return 10;
            case AK_47: return 36;
            case GROZA_OC_14: return 25;
            case ENFIELD_L85S: return 50;
            case JELLYFISH:
            case FIREBALL:
            case CRYSTAL:
            case FLASH:
            case BATTERY:
            case HOLLOW:
                return 5;
            case MOONLIGHT: return 0;
            default: return 0;
        }
    }

    /** Raw serialized-ID boundary retained for save-format compatibility. */
    public static short itemWeightTenths(short rawItemType) {
        return itemWeightTenths(ItemType.fromRawIdOrNull(rawItemType));
    }

    /** Returns an item's buy price; trading derives sell price by halving it. */
    public static short itemPrice(ItemType itemType) {
        if (itemType == null) {
            return 0;
        }
        switch (itemType) {
            case FIELD_FIRST_AID_KIT: return 100;
            case MILITARY_FIRST_AID_KIT: return 250;
            case ANTI_RADIATION_COMPLEX: return 250;
            case UNRESOLVED_104: return 50;
            case UNRESOLVED_105: return 350;
            case UNRESOLVED_106: return 0;
            case AKS_74U_MAGAZINE: return 60;
            case GROZA_OC_14_MAGAZINE: return 50;
            case ENFIELD_L85S_MAGAZINE: return 140;
            case LEATHER_JACKET: return leatherJacketStats.price();
            case CHAIN_ARMOR_JACKET: return chainArmorJacketStats.price();
            case MERCENARY_OVERALLS: return mercenaryOverallsStats.price();
            case SEVA_FLAK_JACKET: return sevaFlakJacketStats.price();
            case STALKER_OVERALLS: return stalkerOverallsStats.price();
            case ECOLOGIST_SSP_99: return ecologistSsp99Stats.price();
            case FORT_12_PISTOL: return 0;
            case AK_47: return 1500;
            case GROZA_OC_14: return 1000;
            case ENFIELD_L85S: return 2000;
            case JELLYFISH: return 400;
            case FIREBALL: return 500;
            case CRYSTAL: return 750;
            case FLASH: return 450;
            case MOONLIGHT: return 600;
            case BATTERY: return 800;
            case HOLLOW: return 500;
            default: return 0;
        }
    }

    /** Raw serialized-ID boundary retained for save-format compatibility. */
    public static short itemPrice(short rawItemType) {
        return itemPrice(ItemType.fromRawIdOrNull(rawItemType));
    }

    private static void resolveHostileAttack() {
        if (!World.enemyDamageWindowActive || World.activeEnemyIndex == -1 || World.endingCutsceneSecondPhase || damageAppliedForCurrentEnemyAction) {
            return;
        }
        byte enemyIndex = 0;
        boolean attackHits = false;
        switch (CharacterModelFactory.enemyWeaponTypeBySlot[World.activeEnemyIndex]) {
            case WeaponSlot.PISTOL:
                enemyIndex = 3;
                attackHits = PlatformUtil.randomInt(100) <= 60;
                break;
            case WeaponSlot.AK_47:
                enemyIndex = 7;
                attackHits = PlatformUtil.randomInt(100) <= 40;
                break;
            case WeaponSlot.GROZA_OC_14:
                enemyIndex = 9;
                attackHits = PlatformUtil.randomInt(100) <= 50;
                break;
            case WeaponSlot.ENFIELD_L85S:
                enemyIndex = 15;
                attackHits = PlatformUtil.randomInt(100) <= 60;
                break;
        }
        if (attackHits) {
            applyDamage(enemyIndex - ((enemyIndex * bulletDefensePercent) / 100));
        }
    }

    /* JADX INFO: renamed from: c */
    public static void update() {
        handleGameplayInput();
        if (Hud.mapTravelCompletePending) {
            Hud.mapTravelCompletePending = false;
            ResourceManager.saveGame();
            World.setWorldMode(WorldModeCode.UNINITIALIZED);
        }
        if (World.openingNarrativePending && Hud.openingNarrativeFinished) {
            Hud.openingNarrativeFinished = false;
            World.openingNarrativePending = false;
            World.setWorldMode((short) 2);
        }
        if (weaponReloadAnimationActive && World.simulationTimeMillis - ((long) weaponReloadStartedAtWorldMillis) >= weaponReloadDurationMillis / 2 && !weaponTransitionSoundPlayed) {
            AudioManager.play(SoundId.WEAPON_RELOAD);
            weaponTransitionSoundPlayed = true;
        }
        if (weaponSwitchAnimationActive && World.simulationTimeMillis - ((long) weaponSwitchStartedAtWorldMillis) >= weaponSwitchDurationMillis / 2 && !weaponTransitionSoundPlayed) {
            AudioManager.play(SoundId.WEAPON_SWITCH);
            weaponTransitionSoundPlayed = true;
        }
        if (World.worldMode != World.WorldMode.PLAYING) {
            return;
        }
        updatePlayerLevelFromExperience();
        hostileTargetInCrosshair = World.acquireEnemyAim();
        resolveHostileAttack();
    }

    public static void selectWeaponSlot(byte weaponSlot) {
        if (weaponReloadAnimationActive) {
            return;
        }
        weaponSwitchAnimationActive = true;
        weaponSwitchStartedAtWorldMillis = (int) World.simulationTimeMillis;
        previousWeaponSlot = currentWeaponSlot;
        currentWeaponSlot = weaponSlot;
        weaponTransitionSoundPlayed = false;
        if (weaponZoomActive) {
            weaponZoomActive = false;
            World.activeCamera.setPerspective(50.0f, ((float) MainMenuScreen.logicalWidth) / MainMenuScreen.logicalHeight, 0.1f, 10000.0f);
        }
    }

    private static void togglePistolAndLongGun() {
        activateInventoryItem(currentWeaponSlot == 0 ? equippedItemIdsBySlot[EquipmentSlot.RIFLE] : ItemId.FORT_12_PISTOL);
        if (weaponZoomActive) {
            weaponZoomActive = false;
            World.activeCamera.setPerspective(50.0f, ((float) MainMenuScreen.logicalWidth) / MainMenuScreen.logicalHeight, 0.1f, 10000.0f);
        }
    }

    private static void reloadWeapon(byte weaponSlot) {
        if (weaponSlot == 0 || weaponSwitchAnimationActive) {
            return;
        }
        weaponZoomActive = false;
        switch (weaponSlot) {
            case WeaponSlot.AK_47:
                if (!hasInventoryItem(ItemId.AKS_74U_MAGAZINE)) {
                    return;
                } else {
                    activateInventoryItem(ItemId.AKS_74U_MAGAZINE);
                }
                break;
            case WeaponSlot.GROZA_OC_14:
                if (!hasInventoryItem(ItemId.GROZA_OC_14_MAGAZINE)) {
                    return;
                } else {
                    activateInventoryItem(ItemId.GROZA_OC_14_MAGAZINE);
                }
                break;
            case WeaponSlot.ENFIELD_L85S:
                if (!hasInventoryItem(ItemId.ENFIELD_L85S_MAGAZINE)) {
                    return;
                } else {
                    activateInventoryItem(ItemId.ENFIELD_L85S_MAGAZINE);
                }
                break;
        }
        weaponTransitionSoundPlayed = false;
        weaponReloadAnimationActive = true;
        weaponReloadStartedAtWorldMillis = (int) World.simulationTimeMillis;
    }

    private static boolean tryApplyItemWeightDelta(short itemId) {
        short previousWeight = currentCarryWeightTenths;
        byte direction = (byte) PlatformUtil.signum(itemId);
        switch (PlatformUtil.absInt((int) itemId)) {
            case ItemId.FIELD_FIRST_AID_KIT:
                currentCarryWeightTenths = (short) (currentCarryWeightTenths + (5 * direction));
                break;
            case ItemId.MILITARY_FIRST_AID_KIT:
                currentCarryWeightTenths = (short) (currentCarryWeightTenths + (10 * direction));
                break;
            case ItemId.ANTI_RADIATION_COMPLEX:
                currentCarryWeightTenths = (short) (currentCarryWeightTenths + (3 * direction));
                break;
            case ItemId.UNRESOLVED_104:
                currentCarryWeightTenths = (short) (currentCarryWeightTenths + (4 * direction));
                break;
            case ItemId.UNRESOLVED_105:
                currentCarryWeightTenths = (short) (currentCarryWeightTenths + (12 * direction));
                break;
            case ItemId.UNRESOLVED_106:
                currentCarryWeightTenths = (short) (currentCarryWeightTenths + (3 * direction));
                break;
            case ItemId.AKS_74U_MAGAZINE:
                currentCarryWeightTenths = (short) (currentCarryWeightTenths + (3 * direction));
                break;
            case ItemId.GROZA_OC_14_MAGAZINE:
                currentCarryWeightTenths = (short) (currentCarryWeightTenths + (4 * direction));
                break;
            case ItemId.ENFIELD_L85S_MAGAZINE:
                currentCarryWeightTenths = (short) (currentCarryWeightTenths + (3 * direction));
                break;
            case ItemId.LEATHER_JACKET:
                currentCarryWeightTenths = (short) (currentCarryWeightTenths + (30 * direction));
                break;
            case ItemId.CHAIN_ARMOR_JACKET:
                currentCarryWeightTenths = (short) (currentCarryWeightTenths + (45 * direction));
                break;
            case ItemId.MERCENARY_OVERALLS:
                currentCarryWeightTenths = (short) (currentCarryWeightTenths + (70 * direction));
                break;
            case ItemId.SEVA_FLAK_JACKET:
                currentCarryWeightTenths = (short) (currentCarryWeightTenths + (50 * direction));
                break;
            case ItemId.STALKER_OVERALLS:
                currentCarryWeightTenths = (short) (currentCarryWeightTenths + (110 * direction));
                break;
            case ItemId.ECOLOGIST_SSP_99:
                currentCarryWeightTenths = (short) (currentCarryWeightTenths + (80 * direction));
                break;
            case ItemId.FORT_12_PISTOL:
                currentCarryWeightTenths = (short) (currentCarryWeightTenths + (10 * direction));
                break;
            case ItemId.AK_47:
                currentCarryWeightTenths = (short) (currentCarryWeightTenths + (36 * direction));
                break;
            case ItemId.GROZA_OC_14:
                currentCarryWeightTenths = (short) (currentCarryWeightTenths + (25 * direction));
                break;
            case ItemId.ENFIELD_L85S:
                currentCarryWeightTenths = (short) (currentCarryWeightTenths + (50 * direction));
                break;
            case ItemId.JELLYFISH:
                currentCarryWeightTenths = (short) (currentCarryWeightTenths + (5 * direction));
                break;
            case ItemId.FIREBALL:
                currentCarryWeightTenths = (short) (currentCarryWeightTenths + (5 * direction));
                break;
            case ItemId.CRYSTAL:
                currentCarryWeightTenths = (short) (currentCarryWeightTenths + (5 * direction));
                break;
            case ItemId.FLASH:
                currentCarryWeightTenths = (short) (currentCarryWeightTenths + (5 * direction));
                break;
            case ItemId.MOONLIGHT:
                currentCarryWeightTenths = (short) (currentCarryWeightTenths + (0 * direction));
                break;
            case ItemId.BATTERY:
                currentCarryWeightTenths = (short) (currentCarryWeightTenths + (5 * direction));
                break;
            case ItemId.HOLLOW:
                currentCarryWeightTenths = (short) (currentCarryWeightTenths + (5 * direction));
                break;
        }
        if (currentCarryWeightTenths <= maximumCarryWeightTenths) {
            return true;
        }
        currentCarryWeightTenths = previousWeight;
        return false;
    }

    private static boolean tryApplyTradeMoneyDelta(short itemId) {
        short previousBalance = moneyBalance;
        short marginPercent = PlatformUtil.signum(itemId) > 0 ? TradeRules.SELL_PERCENT : TradeRules.BUY_PERCENT;
        switch (PlatformUtil.absInt((int) itemId)) {
            // The retail tableswitch contains two explicit no-op selectors.
            // Preserve them separately from the default edge even though all
            // three paths leave moneyBalance untouched.
            case 50:
            case ItemId.MAP_UNLOCK:
                break;
            case ItemId.FIELD_FIRST_AID_KIT:
                moneyBalance = (short) (moneyBalance + ((100 * marginPercent) / TradeRules.PERCENT_SCALE));
                break;
            case ItemId.MILITARY_FIRST_AID_KIT:
                moneyBalance = (short) (moneyBalance + ((250 * marginPercent) / TradeRules.PERCENT_SCALE));
                break;
            case ItemId.ANTI_RADIATION_COMPLEX:
                moneyBalance = (short) (moneyBalance + ((250 * marginPercent) / TradeRules.PERCENT_SCALE));
                break;
            case ItemId.UNRESOLVED_104:
                moneyBalance = (short) (moneyBalance + ((50 * marginPercent) / TradeRules.PERCENT_SCALE));
                break;
            case ItemId.UNRESOLVED_105:
                moneyBalance = (short) (moneyBalance + ((350 * marginPercent) / TradeRules.PERCENT_SCALE));
                break;
            case ItemId.UNRESOLVED_106:
                moneyBalance = (short) (moneyBalance + ((0 * marginPercent) / TradeRules.PERCENT_SCALE));
                break;
            case ItemId.AKS_74U_MAGAZINE:
                moneyBalance = (short) (moneyBalance + ((60 * marginPercent) / TradeRules.PERCENT_SCALE));
                break;
            case ItemId.GROZA_OC_14_MAGAZINE:
                moneyBalance = (short) (moneyBalance + ((50 * marginPercent) / TradeRules.PERCENT_SCALE));
                break;
            case ItemId.ENFIELD_L85S_MAGAZINE:
                moneyBalance = (short) (moneyBalance + ((140 * marginPercent) / TradeRules.PERCENT_SCALE));
                break;
            case ItemId.LEATHER_JACKET:
                moneyBalance = (short) (moneyBalance + ((leatherJacketStats.price() * marginPercent) / TradeRules.PERCENT_SCALE));
                break;
            case ItemId.CHAIN_ARMOR_JACKET:
                moneyBalance = (short) (moneyBalance + ((chainArmorJacketStats.price() * marginPercent) / TradeRules.PERCENT_SCALE));
                break;
            case ItemId.MERCENARY_OVERALLS:
                moneyBalance = (short) (moneyBalance + ((mercenaryOverallsStats.price() * marginPercent) / TradeRules.PERCENT_SCALE));
                break;
            case ItemId.SEVA_FLAK_JACKET:
                moneyBalance = (short) (moneyBalance + ((sevaFlakJacketStats.price() * marginPercent) / TradeRules.PERCENT_SCALE));
                break;
            case ItemId.STALKER_OVERALLS:
                moneyBalance = (short) (moneyBalance + ((stalkerOverallsStats.price() * marginPercent) / TradeRules.PERCENT_SCALE));
                break;
            case ItemId.ECOLOGIST_SSP_99:
                moneyBalance = (short) (moneyBalance + ((ecologistSsp99Stats.price() * marginPercent) / TradeRules.PERCENT_SCALE));
                break;
            case ItemId.FORT_12_PISTOL:
                moneyBalance = (short) (moneyBalance + ((0 * marginPercent) / TradeRules.PERCENT_SCALE));
                break;
            case ItemId.AK_47:
                moneyBalance = (short) (moneyBalance + ((1500 * marginPercent) / TradeRules.PERCENT_SCALE));
                break;
            case ItemId.GROZA_OC_14:
                moneyBalance = (short) (moneyBalance + ((1000 * marginPercent) / TradeRules.PERCENT_SCALE));
                break;
            case ItemId.ENFIELD_L85S:
                moneyBalance = (short) (moneyBalance + ((2000 * marginPercent) / TradeRules.PERCENT_SCALE));
                break;
            case ItemId.JELLYFISH:
                moneyBalance = (short) (moneyBalance + ((400 * marginPercent) / TradeRules.PERCENT_SCALE));
                break;
            case ItemId.FIREBALL:
                moneyBalance = (short) (moneyBalance + ((500 * marginPercent) / TradeRules.PERCENT_SCALE));
                break;
            case ItemId.CRYSTAL:
                moneyBalance = (short) (moneyBalance + ((750 * marginPercent) / TradeRules.PERCENT_SCALE));
                break;
            case ItemId.FLASH:
                moneyBalance = (short) (moneyBalance + ((450 * marginPercent) / TradeRules.PERCENT_SCALE));
                break;
            case ItemId.MOONLIGHT:
                moneyBalance = (short) (moneyBalance + ((600 * marginPercent) / TradeRules.PERCENT_SCALE));
                break;
            case ItemId.BATTERY:
                moneyBalance = (short) (moneyBalance + ((800 * marginPercent) / TradeRules.PERCENT_SCALE));
                break;
            case ItemId.HOLLOW:
                moneyBalance = (short) (moneyBalance + ((500 * marginPercent) / TradeRules.PERCENT_SCALE));
                break;
        }
        if (marginPercent >= 0 || moneyBalance >= 0) {
            return true;
        }
        moneyBalance = previousBalance;
        return false;
    }

    private static void clearEquippedItemSlot(short itemId) {
        byte scan2 = 0;
        while (true) {
            byte slotIndex = scan2;
            if (slotIndex >= EquipmentSlot.COUNT) {
                return;
            }
            if (equippedItemIdsBySlot[slotIndex] == itemId) {
                equippedItemIdsBySlot[slotIndex] = -1;
            }
            scan2 = (byte) (slotIndex + 1);
        }
    }

    private static void assignEquippedItemSlot(short itemId) {
        if (itemId <= ItemId.ENFIELD_L85S) {
            switch (itemId) {
                case ItemId.LEATHER_JACKET:
                case ItemId.CHAIN_ARMOR_JACKET:
                case ItemId.MERCENARY_OVERALLS:
                case ItemId.SEVA_FLAK_JACKET:
                case ItemId.STALKER_OVERALLS:
                case ItemId.ECOLOGIST_SSP_99:
                    equippedItemIdsBySlot[EquipmentSlot.ARMOR] = itemId;
                    break;
                case ItemId.FORT_12_PISTOL:
                    equippedItemIdsBySlot[EquipmentSlot.PISTOL] = itemId;
                    break;
                case ItemId.AK_47:
                case ItemId.GROZA_OC_14:
                case ItemId.ENFIELD_L85S:
                    equippedItemIdsBySlot[EquipmentSlot.RIFLE] = itemId;
                    break;
            }
            return;
        }
        if (itemId < ItemId.JELLYFISH || itemId > ItemId.ARTIFACT_LAST) {
            return;
        }
        byte scan2 = EquipmentSlot.ARTIFACT_FIRST;
        while (true) {
            byte artifactSlot = scan2;
            if (artifactSlot >= EquipmentSlot.COUNT) {
                return;
            }
            if (equippedItemIdsBySlot[artifactSlot] == -1) {
                equippedItemIdsBySlot[artifactSlot] = itemId;
                return;
            }
            scan2 = (byte) (artifactSlot + 1);
        }
    }

    public static boolean isItemEquipped(short itemId) {
        return World.containsItemId(itemId, equippedItemIdsBySlot);
    }

    /* JADX INFO: renamed from: a, reason: collision with other method in class */
    public static void addInventoryItem(short itemId) {
        if (itemId == 0 || itemId == ItemId.UNRESOLVED_106) {
            return;
        }
        if (itemId == ItemId.RADIO) {
            radioAvailable = true;
            return;
        }
        if (itemId < ItemId.QUEST_ITEM_127 || itemId > ItemId.QUEST_ITEM_129) {
            if (tryApplyItemWeightDelta(itemId)) {
                if (itemId >= ItemId.AK_47 && itemId <= ItemId.ENFIELD_L85S) {
                    switch (itemId) {
                        case ItemId.AK_47:
                            addInventoryItem(ItemId.AKS_74U_MAGAZINE);
                            activateInventoryItem(ItemId.AKS_74U_MAGAZINE);
                            break;
                        case ItemId.GROZA_OC_14:
                            addInventoryItem(ItemId.GROZA_OC_14_MAGAZINE);
                            activateInventoryItem(ItemId.GROZA_OC_14_MAGAZINE);
                            break;
                        case ItemId.ENFIELD_L85S:
                            addInventoryItem(ItemId.ENFIELD_L85S_MAGAZINE);
                            activateInventoryItem(ItemId.ENFIELD_L85S_MAGAZINE);
                            break;
                    }
                }
                inventoryItemIds[inventoryItemCount] = itemId;
                inventoryItemCount = (short) (inventoryItemCount + 1);
                if ((itemId < ItemId.MONEY_100 || itemId > ItemId.MONEY_75) && itemId != ItemId.MAP_UNLOCK) {
                    return;
                }
                activateInventoryItem(itemId);
                return;
            }
            return;
        }
        byte scan2 = 0;
        while (true) {
            byte slotIndex = scan2;
            if (slotIndex >= questItemIds.length) {
                return;
            }
            if (questItemIds[slotIndex] == -1) {
                questItemIds[slotIndex] = itemId;
                return;
            }
            scan2 = (byte) (slotIndex + 1);
        }
    }

    private static void applyArmorStats(ArmorStats armorStats, int direction) {
        adjustArmorProtectionStats(
                armorStats.bulletDefensePercent(),
                armorStats.radiationDefensePercent(),
                armorStats.anomalyDefensePercent(),
                direction);
    }

    private static void adjustArmorProtectionStats(short bulletDelta, short radiationDelta, short anomalyDelta, int direction) {
        bulletDefensePercent = (byte) Math.max(0, bulletDefensePercent + (bulletDelta * direction));
        radiationDefensePercent = (byte) Math.max(0, radiationDefensePercent + (radiationDelta * direction));
        anomalyDefensePercent = (byte) Math.max(0, anomalyDefensePercent + (anomalyDelta * direction));
    }

    /* JADX INFO: renamed from: b, reason: collision with other method in class */
    public static void activateInventoryItem(short itemId) {
        assignEquippedItemSlot(itemId);
        switch (itemId) {
            case ItemId.MAP_UNLOCK:
                if (World.currentLocationId != 10) {
                    mapAvailable = true;
                    removeInventoryItem(itemId);
                } else {
                    radioAvailable = true;
                    removeInventoryItem(itemId);
                }
                break;
            case ItemId.FIELD_FIRST_AID_KIT:
                currentHealth = (short) Math.min(currentHealth + 25, (int) maximumHealth);
                removeInventoryItem(itemId);
                break;
            case ItemId.MILITARY_FIRST_AID_KIT:
                currentHealth = (short) Math.min(currentHealth + 75, (int) maximumHealth);
                removeInventoryItem(itemId);
                break;
            case ItemId.ANTI_RADIATION_COMPLEX:
                antiRadiationProtectionActive = true;
                removeInventoryItem(itemId);
                break;
            case ItemId.AKS_74U_MAGAZINE:
                if (hasInventoryItem(ItemId.AK_47)) {
                    weaponAmmoBySlot[1] = 30;
                    removeInventoryItem(itemId);
                }
                break;
            case ItemId.GROZA_OC_14_MAGAZINE:
                if (hasInventoryItem(ItemId.GROZA_OC_14)) {
                    weaponAmmoBySlot[2] = 20;
                    removeInventoryItem(itemId);
                }
                break;
            case ItemId.ENFIELD_L85S_MAGAZINE:
                if (hasInventoryItem(ItemId.ENFIELD_L85S)) {
                    weaponAmmoBySlot[3] = 25;
                    removeInventoryItem(itemId);
                }
                break;
            case ItemId.LEATHER_JACKET:
                applyItemStatEffects(itemId, 1);
                break;
            case ItemId.CHAIN_ARMOR_JACKET:
                applyItemStatEffects(itemId, 1);
                break;
            case ItemId.MERCENARY_OVERALLS:
                applyItemStatEffects(itemId, 1);
                break;
            case ItemId.SEVA_FLAK_JACKET:
                applyItemStatEffects(itemId, 1);
                break;
            case ItemId.STALKER_OVERALLS:
                applyItemStatEffects(itemId, 1);
                break;
            case ItemId.ECOLOGIST_SSP_99:
                applyItemStatEffects(itemId, 1);
                break;
            case ItemId.FORT_12_PISTOL:
                selectWeaponSlot((byte) (itemId - 116));
                break;
            case ItemId.AK_47:
                selectWeaponSlot((byte) (itemId - 116));
                if (hasInventoryItem(ItemId.AKS_74U_MAGAZINE)) {
                    activateInventoryItem(ItemId.AKS_74U_MAGAZINE);
                }
                break;
            case ItemId.GROZA_OC_14:
                selectWeaponSlot((byte) (itemId - 116));
                if (hasInventoryItem(ItemId.GROZA_OC_14_MAGAZINE)) {
                    activateInventoryItem(ItemId.GROZA_OC_14_MAGAZINE);
                }
                break;
            case ItemId.ENFIELD_L85S:
                selectWeaponSlot((byte) (itemId - 116));
                if (hasInventoryItem(ItemId.ENFIELD_L85S_MAGAZINE)) {
                    activateInventoryItem(ItemId.ENFIELD_L85S_MAGAZINE);
                }
                break;
            case ItemId.JELLYFISH:
                applyItemStatEffects(itemId, 1);
                break;
            case ItemId.FIREBALL:
                applyItemStatEffects(itemId, 1);
                break;
            case ItemId.CRYSTAL:
                applyItemStatEffects(itemId, 1);
                break;
            case ItemId.FLASH:
                applyItemStatEffects(itemId, 1);
                break;
            case ItemId.MOONLIGHT:
                applyItemStatEffects(itemId, 1);
                break;
            case ItemId.BATTERY:
                applyItemStatEffects(itemId, 1);
                break;
            case ItemId.HOLLOW:
                applyItemStatEffects(itemId, 1);
                break;
            case ItemId.MONEY_100:
                moneyBalance = (short) (moneyBalance + QuestReward.PICKUP_MONEY_100);
                moneyNotificationAmount = QuestReward.PICKUP_MONEY_100;
                Hud.startMoneyNotification();
                removeInventoryItem(itemId);
                break;
            case ItemId.MONEY_250:
                moneyNotificationAmount = QuestReward.PICKUP_MONEY_250;
                moneyBalance = (short) (moneyBalance + QuestReward.PICKUP_MONEY_250);
                Hud.startMoneyNotification();
                removeInventoryItem(itemId);
                break;
            case ItemId.MONEY_500:
                moneyNotificationAmount = QuestReward.PICKUP_MONEY_500;
                moneyBalance = (short) (moneyBalance + QuestReward.PICKUP_MONEY_500);
                Hud.startMoneyNotification();
                removeInventoryItem(itemId);
                break;
            case ItemId.MONEY_1000:
                moneyBalance = (short) (moneyBalance + QuestReward.PICKUP_MONEY_1000);
                moneyNotificationAmount = QuestReward.PICKUP_MONEY_1000;
                Hud.startMoneyNotification();
                removeInventoryItem(itemId);
                break;
            case ItemId.MONEY_2000:
                moneyBalance = (short) (moneyBalance + QuestReward.PICKUP_MONEY_2000);
                moneyNotificationAmount = QuestReward.PICKUP_MONEY_2000;
                Hud.startMoneyNotification();
                removeInventoryItem(itemId);
                break;
            case ItemId.MONEY_5000:
                moneyBalance = (short) (moneyBalance + QuestReward.PICKUP_MONEY_5000);
                moneyNotificationAmount = QuestReward.PICKUP_MONEY_5000;
                Hud.startMoneyNotification();
                removeInventoryItem(itemId);
                break;
            case ItemId.MONEY_25:
                moneyBalance = (short) (moneyBalance + QuestReward.PICKUP_MONEY_25);
                moneyNotificationAmount = QuestReward.PICKUP_MONEY_25;
                Hud.startMoneyNotification();
                removeInventoryItem(itemId);
                break;
            case ItemId.MONEY_50:
                moneyBalance = (short) (moneyBalance + QuestReward.PICKUP_MONEY_50);
                moneyNotificationAmount = QuestReward.PICKUP_MONEY_50;
                Hud.startMoneyNotification();
                removeInventoryItem(itemId);
                break;
            case ItemId.MONEY_75:
                moneyBalance = (short) (moneyBalance + QuestReward.PICKUP_MONEY_75);
                moneyNotificationAmount = QuestReward.PICKUP_MONEY_75;
                Hud.startMoneyNotification();
                removeInventoryItem(itemId);
                break;
            case ItemId.RADIO:
                if (radioAvailable) {
                    beginDialogue((short) 21, (byte) 0);
                }
                break;
        }
        clampPlayerStats();
    }

    private static void applyItemStatEffects(short itemId, int direction) {
        switch (itemId) {
            case ItemId.LEATHER_JACKET:
                applyArmorStats(leatherJacketStats, direction);
                break;
            case ItemId.CHAIN_ARMOR_JACKET:
                applyArmorStats(chainArmorJacketStats, direction);
                break;
            case ItemId.MERCENARY_OVERALLS:
                applyArmorStats(mercenaryOverallsStats, direction);
                break;
            case ItemId.SEVA_FLAK_JACKET:
                applyArmorStats(sevaFlakJacketStats, direction);
                break;
            case ItemId.STALKER_OVERALLS:
                applyArmorStats(stalkerOverallsStats, direction);
                break;
            case ItemId.ECOLOGIST_SSP_99:
                applyArmorStats(ecologistSsp99Stats, direction);
                break;
            case ItemId.JELLYFISH:
                adjustArmorProtectionStats((short) 5, (short) -10, (short) 0, direction);
                break;
            case ItemId.FIREBALL:
                adjustArmorProtectionStats((short) 10, (short) 0, (short) 0, direction);
                maximumCarryWeightTenths = (short) (maximumCarryWeightTenths - ((10 * direction) * 10));
                break;
            case ItemId.CRYSTAL:
                adjustArmorProtectionStats((short) -5, (short) 0, (short) 0, direction);
                maximumCarryWeightTenths = (short) (maximumCarryWeightTenths + (15 * direction * 10));
                break;
            case ItemId.FLASH:
                maximumHealth = (short) (maximumHealth + (50 * direction));
                weaponAccuracyPercent = (byte) (weaponAccuracyPercent - (10 * direction));
                break;
            case ItemId.MOONLIGHT:
                weaponAccuracyPercent = (byte) (weaponAccuracyPercent + (6 * direction));
                maximumCarryWeightTenths = (short) (maximumCarryWeightTenths - ((15 * direction) * 10));
                adjustArmorProtectionStats((short) 0, (short) -5, (short) 0, direction);
                break;
            case ItemId.BATTERY:
                adjustArmorProtectionStats((short) 0, (short) 10, (short) -60, direction);
                maximumCarryWeightTenths = (short) (maximumCarryWeightTenths + (10 * direction * 10));
                maximumHealth = (short) (maximumHealth + (20 * direction));
                break;
            case ItemId.HOLLOW:
                adjustArmorProtectionStats((short) 0, (short) 0, (short) 15, direction);
                break;
        }
    }

    /* JADX INFO: renamed from: c, reason: collision with other method in class */
    public static void deactivateInventoryItem(short itemId) {
        if (itemId == 116) {
            return;
        }
        clearEquippedItemSlot(itemId);
        switch (itemId) {
            case ItemId.ANTI_RADIATION_COMPLEX:
                antiRadiationProtectionActive = false;
                break;
            case ItemId.LEATHER_JACKET:
                applyItemStatEffects(itemId, -1);
                break;
            case ItemId.CHAIN_ARMOR_JACKET:
                applyItemStatEffects(itemId, -1);
                break;
            case ItemId.MERCENARY_OVERALLS:
                applyItemStatEffects(itemId, -1);
                break;
            case ItemId.SEVA_FLAK_JACKET:
                applyItemStatEffects(itemId, -1);
                break;
            case ItemId.STALKER_OVERALLS:
                applyItemStatEffects(itemId, -1);
                break;
            case ItemId.ECOLOGIST_SSP_99:
                applyItemStatEffects(itemId, -1);
                break;
            case ItemId.AK_47:
            case ItemId.GROZA_OC_14:
            case ItemId.ENFIELD_L85S:
                activateInventoryItem(ItemId.FORT_12_PISTOL);
                break;
            case ItemId.JELLYFISH:
                applyItemStatEffects(itemId, -1);
                break;
            case ItemId.FIREBALL:
                applyItemStatEffects(itemId, -1);
                break;
            case ItemId.CRYSTAL:
                applyItemStatEffects(itemId, -1);
                break;
            case ItemId.FLASH:
                applyItemStatEffects(itemId, -1);
                break;
            case ItemId.MOONLIGHT:
                applyItemStatEffects(itemId, -1);
                break;
            case ItemId.BATTERY:
                applyItemStatEffects(itemId, -1);
                break;
            case ItemId.HOLLOW:
                applyItemStatEffects(itemId, -1);
                break;
        }
        clampPlayerStats();
    }

    public static void buyItem(short itemId) {
        if (tryApplyTradeMoneyDelta((short) (-itemId))) {
            addInventoryItem(itemId);
        }
    }

    public static void sellItem(short itemId) {
        tryApplyTradeMoneyDelta(itemId);
        if (isItemEquipped(itemId)) {
            deactivateInventoryItem(itemId);
        }
        removeInventoryItem(itemId);
    }

    private static void clampPlayerStats() {
        currentHealth = (short) Math.min((int) currentHealth, (int) maximumHealth);
        weaponAccuracyPercent = (byte) Math.max(0, (int) weaponAccuracyPercent);
        maximumCarryWeightTenths = (short) Math.max(0, (int) maximumCarryWeightTenths);
        bulletDefensePercent = (byte) Math.max(0, (int) bulletDefensePercent);
        anomalyDefensePercent = (byte) Math.max(0, (int) anomalyDefensePercent);
        radiationDefensePercent = (byte) Math.max(0, (int) radiationDefensePercent);
    }

    public static void removeInventoryItem(short itemId) {
        if (itemId == ItemId.FORT_12_PISTOL) {
            return;
        }
        short value3 = 0;
        short value4 = 1;
        while (true) {
            short value5 = value4;
            if (value5 >= inventoryItemCount) {
                break;
            }
            if (inventoryItemIds[value5] == itemId) {
                value3 = value5;
                break;
            }
            value4 = (short) (value5 + 1);
        }
        if (value3 <= 0) {
            return;
        }
        short value6 = value3;
        while (true) {
            short value7 = value6;
            if (value7 >= inventoryItemCount - 1) {
                inventoryItemCount = (short) (inventoryItemCount - 1);
                tryApplyItemWeightDelta((short) (-itemId));
                return;
            } else {
                inventoryItemIds[value7] = inventoryItemIds[value7 + 1];
                inventoryItemIds[value7 + 1] = -1;
                value6 = (short) (value7 + 1);
            }
        }
    }

    private static boolean hasInventoryItem(int itemId) {
        for (int slotIndex = 0; slotIndex < inventoryItemCount; slotIndex++) {
            if (itemId == inventoryItemIds[slotIndex]) {
                return true;
            }
        }
        return false;
    }

    /* JADX INFO: renamed from: d, reason: collision with other method in class */
    private static boolean hasInventoryItem(short itemId) {
        return hasInventoryItem((int) itemId);
    }

    private static void tryEnterAdjacentLevel(byte connectionIndex) {
        if (World.dyingEnemyIndex != -1) {
            return;
        }
        World.tryEnterSublevelConnection(connectionIndex);
    }

    public static void awardLevelCompletionItems() {
        byte scan2 = 0;
        while (true) {
            byte rewardIndex = scan2;
            if (rewardIndex >= World.clearRewardCountBySublevel[World.currentSublevelId]) {
                return;
            }
            short rewardItemId = World.sublevelClearRewardItemIds[World.currentSublevelId][rewardIndex];
            if (rewardItemId != 0) {
                addInventoryItem(rewardItemId);
                World.sublevelClearRewardItemIds[World.currentSublevelId][rewardIndex] = 0;
            }
            scan2 = (byte) (rewardIndex + 1);
        }
    }

    private static void recordEnemyDefeat() {
        World.enemyDefeatedBySublevel[World.currentSublevelId][World.aimedEnemyIndex] = true;
        World.defeatedEnemyCount = (byte) (World.defeatedEnemyCount + 1);
        World.beginEnemyDeathAnimation(World.aimedEnemyIndex);
        World.updateEnemyTargetMarker();
        switch (CharacterModelFactory.getEnemyVariantId(World.aimedEnemyIndex)) {
            case EnemyVariant.BANDIT_TIER_0:
                experiencePoints = (short) (experiencePoints + QuestReward.KILL_BANDIT_TIER_0_XP);
                break;
            case EnemyVariant.BANDIT_TIER_1:
                experiencePoints = (short) (experiencePoints + QuestReward.KILL_BANDIT_TIER_1_XP);
                break;
            case EnemyVariant.BANDIT_TIER_2:
                experiencePoints = (short) (experiencePoints + QuestReward.KILL_NO_REWARD_XP);
                break;
            case EnemyVariant.BANDIT_TIER_3:
                experiencePoints = (short) (experiencePoints + QuestReward.KILL_NO_REWARD_XP);
                break;
            case EnemyVariant.KILLER_TIER_1:
                experiencePoints = (short) (experiencePoints + QuestReward.KILL_KILLER_TIER_1_XP);
                break;
            case EnemyVariant.KILLER_TIER_2:
                experiencePoints = (short) (experiencePoints + QuestReward.KILL_KILLER_TIER_2_XP);
                break;
            case EnemyVariant.KILLER_TIER_3:
                experiencePoints = (short) (experiencePoints + QuestReward.KILL_TIER_10_XP);
                break;
            case EnemyVariant.STALKER_TIER_1:
                experiencePoints = (short) (experiencePoints + QuestReward.KILL_STALKER_TIER_1_XP);
                break;
            case EnemyVariant.STALKER_TIER_2:
                experiencePoints = (short) (experiencePoints + QuestReward.KILL_TIER_10_XP);
                break;
            case EnemyVariant.STALKER_TIER_3:
                experiencePoints = (short) (experiencePoints + QuestReward.KILL_STALKER_TIER_3_XP);
                break;
            case EnemyVariant.SOLDIER_TIER_1:
                experiencePoints = (short) (experiencePoints + QuestReward.KILL_NO_REWARD_XP);
                break;
            case EnemyVariant.SOLDIER_TIER_2:
                experiencePoints = (short) (experiencePoints + QuestReward.KILL_SOLDIER_TIER_2_XP);
                break;
            case EnemyVariant.SOLDIER_TIER_3:
                experiencePoints = (short) (experiencePoints + QuestReward.KILL_SOLDIER_TIER_3_XP);
                break;
        }
        if (World.enemyCountBySublevel[World.currentSublevelId] - World.defeatedEnemyCount == 0) {
            awardLevelCompletionItems();
        }
    }

    private static void updatePlayerLevelFromExperience() {
        if (experiencePoints >= 150 && experiencePoints < 210) {
            playerLevel = (short) Math.max(2, (int) playerLevel);
            return;
        }
        if (experiencePoints >= 210 && experiencePoints < 290) {
            playerLevel = (short) Math.max(3, (int) playerLevel);
            return;
        }
        if (experiencePoints >= 290 && experiencePoints < 390) {
            playerLevel = (short) Math.max(4, (int) playerLevel);
            return;
        }
        if (experiencePoints >= 390 && experiencePoints < 530) {
            playerLevel = (short) Math.max(5, (int) playerLevel);
            return;
        }
        if (experiencePoints >= 530 && experiencePoints < 670) {
            playerLevel = (short) Math.max(6, (int) playerLevel);
            return;
        }
        if (experiencePoints >= 670 && experiencePoints < 810) {
            playerLevel = (short) Math.max(7, (int) playerLevel);
            return;
        }
        if (experiencePoints >= 810 && experiencePoints < 1010) {
            playerLevel = (short) Math.max(8, (int) playerLevel);
            return;
        }
        if (experiencePoints >= 1010 && experiencePoints < 1230) {
            playerLevel = (short) Math.max(9, (int) playerLevel);
        } else if (experiencePoints >= 1230) {
            playerLevel = (short) Math.min(10, (int) playerLevel);
        }
    }

    private static void fireWeapon(byte weaponSlot) {
        if (weaponSwitchAnimationActive || weaponReloadAnimationActive) {
            return;
        }
        if (weaponAmmoBySlot[weaponSlot] > 0 || weaponSlot == 0) {
            muzzleFlashPending = true;
            World.weaponRecoilStartedAtMillis = (int) World.simulationTimeMillis;
            World.weaponRecoilActive = true;
            int gunshotSoundId = SoundId.RIFLE_FIRE;
            switch (weaponSlot) {
                case WeaponSlot.PISTOL:
                    weaponAccuracyPercent = (byte) 60;
                    gunshotSoundId = SoundId.PISTOL_FIRE;
                    short[] ammoBySlot = weaponAmmoBySlot;
                    ammoBySlot[0] = (short) (ammoBySlot[0] - 1);
                    if (weaponAmmoBySlot[0] < 1) {
                        weaponAmmoBySlot[0] = 12;
                    }
                    break;
                case WeaponSlot.AK_47:
                    weaponAccuracyPercent = (byte) 40;
                    short[] ammoBySlot2 = weaponAmmoBySlot;
                    ammoBySlot2[1] = (short) (ammoBySlot2[1] - 1);
                    break;
                case WeaponSlot.GROZA_OC_14:
                    weaponAccuracyPercent = (byte) 50;
                    short[] ammoBySlot3 = weaponAmmoBySlot;
                    ammoBySlot3[2] = (short) (ammoBySlot3[2] - 1);
                    break;
                case WeaponSlot.ENFIELD_L85S:
                    weaponAccuracyPercent = (byte) 60;
                    short[] ammoBySlot4 = weaponAmmoBySlot;
                    ammoBySlot4[3] = (short) (ammoBySlot4[3] - 1);
                    break;
            }
            AudioManager.play(gunshotSoundId);
            if (!hostileTargetInCrosshair || PlatformUtil.randomInt(100) > weaponAccuracyPercent) {
                return;
            }
            recordEnemyDefeat();
        }
    }

    public static void applyDamage(int amount) {
        damageAppliedForCurrentEnemyAction = true;
        Hud.damageOverlayActive = true;
        Hud.damageOverlayUntil = ((int) World.simulationTimeMillis) + 500;
        currentHealth = (short) (currentHealth - amount);
        if (!World.radiationDamageActive) {
            AudioManager.play(SoundId.RIFLE_FIRE);
        }
        AudioManager.vibrate(100);
    }

    public static void enterMapTravelScreen() {
        World.setWorldMode(WorldModeCode.WORLD_MAP);
        commitMapTravelSelection();
    }

    private static void handleGameplayInput() {
        if (World.worldMode == World.WorldMode.SUBLEVEL_CONNECTION || World.worldMode == World.WorldMode.DEATH || World.worldMode == World.WorldMode.ENDING || endingCutsceneActive || World.worldMode == World.WorldMode.FINALIZE_SUBLEVEL_CONNECTION || World.worldMode == World.WorldMode.LOAD_LOCATION || World.worldMode == World.WorldMode.LOAD_REQUESTED) {
            return;
        }
        switch (World.worldMode) {
            case PLAYING:
                if (!World.simulationPaused) {
                    InputState.leftHeldPastAccelerationThreshold = System.currentTimeMillis() - InputState.leftPressedAtMillis >= 200 && InputState.leftPressedAtMillis != -1;
                    InputState.rightHeldPastAccelerationThreshold = System.currentTimeMillis() - InputState.rightPressedAtMillis >= 200 && InputState.rightPressedAtMillis != -1;
                    InputState.downHeldPastAccelerationThreshold = System.currentTimeMillis() - InputState.downPressedAtMillis >= 200 && InputState.downPressedAtMillis != -1;
                    InputState.upHeldPastAccelerationThreshold = System.currentTimeMillis() - InputState.upPressedAtMillis >= 200 && InputState.upPressedAtMillis != -1;
                    if (InputState.fireKeyPressed || InputState.digit5Pressed) {
                        InputState.fireKeyPressed = false;
                        InputState.digit5Pressed = false;
                        if (World.findNearbyUsableSublevelConnection()) {
                            tryEnterAdjacentLevel(World.nearbySublevelConnectionIndex);
                        } else if (World.findNearbyDialogueTrigger()) {
                            dispatchWorldEntityInteraction(World.nearbyDialogueTriggerIndex);
                        } else {
                            fireWeapon(currentWeaponSlot);
                        }
                    }
                    if (InputState.leftKeyPressed || InputState.digit4Pressed) {
                        World.rotateAimLeft();
                    }
                    if (InputState.rightKeyPressed || InputState.digit6Pressed) {
                        World.rotateAimRight();
                    }
                    if (InputState.upKeyPressed || InputState.digit2Pressed) {
                        World.rotateAimUp();
                    }
                    if (InputState.downKeyPressed || InputState.digit8Pressed) {
                        World.rotateAimDown();
                    }
                    if (InputState.digit1Pressed) {
                        reloadWeapon(currentWeaponSlot);
                        InputState.digit1Pressed = false;
                    }
                    if (InputState.poundKeyPressed) {
                        InputState.poundKeyPressed = false;
                        if (currentWeaponSlot == 3) {
                            weaponZoomActive = !weaponZoomActive;
                            if (weaponZoomActive) {
                                World.activeCamera.setPerspective(30.0f, ((float) MainMenuScreen.logicalWidth) / MainMenuScreen.logicalHeight, 0.1f, 10000.0f);
                            } else {
                                World.activeCamera.setPerspective(50.0f, ((float) MainMenuScreen.logicalWidth) / MainMenuScreen.logicalHeight, 0.1f, 10000.0f);
                            }
                        }
                    }
                    if (InputState.digit3Pressed) {
                        InputState.digit3Pressed = false;
                        if (hasInventoryItem(ItemId.FIELD_FIRST_AID_KIT)) {
                            activateInventoryItem(ItemId.FIELD_FIRST_AID_KIT);
                        } else if (hasInventoryItem(ItemId.MILITARY_FIRST_AID_KIT)) {
                            activateInventoryItem(ItemId.MILITARY_FIRST_AID_KIT);
                        }
                    }
                    if (InputState.digit0Pressed) {
                        InputState.digit0Pressed = false;
                        tryEnterAdjacentLevel(World.currentConnectionIndex);
                    }
                    if (InputState.rightSoftKeyPressed) {
                        if (weaponZoomActive) {
                            weaponZoomActive = false;
                        }
                        InputState.rightSoftKeyPressed = false;
                        if (radioAvailable) {
                            activateInventoryItem(ItemId.RADIO);
                        } else if (mapAvailable) {
                            ResourceManager.loadInventoryUiImages();
                            enterMapTravelScreen();
                        } else {
                            togglePistolAndLongGun();
                        }
                    }
                    if (InputState.leftSoftKeyPressed) {
                        InputState.leftSoftKeyPressed = false;
                        World.simulationPaused = true;
                        rebuildAvailableMapLocations();
                        ResourceManager.loadInventoryUiImages();
                        UiLayout.inventoryController = new InventoryController();
                        Application.instance.showScreen(UiLayout.listMenuScreen, ListMenuContext.PAUSE_MENU);
                        Application.instance.requestRepaint();
                    }
                    if (InputState.starKeyPressed) {
                        InputState.starKeyPressed = false;
                    }
                    break;
                }
                break;
            case DEATH:
                if (InputState.leftSoftKeyPressed) {
                    InputState.leftSoftKeyPressed = false;
                }
                if (InputState.rightSoftKeyPressed) {
                    InputState.rightSoftKeyPressed = false;
                }
                break;
            case WORLD_MAP:
                handleMapTravelInput();
                break;
            case DIALOGUE:
                handleDialogueInput();
                break;
            case OPENING_NARRATIVE:
                if (InputState.rightSoftKeyPressed) {
                    InputState.rightSoftKeyPressed = false;
                    ResourceManager.releaseUiImages();
                    World.setWorldMode((short) 2);
                    World.openingNarrativePending = false;
                    Hud.openingNarrativeFinished = false;
                }
                break;
        }
    }

    private static void unlockMapLocation(byte locationId) {
        mapAvailable = true;
        World.locationUnlocked[locationId] = true;
    }

    public static byte mapLocationTextIndex(byte locationId) {
        return World.indexOfByte(locationId, mapLocationOrder);
    }

    private static void rebuildAvailableMapLocations() {
        byte orderIndex;
        availableMapLocationTextIds = new int[13];
        availableMapLocationIds = new byte[13];
        availableMapLocationCount = (byte) 0;
        byte scan2 = 1;
        while (true) {
            byte locationId = scan2;
            if (locationId >= 17) {
                return;
            }
            if (isMapLocationAvailable((int) locationId) && (orderIndex = mapLocationTextIndex(locationId)) != -1) {
                availableMapLocationTextIds[availableMapLocationCount] = (short) (orderIndex + 354);
                availableMapLocationIds[availableMapLocationCount] = locationId;
                availableMapLocationCount = (byte) (availableMapLocationCount + 1);
            }
            scan2 = (byte) (locationId + 1);
        }
    }

    /* JADX INFO: renamed from: a, reason: collision with other method in class */
    public static boolean isMapLocationAvailable(int locationId) {
        return (!World.locationClosed[locationId] && (World.locationRepeatable[locationId] || World.locationUnlocked[locationId])) || World.currentLocationId == locationId;
    }

    private static void commitMapTravelSelection() {
        Hud.mapLocationLabelLines = BitmapFont.wrapText(mapLocationTextIndex((byte) World.currentLocationId) + MapLocation.MISSION_TEXT_BASE, Hud.mapLabelWidth, 0);
        World.selectedMapLocationId = World.currentLocationId;
        if (mapAvailable) {
            World.locationRepeatable[World.currentLocationId] = World.currentLocationId == 1 || World.currentLocationId == 6 || World.currentLocationId == 12;
            World.locationClosed[World.currentLocationId] = !World.locationRepeatable[World.currentLocationId];
            if (World.currentLocationId == mapLocationOrder[0]) {
                rustyDialoguePhase = (byte) 3;
                experiencePoints = (short) (experiencePoints + QuestReward.MISSION_FOREST_ROAD_XP);
            }
            if (World.currentLocationId == mapLocationOrder[1]) {
                rustyDialoguePhase = (byte) 5;
                experiencePoints = (short) (experiencePoints + QuestReward.MISSION_SEWERAGE_STALKER_XP);
            }
            if (World.currentLocationId == mapLocationOrder[2]) {
                galoshDialoguePhase = (byte) 1;
                experiencePoints = (short) (experiencePoints + QuestReward.MISSION_BANDIT_BASE_XP);
            }
            if (World.currentLocationId == mapLocationOrder[3]) {
                experiencePoints = (short) (experiencePoints + QuestReward.MISSION_BANDIT_DEN_XP);
            }
            if (World.currentLocationId == mapLocationOrder[5]) {
                muzzleDialoguePhase = (byte) 2;
                experiencePoints = (short) (experiencePoints + QuestReward.MISSION_COPE_BANDITS_XP);
            }
            if (World.currentLocationId == mapLocationOrder[6]) {
                parentDialoguePhase = (byte) 2;
                experiencePoints = (short) (experiencePoints + QuestReward.MISSION_BATTERY_XP);
            }
            if (World.currentLocationId == mapLocationOrder[7]) {
                experiencePoints = (short) (experiencePoints + QuestReward.MISSION_LIQUIDATE_MANIKOVSKIY_XP);
            }
            if (World.currentLocationId == mapLocationOrder[9]) {
                parentDialoguePhase = (byte) 4;
                experiencePoints = (short) (experiencePoints + QuestReward.MISSION_EXIT_POINT_XP);
            }
            if (World.currentLocationId == mapLocationOrder[10]) {
                belomorDialoguePhase = (byte) 2;
                experiencePoints = (short) (experiencePoints + QuestReward.MISSION_BELOMOR_FRIENDS_XP);
            }
            if (World.currentLocationId == mapLocationOrder[11]) {
                hoseDialoguePhase = (byte) 2;
                experiencePoints = (short) (experiencePoints + QuestReward.MISSION_SEWERAGE_CD_XP);
            }
            if (World.currentLocationId == mapLocationOrder[12]) {
                experiencePoints = (short) (experiencePoints + QuestReward.MISSION_SECOND_GROUP_SHELTER_XP);
            }
        }
    }

    private static void handleMapTravelInput() {
        if (InputState.rightSoftKeyPressed || InputState.fireKeyPressed || InputState.digit5Pressed) {
            InputState.digit5Pressed = false;
            InputState.fireKeyPressed = false;
            InputState.rightSoftKeyPressed = false;
            if (Hud.mapTravelActive) {
                return;
            }
            if (World.selectedMapLocationId == World.currentLocationId && !World.worldUnloaded) {
                World.setWorldMode(World.previousWorldMode);
                ResourceManager.releaseUiImages();
                World.simulationPaused = false;
                return;
            } else {
                if (!isMapLocationAvailable(World.selectedMapLocationId)) {
                    return;
                }
                Hud.startMapTravelAnimation();
                World.mapTravelOriginSublevelId = World.currentSublevelId;
                World.currentLocationId = World.selectedMapLocationId;
            }
        }
        if (InputState.leftKeyPressed || InputState.upKeyPressed || InputState.digit2Pressed || InputState.digit4Pressed) {
            InputState.digit4Pressed = false;
            InputState.digit2Pressed = false;
            InputState.upKeyPressed = false;
            InputState.leftKeyPressed = false;
            if (hasAlternativeMapLocation()) {
                while (true) {
                    World.selectedMapLocationId++;
                    if (World.selectedMapLocationId > LevelLimits.MAX_LOCATIONS - 1) {
                        World.selectedMapLocationId = 1;
                    }
                    if (isMapLocationAvailable(World.selectedMapLocationId)) {
                        break;
                    } else if (World.selectedMapLocationId == LevelLimits.MAX_LOCATIONS - 1) {
                        World.selectedMapLocationId = 0;
                    }
                }
            }
            Hud.mapLocationLabelLines = BitmapFont.wrapText(mapLocationTextIndex((byte) World.selectedMapLocationId) + MapLocation.MISSION_TEXT_BASE, Hud.mapLabelWidth, 0);
        }
        if (InputState.rightKeyPressed || InputState.downKeyPressed || InputState.digit8Pressed || InputState.digit6Pressed) {
            InputState.digit6Pressed = false;
            InputState.digit8Pressed = false;
            InputState.downKeyPressed = false;
            InputState.rightKeyPressed = false;
            boolean atStartLocation = World.currentLocationId == 0;
            if (hasAlternativeMapLocation()) {
                do {
                    World.selectedMapLocationId--;
                    if (World.selectedMapLocationId < ((byte) (atStartLocation ? 0 : 1))) {
                        World.selectedMapLocationId = LevelLimits.MAX_LOCATIONS - 1;
                    }
                    if (atStartLocation && World.selectedMapLocationId == 0) {
                        break;
                    }
                } while (!isMapLocationAvailable(World.selectedMapLocationId));
            }
            Hud.mapLocationLabelLines = BitmapFont.wrapText(mapLocationTextIndex((byte) World.selectedMapLocationId) + MapLocation.MISSION_TEXT_BASE, Hud.mapLabelWidth, 0);
        }
    }

    private static boolean hasAlternativeMapLocation() {
        byte scan2 = 1;
        while (true) {
            byte locationId = scan2;
            if (locationId >= 17) {
                return false;
            }
            if (locationId != World.currentLocationId && isMapLocationAvailable((int) locationId)) {
                return true;
            }
            scan2 = (byte) (locationId + 1);
        }
    }

    public static void beginDialogue(short speakerId, byte entityIndex) {
        dialogueSpeakerId = speakerId;
        dialogueWorldEntityIndex = entityIndex;
        dialogueNodeIndex = (byte) 0;
        selectedDialogueChoice = (byte) 0;
        dialogueTextPairIndex = (byte) 0;
        dialogueTerminalState = false;
        dialogueTextIds = null;
        dialogueChoiceLayout = null;
        System.gc();
        switch (dialogueSpeakerId) {
            case DialogueSpeaker.WONK:
                switch (wonkDialoguePhase) {
                    case DialoguePhase.PHASE_0:
                        dialogueTextIds = wonkDialogueTextIdsPhase0;
                        break;
                }
                dialogueChoiceLayout = wonkDialogueChoiceLayoutsByPhase[wonkDialoguePhase];
                break;
            case DialogueSpeaker.FENCE:
                switch (fenceDialoguePhase) {
                    case DialoguePhase.PHASE_0:
                        dialogueTextIds = fenceDialogueTextIdsPhase0;
                        break;
                    case DialoguePhase.PHASE_1:
                        dialogueTextIds = fenceDialogueTextIdsPhase1;
                        break;
                }
                dialogueChoiceLayout = fenceDialogueChoiceLayoutsByPhase[fenceDialoguePhase];
                break;
            case DialogueSpeaker.RUSTY:
                switch (rustyDialoguePhase) {
                    case DialoguePhase.PHASE_0:
                        dialogueTextIds = rustyDialogueTextIdsPhase0;
                        break;
                    case DialoguePhase.PHASE_1:
                        dialogueTextIds = rustyDialogueTextIdsPhase1;
                        break;
                    case DialoguePhase.PHASE_2:
                        dialogueTextIds = rustyDialogueTextIdsPhase2;
                        break;
                    case DialoguePhase.PHASE_3:
                        dialogueTextIds = rustyDialogueTextIdsPhase3;
                        break;
                    case DialogueSpeaker.WONK:
                        dialogueTextIds = rustyDialogueTextIdsPhase4;
                        break;
                    case DialogueSpeaker.FENCE:
                        dialogueTextIds = rustyDialogueTextIdsPhase5;
                        break;
                    case DialogueSpeaker.RUSTY:
                        dialogueTextIds = rustyDialogueTextIdsPhase6;
                        break;
                }
                dialogueChoiceLayout = rustyDialogueChoiceLayoutsByPhase[rustyDialoguePhase];
                break;
            case DialogueSpeaker.GALOSH:
                switch (galoshDialoguePhase) {
                    case DialoguePhase.PHASE_0:
                        dialogueTextIds = galoshDialogueTextIdsPhase0;
                        break;
                    case DialoguePhase.PHASE_1:
                        dialogueTextIds = galoshDialogueTextIdsPhase1;
                        break;
                }
                dialogueChoiceLayout = galoshDialogueChoiceLayoutsByPhase[galoshDialoguePhase];
                break;
            case DialogueSpeaker.MOLE:
                switch (moleDialoguePhase) {
                    case DialoguePhase.PHASE_0:
                        dialogueTextIds = moleDialogueTextIdsPhase0;
                        break;
                }
                dialogueChoiceLayout = moleDialogueChoiceLayoutsByPhase[moleDialoguePhase];
                break;
            case DialogueSpeaker.PARENT:
                switch (parentDialoguePhase) {
                    case DialoguePhase.PHASE_0:
                        dialogueTextIds = parentDialogueTextIdsPhase0;
                        break;
                    case DialoguePhase.PHASE_1:
                        dialogueTextIds = parentDialogueTextIdsPhase1;
                        break;
                    case DialoguePhase.PHASE_2:
                        dialogueTextIds = parentDialogueTextIdsPhase2;
                        break;
                    case DialoguePhase.PHASE_3:
                        dialogueTextIds = parentDialogueTextIdsPhase3;
                        break;
                    case DialogueSpeaker.WONK:
                        dialogueTextIds = parentDialogueTextIdsPhase4;
                        break;
                }
                dialogueChoiceLayout = parentDialogueChoiceLayoutsByPhase[parentDialoguePhase];
                break;
            case DialogueSpeaker.MUZZLE:
                switch (muzzleDialoguePhase) {
                    case DialoguePhase.PHASE_0:
                        dialogueTextIds = muzzleDialogueTextIdsPhase0;
                        break;
                    case DialoguePhase.PHASE_1:
                        dialogueTextIds = muzzleDialogueTextIdsPhase1;
                        break;
                    case DialoguePhase.PHASE_2:
                        dialogueTextIds = muzzleDialogueTextIdsPhase2;
                        break;
                    case DialoguePhase.PHASE_3:
                        dialogueTextIds = muzzleDialogueTextIdsPhase3;
                        break;
                }
                dialogueChoiceLayout = muzzleDialogueChoiceLayoutsByPhase[muzzleDialoguePhase];
                break;
            case DialogueSpeaker.GUTALIN:
                switch (gutalinDialoguePhase) {
                    case DialoguePhase.PHASE_0:
                        dialogueTextIds = gutalinDialogueTextIdsPhase0;
                        break;
                    case DialoguePhase.PHASE_1:
                        dialogueTextIds = gutalinDialogueTextIdsPhase1;
                        break;
                }
                dialogueChoiceLayout = gutalinDialogueChoiceLayoutsByPhase[gutalinDialoguePhase];
                break;
            case DialogueSpeaker.HOSE:
                if (hoseDialoguePhase == -1) {
                    return;
                }
                switch (hoseDialoguePhase) {
                    case DialoguePhase.PHASE_0:
                        dialogueTextIds = hoseDialogueTextIdsPhase0;
                        break;
                    case DialoguePhase.PHASE_1:
                        dialogueTextIds = hoseDialogueTextIdsPhase1;
                        break;
                    case DialoguePhase.PHASE_2:
                        dialogueTextIds = hoseDialogueTextIdsPhase2;
                        break;
                }
                dialogueChoiceLayout = hoseDialogueChoiceLayoutsByPhase[hoseDialoguePhase];
                break;
            case DialogueSpeaker.BELOMOR:
                switch (belomorDialoguePhase) {
                    case DialoguePhase.PHASE_0:
                        dialogueTextIds = belomorDialogueTextIdsPhase0;
                        break;
                    case DialoguePhase.PHASE_1:
                        dialogueTextIds = belomorDialogueTextIdsPhase1;
                        break;
                    case DialoguePhase.PHASE_2:
                        dialogueTextIds = belomorDialogueTextIdsPhase2;
                        break;
                    case DialoguePhase.PHASE_3:
                        dialogueTextIds = belomorDialogueTextIdsPhase3;
                        break;
                }
                dialogueChoiceLayout = belomorDialogueChoiceLayoutsByPhase[belomorDialoguePhase];
                break;
            case DialogueSpeaker.KAINAZOVSKIY:
                switch (kainazovskiyDialoguePhase) {
                    case DialoguePhase.PHASE_0:
                        dialogueTextIds = kainazovskiyDialogueTextIdsPhase0;
                        break;
                    case DialoguePhase.PHASE_1:
                        dialogueTextIds = kainazovskiyDialogueTextIdsPhase1;
                        break;
                    case DialoguePhase.PHASE_2:
                        dialogueTextIds = kainazovskiyDialogueTextIdsPhase2;
                        break;
                }
                dialogueChoiceLayout = kainazovskiyDialogueChoiceLayoutsByPhase[kainazovskiyDialoguePhase];
                break;
            case DialogueSpeaker.COWARD:
                switch (cowardDialoguePhase) {
                    case DialoguePhase.PHASE_0:
                        dialogueTextIds = cowardDialogueTextIdsPhase0;
                        break;
                }
                dialogueChoiceLayout = cowardDialogueChoiceLayoutsByPhase[cowardDialoguePhase];
                break;
            case DialogueSpeaker.WHISTLER:
                switch (whistlerDialoguePhase) {
                    case DialoguePhase.PHASE_0:
                        dialogueTextIds = whistlerDialogueTextIdsPhase0;
                        break;
                }
                dialogueChoiceLayout = whistlerDialogueChoiceLayoutsByPhase[whistlerDialoguePhase];
                break;
            case DialogueSpeaker.MANIKOVSKIY:
                switch (manikovskiyDialoguePhase) {
                    case DialoguePhase.PHASE_0:
                        dialogueTextIds = manikovskiyDialogueTextIdsPhase0;
                        break;
                }
                dialogueChoiceLayout = manikovskiyDialogueChoiceLayoutsByPhase[manikovskiyDialoguePhase];
                break;
            case DialogueSpeaker.CAP:
                switch (capDialoguePhase) {
                    case DialoguePhase.PHASE_0:
                        dialogueTextIds = capDialogueTextIdsPhase0;
                        break;
                }
                dialogueChoiceLayout = capDialogueChoiceLayoutsByPhase[capDialoguePhase];
                break;
            case DialogueSpeaker.KOBOLD:
                switch (koboldDialoguePhase) {
                    case DialoguePhase.PHASE_0:
                        dialogueTextIds = koboldDialogueTextIdsPhase0;
                        break;
                    case DialoguePhase.PHASE_1:
                        dialogueTextIds = koboldDialogueTextIdsPhase1;
                        break;
                    case DialoguePhase.PHASE_2:
                        dialogueTextIds = koboldDialogueTextIdsPhase2;
                        break;
                }
                dialogueChoiceLayout = koboldDialogueChoiceLayoutsByPhase[koboldDialoguePhase];
                break;
            case DialogueSpeaker.GHOST:
                switch (ghostDialoguePhase) {
                    case DialoguePhase.PHASE_0:
                        dialogueTextIds = ghostDialogueTextIdsPhase0;
                        break;
                }
                dialogueChoiceLayout = ghostDialogueChoiceLayoutsByPhase[ghostDialoguePhase];
                break;
            case DialogueSpeaker.RADIO:
                switch (radioDialoguePhase) {
                    case DialoguePhase.PHASE_0:
                        dialogueTextIds = radioDialogueTextIdsPhase0;
                        break;
                    case DialoguePhase.PHASE_1:
                        dialogueTextIds = radioDialogueTextIdsPhase1;
                        break;
                }
                dialogueChoiceLayout = radioDialogueChoiceLayoutsByPhase[radioDialoguePhase];
                break;
        }
        if (dialogueTextIds != null) {
            Hud.initializeDialogueTextCache();
            Hud.resetDialogueTitleScroll();
            World.setWorldMode((short) 9);
        }
    }

    private static void advanceDialogue() {
        switch (dialogueSpeakerId) {
            case DialogueSpeaker.WONK:
                if (wonkDialoguePhase == 0) {
                    if (dialogueNodeIndex == 3) {
                        dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                        dialogueTerminalState = true;
                    } else if (wonkDialogueChoiceLayoutsByPhase[wonkDialoguePhase][dialogueNodeIndex] == 1) {
                        dialogueNodeIndex = (byte) (dialogueNodeIndex + 1);
                        dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                    }
                }
                break;
            case DialogueSpeaker.FENCE:
                if (fenceDialoguePhase == 0) {
                    if (fenceDialogueChoiceLayoutsByPhase[fenceDialoguePhase][dialogueNodeIndex] == 1) {
                        dialogueNodeIndex = (byte) (dialogueNodeIndex + 1);
                        dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                    } else if (dialogueNodeIndex == 2) {
                        if (selectedDialogueChoice == 0) {
                            dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                            fenceDialoguePhase = (byte) 1;
                            experiencePoints = (short) (experiencePoints + QuestReward.FENCE_RADIO_DEAL_XP);
                            dialogueTerminalState = true;
                        } else if (selectedDialogueChoice == 1) {
                            World.setWorldMode(World.previousWorldMode);
                        }
                    }
                }
                if (fenceDialoguePhase == 1) {
                    World.setWorldMode(World.previousWorldMode);
                }
                break;
            case DialogueSpeaker.RUSTY:
                if (rustyDialoguePhase == 0) {
                    if (rustyDialogueChoiceLayoutsByPhase[rustyDialoguePhase][dialogueNodeIndex] == 1) {
                        dialogueNodeIndex = (byte) (dialogueNodeIndex + 1);
                        dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                    } else if (selectedDialogueChoice == 0) {
                        rustyDialoguePhase = (byte) 2;
                        dialogueNodeIndex = (byte) 0;
                        dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                        unlockMapLocation(mapLocationOrder[0]);
                        dialogueTerminalState = true;
                    } else if (selectedDialogueChoice == 1) {
                        dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 2);
                        dialogueTerminalState = true;
                    } else if (selectedDialogueChoice == 2) {
                        dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 3);
                        rustyDialoguePhase = (byte) 1;
                        dialogueTerminalState = true;
                    }
                }
                if (rustyDialoguePhase == 1) {
                    if (dialogueNodeIndex != 0) {
                        if (dialogueNodeIndex == 1) {
                            if (selectedDialogueChoice != 0) {
                                if (selectedDialogueChoice == 1) {
                                    dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 2);
                                    dialogueTerminalState = true;
                                }
                                if (selectedDialogueChoice == 2) {
                                    dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 3);
                                    rustyDialoguePhase = (byte) 1;
                                    dialogueTerminalState = true;
                                }
                            } else {
                                rustyDialoguePhase = (byte) 2;
                                dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                                unlockMapLocation(mapLocationOrder[0]);
                                dialogueTerminalState = true;
                            }
                        }
                    } else if (selectedDialogueChoice != 0) {
                        dialogueNodeIndex = (byte) 0;
                        World.setWorldMode(World.previousWorldMode);
                    } else {
                        dialogueNodeIndex = (byte) (dialogueNodeIndex + 1);
                        dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                    }
                }
                if (rustyDialoguePhase != 2) {
                    if (rustyDialoguePhase == 3) {
                        if (rustyDialogueChoiceLayoutsByPhase[rustyDialoguePhase][dialogueNodeIndex] != 1) {
                            if (dialogueNodeIndex == 2) {
                                if (selectedDialogueChoice == 0) {
                                    dialogueNodeIndex = (byte) (dialogueNodeIndex + 1);
                                    dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                                } else if (selectedDialogueChoice == 1) {
                                    rustyDialoguePhase = (byte) 6;
                                    dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 4);
                                    dialogueTerminalState = true;
                                    addInventoryItem(ItemId.RADIO);
                                } else if (selectedDialogueChoice == 2) {
                                    dialogueTerminalState = true;
                                    dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 5);
                                }
                            }
                            if (dialogueNodeIndex == 3 && (selectedDialogueChoice == 0 || selectedDialogueChoice == 1)) {
                                rustyDialoguePhase = (byte) 4;
                                unlockMapLocation(mapLocationOrder[1]);
                                World.setWorldMode(World.previousWorldMode);
                            }
                        } else {
                            dialogueNodeIndex = (byte) (dialogueNodeIndex + 1);
                            dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                        }
                    }
                    if (rustyDialoguePhase != 4) {
                        if (rustyDialoguePhase == 5) {
                            if (dialogueNodeIndex == 0) {
                                if (selectedDialogueChoice == 0 && gaveFirstAidToWhistler) {
                                    rustyDialoguePhase = (byte) 6;
                                    dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                                    addInventoryItem(ItemId.RADIO);
                                    dialogueTerminalState = true;
                                } else if (selectedDialogueChoice == 1 && !gaveFirstAidToWhistler) {
                                    dialogueNodeIndex = (byte) (dialogueNodeIndex + 2);
                                    dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 2);
                                }
                            }
                            if (dialogueNodeIndex == 2) {
                                if (selectedDialogueChoice == 0 && hasInventoryItem(ItemId.MOONLIGHT)) {
                                    rustyDialoguePhase = (byte) 6;
                                    if (isItemEquipped(ItemId.MOONLIGHT)) {
                                        deactivateInventoryItem(ItemId.MOONLIGHT);
                                    }
                                    removeInventoryItem(ItemId.MOONLIGHT);
                                    addInventoryItem(ItemId.RADIO);
                                    dialogueTerminalState = true;
                                    dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                                } else if (selectedDialogueChoice == 1) {
                                    rustyDialoguePhase = (byte) 6;
                                    addInventoryItem(ItemId.RADIO);
                                    dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 2);
                                    dialogueTerminalState = true;
                                }
                            }
                        }
                        if (rustyDialoguePhase == 6) {
                            World.setWorldMode(World.previousWorldMode);
                        }
                    } else {
                        World.setWorldMode(World.previousWorldMode);
                    }
                } else {
                    World.setWorldMode(World.previousWorldMode);
                }
                break;
            case DialogueSpeaker.GALOSH:
                if (galoshDialoguePhase == 0) {
                    if (selectedDialogueChoice == 4) {
                        World.setWorldMode(World.previousWorldMode);
                    } else {
                        dialogueTextPairIndex = (byte) (dialogueTextPairIndex + selectedDialogueChoice + 1);
                        dialogueTerminalState = true;
                        if (selectedDialogueChoice == 3) {
                            unlockMapLocation(mapLocationOrder[2]);
                        }
                    }
                }
                if (galoshDialoguePhase == 1 && selectedDialogueChoice == 0) {
                    dialogueTerminalState = true;
                    dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                    break;
                }
                break;
            case DialogueSpeaker.MOLE:
                if (moleDialoguePhase == 0) {
                    if (dialogueNodeIndex != 0) {
                        if (dialogueNodeIndex == 1) {
                            if (selectedDialogueChoice == 0) {
                                dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                                moneyBalance = (short) (moneyBalance - 50);
                                dialogueTerminalState = true;
                            } else if (selectedDialogueChoice == 1) {
                                dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 2);
                                moneyBalance = (short) (moneyBalance - 50);
                                dialogueTerminalState = true;
                            } else if (selectedDialogueChoice == 2) {
                                dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 3);
                                moneyBalance = (short) (moneyBalance - 50);
                                dialogueTerminalState = true;
                            } else if (selectedDialogueChoice == 3) {
                                World.setWorldMode(World.previousWorldMode);
                            }
                        }
                    } else if (selectedDialogueChoice == 0) {
                        dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                        dialogueNodeIndex = (byte) (dialogueNodeIndex + 1);
                    } else if (selectedDialogueChoice == 1) {
                        dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 6);
                        dialogueTerminalState = true;
                    } else if (selectedDialogueChoice == 2) {
                        World.setWorldMode(World.previousWorldMode);
                    }
                }
                break;
            case DialogueSpeaker.PARENT:
                if (parentDialoguePhase == 0) {
                    if (dialogueNodeIndex == 0 || dialogueNodeIndex == 1) {
                        dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                        dialogueNodeIndex = (byte) (dialogueNodeIndex + 1);
                    } else if (dialogueNodeIndex == 2) {
                        if (selectedDialogueChoice == 0) {
                            dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                            dialogueTerminalState = true;
                            parentDialoguePhase = (byte) 1;
                            unlockMapLocation(mapLocationOrder[6]);
                        } else if (selectedDialogueChoice != 1) {
                            if (selectedDialogueChoice == 2) {
                                dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 3);
                                dialogueTerminalState = true;
                            }
                        } else if (moneyBalance >= 500) {
                            dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 2);
                            dialogueTerminalState = true;
                            moneyBalance = (short) (moneyBalance - 500);
                            unlockMapLocation((byte) 9);
                            parentDialoguePhase = (byte) 3;
                        }
                    }
                }
                if (parentDialoguePhase == 1) {
                    if (selectedDialogueChoice != 0) {
                        if (selectedDialogueChoice == 1) {
                            World.setWorldMode(World.previousWorldMode);
                        }
                    } else if (moneyBalance >= 500) {
                        dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                        dialogueTerminalState = true;
                        moneyBalance = (short) (moneyBalance - 500);
                        unlockMapLocation((byte) 9);
                        World.locationClosed[mapLocationOrder[6]] = true;
                        parentDialoguePhase = (byte) 3;
                    }
                }
                if (parentDialoguePhase == 2) {
                    if (selectedDialogueChoice != 0) {
                        if (selectedDialogueChoice != 1) {
                            if (selectedDialogueChoice == 2) {
                                World.setWorldMode(World.previousWorldMode);
                            }
                        } else if (moneyBalance >= 500) {
                            dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 2);
                            dialogueTerminalState = true;
                            moneyBalance = (short) (moneyBalance - 500);
                            unlockMapLocation((byte) 9);
                            parentDialoguePhase = (byte) 3;
                        }
                    } else if (hasInventoryItem(ItemId.BATTERY)) {
                        dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                        dialogueTerminalState = true;
                        if (isItemEquipped(ItemId.BATTERY)) {
                            deactivateInventoryItem(ItemId.BATTERY);
                        }
                        removeInventoryItem(ItemId.BATTERY);
                        unlockMapLocation((byte) 9);
                        parentDialoguePhase = (byte) 3;
                    }
                }
                if (parentDialoguePhase == 3) {
                    World.setWorldMode(World.previousWorldMode);
                } else if (parentDialoguePhase == 4) {
                    if (dialogueNodeIndex != 1) {
                        dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                        dialogueNodeIndex = (byte) (dialogueNodeIndex + 1);
                    } else {
                        unlockMapLocation(mapLocationOrder[8]);
                        World.setDialogueTriggerCode(dialogueWorldEntityIndex, DialogueTriggerCode.NONE);
                        World.setWorldMode(World.previousWorldMode);
                    }
                }
                break;
            case DialogueSpeaker.MUZZLE:
                if (muzzleDialoguePhase == 0) {
                    if (selectedDialogueChoice == 0) {
                        dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                        dialogueTerminalState = true;
                        muzzleDialoguePhase = (byte) 1;
                        unlockMapLocation(mapLocationOrder[5]);
                    } else if (selectedDialogueChoice == 1) {
                        dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 2);
                        dialogueTerminalState = true;
                    } else if (selectedDialogueChoice == 2) {
                        World.setWorldMode(World.previousWorldMode);
                    }
                }
                if (muzzleDialoguePhase == 1) {
                    dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                    dialogueTerminalState = true;
                } else if (muzzleDialoguePhase == 2) {
                    muzzleDialoguePhase = (byte) 3;
                    addInventoryItem(ItemId.MERCENARY_OVERALLS);
                    World.setWorldMode(World.previousWorldMode);
                } else if (muzzleDialoguePhase == 3) {
                    World.setWorldMode(World.previousWorldMode);
                }
                break;
            case DialogueSpeaker.GUTALIN:
                if (gutalinDialoguePhase == 0) {
                    if (selectedDialogueChoice == 0) {
                        if (moneyBalance >= 600) {
                            dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                            moneyBalance = (short) (moneyBalance - 600);
                            playerLevel = (short) (playerLevel + 1);
                            gutalinDialoguePhase = (byte) 1;
                            dialogueTerminalState = true;
                        }
                    } else if (selectedDialogueChoice == 1) {
                        dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 2);
                        dialogueTerminalState = true;
                    }
                }
                if (gutalinDialoguePhase == 1) {
                    World.setWorldMode(World.previousWorldMode);
                }
                break;
            case DialogueSpeaker.HOSE:
                if (hoseDialoguePhase == 0) {
                    if (dialogueNodeIndex == 0) {
                        dialogueNodeIndex = (byte) (dialogueNodeIndex + 1);
                        dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                    } else if (selectedDialogueChoice == 0) {
                        dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                        hoseDialoguePhase = (byte) 1;
                        unlockMapLocation(mapLocationOrder[11]);
                        dialogueTerminalState = true;
                    } else if (selectedDialogueChoice == 1) {
                        dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 2);
                        dialogueTerminalState = true;
                    }
                }
                if (hoseDialoguePhase == 1) {
                    World.setWorldMode(World.previousWorldMode);
                } else if (hoseDialoguePhase == 2) {
                    dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                    dialogueTerminalState = true;
                    moneyBalance = (short) (moneyBalance + QuestReward.HOSE_CD_DELIVERY_MONEY);
                    World.setDialogueTriggerCode(dialogueWorldEntityIndex, DialogueTriggerCode.NONE);
                    hoseDialoguePhase = (byte) -1;
                }
                break;
            case DialogueSpeaker.BELOMOR:
                if (belomorDialoguePhase == 0) {
                    if (dialogueNodeIndex < 3) {
                        dialogueNodeIndex = (byte) (dialogueNodeIndex + 1);
                        dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                    } else if (selectedDialogueChoice == 0) {
                        unlockMapLocation(mapLocationOrder[10]);
                        belomorDialoguePhase = (byte) 1;
                        World.setWorldMode(World.previousWorldMode);
                    } else if (selectedDialogueChoice == 1) {
                        World.setWorldMode(World.previousWorldMode);
                    }
                }
                if (belomorDialoguePhase == 1 || belomorDialoguePhase == 3) {
                    World.setWorldMode(World.previousWorldMode);
                } else if (belomorDialoguePhase == 2) {
                    if (dialogueNodeIndex != 1) {
                        dialogueNodeIndex = (byte) (dialogueNodeIndex + 1);
                        dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                    } else {
                        belomorDialoguePhase = (byte) 3;
                        World.setWorldMode(World.previousWorldMode);
                    }
                }
                break;
            case DialogueSpeaker.KAINAZOVSKIY:
                if (kainazovskiyDialoguePhase != 0) {
                    if (kainazovskiyDialoguePhase == 1) {
                        if (dialogueNodeIndex == 1) {
                            World.setWorldMode(World.previousWorldMode);
                            unlockMapLocation(mapLocationOrder[12]);
                            kainazovskiyDialoguePhase = (byte) 1;
                        } else {
                            dialogueNodeIndex = (byte) (dialogueNodeIndex + 1);
                            dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                        }
                    }
                    if (kainazovskiyDialoguePhase == 2) {
                        World.setWorldMode(World.previousWorldMode);
                        World.setDialogueTriggerCode(dialogueWorldEntityIndex, DialogueTriggerCode.NONE);
                        koboldDialoguePhase = (byte) 2;
                        addInventoryItem(ItemId.QUEST_ITEM_128);
                    }
                } else if (dialogueNodeIndex != 1) {
                    if (dialogueNodeIndex != 6) {
                        dialogueNodeIndex = (byte) (dialogueNodeIndex + 1);
                        dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                    } else {
                        World.setWorldMode(World.previousWorldMode);
                        unlockMapLocation(mapLocationOrder[12]);
                        kainazovskiyDialoguePhase = (byte) 1;
                    }
                } else if (selectedDialogueChoice != 0 || choseToKillManikovskiy) {
                    dialogueNodeIndex = (byte) (dialogueNodeIndex + 3);
                    dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 2);
                }
                break;
            case DialogueSpeaker.COWARD:
                if (cowardDialoguePhase == 0) {
                    if (dialogueNodeIndex == 0) {
                        dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                        dialogueNodeIndex = (byte) (dialogueNodeIndex + 1);
                    } else if (dialogueNodeIndex == 1) {
                        unlockMapLocation(mapLocationOrder[4]);
                        World.setDialogueTriggerCode(dialogueWorldEntityIndex, DialogueTriggerCode.NONE);
                        World.setWorldMode(World.previousWorldMode);
                    }
                }
                break;
            case DialogueSpeaker.WHISTLER:
                if (whistlerDialoguePhase == 0) {
                    if (dialogueNodeIndex == 0) {
                        dialogueNodeIndex = (byte) (dialogueNodeIndex + 1);
                        dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                    } else if (dialogueNodeIndex == 1) {
                        if (selectedDialogueChoice == 0 && (hasInventoryItem(ItemId.FIELD_FIRST_AID_KIT) || hasInventoryItem(ItemId.MILITARY_FIRST_AID_KIT))) {
                            dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                            dialogueTerminalState = true;
                            gaveFirstAidToWhistler = true;
                            if (hasInventoryItem(ItemId.FIELD_FIRST_AID_KIT)) {
                                removeInventoryItem(ItemId.FIELD_FIRST_AID_KIT);
                            } else if (hasInventoryItem(ItemId.MILITARY_FIRST_AID_KIT)) {
                                removeInventoryItem(ItemId.MILITARY_FIRST_AID_KIT);
                            }
                            World.setDialogueTriggerCode(dialogueWorldEntityIndex, DialogueTriggerCode.NONE);
                            mapAvailable = true;
                        } else if (selectedDialogueChoice == 1) {
                            dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 2);
                            dialogueTerminalState = true;
                            addInventoryItem((short) 141);
                            addInventoryItem(ItemId.MOONLIGHT);
                            World.setDialogueTriggerCode(dialogueWorldEntityIndex, DialogueTriggerCode.NONE);
                            mapAvailable = true;
                        }
                    }
                }
                break;
            case DialogueSpeaker.MANIKOVSKIY:
                World.setDialogueTriggerCode(dialogueWorldEntityIndex, DialogueTriggerCode.NONE);
                if (selectedDialogueChoice != 0) {
                    dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 2);
                    unlockMapLocation(mapLocationOrder[8]);
                    experiencePoints = (short) (experiencePoints + QuestReward.MANIKOVSKIY_ASSIGNMENT_XP);
                    dialogueTerminalState = true;
                } else {
                    choseToKillManikovskiy = true;
                    addInventoryItem(ItemId.RADIO);
                    World.setWorldMode(World.previousWorldMode);
                }
                break;
            case DialogueSpeaker.CAP:
                if (dialogueNodeIndex == 2) {
                    unlockMapLocation(mapLocationOrder[7]);
                    World.setDialogueTriggerCode(dialogueWorldEntityIndex, DialogueTriggerCode.NONE);
                    World.setWorldMode(World.previousWorldMode);
                }
                dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                dialogueNodeIndex = (byte) (dialogueNodeIndex + 1);
                break;
            case DialogueSpeaker.KOBOLD:
                if (koboldDialoguePhase == 0) {
                    if (dialogueNodeIndex == 1) {
                        World.setDialogueTriggerCode(dialogueWorldEntityIndex, DialogueTriggerCode.NONE);
                        World.setWorldMode(World.previousWorldMode);
                        addInventoryItem(ItemId.QUEST_ITEM_127);
                        kainazovskiyDialoguePhase = (byte) 2;
                    } else {
                        dialogueNodeIndex = (byte) (dialogueNodeIndex + 1);
                        dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                    }
                }
                if (koboldDialoguePhase == 1) {
                    if (dialogueNodeIndex == 3) {
                        koboldDialoguePhase = (byte) 0;
                        World.mapTravelOriginSublevelId = World.currentSublevelId;
                        World.currentLocationId = 16;
                        World.locationRepeatable[World.currentLocationId] = World.currentLocationId == 1 || World.currentLocationId == 6 || World.currentLocationId == 12;
                        World.locationClosed[World.currentLocationId] = !World.locationRepeatable[World.currentLocationId];
                        World.setWorldMode(WorldModeCode.UNINITIALIZED);
                        World.setDialogueTriggerCode(dialogueWorldEntityIndex, DialogueTriggerCode.NONE);
                    } else {
                        dialogueNodeIndex = (byte) (dialogueNodeIndex + 1);
                        dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                    }
                }
                if (koboldDialoguePhase == 2) {
                    World.setWorldMode((short) 2);
                    World.setDialogueTriggerCode(dialogueWorldEntityIndex, DialogueTriggerCode.NONE);
                    endingCutsceneActive = true;
                }
                break;
            case DialogueSpeaker.GHOST:
                if (dialogueNodeIndex != 4) {
                    dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                    dialogueNodeIndex = (byte) (dialogueNodeIndex + 1);
                } else {
                    Application.instance.playerCount = (byte) 0;
                    World.setTimedWorldMode((short) 11, 5000);
                }
                break;
            case DialogueSpeaker.RADIO:
                if (radioDialoguePhase == 0) {
                    dialogueTerminalState = true;
                    unlockMapLocation(mapLocationOrder[3]);
                    dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                    radioAvailable = false;
                    radioDialoguePhase = (byte) 1;
                } else if (radioDialoguePhase == 1) {
                    if (dialogueNodeIndex != 1) {
                        dialogueNodeIndex = (byte) (dialogueNodeIndex + 1);
                        dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                    } else {
                        dialogueTerminalState = true;
                        unlockMapLocation(mapLocationOrder[9]);
                        dialogueTextPairIndex = (byte) (dialogueTextPairIndex + 1);
                        radioAvailable = false;
                    }
                }
                break;
        }
    }

    private static void handleDialogueInput() {
        if (dialogueChoiceLayout.length != 0) {
            currentDialogueChoiceCount = dialogueChoiceLayout[dialogueNodeIndex];
            if (InputState.leftKeyPressed || InputState.upKeyPressed) {
                InputState.upKeyPressed = false;
                InputState.leftKeyPressed = false;
                selectedDialogueChoice = (byte) Math.max(0, selectedDialogueChoice - 1);
            }
            if (InputState.rightKeyPressed || InputState.downKeyPressed) {
                InputState.downKeyPressed = false;
                InputState.rightKeyPressed = false;
                selectedDialogueChoice = (byte) Math.min(currentDialogueChoiceCount - 1, selectedDialogueChoice + 1);
            }
        }
        if (InputState.rightSoftKeyPressed || InputState.fireKeyPressed) {
            InputState.rightSoftKeyPressed = false;
            InputState.fireKeyPressed = false;
            if (dialogueTerminalState) {
                World.setWorldMode(World.previousWorldMode);
                return;
            }
            advanceDialogue();
            Hud.initializeDialogueTextCache();
            Hud.resetDialogueTitleScroll();
        }
    }

    private static void openPickupScreen() {
        ResourceManager.loadInventoryUiImages();
        Application.instance.showScreen(UiLayout.inventoryController, InventoryContext.ITEM_TRANSFER);
        Application.instance.requestRepaint();
    }

    private static void openMerchantScreen() {
        ResourceManager.loadInventoryUiImages();
        Application.instance.showScreen(UiLayout.inventoryController, InventoryContext.TRADE);
        Application.instance.requestRepaint();
    }

    private static void dispatchWorldEntityInteraction(byte entityIndex) {
        interactionWorldEntityIndex = entityIndex;
        short triggerCode = World.getDialogueTriggerCode(entityIndex);
        if (triggerCode == DialogueTriggerCode.NONE || triggerCode <= DialogueTriggerCode.SPEAKER_RANGE_LAST) {
            if (triggerCode == DialogueTriggerCode.MERCHANT_BASIC) {
                merchantItemIds = new short[]{ItemId.FIELD_FIRST_AID_KIT, ItemId.ANTI_RADIATION_COMPLEX, ItemId.AKS_74U_MAGAZINE, ItemId.AK_47, ItemId.LEATHER_JACKET, ItemId.CHAIN_ARMOR_JACKET};
                openMerchantScreen();
                return;
            }
            if (triggerCode == DialogueTriggerCode.MERCHANT_STANDARD) {
                merchantItemIds = new short[]{ItemId.FIELD_FIRST_AID_KIT, ItemId.MILITARY_FIRST_AID_KIT, ItemId.ANTI_RADIATION_COMPLEX, ItemId.AKS_74U_MAGAZINE, ItemId.AK_47, ItemId.LEATHER_JACKET, ItemId.CHAIN_ARMOR_JACKET, ItemId.MERCENARY_OVERALLS, ItemId.GROZA_OC_14, ItemId.GROZA_OC_14_MAGAZINE};
                openMerchantScreen();
                return;
            } else if (triggerCode == DialogueTriggerCode.MERCHANT_FULL) {
                merchantItemIds = new short[]{ItemId.FIELD_FIRST_AID_KIT, ItemId.MILITARY_FIRST_AID_KIT, ItemId.ANTI_RADIATION_COMPLEX, ItemId.AKS_74U_MAGAZINE, ItemId.AK_47, ItemId.LEATHER_JACKET, ItemId.CHAIN_ARMOR_JACKET, ItemId.MERCENARY_OVERALLS, ItemId.STALKER_OVERALLS, ItemId.GROZA_OC_14, ItemId.GROZA_OC_14_MAGAZINE, ItemId.ENFIELD_L85S, ItemId.ENFIELD_L85S_MAGAZINE};
                openMerchantScreen();
                return;
            } else {
                if (triggerCode != DialogueTriggerCode.NONE) {
                    beginDialogue(triggerCode, entityIndex);
                    return;
                }
                return;
            }
        }
        if (triggerCode < DialogueTriggerCode.UNLOCK_MAP_AND_PICKUP_131 || triggerCode > DialogueTriggerCode.SCRIPTED_LAST) {
            if (triggerCode > DialogueTriggerCode.DIRECT_ITEM_GRANT_ABOVE || triggerCode == ItemId.MAP_UNLOCK) {
                addInventoryItem(triggerCode);
                World.setDialogueTriggerCode(entityIndex, DialogueTriggerCode.NONE);
                return;
            }
            if (triggerCode == DialogueTriggerCode.PICKUP_HOLLOW_AND_MAGAZINE) {
                pickupItemIds = new short[]{ItemId.HOLLOW, ItemId.AKS_74U_MAGAZINE};
                openPickupScreen();
                return;
            } else if (triggerCode != DialogueTriggerCode.AWARD_QUEST_ITEMS_127_140) {
                pickupItemIds = new short[]{triggerCode};
                openPickupScreen();
                return;
            } else {
                addInventoryItem(ItemId.QUEST_ITEM_127);
                addInventoryItem(ItemId.MONEY_100);
                World.setDialogueTriggerCode(entityIndex, DialogueTriggerCode.NONE);
                return;
            }
        }
        if (triggerCode == DialogueTriggerCode.UNLOCK_MAP_AND_PICKUP_131) {
            mapAvailable = true;
            pickupItemIds = new short[]{ItemId.QUEST_ITEM_131};
            openPickupScreen();
        }
        if (triggerCode == DialogueTriggerCode.AWARD_QUEST_ITEMS_140_128) {
            addInventoryItem(ItemId.MONEY_100);
            addInventoryItem(ItemId.QUEST_ITEM_128);
            World.setDialogueTriggerCode(entityIndex, DialogueTriggerCode.NONE);
        }
        if (triggerCode == DialogueTriggerCode.AWARD_127_AND_PICKUP_FLASH) {
            addInventoryItem(ItemId.QUEST_ITEM_127);
            pickupItemIds = new short[]{ItemId.FLASH};
            openPickupScreen();
        }
        if (triggerCode == DialogueTriggerCode.PICKUP_MILITARY_FIRST_AID_KIT) {
            pickupItemIds = new short[]{ItemId.MILITARY_FIRST_AID_KIT};
            openPickupScreen();
        }
        if (triggerCode == DialogueTriggerCode.PICKUP_GROZA_OC_14) {
            pickupItemIds = new short[]{ItemId.GROZA_OC_14};
            openPickupScreen();
        }
        if (triggerCode == DialogueTriggerCode.PICKUP_FIELD_FIRST_AID_KIT) {
            pickupItemIds = new short[]{ItemId.FIELD_FIRST_AID_KIT};
            openPickupScreen();
        }
        if (triggerCode == DialogueTriggerCode.UNLOCK_MAP_AND_PICKUP_BATTERY) {
            mapAvailable = true;
            pickupItemIds = new short[]{ItemId.BATTERY, ItemId.MILITARY_FIRST_AID_KIT};
            openPickupScreen();
        }
        if (triggerCode == DialogueTriggerCode.PICKUP_AK_47) {
            pickupItemIds = new short[]{ItemId.AK_47};
            openPickupScreen();
        }
        if (triggerCode == DialogueTriggerCode.SCRIPTED_LAST) {
            mapAvailable = true;
            World.setDialogueTriggerCode(entityIndex, DialogueTriggerCode.NONE);
        }
    }
}
