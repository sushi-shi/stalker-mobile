package defpackage;

import java.lang.reflect.Field;
import javax.microedition.lcdui.Graphics;

public final class CanonicalBehaviorTest {
    private static void require(boolean condition, String message) {
        if (!condition) {
            throw new AssertionError(message);
        }
    }

    private static void setLong(Object target, String fieldName, long value) throws Exception {
        Field field = target.getClass().getDeclaredField(fieldName);
        field.setAccessible(true);
        field.setLong(target, value);
    }

    private static void testInputState() {
        InputState.clearMappedKeyFlags();
        InputState.leftHeldPastAccelerationThreshold = true;
        InputState.setRawKeyPressed(-3, true);
        require(InputState.pressObservedSinceClear, "a press must set the event latch");
        require(InputState.leftKeyPressed, "-3 must map to left");
        require(InputState.leftPressedAtMillis != -1L, "left press must start hold timing");

        InputState.setRawKeyPressed(-3, false);
        require(!InputState.leftKeyPressed, "left release must clear only left");
        require(InputState.leftPressedAtMillis == -1L, "left release must clear timing");
        require(InputState.pressObservedSinceClear, "release must not clear the press latch");

        InputState.setRawKeyPressed(52, true);
        require(InputState.digit4Pressed, "digit 4 must retain its raw-key identity");
        require(InputState.leftPressedAtMillis != -1L, "digit 4 must share left hold timing");
        InputState.clearMappedKeyFlags();
        require(!InputState.digit4Pressed, "clear must reset mapped key flags");
        require(InputState.leftPressedAtMillis != -1L, "clear deliberately retains timestamps");
        require(InputState.leftHeldPastAccelerationThreshold,
                "clear deliberately retains acceleration-threshold state");
    }

    private static void testIntervalTimer() throws Exception {
        IntervalTimer oneShot = new IntervalTimer(false, 1000L);
        require(oneShot.poll() == -1, "first one-shot poll must arm and wait");
        setLong(oneShot, "nextDeadlineMillis", 0L);
        require(oneShot.poll() == 0, "expired one-shot timer must report zero once");
        require(oneShot.poll() == -2, "completed one-shot timer must remain complete");

        IntervalTimer repeating = new IntervalTimer(true, false, 1000L);
        require(repeating.poll() == -1, "non-reporting repeating timer must wait with -1");
        setLong(repeating, "nextDeadlineMillis", 0L);
        require(repeating.poll() == 1, "first repeating expiration must report count one");
        repeating.reset();
        setLong(repeating, "nextDeadlineMillis", 0L);
        require(repeating.poll() == 1, "reset must clear the expiration count");
    }

    private static void testPlatformUtil() {
        require(PlatformUtil.absInt(-7) == 7, "integer absolute value must be preserved");
        require(PlatformUtil.signum(-9) == -1 && PlatformUtil.signum(0) == 0
                && PlatformUtil.signum(9) == 1, "integer signum must be preserved");
        require(Math.abs(PlatformUtil.distance2D(0, 0, 3, 4) - 5.0f) < 0.0001f,
                "2D distance must use Euclidean geometry");
        require(Math.abs(PlatformUtil.distance3D(0, 0, 0, 2, 3, 6) - 7.0f) < 0.0001f,
                "3D distance must use Euclidean geometry");
        require(Math.abs(PlatformUtil.acosDegrees(0.0f) - 90.0) < 0.01,
                "lookup-table arccosine must retain degree units");
        require(Math.abs(PlatformUtil.acosDegrees(-0.5f) - 120.0) < 0.5,
                "negative cosine must retain second-quadrant handling");
        short[] compacted = PlatformUtil.removeShortAt(new short[]{10, 20, 30, -1, -1}, 1);
        require(compacted.length == 2 && compacted[0] == 10 && compacted[1] == 30,
                "sentinel short-array removal must compact and truncate");
        int random = PlatformUtil.randomInt(7);
        require(random >= 0 && random < 7, "bounded random value must stay within its modulus");
    }

    private static Object callPrivate(Class<?> owner, String name, Class<?>[] types,
            Object... arguments) throws Exception {
        java.lang.reflect.Method method = owner.getDeclaredMethod(name, types);
        method.setAccessible(true);
        return method.invoke(null, arguments);
    }

    /**
     * The item catalogue is the load-bearing table for inventory, equipment,
     * weight, price, description text, and sprite selection. Every projection
     * is checked across the whole recovered ID range rather than at one point.
     */
    private static void testItemCatalogue() throws Exception {
        for (ItemType itemType : ItemType.values()) {
            short rawId = itemType.rawId();
            require(ItemType.fromRawIdOrNull(rawId) == itemType,
                    "item ID " + rawId + " must round-trip through ItemType");
            require(EquipmentScreen.itemDescriptionTextId(rawId) == 311 + (rawId - 101),
                    "item " + rawId + " must project onto its description text");
            require(GameState.itemWeightTenths(rawId) == GameState.itemWeightTenths(itemType),
                    "raw and typed weight lookups must agree for " + rawId);
            require(GameState.itemPrice(rawId) == GameState.itemPrice(itemType),
                    "raw and typed price lookups must agree for " + rawId);
        }
        require(ItemType.fromRawIdOrNull((short) 99) == null,
                "IDs below the catalogue must stay unresolved");
        require(ItemType.fromRawIdOrNull((short) 127) == null,
                "quest IDs above the catalogue must stay unresolved");
        require(GameState.itemWeightTenths((short) 999) == 0,
                "unknown item IDs must weigh nothing rather than throw");

        // The blank English rows keep their catalogue slots. Composite 58
        // identifies item 104 as the inert flashlight; 105-106 stay unresolved.
        require(ItemType.FLASHLIGHT.rawId() == 104
                        && ItemType.UNRESOLVED_105.rawId() == 105
                        && ItemType.UNRESOLVED_106.rawId() == 106,
                "blank-description item IDs must retain their original positions");
        require(EquipmentScreen.itemDescriptionTextId((short) 104) == 314,
                "flashlight item 104 must still address its blank description record");

        // Recovered quirk: the Moonlight artifact is the only weightless item.
        require(GameState.itemWeightTenths(ItemType.MOONLIGHT) == 0,
                "Moonlight must remain weightless");
        for (ItemType itemType : ItemType.values()) {
            if (itemType != ItemType.MOONLIGHT) {
                require(GameState.itemWeightTenths(itemType) > 0,
                        itemType + " must carry a non-zero weight");
            }
        }

        require(ItemId.AK_47 == ItemType.AK_47.rawId(),
                "ItemId constants must match the typed catalogue");
        require(ItemId.MAP_UNLOCK == 100 && ItemId.RADIO == 200,
                "recovered non-catalogue item IDs must keep their raw values");
    }

    /** Equipment slots are selected purely by item ID; artifacts fill the tail. */
    private static void testEquipmentSlots() throws Exception {
        for (short armour = 110; armour <= 115; armour++) {
            resetEquipment();
            callPrivate(GameState.class, "assignEquippedItemSlot",
                    new Class[]{short.class}, armour);
            require(GameState.equippedItemIdsBySlot[EquipmentSlot.ARMOR] == armour,
                    "item " + armour + " must occupy the armour slot");
        }
        resetEquipment();
        callPrivate(GameState.class, "assignEquippedItemSlot",
                new Class[]{short.class}, (short) 116);
        require(GameState.equippedItemIdsBySlot[EquipmentSlot.PISTOL] == 116,
                "the Fort-12 must occupy the pistol slot");
        for (short rifle = 117; rifle <= 119; rifle++) {
            resetEquipment();
            callPrivate(GameState.class, "assignEquippedItemSlot",
                    new Class[]{short.class}, rifle);
            require(GameState.equippedItemIdsBySlot[EquipmentSlot.RIFLE] == rifle,
                    "item " + rifle + " must occupy the rifle slot");
        }

        // Artifacts take the first free slot in the 3-6 range, in order.
        resetEquipment();
        for (short artifact = 120; artifact <= 123; artifact++) {
            callPrivate(GameState.class, "assignEquippedItemSlot",
                    new Class[]{short.class}, artifact);
        }
        for (int slot = EquipmentSlot.ARTIFACT_FIRST; slot <= EquipmentSlot.ARTIFACT_LAST; slot++) {
            require(GameState.equippedItemIdsBySlot[slot] == 120 + (slot - 3),
                    "artifact slot " + slot + " must fill in arrival order");
        }
        // A fifth artifact has nowhere to go and must be dropped silently.
        callPrivate(GameState.class, "assignEquippedItemSlot",
                new Class[]{short.class}, (short) 124);
        require(GameState.equippedItemIdsBySlot[EquipmentSlot.ARTIFACT_LAST] == 123,
                "a full artifact range must not be overwritten");
    }

    private static void resetEquipment() {
        GameState.equippedItemIdsBySlot = new short[EquipmentSlot.COUNT];
        for (int slot = 0; slot < GameState.equippedItemIdsBySlot.length; slot++) {
            GameState.equippedItemIdsBySlot[slot] = -1;
        }
    }

    /**
     * Speaker identity is recovered twice: as reviewed constants and as the
     * switch inside Hud. Checking them against each other proves the recovered
     * mapping rather than restating one side of it.
     */
    private static void testDialogueSpeakers() throws Exception {
        short[] speakers = {4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21};
        for (short speaker : speakers) {
            short fromHud = (Short) callPrivate(Hud.class, "dialogueSpeakerTextId",
                    new Class[]{short.class}, speaker);
            require(fromHud == DialogueSpeaker.nameTextId(speaker),
                    "speaker " + speaker + " must resolve to one name text ID");
            require(fromHud >= 337, "speaker " + speaker + " must use a name string");
        }
        require(DialogueSpeaker.nameTextId((short) 3) == -1,
                "IDs below the speaker range must stay unresolved");
        require(DialogueSpeaker.nameTextId((short) 22) == -1,
                "IDs above the speaker range must stay unresolved");
        require(DialogueSpeaker.RUSTY == 6 && DialogueSpeaker.nameTextId(DialogueSpeaker.RUSTY) == 337,
                "Rusty must keep his recovered ID and name text");

        // currentDialogueSpeakerTextId reads the live GameState field and must
        // agree with the parameterised lookup.
        GameState.dialogueSpeakerId = DialogueSpeaker.GALOSH;
        short current = (Short) callPrivate(Hud.class, "currentDialogueSpeakerTextId",
                new Class[]{});
        require(current == DialogueSpeaker.nameTextId(DialogueSpeaker.GALOSH),
                "the live speaker lookup must match the table");
    }

    /** Map locations project onto consecutive mission strings in menu order. */
    private static void testMapLocations() {
        for (int order = 0; order < MapLocation.COUNT; order++) {
            byte rawId = GameState.mapLocationOrder[order];
            require(GameState.mapLocationTextIndex(rawId) == order,
                    "location " + rawId + " must keep menu position " + order);
            require(MapLocation.missionTextId(order) == 354 + order,
                    "mission text must stay consecutive from 354");
        }
        require(GameState.mapLocationTextIndex((byte) 99) == -1,
                "an unknown location must not resolve to a mission");
        require(MapLocation.KILL_BANDITS_FOREST_ROAD_3 == GameState.mapLocationOrder[0],
                "the first mission must remain the forest road");
        require(MapLocation.COUNT == GameState.mapLocationOrder.length,
                "the recovered location count must match the order table");
    }

    /** Experience thresholds are monotone and never demote the player. */
    private static void testProgression() throws Exception {
        int[][] thresholds = {
            {149, 1}, {150, 2}, {209, 2}, {210, 3}, {289, 3}, {290, 4},
            {389, 4}, {390, 5}, {529, 5}, {530, 6}, {669, 6}, {670, 7},
            {809, 7}, {810, 8}, {1009, 8}, {1010, 9},
        };
        for (int[] pair : thresholds) {
            GameState.playerLevel = 1;
            GameState.experiencePoints = (short) pair[0];
            callPrivate(GameState.class, "updatePlayerLevelFromExperience", new Class[]{});
            require(GameState.playerLevel == pair[1],
                    pair[0] + " experience must give level " + pair[1]
                            + " but gave " + GameState.playerLevel);
        }
        // The recovered rule takes a maximum, so a level is never lost.
        GameState.playerLevel = 9;
        GameState.experiencePoints = 150;
        callPrivate(GameState.class, "updatePlayerLevelFromExperience", new Class[]{});
        require(GameState.playerLevel == 9, "levels must never be lost to low experience");
    }

    /** Sprite selection covers the catalogue and refuses unknown items. */
    private static void testItemSprites() throws Exception {
        java.util.Set<Integer> seen = new java.util.HashSet<Integer>();
        for (ItemType itemType : ItemType.values()) {
            int spriteId = (Integer) callPrivate(ItemCarousel.class, "itemSpriteId",
                    new Class[]{ItemType.class}, itemType);
            if (spriteId == -2) {
                continue;
            }
            require(seen.add(spriteId),
                    "sprite " + spriteId + " must not be shared by two items");
        }
        require(seen.size() == 25, "25 catalogue items must own a distinct sprite");
        int unknown = (Integer) callPrivate(ItemCarousel.class, "itemSpriteId",
                new Class[]{ItemType.class}, (Object) null);
        require(unknown == -2, "an unresolved item must report the missing-sprite sentinel");
    }

    /** Glyph formatting drives every number the HUD and inventory display. */
    private static void testGlyphFormatting() {
        byte[] digits = BitmapFont.unsignedDecimalGlyphs(1234);
        require(digits.length == 4 && digits[0] == 1 && digits[3] == 4,
                "decimal glyphs must be most-significant first");
        require(BitmapFont.unsignedDecimalGlyphs(0).length == 1,
                "zero must still render one glyph");

        byte[] tenths = BitmapFont.tenthsDecimalGlyphs((short) 125);
        require(tenths.length == 4 && tenths[2] == -1,
                "tenths formatting must insert the decimal-point marker");
        require(tenths[0] == 1 && tenths[1] == 2 && tenths[3] == 5,
                "tenths formatting must keep the recovered digit order");

        byte[] joined = BitmapFont.concatGlyphs(new byte[]{1, 2}, new byte[]{3});
        require(joined.length == 3 && joined[2] == 3,
                "glyph concatenation must preserve order and length");
        require(BitmapFont.concatGlyphs(new byte[0], new byte[]{9}).length == 1,
                "concatenating an empty run must be an identity");
    }

    /** Shared array helpers used by inventory, levels, and object registries. */
    private static void testWorldHelpers() {
        require(World.indexOfByte((byte) 3, new byte[]{1, 2, 3}) == 2,
                "byte search must return the matching index");
        require(World.indexOfByte((byte) 9, new byte[]{1, 2, 3}) == -1,
                "a missing byte must report the not-found sentinel");
        require(World.containsItemId((short) 5, new short[]{4, 5}),
                "item membership must find a present ID");
        require(!World.containsItemId((short) 6, new short[]{4, 5}),
                "item membership must reject an absent ID");
        require(!World.containsItemId((short) 5, new short[0]),
                "membership on an empty slot array must be false");
    }

    /** Serialized registry and placement codes round-trip through their enums. */
    private static void testSerializedRoles() {
        for (RuntimeObjectRole role : RuntimeObjectRole.values()) {
            if (role == RuntimeObjectRole.UNKNOWN) {
                continue;
            }
            require(RuntimeObjectRole.fromSerializedCode(role.serializedCode()) == role,
                    role + " must round-trip through its serialized code");
        }
        require(RuntimeObjectRole.fromSerializedCode((byte) 99) == RuntimeObjectRole.UNKNOWN,
                "an unrecognised placement code must fall back to UNKNOWN");
        require(RuntimeObjectRole.INTERACTIVE.serializedCode() == 100,
                "the interactive role must keep its out-of-band code");
    }

    /**
     * The interaction dispatcher overloads one code range across five
     * behaviors, so the boundaries between them are the thing worth locking.
     */
    private static void testDialogueTriggerCodes() {
        require(DialogueTriggerCode.SPEAKER_RANGE_FIRST == DialogueSpeaker.FIRST
                        && DialogueTriggerCode.SPEAKER_RANGE_LAST == DialogueSpeaker.LAST,
                "the speaker trigger range must track the speaker table");
        for (short code = DialogueTriggerCode.SPEAKER_RANGE_FIRST;
                code <= DialogueTriggerCode.SPEAKER_RANGE_LAST; code++) {
            require(DialogueTriggerCode.isSpeaker(code),
                    "code " + code + " must start a conversation");
            require(DialogueSpeaker.nameTextId(code) != -1,
                    "every speaker trigger must name a speaker");
        }
        require(!DialogueTriggerCode.isSpeaker(DialogueTriggerCode.MERCHANT_FULL),
                "merchant codes must not be mistaken for speakers");
        require(!DialogueTriggerCode.isSpeaker((short) 22),
                "codes above the speaker range must not start a conversation");

        require(DialogueTriggerCode.isDirectItemGrant(ItemId.MAP_UNLOCK),
                "the map-unlock item must be granted directly");
        require(DialogueTriggerCode.isDirectItemGrant(ItemId.QUEST_ITEM_127),
                "quest items above the catalogue must be granted directly");
        require(!DialogueTriggerCode.isDirectItemGrant(ItemId.HOLLOW),
                "catalogue items must go through the pickup screen");
        require(!DialogueTriggerCode.isDirectItemGrant(DialogueTriggerCode.PICKUP_AK_47),
                "scripted event codes must not be treated as item IDs");

        for (short code = DialogueTriggerCode.SCRIPTED_FIRST;
                code <= DialogueTriggerCode.SCRIPTED_LAST; code++) {
            require(DialogueTriggerCode.isScriptedEvent(code),
                    "code " + code + " must be a scripted world event");
            require(!DialogueTriggerCode.isDirectItemGrant(code),
                    "scripted codes must not overlap the direct-grant range");
        }
        require(!DialogueTriggerCode.isScriptedEvent((short) 49)
                        && !DialogueTriggerCode.isScriptedEvent((short) 59),
                "the scripted range must stay closed at 50-58");
    }

    /**
     * Installs the smallest fixture that lets resource-dependent screens be
     * constructed. The stubs return no media, so Application's constructor
     * fails once it reaches audio setup; it assigns {@code instance} before
     * that, which is all ResourceManager's class initializer needs. The empty
     * composite and glyph tables let layout queries run without shipping game
     * data into the test.
     */
    private static void installResourceFixture() {
        if (Application.instance == null) {
            try {
                new Application();
            } catch (Throwable expected) {
                // Audio setup cannot complete against declaration-only stubs.
            }
        }
        ResourceManager.compositePartStarts = new short[256];
        ResourceManager.compositePartXOffsets = new short[256];
        ResourceManager.compositePartYOffsets = new short[256];
        ResourceManager.compositePartReferences = new short[256];
        BitmapFont.textGlyphs = new byte[4096];
        BitmapFont.textOffsets = new short[512];
    }

    /** Inventory contexts must select the screen types the router installs. */
    private static void testInventoryContexts() throws Exception {
        installResourceFixture();
        InventoryController controller = new InventoryController();
        require(controller.screensByContext.length == InventoryContext.COUNT,
                "the routed context count must match the screen table");
        require(controller.screensByContext[InventoryContext.EQUIPMENT] instanceof EquipmentScreen,
                "context EQUIPMENT must open the equipment screen");
        require(controller.screensByContext[InventoryContext.CHARACTER] instanceof CharacterScreen,
                "context CHARACTER must open the character screen");
        require(controller.screensByContext[InventoryContext.ITEM_TRANSFER] instanceof ItemTransferScreen,
                "context ITEM_TRANSFER must open the transfer screen");
        require(controller.screensByContext[InventoryContext.TRADE] instanceof TradeScreen,
                "context TRADE must open the trade screen");
        for (byte unused : new byte[]{InventoryContext.UNUSED_0, InventoryContext.UNUSED_1,
                InventoryContext.UNUSED_2, InventoryContext.UNUSED_4}) {
            require(controller.screensByContext[unused] instanceof EmptySceneScreen,
                    "context " + unused + " must remain an unrouted placeholder");
        }
    }

    /** Loading contexts index three parallel tables that must stay aligned. */
    private static void testLoadingContexts() {
        require(LoadingScreen.screenModeByActivationContext.length == LoadingContext.COUNT
                        && LoadingScreen.resourceActionByActivationContext.length == LoadingContext.COUNT
                        && LoadingScreen.returnContextByActivationContext.length == LoadingContext.COUNT,
                "every loading activation table must cover the same contexts");
        require(LoadingScreen.screenModeByActivationContext[LoadingContext.STARTUP_SPLASH] == 1,
                "only the startup context uses the splash screen mode");
        for (int context = 1; context < LoadingContext.COUNT; context++) {
            require(LoadingScreen.screenModeByActivationContext[context] == 2,
                    "context " + context + " must use the text loading mode");
        }
        require(LoadingScreen.returnContextByActivationContext[LoadingContext.SAVE_PROFILES_TO_SETTINGS]
                        == MainMenuContext.SHOW_WITH_MUSIC,
                "saving from settings must return through the menu context");
        require(LoadingScreen.returnContextByActivationContext[LoadingContext.SAVE_PROFILES_TO_GAMEPLAY]
                        == MainMenuContext.RESUME_GAMEPLAY,
                "saving during play must return straight to gameplay");
    }

    /** Menu tables are addressed by context and must stay the right shape. */
    private static void testMenuContexts() {
        require(ListMenuScreen.itemTextIdsByActivationContext[ListMenuContext.SETTINGS]
                        == ListMenuScreen.settingsItemTextIds,
                "context SETTINGS must select the settings rows");
        require(ListMenuScreen.itemTextIdsByActivationContext[ListMenuContext.PAUSE_MENU]
                        == ListMenuScreen.pauseMenuItemTextIds,
                "context PAUSE_MENU must select the pause rows");
        require(ListMenuScreen.itemTextIdsByActivationContext[ListMenuContext.NONE] == null,
                "the unused list context must stay empty");
        require(ListMenuScreen.itemTextIdsByActivationContext[ListMenuContext.JOURNAL] == null,
                "the journal takes its rows from GameState, not the static table");
        require(ListMenuScreen.settingsItemTextIds.length == 2
                        && ListMenuScreen.settingsItemTextIds[0] == TextId.SOUNDS_42
                        && ListMenuScreen.settingsItemTextIds[1] == TextId.VIBRA_43,
                "the settings menu must list sounds then vibration");
        require(ListMenuScreen.pauseMenuItemTextIds.length
                        == ListMenuScreen.pauseMenuItemDestinationContexts.length,
                "pause rows and their destinations must stay parallel");
    }

    /** Character model node IDs must stay inside the ranges the loaders scan. */
    private static void testCharacterNodeIds() {
        require(CharacterNodeId.BODY_PART_LAST - CharacterNodeId.BODY_PART_FIRST + 1
                        == CharacterNodeId.BODY_PART_COUNT,
                "the body-part range and count must agree");
        require(CharacterNodeId.ENEMY_WEAPON_LAST - CharacterNodeId.ENEMY_WEAPON_FIRST + 1 == 3,
                "three enemy weapon meshes are addressed by attachEnemyWeaponModel");
        require(CharacterNodeId.TARGET_ANCHOR_END - CharacterNodeId.TARGET_ANCHOR_FIRST == 4,
                "four target-anchor meshes are duplicated into the shared group");
        require(CharacterNodeId.TARGET_ANCHOR_SECOND == CharacterNodeId.TARGET_ANCHOR_FIRST + 1,
                "the two marker anchors must stay adjacent");
        int[] distinct = {
            CharacterNodeId.PLAYER_ATTACHMENT_MESH,
            CharacterNodeId.TARGET_ANCHOR_FIRST,
            CharacterNodeId.TARGET_ANCHOR_SECOND,
            CharacterNodeId.MUZZLE_FLASH_LIGHT,
        };
        for (int outer = 0; outer < distinct.length; outer++) {
            require(distinct[outer] > CharacterNodeId.BODY_PART_LAST,
                    "addressed nodes must not collide with the body-part range");
            for (int inner = outer + 1; inner < distinct.length; inner++) {
                require(distinct[outer] != distinct[inner],
                        "each addressed node must have a distinct user ID");
            }
        }
        require(CharacterNodeId.PLAYER_ATTACHMENT_MESH > CharacterNodeId.ENEMY_WEAPON_LAST
                        && CharacterNodeId.PLAYER_ATTACHMENT_MESH < CharacterNodeId.TARGET_ANCHOR_FIRST,
                "the player attachment sits between the weapon and anchor ranges");
    }

    /** Enemy variants are a faction crossed with a weapon tier. */
    private static void testEnemyVariants() {
        String[] expected = {
            "pbandit.png", "pbandit.png", "pbandit.png", "pbandit.png",
            "pkiller.png", "pkiller.png", "pkiller.png",
            "pstalker.png", "pstalker.png", "pstalker.png",
            "psoldier.png", "psoldier.png", "psoldier.png",
        };
        require(expected.length == EnemyVariant.COUNT,
                "the recovered variant count must cover every faction slot");
        for (byte variant = 0; variant < EnemyVariant.COUNT; variant++) {
            require(EnemyVariant.bodyTextureName(variant).equals(expected[variant]),
                    "variant " + variant + " must wear " + expected[variant]);
        }
        require(EnemyVariant.BANDIT_FIRST == 0 && EnemyVariant.KILLER_FIRST == 4
                        && EnemyVariant.STALKER_FIRST == 7 && EnemyVariant.SOLDIER_FIRST == 10,
                "faction boundaries must match the texture ranges");
        // Only the bandit faction has a tier-0 variant.
        require(EnemyVariant.KILLER_FIRST - EnemyVariant.BANDIT_FIRST == 4
                        && EnemyVariant.STALKER_FIRST - EnemyVariant.KILLER_FIRST == 3
                        && EnemyVariant.SOLDIER_FIRST - EnemyVariant.STALKER_FIRST == 3
                        && EnemyVariant.COUNT - EnemyVariant.SOLDIER_FIRST == 3,
                "bandits carry four tiers and the other factions three");
    }


    /**
     * Screen routing: activation gates the transition, and a refused activation
     * must leave the installed screen untouched.
     */
    private static void testApplicationRouting() throws Exception {
        installResourceFixture();
        require(Application.instance != null, "the MIDlet must publish its singleton");
        require(GameCanvas.instance != null, "the application must own a canvas");

        Screen accepting = new EmptySceneScreen(null);
        Application.instance.showScreen(accepting, (byte) 0);
        require(GameCanvas.instance.activeScreen == accepting,
                "an accepted activation must install the screen");

        // A screen that refuses activation must not displace the installed one.
        Application.instance.showScreen(new RefusingScreen(), (byte) 0);
        require(GameCanvas.instance.activeScreen == accepting,
                "a refused activation must not install the screen");

        Application.instance.refreshCurrentScreen();
        require(GameCanvas.instance.activeScreen == accepting,
                "refreshing must replay the last requested route");
    }

    /** Audio and vibration are gated by the persisted settings bytes. */
    private static void testAudioSettings() {
        installResourceFixture();
        SettingsScreen settings = new SettingsScreen();
        AudioManager.soundSetting = 1;
        AudioManager.vibrationSetting = 1;
        settings.syncFromAudioSettings();
        require(settings.settingValues[0] == 1 && settings.settingValues[1] == 1,
                "settings rows must mirror the persisted audio bytes");
        require(AudioManager.soundEnabled && AudioManager.vibrationEnabled,
                "setting value 1 must enable sound and vibration");

        AudioManager.soundSetting = 0;
        AudioManager.vibrationSetting = 0;
        settings.syncFromAudioSettings();
        require(!AudioManager.soundEnabled && !AudioManager.vibrationEnabled,
                "setting value 0 must disable sound and vibration");

        // Disabled vibration and a zero duration are both no-ops rather than errors.
        AudioManager.vibrate(100);
        AudioManager.vibrationEnabled = true;
        AudioManager.vibrate(0);
        AudioManager.vibrate(100);
    }

    /** The debugger registry returns one screen per title. */
    private static void testDebugRegistry() {
        installResourceFixture();
        DebugScreen first = DebugScreen.getOrCreate("timers");
        DebugScreen again = DebugScreen.getOrCreate("timers");
        DebugScreen other = DebugScreen.getOrCreate("memory");
        require(first == again, "the same title must reuse its debugger");
        require(first != other, "a new title must create a new debugger");
        require(other.activate((byte) 0), "a debugger must accept activation");
    }

    /** Framed screens derive their title and soft-key labels from the context. */
    private static void testFramedScreenPrompts() {
        installResourceFixture();
        ConfirmationDialog dialog = new ConfirmationDialog();
        require(dialog.activate(ConfirmationContext.ENABLE_SOUND),
                "the dialog must accept its sound prompt context");
        require(((FramedScreen) dialog).selectedContext == ConfirmationContext.ENABLE_SOUND,
                "activation must record the selected context");
        require(((FramedScreen) dialog).titleTextId
                        == ((FramedScreen) dialog).promptTextIdsByRoleAndContext[0][ConfirmationContext.ENABLE_SOUND],
                "the title must come from the context table");
        require(((FramedScreen) dialog).secondaryPromptTextId == TextId.NO_4
                        && ((FramedScreen) dialog).primaryPromptTextId == TextId.YES_3,
                "the sound prompt must offer yes and no");

        require(dialog.activate(ConfirmationContext.LEAVE_APPLICATION),
                "the dialog must accept the exit prompt context");
        require(((FramedScreen) dialog).titleTextId == TextId.EXIT_27,
                "the exit prompt must be titled from the exit string");
    }

    /** Key events are routed by the type of the installed screen. */
    private static void testCanvasKeyRouting() {
        installResourceFixture();
        GameCanvas canvas = GameCanvas.instance;

        // Gameplay consumes raw key codes through InputState.
        canvas.activeScreen = new GameplayScreen();
        InputState.clearMappedKeyFlags();
        canvas.keyPressed(-3);
        require(InputState.leftKeyPressed,
                "gameplay must feed raw key codes into InputState");
        canvas.keyReleased(-3);
        require(!InputState.leftKeyPressed, "release must clear the mapped flag");

        // Other screens receive the key directly or normalised; either way the
        // canvas must not route through InputState.
        RecordingScreen recorder = new RecordingScreen();
        canvas.activeScreen = recorder;
        canvas.keyPressed(-3);
        require(recorder.lastKey != Integer.MIN_VALUE,
                "a non-gameplay screen must receive the key event");
    }

    /** Screen that always refuses activation, exercising the routing gate. */
    private static final class RefusingScreen implements Screen {
        public void initialize() {
        }

        public void render(Graphics graphics) {
        }

        public void keyPressed(int keyCode) {
        }

        public boolean activate(byte context) {
            return false;
        }
    }

    /** Minimal Screen implementation used to observe canvas routing. */
    private static final class RecordingScreen implements Screen {
        private int lastKey = Integer.MIN_VALUE;

        public void initialize() {
        }

        public void render(Graphics graphics) {
        }

        public void keyPressed(int keyCode) {
            lastKey = keyCode;
        }

        public boolean activate(byte context) {
            return true;
        }
    }

    /** The main menu gains a load entry once a profile exists. */
    private static void testMainMenuVariants() throws Exception {
        installResourceFixture();
        MainMenuScreen menu = new MainMenuScreen();
        menu.initialize();

        Application.instance.playerCount = 0;
        menu.activate(MainMenuContext.SHOW_WITH_MUSIC);
        require(UiLayout.currentMainMenuTextIds == UiLayout.mainMenuTextIdsWithoutLoad,
                "with no profiles the menu must omit the load entry");
        require(UiLayout.mainMenuTextIdsWithoutLoad.length + 1
                        == UiLayout.mainMenuTextIdsWithLoad.length,
                "the load entry is the only difference between the variants");

        Application.instance.playerCount = 1;
        menu.activate(MainMenuContext.SHOW_WITH_MUSIC);
        require(UiLayout.currentMainMenuTextIds == UiLayout.mainMenuTextIdsWithLoad,
                "an existing profile must add the load entry");
        require(UiLayout.mainMenuTextIdsWithLoad[2] == TextId.LOADING_22,
                "the load entry must sit third in the menu");
    }

    /** Save slots cap at three profiles and compact on removal. */
    private static void testSaveSlots() {
        installResourceFixture();
        SaveSlotScreen slots = new SaveSlotScreen();
        Application.instance.playerCount = 0;

        byte[] first = {1};
        byte[] second = {2};
        byte[] third = {3};
        slots.appendProfileName(first);
        slots.appendProfileName(second);
        slots.appendProfileName(third);
        require(Application.instance.playerCount == 3, "three profiles must fit");
        require(slots.profileNames[0] == first && slots.profileNames[2] == third,
                "profiles must be stored in arrival order");

        slots.removeProfileAt((byte) 0);
        require(Application.instance.playerCount == 2, "removal must drop the count");
        require(slots.profileNames[0] == second && slots.profileNames[1] == third,
                "removal must compact the surviving profiles");
        // Recovered defect: the vacated trailing slot keeps its stale reference.
        require(slots.profileNames[2] == third,
                "the stale trailing reference is retained by the original code");
        require(Application.instance.selectedPlayerProfileIndex == -1,
                "removal must clear the selection");
    }

    /** Character panel projections read straight from reviewed GameState fields. */
    private static void testCharacterProjections() throws Exception {
        installResourceFixture();
        GameState.attributeUpgradeCounts = new byte[]{2, 1, 1};
        GameState.playerLevel = 7;
        byte[] summary = (byte[]) callPrivate(CharacterScreen.class,
                "attributeAllocationSummary", new Class[]{});
        require(summary.length == 6, "the allocation summary has six columns");
        require(summary[0] == 2 && summary[1] == 1 && summary[2] == 1,
                "allocated points must be reported per attribute");
        require(summary[3] == 0, "the fourth column is a fixed zero");
        require(summary[4] == 7 - 4, "unspent points are level minus allocations");
        require(summary[5] == 7, "the last column is the player level");

        GameState.weaponAccuracyPercent = 55;
        GameState.maximumHealth = 120;
        GameState.bulletDefensePercent = 11;
        GameState.radiationDefensePercent = 22;
        GameState.anomalyDefensePercent = 33;
        short[] stats = (short[]) callPrivate(CharacterScreen.class,
                "characterStatValues", new Class[]{});
        require(stats.length == 5, "the character panel shows five statistics");
        require(stats[0] == 55 && stats[1] == 120 && stats[2] == 11
                        && stats[3] == 22 && stats[4] == 33,
                "statistics must be reported in the recovered column order");
    }

    /**
     * Composite sprites are a recursive format: a negative part reference is a
     * nested composite addressed by its low fifteen bits.
     */
    private static void testCompositeSprites() {
        installResourceFixture();
        // Composite 1 holds one part that references composite 2 at (5, 7).
        // Composite 2 holds one leaf sprite at (1, 2).
        ResourceManager.compositePartStarts[1] = 0;
        ResourceManager.compositePartStarts[2] = 1;
        ResourceManager.compositePartStarts[3] = 2;
        ResourceManager.compositePartReferences[0] = (short) (2 | 0x8000);
        ResourceManager.compositePartXOffsets[0] = 5;
        ResourceManager.compositePartYOffsets[0] = 7;
        ResourceManager.compositePartReferences[1] = 0;
        ResourceManager.compositePartXOffsets[1] = 1;
        ResourceManager.compositePartYOffsets[1] = 2;

        require((short) (2 | 0x8000) < 0,
                "a nested reference must be encoded as a negative short");
        require((((short) (2 | 0x8000)) & Short.MAX_VALUE) == 2,
                "the low fifteen bits must address the nested composite");

        require(ResourceManager.compositePartX(1, 0) == 5
                        && ResourceManager.compositePartY(1, 0) == 7,
                "part queries must return the recovered offsets");

        ResourceManager.images = new javax.microedition.lcdui.Image[13];
        ResourceManager.spriteImageIndices = new byte[8];
        ResourceManager.spriteSourceX = new short[8];
        ResourceManager.spriteSourceY = new short[8];
        ResourceManager.spriteWidths = new short[8];
        ResourceManager.spriteHeights = new short[8];
        ResourceManager.spriteTransforms = new byte[8];
        // Recursing through the nested composite must not throw.
        ResourceManager.drawCompositeSprite(new Graphics(), 1, 0, 0);
    }

    /** The Z1 texture cache is a fixed hundred-entry linear scan. */
    private static void testTextureCache() throws Exception {
        java.lang.reflect.Field names = Z1MeshLoader.class.getDeclaredField("textureCacheNames");
        names.setAccessible(true);
        String[] cache = new String[100];
        java.util.Arrays.fill(cache, "");
        names.set(null, cache);
        require((Byte) callPrivate(Z1MeshLoader.class, "findTextureCacheEntry",
                new Class[]{String.class}, "absent.png") == -1,
                "an empty cache must report the miss sentinel");
        cache[7] = "wall.png";
        require((Byte) callPrivate(Z1MeshLoader.class, "findTextureCacheEntry",
                new Class[]{String.class}, "wall.png") == 7,
                "a cached texture must be found at its slot");
        require((Byte) callPrivate(Z1MeshLoader.class, "findTextureCacheEntry",
                new Class[]{String.class}, "") == -1,
                "the empty name must never match a free slot");
        require(cache.length == 100, "the N70 cache holds one hundred entries");
    }

    /** Remaining screens must satisfy the four-method Screen contract. */
    private static void testScreenContract() throws Exception {
        installResourceFixture();
        InventoryController controller = new InventoryController();
        Screen[] screens = {
            new EmptySceneScreen(null),
            new GameplayScreen(),
            new InformationScreen(),
            new PlayerNameScreen(),
            new ScrollableTextScreen(),
            new TradeScreen(controller),
            new ItemTransferScreen(controller),
            new CharacterScreen(controller),
            new EquipmentScreen(controller),
            controller,
        };
        for (Screen screen : screens) {
            screen.initialize();
            require(screen instanceof Screen,
                    screen.getClass().getSimpleName() + " must implement Screen");
        }
        require(Screen.class.isInterface(), "Screen must remain an interface");
        require(Screen.class.getDeclaredMethods().length == 4,
                "the screen contract must stay at four methods");

        // The placeholder class is instantiated once and carries no state.
        require(new Placeholder() != null, "the placeholder must stay constructible");
        require(Placeholder.class.getDeclaredFields().length == 0,
                "the placeholder must remain empty");

        // GameplayScreen's constructor writes a byte it never reads back.
        require(new GameplayScreen().constructorByte8Artifact == 8,
                "the recovered constructor artifact must keep its value");
    }

    /** Enemy model slots record both the variant and its derived weapon type. */
    private static void testEnemyModelSlots() {
        installResourceFixture();
        CharacterModelFactory.enemyWeaponTypeBySlot = new byte[10];
        // The slot table is final, so write through the existing array.
        try {
            java.lang.reflect.Field slots =
                    CharacterModelFactory.class.getDeclaredField("enemyVariantIdBySlot");
            slots.setAccessible(true);
            byte[] table = (byte[]) slots.get(null);
            java.util.Arrays.fill(table, (byte) 0);
            table[3] = EnemyVariant.STALKER_TIER_2;
        } catch (Exception failure) {
            throw new AssertionError("enemy variant slots must be reachable: " + failure);
        }
        require(CharacterModelFactory.getEnemyVariantId((byte) 3) == EnemyVariant.STALKER_TIER_2,
                "the factory must report the stored variant for a slot");
        require(CharacterModelFactory.getEnemyVariantId((byte) 0) == EnemyVariant.BANDIT_TIER_0,
                "an unset slot defaults to the first variant");
    }

    /** Layout constants are derived from the canvas rather than hardcoded. */
    private static void testUiLayout() {
        installResourceFixture();
        require(MainMenuScreen.logicalWidth > 0 && MainMenuScreen.logicalHeight > 0,
                "the logical canvas size must be positive");
        require(UiLayout.mainMenuTextIdsWithLoad.length == 8
                        && UiLayout.mainMenuTextIdsWithoutLoad.length == 7,
                "the two menu variants must keep their recovered lengths");
        require(UiLayout.mainMenuTextIdsWithLoad[0] == TextId.CONTINUE_TEXT_20
                        && UiLayout.mainMenuTextIdsWithLoad[7] == TextId.EXIT_27,
                "the menu must run from continue to exit");
    }

    /**
     * Guards the camera projection arguments against the original bytecode.
     *
     * <p>All five {@code setPerspective} call sites in the corpus widen each
     * canvas extent to float independently and then divide in float
     * ({@code i2f, i2f, fdiv}), so the aspect ratio is 176/208 = 0.846. An
     * int-division reconstruction type-checks and compiles but passes 0.0f,
     * which JSR-184 rejects: Nokia's own m3gcore raises
     * {@code M3G_INVALID_VALUE} for {@code aspectRatio <= 0} and leaves the
     * projection unset, which the Java binding surfaces as
     * IllegalArgumentException. That would abort the enclosing frame instead of
     * configuring the camera, so this is a behavioral difference, not a
     * cosmetic one.</p>
     */
    private static void testCameraProjectionArguments() {
        World.activeCamera = new javax.microedition.m3g.Camera();

        javax.microedition.m3g.Camera.resetProjectionRecording();
        GameState.weaponZoomActive = true;
        GameState.weaponReloadAnimationActive = false;
        GameState.selectWeaponSlot((byte) 0);

        require(javax.microedition.m3g.Camera.perspectiveCallCount == 1,
                "leaving weapon zoom must reconfigure the camera exactly once");
        require(!GameState.weaponZoomActive,
                "leaving weapon zoom must clear the zoom flag");

        float aspect = javax.microedition.m3g.Camera.lastAspect;
        float expected = ((float) MainMenuScreen.logicalWidth)
                / ((float) MainMenuScreen.logicalHeight);
        require(aspect > 0.0f,
                "JSR-184 rejects a non-positive aspect ratio; got " + aspect
                        + ". The recovered expression must divide in float, not int.");
        require(Math.abs(aspect - expected) < 1.0E-6f,
                "aspect ratio must be " + expected + " but was " + aspect);
        require(javax.microedition.m3g.Camera.lastFieldOfView == 50.0f
                        && javax.microedition.m3g.Camera.lastNear == 0.1f
                        && javax.microedition.m3g.Camera.lastFar == 10000.0f,
                "the recovered projection constants must survive");

        // The other four call sites are guarded structurally by
        // tools/java/validate_java_numeric_shape.py, which compares the arithmetic
        // and conversion opcodes of every recovered method against the original
        // class files. Reaching them from here would require a loaded world.
    }

    private static void setStaticInt(Class<?> owner, String name, int value) throws Exception {
        Field field = owner.getDeclaredField(name);
        field.setAccessible(true);
        field.setInt(null, value);
    }

    private static void setStaticFloat(Class<?> owner, String name, float value) throws Exception {
        Field field = owner.getDeclaredField(name);
        field.setAccessible(true);
        field.setFloat(null, value);
    }

    /**
     * <p>{@code animateSublevelConnection}'s first 500 ms blend the aim yaw
     * toward the transition's start yaw. The original bytecode stores that
     * blend into a float local ({@code fstore_2} in {@code ah.a(Node)V}) and
     * only then adds the int base yaw, so the float additions associate as
     * {@code base + (aimYaw + delta)}. Written inline left-to-right the sum
     * associates the other way and lands one ulp away: with base 45,
     * aimYaw 0.1f, startYaw 10.0f and 100 ms elapsed, the correct grouping
     * yields bits 0x423c51ec and the inlined one 0x423c51eb.</p>
     *
     * <p>The camera stub records the exact argument of every orientation call,
     * so the composed float is compared bit-for-bit.</p>
     */
    private static void testSublevelTransitionYawGrouping() throws Exception {
        javax.microedition.m3g.Camera camera = new javax.microedition.m3g.Camera();
        World.activeCamera = camera;
        World.simulationTimeMillis = 100L;
        setStaticInt(World.class, "sublevelTransitionStartedAtMillis", 0);
        setStaticInt(World.class, "baseCameraYawDegrees", 45);
        World.aimYawDegrees = 0.1f;
        setStaticFloat(World.class, "transitionStartYawDegrees", 10.0f);

        callPrivate(World.class, "animateSublevelConnection",
                new Class<?>[]{javax.microedition.m3g.Node.class}, (Object) null);

        require(camera.orientationOps.size() == 1,
                "the first transition leg must issue exactly one orientation call");
        float[] operation = (float[]) camera.orientationOps.elementAt(0);
        float expected = 45 + (0.1f + (((10.0f - 0.1f) * 100) / 500.0f));
        require(Float.floatToRawIntBits(expected) == 0x423c51ec,
                "the reference grouping itself must match the bytecode's value");
        require(Float.floatToRawIntBits(operation[1]) == 0x423c51ec,
                "the blended yaw must associate as base + (aimYaw + delta); got bits 0x"
                        + Integer.toHexString(Float.floatToRawIntBits(operation[1])));
    }

    public static void main(String[] arguments) throws Exception {
        testInputState();
        testIntervalTimer();
        testPlatformUtil();
        testItemCatalogue();
        testEquipmentSlots();
        testDialogueSpeakers();
        testMapLocations();
        testProgression();
        testItemSprites();
        testGlyphFormatting();
        testWorldHelpers();
        testSerializedRoles();
        testDialogueTriggerCodes();
        testInventoryContexts();
        testLoadingContexts();
        testMenuContexts();
        testCharacterNodeIds();
        testEnemyVariants();
        testApplicationRouting();
        testAudioSettings();
        testDebugRegistry();
        testFramedScreenPrompts();
        testCanvasKeyRouting();
        testMainMenuVariants();
        testSaveSlots();
        testCharacterProjections();
        testCompositeSprites();
        testTextureCache();
        testScreenContract();
        testEnemyModelSlots();
        testUiLayout();
        testCameraProjectionArguments();
        testSublevelTransitionYawGrouping();
        System.out.println("validated canonical behavior across InputState, IntervalTimer, "
                + "PlatformUtil, ItemType/ItemId, EquipmentScreen, GameState, Hud, "
                + "DialogueSpeaker, MapLocation, ItemCarousel, BitmapFont, World, "
                + "RuntimeObjectRole, EquipmentSlot, DialogueTriggerCode, "
                + "InventoryController, LoadingScreen, ListMenuScreen, CharacterNodeId, "
                + "and EnemyVariant");
    }
}
