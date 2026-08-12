package defpackage;

import java.io.DataInputStream;
import java.io.PrintStream;

/**
 * Runs a named scenario against the recovered N70 code and dumps the resulting
 * state. This is the "retail" half of the retail-versus-candidate comparison.
 *
 * <p>Resources are supplied by putting the JAR's non-class entries on the
 * classpath, so {@code getResourceAsStream("/d")} resolves exactly as it does
 * on a device and {@code ResourceManager}'s class initialiser opens the real
 * pack. Nothing on the parse path is stubbed.</p>
 *
 * <p>State is serialised by {@link OracleDump} through reflection, so a
 * scenario names classes rather than fields and cannot silently omit one.</p>
 *
 * <p>Usage: {@code java defpackage.ParseOracle <scenario>}</p>
 */
public final class ParseOracle {

    /**
     * Brings the application far enough up to read resources.
     *
     * <p>{@code Application}'s constructor assigns {@code instance} before it
     * reaches audio setup, which fails against declaration-only stubs. That is
     * all {@code ResourceManager}'s class initialiser needs to open {@code /d}.</p>
     */
    private static void bootstrapApplication() {
        if (Application.instance == null) {
            try {
                new Application();
            } catch (Throwable expected) {
                // Expected: no MMAPI implementation behind the stubs.
            }
        }
    }

    /**
     * The exact order {@code LoadingScreen.bootstrapResourcesAndScreens} uses.
     * The pack is a single sequential stream, so the order is part of the format.
     */
    private static void parseDataPack() throws Exception {
        bootstrapApplication();
        DataInputStream pack = ResourceManager.bootstrapInput;
        if (pack == null) {
            throw new IllegalStateException("ResourceManager.bootstrapInput is null; "
                    + "is the resource directory on the classpath?");
        }
        BitmapFont.loadFont(pack, 0);
        BitmapFont.loadFont(pack, 1);
        BitmapFont.loadTextTable(pack);
        ResourceManager.readSpriteTables(pack);
        BitmapFont.initializeNumberSpriteIds();
    }

    private static void scenarioDataPack(PrintStream out) throws Exception {
        parseDataPack();
        OracleDump.dumpClasses(out, BitmapFont.class, ResourceManager.class, UiLayout.class);
        // How much of the pack the sequential read consumed. A candidate that
        // stops at a different offset has a different understanding of the
        // format even if every table above happens to match.
        OracleDump.value(out, "pack.available", ResourceManager.bootstrapInput.available());
    }

    /**
     * Item, armour, and progression rules. Pure logic with no resources, so it
     * isolates arithmetic differences from parsing differences.
     */
    private static void scenarioItemRules(PrintStream out) throws Exception {
        for (ItemType itemType : ItemType.values()) {
            OracleDump.value(out, "weightTenths." + itemType.name(),
                    GameState.itemWeightTenths(itemType));
            OracleDump.value(out, "price." + itemType.name(),
                    GameState.itemPrice(itemType));
        }

        // The raw serialized-ID boundary, including both ends of the reviewed
        // 101..126 range and values outside it.
        for (short raw : new short[]{99, 100, 101, 113, 126, 127, -1}) {
            OracleDump.value(out, "weightTenthsRaw[" + raw + "]",
                    GameState.itemWeightTenths(raw));
            OracleDump.value(out, "priceRaw[" + raw + "]", GameState.itemPrice(raw));
        }

        GameState.ArmorStats[] armour = {
            GameState.leatherJacketStats, GameState.chainArmorJacketStats,
            GameState.mercenaryOverallsStats, GameState.sevaFlakJacketStats,
            GameState.stalkerOverallsStats, GameState.ecologistSsp99Stats,
        };
        String[] armourNames = {
            "leatherJacketStats", "chainArmorJacketStats", "mercenaryOverallsStats",
            "sevaFlakJacketStats", "stalkerOverallsStats", "ecologistSsp99Stats",
        };
        for (int index = 0; index < armour.length; index++) {
            String name = "armor." + armourNames[index] + ".";
            OracleDump.value(out, name + "bullet", armour[index].bulletDefensePercent());
            OracleDump.value(out, name + "radiation", armour[index].radiationDefensePercent());
            OracleDump.value(out, name + "anomaly", armour[index].anomalyDefensePercent());
            OracleDump.value(out, name + "price", armour[index].price());
        }

        // Every static field, so a wrong initial value in the candidate's
        // generated field block fails here rather than sitting undetected.
        OracleDump.dumpClasses(out, GameState.class);

        // The nine money pickups, driven through `addInventoryItem` -- which is
        // how they are actually collected, because money and the map unlock are
        // the two item classes that activate themselves the moment they land in
        // the inventory.
        //
        // Each one writes `GameState.moneyNotificationAmount` (an `int` on
        // `GameState`) and calls `Hud.startMoneyNotification()`, which writes
        // `moneyNotificationActive` and `moneyNotificationFrame` (a `boolean`
        // and a `byte` on `Hud`). All three are dumped, because they live on
        // two different classes and a reconstruction that put them on one would
        // still balance.
        //
        // Runs after the field dump above so every key before this keeps the
        // class-initialised value it had.
        java.lang.reflect.Field notificationFrame =
                Hud.class.getDeclaredField("moneyNotificationFrame");
        notificationFrame.setAccessible(true);
        StringBuffer pickups = new StringBuffer();
        for (short itemId = (short) 139; itemId <= (short) 149; itemId++) {
            GameState.resetForNewGame();
            GameState.moneyNotificationAmount = -1;
            Hud.moneyNotificationActive = false;
            notificationFrame.setByte(null, (byte) 7);
            short balanceBefore = GameState.moneyBalance;
            GameState.addInventoryItem(itemId);
            pickups.append(itemId).append('=')
                   .append(GameState.moneyNotificationAmount).append('/')
                   .append(GameState.moneyBalance - balanceBefore).append('/')
                   .append(Hud.moneyNotificationActive ? 1 : 0).append('/')
                   .append(notificationFrame.getByte(null)).append('/')
                   .append(GameState.inventoryItemCount).append(',');
        }
        OracleDump.value(out, "money.pickups", pickups.toString());

        // Buying and selling, the only readers of `tryApplyTradeMoneyDelta`'s
        // duplicate price table. `TradeRules` directs the reimplementation to
        // derive that delta from `itemPrice` instead of carrying the table
        // twice, so this is where the two are proved entry for entry -- and
        // where the buy guard (which restores the balance rather than letting
        // it go negative) and the unconditional sell credit are compared.
        StringBuffer trades = new StringBuffer();
        for (short itemId = (short) 101; itemId <= (short) 126; itemId++) {
            for (int balance : new int[]{0, 250, 5000}) {
                GameState.resetForNewGame();
                GameState.moneyBalance = (short) balance;
                GameState.buyItem(itemId);
                trades.append("buy").append(itemId).append('@').append(balance).append('=')
                      .append(GameState.moneyBalance).append('/')
                      .append(GameState.inventoryItemCount).append('/')
                      .append(GameState.currentCarryWeightTenths).append(',');
                GameState.resetForNewGame();
                GameState.moneyBalance = (short) balance;
                GameState.addInventoryItem(itemId);
                GameState.sellItem(itemId);
                trades.append("sell").append(itemId).append('@').append(balance).append('=')
                      .append(GameState.moneyBalance).append('/')
                      .append(GameState.inventoryItemCount).append('/')
                      .append(GameState.currentCarryWeightTenths).append(',');
            }
        }
        OracleDump.value(out, "trade.buySell", trades.toString());

        // `upgradeAttribute`: the accuracy row compounds by a tenth of itself
        // while the other two step by flat amounts, and the guard stops the
        // whole method once the three counts have consumed the player level --
        // so five presses at level 1 spend exactly one point.
        StringBuffer upgrades = new StringBuffer();
        for (int level = 1; level <= 4; level++) {
            for (byte attribute = 0; attribute < 3; attribute++) {
                GameState.resetForNewGame();
                GameState.playerLevel = (short) level;
                for (int step = 0; step < 5; step++) {
                    GameState.upgradeAttribute(attribute);
                }
                upgrades.append(level).append(':').append(attribute).append('=')
                        .append(GameState.weaponAccuracyPercent).append('/')
                        .append(GameState.maximumHealth).append('/')
                        .append(GameState.maximumCarryWeightTenths).append('/')
                        .append(GameState.attributeUpgradeCounts[attribute]).append(',');
            }
        }
        OracleDump.value(out, "trade.upgradeAttribute", upgrades.toString());
    }

    /**
     * Sweeps the recovered trigonometry over a fixed grid of inputs.
     *
     * <p>Pure functions of a float, so this isolates arithmetic from parsing
     * and from wall-clock time. It deliberately samples across the three
     * inversions in the shipped sine table (indices 79/80, 125/126, 132/133),
     * where the binary search in {@code findSineIndex} can terminate on either
     * side of a non-monotonic pair.</p>
     */
    private static void scenarioPlatformUtil(PrintStream out) throws Exception {
        java.lang.reflect.Method findSineIndex =
                PlatformUtil.class.getDeclaredMethod("findSineIndex", Float.TYPE);
        findSineIndex.setAccessible(true);
        java.lang.reflect.Method inverseSine =
                PlatformUtil.class.getDeclaredMethod("inverseSineDegrees", Float.TYPE);
        inverseSine.setAccessible(true);

        // A regular sweep plus exact hits on the inverted pairs.
        float[] probes = new float[221];
        for (int step = 0; step <= 200; step++) {
            probes[step] = (step - 100) / 100.0f;
        }
        float[] inversions = {
            0.73f, 0.73135f, 0.7305f, 0.732f,
            0.994968f, 0.995f, 0.99498f, 0.9952f,
            0.997f, 0.99725f, 0.9971f, 0.9974f,
            0.0f, 1.0f, -1.0f, 0.5f, -0.5f, 0.87f, 0.99999f, 1.5f,
        };
        System.arraycopy(inversions, 0, probes, 201, inversions.length);

        for (float probe : probes) {
            String key = Integer.toString(Float.floatToRawIntBits(probe));
            OracleDump.value(out, "findSineIndex[" + key + "]",
                    findSineIndex.invoke(null, probe));
            OracleDump.value(out, "inverseSineDegrees[" + key + "]",
                    inverseSine.invoke(null, probe));
            OracleDump.value(out, "acosDegrees[" + key + "]",
                    PlatformUtil.acosDegrees(probe));
        }

        // Distances exercise the float-then-double sqrt round trip.
        float[][] segments = {
            {0f, 0f, 3f, 4f}, {1.5f, -2.25f, -7.75f, 11.125f}, {0f, 0f, 0f, 0f},
        };
        for (float[] segment : segments) {
            OracleDump.value(out, "distance2D" + java.util.Arrays.toString(segment),
                    PlatformUtil.distance2D(segment[0], segment[1], segment[2], segment[3]));
        }
        OracleDump.value(out, "distance3D",
                PlatformUtil.distance3D(0f, 0f, 0f, 2f, 3f, 6f));

        for (int value : new int[]{0, 1, -1, 7, -7, Integer.MIN_VALUE, Integer.MAX_VALUE}) {
            OracleDump.value(out, "signum[" + value + "]", PlatformUtil.signum(value));
            OracleDump.value(out, "absInt[" + value + "]", PlatformUtil.absInt(value));
        }
    }

    /**
     * Measures every record of the real string table with both fonts.
     *
     * <p>This is the text-layout half of the lifecycle: glyph advance, range
     * measurement, and record extents over the actual {@code /d} data rather
     * than a synthetic fixture. It exercises the control-glyph masking path,
     * where any index at or below {@code WRAPPED_GLYPH_THRESHOLD} collapses
     * onto glyph 0.</p>
     *
     * <p>{@code fitEndIndex} has its own focused sweep below. Retail's
     * exception handler returns the last glyph index when fitting walks off
     * the array.</p>
     */
    private static void scenarioTextLayout(PrintStream out) throws Exception {
        parseDataPack();

        int recordCount = BitmapFont.textOffsets.length - 1;
        OracleDump.value(out, "textRecordCount", recordCount);

        for (int fontIndex = 0; fontIndex < 2; fontIndex++) {
            for (int textId = 0; textId < recordCount; textId++) {
                byte[] glyphs = BitmapFont.copyTextGlyphs(textId);
                String key = "font" + fontIndex + ".text" + textId;
                OracleDump.value(out, key + ".length", BitmapFont.textLength(textId));
                OracleDump.value(out, key + ".width",
                        BitmapFont.measureGlyphRange(fontIndex, glyphs, 0, glyphs.length));
            }
            OracleDump.value(out, "font" + fontIndex + ".height",
                    BitmapFont.fontHeight(fontIndex));
        }

        // Every glyph index the advance path can actually serve. The sweep
        // stops at -12: an index at or below WRAPPED_GLYPH_THRESHOLD is masked
        // with 0xFF, which lands past the end of this build's 118-entry width
        // table and throws. That branch is dormant with real text records, so
        // it is documented rather than swept.
        for (int fontIndex = 0; fontIndex < 2; fontIndex++) {
            for (int glyph = -12; glyph < 118; glyph++) {
                OracleDump.value(out, "advance.font" + fontIndex + "[" + glyph + "]",
                        BitmapFont.glyphAdvance(fontIndex, glyph));
            }
        }
    }

    /**
     * Parses the `objects` registry and every level `l0`..`l16`.
     *
     * <p>Runs the recovered {@code World.loadObjectRegistry} and
     * {@code World.parseLevel} over the real payloads and dumps every array
     * they fill, including the derived viewpoint destinations and the Z
     * negation applied by {@code normalizeLevelCoordinates}.</p>
     *
     * <p>Both parsers are private and both swallow their exceptions, so they
     * are invoked reflectively and the resulting {@code World} statics are read
     * back rather than any return value.</p>
     */
    private static void scenarioLevelParse(PrintStream out) throws Exception {
        bootstrapApplication();

        java.lang.reflect.Method loadRegistry =
                World.class.getDeclaredMethod("loadObjectRegistry");
        loadRegistry.setAccessible(true);
        loadRegistry.invoke(null);

        OracleDump.value(out, "objectsLoaded", readBoolean("objectsLoaded"));
        dumpWorldArray(out, "registry", "objectTypes");
        dumpWorldArray(out, "registry", "objectSubtypes");
        dumpWorldArray(out, "registry", "objectModelPaths");
        dumpWorldArray(out, "registry", "objectTexturePaths");
        dumpWorldArray(out, "registry", "objectRenderModes");
        dumpWorldArray(out, "registry", "objectFlags");
        dumpWorldArray(out, "registry", "characterAttachmentNodeIds");
        dumpWorldArray(out, "registry", "characterInitialAnimationTimeUnits");
        dumpWorldArray(out, "registry", "objectScales");

        java.lang.reflect.Method parseLevel =
                World.class.getDeclaredMethod("parseLevel", Integer.TYPE);
        parseLevel.setAccessible(true);

        String[] levelArrays = {
            "sectionHeaders", "viewpointCountBySublevel", "viewpointRecords",
            "viewpointRequiredItemIds", "viewpointDestinations",
            "transitionPathCountBySublevel", "transitionPathRecords",
            "sceneryCountBySublevel", "sceneryInstanceRecords",
            "lightCountBySublevel", "lightInstanceRecords",
            "orientedPropCountBySublevel", "orientedPropRecords",
            "interactiveCountBySublevel", "interactiveRecords",
            "enemyCountBySublevel", "enemySpawnRecords",
            "clearRewardCountBySublevel", "sublevelClearRewardItemIds",
            "sectionLinkTargetOrRadiationClass", "sectionLinkKind",
        };

        for (int locationId = 0; locationId <= 16; locationId++) {
            parseLevel.invoke(null, locationId);
            String prefix = "l" + locationId;
            OracleDump.value(out, prefix + ".currentSublevelId", readByte("currentSublevelId"));
            OracleDump.value(out, prefix + ".currentConnectionIndex",
                    readByte("currentConnectionIndex"));
            OracleDump.value(out, prefix + ".sublevelCount", readByte("sublevelCount"));
            for (String name : levelArrays) {
                dumpWorldArray(out, prefix, name);
            }
        }
    }

    private static java.lang.reflect.Field worldField(String name) throws Exception {
        java.lang.reflect.Field field = World.class.getDeclaredField(name);
        field.setAccessible(true);
        return field;
    }

    private static Object readBoolean(String name) throws Exception {
        return worldField(name).getBoolean(null);
    }

    private static Object readByte(String name) throws Exception {
        return worldField(name).getByte(null);
    }

    private static void dumpWorldArray(PrintStream out, String prefix, String name)
            throws Exception {
        OracleDump.value(out, prefix + "." + name, worldField(name).get(null));
    }

    /**
     * Emits the `qpmrsp` save record produced by the recovered `saveGame`.
     *
     * <p>This is the byte-exactness case that matters most: the record is an
     * unversioned, fixed-order stream with no header, no field count and no
     * terminator, so the layout <em>is</em> the format. A save written by the
     * original has to load in the port and vice versa.</p>
     *
     * <p>The world/game statics are set to a fixed synthetic state first, so the
     * record is deterministic and does not depend on a loaded level. The record
     * is dumped as raw bytes rather than as decoded fields, so a field written
     * in the wrong order or at the wrong width fails even when every individual
     * value is right.</p>
     */
    private static void scenarioSaveRoundTrip(PrintStream out) throws Exception {
        bootstrapApplication();

        World.currentLocationId = 5;
        World.locationClosed[3] = true;
        World.locationUnlocked[0] = true;
        World.locationUnlocked[9] = true;
        World.locationRepeatable[16] = true;

        GameState.inventoryItemCount = 4;
        GameState.inventoryItemIds[0] = 101;
        GameState.inventoryItemIds[1] = 117;
        GameState.inventoryItemIds[2] = 126;
        GameState.inventoryItemIds[3] = -1;
        GameState.equippedItemIdsBySlot =
                new short[]{117, 116, 113, -1, 120, -1, -1};
        GameState.currentWeaponSlot = 2;
        GameState.currentHealth = 73;
        GameState.currentCarryWeightTenths = 212;
        GameState.moneyBalance = 1234;
        GameState.maximumHealth = 120;
        GameState.maximumCarryWeightTenths = 400;
        GameState.weaponAccuracyPercent = 65;
        GameState.bulletDefensePercent = 45;
        GameState.radiationDefensePercent = 20;
        GameState.anomalyDefensePercent = 30;
        GameState.playerLevel = 7;
        GameState.experiencePoints = 890;
        GameState.attributeUpgradeCounts = new byte[]{2, 1, 4};
        GameState.weaponAmmoBySlot = new short[]{30, 12, 0, 7};

        GameState.parentDialoguePhase = 0;
        GameState.rustyDialoguePhase = 1;
        GameState.cowardDialoguePhase = 2;
        GameState.whistlerDialoguePhase = 3;
        GameState.wonkDialoguePhase = 4;
        GameState.fenceDialoguePhase = 5;
        GameState.galoshDialoguePhase = 6;
        GameState.hoseDialoguePhase = 7;
        GameState.radioDialoguePhase = 8;
        GameState.ghostDialoguePhase = 9;
        GameState.kainazovskiyDialoguePhase = 10;
        GameState.moleDialoguePhase = 11;
        GameState.muzzleDialoguePhase = 12;
        GameState.capDialoguePhase = 13;
        GameState.manikovskiyDialoguePhase = 14;
        GameState.gutalinDialoguePhase = 15;
        GameState.belomorDialoguePhase = 16;
        GameState.koboldDialoguePhase = 17;

        GameState.gaveFirstAidToWhistler = true;
        GameState.choseToKillManikovskiy = false;
        Hud.mapTravelStartLocation = 6;

        ResourceManager.saveGame();

        byte[] record = javax.microedition.rms.RecordStore.lastReplacedRecord("qpmrsp");
        if (record == null) {
            throw new IllegalStateException("saveGame wrote no qpmrsp record");
        }
        OracleDump.value(out, "qpmrsp.length", record.length);
        OracleDump.value(out, "qpmrsp.bytes", record);

        ResourceManager.saveSettings();
        byte[] settings = javax.microedition.rms.RecordStore.lastReplacedRecord("qpset");
        OracleDump.value(out, "qpset.bytes", settings);

        // The other half: load the record back and compare the *state*, not the
        // bytes.
        //
        // Every field the record carries is scrambled to a sentinel first, so a
        // load that skips one shows up as the sentinel rather than as the value
        // it happened to already have. The record was written from live statics
        // above, so "the load worked" means every one of them comes back.
        World.currentLocationId = -99;
        for (int index = 0; index < World.locationClosed.length; index++) {
            World.locationClosed[index] = true;
            World.locationUnlocked[index] = true;
            World.locationRepeatable[index] = true;
        }
        GameState.inventoryItemCount = 0;
        GameState.inventoryItemIds = new short[100];
        GameState.equippedItemIdsBySlot = new short[]{-9, -9, -9, -9, -9, -9, -9};
        GameState.currentWeaponSlot = (byte) 3;
        GameState.weaponSwitchAnimationActive = false;
        GameState.weaponReloadAnimationActive = false;
        // Private on `GameState`, so reached the way every other private field
        // in this file is: by reflection, not by widening the reconstruction.
        java.lang.reflect.Field transitionSoundPlayed =
                GameState.class.getDeclaredField("weaponTransitionSoundPlayed");
        transitionSoundPlayed.setAccessible(true);
        transitionSoundPlayed.setBoolean(null, true);
        GameState.previousWeaponSlot = (byte) 0;
        GameState.currentHealth = (short) -1;
        GameState.currentCarryWeightTenths = (short) -1;
        GameState.moneyBalance = (short) -1;
        GameState.maximumHealth = (short) -1;
        GameState.maximumCarryWeightTenths = (short) -1;
        GameState.weaponAccuracyPercent = (byte) -1;
        GameState.bulletDefensePercent = (byte) -1;
        GameState.radiationDefensePercent = (byte) -1;
        GameState.anomalyDefensePercent = (byte) -1;
        GameState.playerLevel = (short) -1;
        GameState.experiencePoints = (short) -1;
        GameState.attributeUpgradeCounts = new byte[]{-1, -1, -1};
        GameState.weaponAmmoBySlot = new short[]{-1, -1, -1, -1};
        GameState.parentDialoguePhase = (byte) -1;
        GameState.rustyDialoguePhase = (byte) -1;
        GameState.cowardDialoguePhase = (byte) -1;
        GameState.whistlerDialoguePhase = (byte) -1;
        GameState.wonkDialoguePhase = (byte) -1;
        GameState.fenceDialoguePhase = (byte) -1;
        GameState.galoshDialoguePhase = (byte) -1;
        GameState.hoseDialoguePhase = (byte) -1;
        GameState.radioDialoguePhase = (byte) -1;
        GameState.ghostDialoguePhase = (byte) -1;
        GameState.kainazovskiyDialoguePhase = (byte) -1;
        GameState.moleDialoguePhase = (byte) -1;
        GameState.muzzleDialoguePhase = (byte) -1;
        GameState.capDialoguePhase = (byte) -1;
        GameState.manikovskiyDialoguePhase = (byte) -1;
        GameState.gutalinDialoguePhase = (byte) -1;
        GameState.belomorDialoguePhase = (byte) -1;
        GameState.koboldDialoguePhase = (byte) -1;
        GameState.gaveFirstAidToWhistler = false;
        GameState.choseToKillManikovskiy = true;
        Hud.mapTravelStartLocation = (byte) -1;

        ResourceManager.loadGame();

        // `loadGame` calls `GameState.selectWeaponSlot(GameState.currentWeaponSlot)`
        // **mid-stream**, right after reading the slot and before the six stat
        // shorts (`ResourceManager.java:195`). These four are what that call
        // writes, and none of them is in the record: a decoder that fills a
        // struct and assigns afterwards produces the same twenty-four saved
        // values and a different four here.
        //
        // `previousWeaponSlot` comes back as the *saved* slot rather than the
        // scrambled 3, because the read lands in `currentWeaponSlot` before
        // `selectWeaponSlot` copies it across. It is still a discriminator: the
        // scramble set it to 0.
        OracleDump.value(out, "loaded.previousWeaponSlot", GameState.previousWeaponSlot);
        OracleDump.value(out, "loaded.weaponSwitchAnimationActive",
                GameState.weaponSwitchAnimationActive);
        OracleDump.value(out, "loaded.weaponSwitchStartedAtWorldMillis",
                GameState.weaponSwitchStartedAtWorldMillis);
        OracleDump.value(out, "loaded.weaponTransitionSoundPlayed",
                transitionSoundPlayed.getBoolean(null));
        OracleDump.value(out, "loaded.mapTravelStartLocation", Hud.mapTravelStartLocation);

        // Re-saving the loaded state must reproduce the record byte for byte.
        // That is the round trip proper: encode, scramble, decode, encode.
        ResourceManager.saveGame();
        OracleDump.value(out, "reloaded.qpmrsp.bytes",
                javax.microedition.rms.RecordStore.lastReplacedRecord("qpmrsp"));

        // And the whole of both classes, so a field restored to the wrong value
        // fails here even when the re-encoded bytes happen to agree.
        OracleDump.dumpClasses(out, GameState.class);
        OracleDump.value(out, "loaded.currentLocationId", World.currentLocationId);
        OracleDump.value(out, "loaded.locationClosed", World.locationClosed);
        OracleDump.value(out, "loaded.locationUnlocked", World.locationUnlocked);
        OracleDump.value(out, "loaded.locationRepeatable", World.locationRepeatable);

        // The record's length is carried by `inventoryItemCount` and nothing
        // else, so a decoder that assumes a count reads the following fields
        // from the wrong offsets -- or, worse, happens to agree on the one
        // count the scenario above used. Three more sizes, each saved and
        // loaded back, pin the count as *data*.
        //
        // Runs last: it overwrites the inventory the dump above compared.
        StringBuffer counts = new StringBuffer();
        int[] sizes = {0, 1, 9};
        for (int scan = 0; scan < sizes.length; scan++) {
            int count = sizes[scan];
            GameState.inventoryItemCount = (short) count;
            GameState.inventoryItemIds = new short[100];
            for (int index = 0; index < count; index++) {
                GameState.inventoryItemIds[index] = (short) (101 + index);
            }
            ResourceManager.saveGame();
            byte[] sized = javax.microedition.rms.RecordStore.lastReplacedRecord("qpmrsp");
            GameState.inventoryItemCount = (short) 99;
            GameState.inventoryItemIds = new short[100];
            ResourceManager.loadGame();
            counts.append(count).append('=').append(sized.length).append('/')
                  .append(GameState.inventoryItemCount).append('[');
            for (int index = 0; index < 10; index++) {
                counts.append(GameState.inventoryItemIds[index]);
                counts.append(index == 9 ? ']' : ',');
            }
            // The stat that follows the inventory in the stream, so a decoder
            // that read the wrong number of shorts lands here.
            counts.append('h').append(GameState.currentHealth).append(',');
        }
        OracleDump.value(out, "loaded.inventoryCounts", counts.toString());
    }

    /**
     * Records the draw calls `BitmapFont` issues for every real text record.
     *
     * <p>Comparing rendered <em>pixels</em> between the recovered Java and the
     * port would need the rasteriser written twice. What belongs to the game is
     * the ordered sequence of draw calls — what it draws, where, with which
     * source rectangle and anchor — so that is what is compared. The rasteriser
     * is verified separately against its own goldens.</p>
     */
    private static void scenarioTextRender(PrintStream out) throws Exception {
        parseDataPack();

        // BitmapFont.drawGlyph draws through GameCanvas.currentGraphics, not
        // through any Graphics handed to it, so that is the one to install.
        javax.microedition.lcdui.Graphics graphics =
                javax.microedition.lcdui.Image.createImage(1, 1).getGraphics();
        GameCanvas.currentGraphics = graphics;
        Hud.graphics = graphics;

        int recordCount = BitmapFont.textOffsets.length - 1;
        for (int fontIndex = 0; fontIndex < 2; fontIndex++) {
            for (int textId = 0; textId < recordCount; textId++) {
                javax.microedition.lcdui.Graphics.resetRecording();
                BitmapFont.drawText(fontIndex, textId, 10, 20, 0);
                String[] recorded = javax.microedition.lcdui.Graphics.recordedCalls();
                OracleDump.value(out,
                        "draw.font" + fontIndex + ".text" + textId + ".count", recorded.length);
                OracleDump.value(out,
                        "draw.font" + fontIndex + ".text" + textId, recorded);
            }
        }

        // Anchors change the origin the run starts from. Only 0..11 with
        // horizontal bits != 3 are representable: `anchorShiftCounts` has three
        // entries and is indexed both by `anchor & 3` and by `anchor >>> 2`, so
        // anything outside that range throws ArrayIndexOutOfBounds. Standard
        // MIDP anchors such as BOTTOM (32) are therefore *not* usable here.
        for (int anchor : new int[]{0, 1, 2, 4, 5, 6, 8, 9, 10}) {
            javax.microedition.lcdui.Graphics.resetRecording();
            BitmapFont.drawText(0, 20, 40, 60, anchor);
            OracleDump.value(out, "anchor[" + anchor + "]",
                    javax.microedition.lcdui.Graphics.recordedCalls());
        }
    }

    /**
     * Runs `GameState.resetForNewGame` and dumps every resulting field.
     *
     * <p>This is the whole start-of-game path: the inventory and equipment
     * arrays clear, the eighteen dialogue phases reset (kobold to 1, the rest to
     * 0), stats return to their starting values, and the pistol is added and
     * activated -- which in turn assigns the pistol equipment slot and selects
     * weapon slot 0.</p>
     */
    private static void scenarioNewGame(PrintStream out) throws Exception {
        bootstrapApplication();
        GameState.resetForNewGame();
        OracleDump.dumpClasses(out, GameState.class);
    }

    /**
     * Drives `resolveHostileAttack` through a long seeded sequence.
     *
     * <p>`PlatformUtil.randomInt` is `(nextInt() & MAX_VALUE) % bound`, not
     * `nextInt(bound)`, so the roll stream is only reproducible if the RNG
     * matches bit for bit. The seed is forced through reflection and the health
     * trace is dumped after every resolution, which pins both the roll sequence
     * and the damage arithmetic.</p>
     */
    private static void scenarioCombatRolls(PrintStream out) throws Exception {
        bootstrapApplication();

        // `PlatformUtil.random` is `static final`, so it cannot be replaced.
        // Reseeding the existing instance reaches the same state:
        // `setSeed(s)` and `new Random(s)` both scramble to `(s ^ MULT) & MASK`.
        java.lang.reflect.Field randomField =
                PlatformUtil.class.getDeclaredField("random");
        randomField.setAccessible(true);
        java.util.Random random = (java.util.Random) randomField.get(null);
        java.lang.reflect.Method resolve =
                GameState.class.getDeclaredMethod("resolveHostileAttack");
        resolve.setAccessible(true);

        for (int weapon = 0; weapon < 4; weapon++) {
            for (int defence : new int[]{0, 25, 50, 99, 100}) {
                random.setSeed(1234567L);
                GameState.resetForNewGame();
                GameState.bulletDefensePercent = (byte) defence;

                World.enemyDamageWindowActive = true;
                World.activeEnemyIndex = 0;
                World.endingCutsceneSecondPhase = false;
                World.radiationDamageActive = false;
                CharacterModelFactory.enemyWeaponTypeBySlot =
                        new byte[LevelLimits.MAX_INSTANCES_PER_SECTION];
                CharacterModelFactory.enemyWeaponTypeBySlot[0] = (byte) weapon;

                StringBuffer trace = new StringBuffer();
                for (int round = 0; round < 64; round++) {
                    GameState.damageAppliedForCurrentEnemyAction = false;
                    resolve.invoke(null);
                    trace.append(GameState.currentHealth).append(',');
                }
                OracleDump.value(out,
                        "combat.weapon" + weapon + ".defence" + defence, trace.toString());
                OracleDump.value(out,
                        "combat.weapon" + weapon + ".defence" + defence + ".finalHealth",
                        GameState.currentHealth);
            }
        }
    }

    /**
     * Runs `beginDialogue` for every speaker at every reachable phase.
     *
     * <p>Sweeps speakers 4..21 and phases 0..7, forcing the phase field through
     * reflection, and dumps the selected text-ID and choice-layout tables plus
     * the reset cursor state. A phase past a speaker's last leaves the text
     * table null, which is part of what is compared.</p>
     */
    private static void scenarioDialogueAdvance(PrintStream out) throws Exception {
        // beginDialogue ends by calling Hud.initializeDialogueTextCache, which
        // wraps the selected lines -- so the real text table has to be loaded.
        // That also means this scenario exercises BitmapFont.wrapText against
        // corpus data, the path docs/STATUS.md warns can fail to terminate on a
        // synthetic record with no break glyph.
        parseDataPack();

        String[] speakerFields = {
            "wonkDialoguePhase", "fenceDialoguePhase", "rustyDialoguePhase",
            "galoshDialoguePhase", "moleDialoguePhase", "parentDialoguePhase",
            "muzzleDialoguePhase", "gutalinDialoguePhase", "hoseDialoguePhase",
            "belomorDialoguePhase", "kainazovskiyDialoguePhase", "cowardDialoguePhase",
            "whistlerDialoguePhase", "manikovskiyDialoguePhase", "capDialoguePhase",
            "koboldDialoguePhase", "ghostDialoguePhase", "radioDialoguePhase",
        };

        for (short speaker = DialogueSpeaker.FIRST; speaker <= DialogueSpeaker.LAST; speaker++) {
            java.lang.reflect.Field phaseField =
                    GameState.class.getDeclaredField(speakerFields[speaker - DialogueSpeaker.FIRST]);
            phaseField.setAccessible(true);
            for (byte phase = 0; phase < 8; phase++) {
                String key = "speaker" + speaker + ".phase" + phase;
                phaseField.setByte(null, phase);
                try {
                    GameState.beginDialogue(speaker, (byte) 0);
                    OracleDump.value(out, key + ".textIds", GameState.dialogueTextIds);
                    OracleDump.value(out, key + ".choiceLayout", GameState.dialogueChoiceLayout);
                    OracleDump.value(out, key + ".nodeIndex", GameState.dialogueNodeIndex);
                    OracleDump.value(out, key + ".terminal", GameState.dialogueTerminalState);
                    OracleDump.value(out, key + ".speakerId", GameState.dialogueSpeakerId);
                } catch (Throwable failure) {
                    // A phase past the speaker's layout table throws; that is a
                    // real outcome and is compared like any other.
                    if (System.getenv("ORACLE_TRACE") != null) {
                        failure.printStackTrace();
                    }
                    OracleDump.value(out, key + ".throws", failure.getClass().getName());
                }
            }
        }
    }

    /**
     * Drives the aim-rotation and clock methods through scripted sequences.
     *
     * <p>Aim is clamped by the current viewpoint's yaw bounds, so the viewpoint
     * record is forced directly rather than by loading a level. Most of the
     * state involved is private, so it is reached reflectively.</p>
     */
    private static void scenarioWorldCamera(PrintStream out) throws Exception {
        bootstrapApplication();

        java.lang.reflect.Method clampPitch =
                World.class.getDeclaredMethod("clampAimPitch", Float.TYPE);
        clampPitch.setAccessible(true);
        java.lang.reflect.Method clampYaw =
                World.class.getDeclaredMethod("clampAimYaw", Float.TYPE);
        clampYaw.setAccessible(true);

        for (int probe = -120; probe <= 120; probe += 5) {
            OracleDump.value(out, "clampAimPitch[" + probe + "]",
                    clampPitch.invoke(null, (float) probe));
        }

        java.lang.reflect.Field viewpointRecords = worldField("viewpointRecords");
        float[][][] records = new float[15][5][8];
        viewpointRecords.set(null, records);
        World.currentSublevelId = 0;
        World.currentConnectionIndex = 0;

        for (float[] bounds : new float[][]{{45f, 45f}, {30f, 60f}, {0f, 0f}, {90f, 10f}}) {
            records[0][0][LevelRecord.VIEWPOINT_YAW_BOUND_FIRST] = bounds[0];
            records[0][0][LevelRecord.VIEWPOINT_YAW_BOUND_SECOND] = bounds[1];
            for (int probe = -150; probe <= 150; probe += 10) {
                OracleDump.value(out,
                        "clampAimYaw[" + bounds[0] + "," + bounds[1] + "][" + probe + "]",
                        clampYaw.invoke(null, (float) probe));
            }
        }

        java.lang.reflect.Field aimPitch = worldField("aimPitchDegrees");
        java.lang.reflect.Field aimSnap = worldField("aimSnapActive");

        for (int accelerated = 0; accelerated < 2; accelerated++) {
            boolean fast = accelerated == 1;
            records[0][0][LevelRecord.VIEWPOINT_YAW_BOUND_FIRST] = 45f;
            records[0][0][LevelRecord.VIEWPOINT_YAW_BOUND_SECOND] = 45f;
            World.aimYawDegrees = 0f;
            aimPitch.setFloat(null, 0f);
            aimSnap.setBoolean(null, false);
            InputState.leftHeldPastAccelerationThreshold = fast;
            InputState.rightHeldPastAccelerationThreshold = fast;
            InputState.upHeldPastAccelerationThreshold = fast;
            InputState.downHeldPastAccelerationThreshold = fast;

            StringBuffer trace = new StringBuffer();
            for (int step = 0; step < 40; step++) {
                switch (step % 4) {
                    case 0: World.rotateAimLeft(); break;
                    case 1: World.rotateAimUp(); break;
                    case 2: World.rotateAimRight(); break;
                    default: World.rotateAimDown(); break;
                }
                trace.append(Float.floatToRawIntBits(World.aimYawDegrees)).append(':')
                     .append(Float.floatToRawIntBits(aimPitch.getFloat(null))).append(',');
            }
            OracleDump.value(out, "aimTrace.accelerated" + accelerated, trace.toString());
        }

        // With the aim snap engaged every rotation must be a no-op.
        aimSnap.setBoolean(null, true);
        World.aimYawDegrees = 7f;
        aimPitch.setFloat(null, -3f);
        World.rotateAimLeft();
        World.rotateAimUp();
        World.rotateAimRight();
        World.rotateAimDown();
        OracleDump.value(out, "aimSnap.yaw", Float.floatToRawIntBits(World.aimYawDegrees));
        OracleDump.value(out, "aimSnap.pitch", Float.floatToRawIntBits(aimPitch.getFloat(null)));
    }

    /**
     * Records the draw calls `Hud.drawSoftKeys` issues across its branch matrix.
     *
     * <p>Also exercises `ResourceManager.drawCompositeSprite` over every
     * composite in the real `/d` pack, which is the recursive part-expansion
     * the HUD and every screen draw through.</p>
     */
    private static java.lang.reflect.Field menuField(String name) throws Exception {
        java.lang.reflect.Field field = MainMenuScreen.class.getDeclaredField(name);
        field.setAccessible(true);
        return field;
    }

    /**
     * MainMenuScreen.render, across every animation state.
     *
     * The three render bodies differ in ways that are easy to get subtly
     * wrong and hard to see: only the stable one clears the background, the
     * two transition bodies are identical apart from a sign and a comparison,
     * and both mutate the label positions as a side effect of drawing. So the
     * sweep dumps the recorded calls *and* the state each render left behind.
     */
    private static void scenarioMainMenuRender(PrintStream out) throws Exception {
        parseDataPack();
        // MainMenuScreen is only installed after the startup transition has
        // loaded the four initial UI atlases. The recording Graphics stub
        // accepts a null Image even though MIDP drawImage does not, so leaving
        // MENU_ONLY null here used to hide an invalid half-loaded fixture.
        ResourceManager.loadInitialUiImages();
        javax.microedition.lcdui.Graphics graphics =
                javax.microedition.lcdui.Image.createImage(1, 1).getGraphics();
        GameCanvas.currentGraphics = graphics;

        MainMenuScreen menu = new MainMenuScreen();
        // `selectMenuVariant` derives `menuItemCount` from the destination
        // table's length, and that table is only built by `initialize()`.
        menu.initialize();
        java.lang.reflect.Method selectVariant =
                MainMenuScreen.class.getDeclaredMethod("selectMenuVariant", boolean.class);
        selectVariant.setAccessible(true);

        java.lang.reflect.Field animationState = menuField("animationState");
        java.lang.reflect.Field previousSelected = menuField("previousSelectedIndex");
        java.lang.reflect.Field incomingX = menuField("incomingLabelX");
        java.lang.reflect.Field outgoingX = menuField("outgoingLabelX");
        java.lang.reflect.Field menuItemCount = menuField("menuItemCount");

        // The layout values the render bodies read, so a divergence in them
        // shows up here rather than only inside a screen nobody compares.
        OracleDump.value(out, "layout.menuCenterX", UiLayout.menuCenterX);
        OracleDump.value(out, "layout.menuBaselineY", UiLayout.menuBaselineY);
        OracleDump.value(out, "layout.menuTransitionClipTopY", UiLayout.menuTransitionClipTopY);
        OracleDump.value(out, "layout.menuTransitionClipHeight", UiLayout.menuTransitionClipHeight);

        for (int profiles = 0; profiles < 2; profiles++) {
            boolean hasProfiles = profiles == 1;
            selectVariant.invoke(menu, hasProfiles);
            int count = menuItemCount.getInt(menu);
            OracleDump.value(out, "variant" + profiles + ".menuItemCount", count);

            StringBuffer textIds = new StringBuffer();
            for (int index = 0; index < UiLayout.currentMainMenuTextIds.length; index++) {
                textIds.append(UiLayout.currentMainMenuTextIds[index]).append(',');
            }
            OracleDump.value(out, "variant" + profiles + ".textIds", textIds.toString());

            int[] states = {2, 3, 4, 5, -1, 0};
            for (int state : states) {
                for (int selected = 0; selected < count; selected++) {
                    for (int offset : new int[]{-176, -20, 0, 20, 176}) {
                        String key = "variant" + profiles + ".state" + state
                                + ".selected" + selected + ".offset" + offset;

                        animationState.setInt(menu, state);
                        menu.selectedIndex = selected;
                        previousSelected.setInt(menu,
                                selected == 0 ? count - 1 : selected - 1);
                        incomingX.setInt(menu, UiLayout.menuCenterX + offset);
                        outgoingX.setInt(menu, UiLayout.menuCenterX);

                        javax.microedition.lcdui.Graphics.resetRecording();
                        try {
                            menu.render(graphics);
                            OracleDump.value(out, key,
                                    javax.microedition.lcdui.Graphics.recordedCalls());
                        } catch (Throwable failure) {
                            OracleDump.value(out, key + ".throws",
                                    failure.getClass().getName());
                        }
                        OracleDump.value(out, key + ".animationState",
                                animationState.getInt(menu));
                        OracleDump.value(out, key + ".incomingLabelX", incomingX.getInt(menu));
                        OracleDump.value(out, key + ".outgoingLabelX", outgoingX.getInt(menu));
                    }
                }
            }
        }
    }

    private static void scenarioHudRender(PrintStream out) throws Exception {
        parseDataPack();
        // LoadingScreen performs this immediately after parsing `/d` and
        // constructing the screens. Rendering the HUD before it leaves every
        // sprite atlas null; the recording Graphics stub tolerated that even
        // though a real MIDP implementation does not.
        ResourceManager.loadInitialUiImages();
        javax.microedition.lcdui.Graphics graphics =
                javax.microedition.lcdui.Image.createImage(1, 1).getGraphics();
        GameCanvas.currentGraphics = graphics;
        Hud.graphics = graphics;

        // loadResources(), against the real archive.
        //
        // The seven `/g2d` sprites are rebuilt by the packed-PNG reader and
        // handed to `Image.createImage(byte[], 0, length)`, so each one's
        // recorded name carries the length of the stream it reconstructed --
        // which makes this a byte-exact comparison of that reconstruction over
        // the shipped sheet. The five named images follow. The *extents* cannot
        // be compared here: the recording stub reports every image as 1x1, which
        // is why the weapon sweep below injects placeholder sizes on both sides.
        Hud.loadResources();
        OracleDump.value(out, "hud.loadResources.resourcesLoaded", Hud.resourcesLoaded);
        OracleDump.value(out, "hud.loadResources.weaponSprites", Hud.weaponSprites);
        OracleDump.value(out, "hud.loadResources.aimReticleSprites", Hud.aimReticleSprites);
        OracleDump.value(out, "hud.loadResources.hudFrameImage", Hud.hudFrameImage);
        OracleDump.value(out, "hud.loadResources.muzzleFlashImage", Hud.muzzleFlashImage);
        OracleDump.value(out, "hud.loadResources.radiationIconImage", Hud.radiationIconImage);
        java.lang.reflect.Field lockImage = Hud.class.getDeclaredField("interactionLockImage");
        lockImage.setAccessible(true);
        java.lang.reflect.Field overlayImage = Hud.class.getDeclaredField("damageOverlayImage");
        overlayImage.setAccessible(true);
        OracleDump.value(out, "hud.loadResources.interactionLockImage",
                lockImage.get(null));
        OracleDump.value(out, "hud.loadResources.damageOverlayImage",
                overlayImage.get(null));
        // The guard: a second call reads nothing, so the sprite array is still
        // the one the first call built rather than a re-read of the stream.
        javax.microedition.lcdui.Image firstWeapon = Hud.weaponSprites[0];
        Hud.loadResources();
        OracleDump.value(out, "hud.loadResources.secondCallIsNoOp",
                Hud.weaponSprites[0] == firstWeapon);

        // Every composite the pack defines, expanded.
        int compositeCount = ResourceManager.compositePartStarts.length - 1;
        OracleDump.value(out, "compositeCount", compositeCount);
        for (int composite = 0; composite < compositeCount; composite++) {
            javax.microedition.lcdui.Graphics.resetRecording();
            try {
                ResourceManager.drawCompositeSprite(graphics, composite, 3, 5);
                OracleDump.value(out, "composite" + composite,
                        javax.microedition.lcdui.Graphics.recordedCalls());
                OracleDump.value(out, "composite" + composite + ".width",
                        ResourceManager.compositeWidth(composite));
            } catch (Throwable failure) {
                OracleDump.value(out, "composite" + composite + ".throws",
                        failure.getClass().getName());
            }
        }

        // The soft-key branch matrix.
        for (int left : new int[]{0, 1}) {
            for (int right : new int[]{0, 1}) {
                for (int center : new int[]{-1, 20, 389}) {
                    for (int drawCenter = 0; drawCenter < 2; drawCenter++) {
                        String key = "softKeys." + left + "." + right + "." + center
                                + "." + drawCenter;
                        javax.microedition.lcdui.Graphics.resetRecording();
                        try {
                            Hud.drawSoftKeys(left, right, center, drawCenter == 1);
                            OracleDump.value(out, key,
                                    javax.microedition.lcdui.Graphics.recordedCalls());
                        } catch (Throwable failure) {
                            OracleDump.value(out, key + ".throws",
                                    failure.getClass().getName());
                        }
                    }
                }
            }
        }

        // The map marker table: 17 locations reading composite parts 4..19,
        // where 15 and 16 read the same part.
        Hud.initializeMapLocationPositions();
        StringBuffer markers = new StringBuffer();
        for (int location = 0; location < Hud.mapLocationPositions.length; location++) {
            markers.append(location).append('=')
                   .append(Hud.mapLocationPositions[location][0]).append(':')
                   .append(Hud.mapLocationPositions[location][1]).append(',');
        }
        OracleDump.value(out, "hud.mapLocationPositions", markers.toString());

        // The health meter across the full range, and the equipment-screen
        // anchor the flash argument switches to.
        java.lang.reflect.Field frame = Hud.class.getDeclaredField("hudFrameImage");
        frame.setAccessible(true);
        frame.set(null, javax.microedition.lcdui.Image.createImage(4, 4));
        for (int flash = 0; flash < 2; flash++) {
            for (int health : new int[]{0, 1, 25, 50, 99, 100, 200}) {
                GameState.currentHealth = (short) health;
                GameState.maximumHealth = (short) 100;
                javax.microedition.lcdui.Graphics.resetRecording();
                String key = "hud.health." + flash + "." + health;
                try {
                    Hud.drawHealthAndDamageOverlay(flash == 1);
                    OracleDump.value(out, key,
                            javax.microedition.lcdui.Graphics.recordedCalls());
                } catch (Throwable failure) {
                    OracleDump.value(out, key + ".throws", failure.getClass().getName());
                }
            }
        }

        // The radiation meter, which scales against a bare 20000.
        java.lang.reflect.Method radiation =
                Hud.class.getDeclaredMethod("drawRadiationBar");
        radiation.setAccessible(true);
        java.lang.reflect.Field icon = Hud.class.getDeclaredField("radiationIconImage");
        icon.setAccessible(true);
        icon.set(null, javax.microedition.lcdui.Image.createImage(6, 6));
        for (int remaining : new int[]{0, 1, 10000, 19999, 20000, 40000}) {
            GameState.antiRadiationProtectionRemaining = remaining;
            javax.microedition.lcdui.Graphics.resetRecording();
            String key = "hud.radiation." + remaining;
            try {
                radiation.invoke(null);
                OracleDump.value(out, key,
                        javax.microedition.lcdui.Graphics.recordedCalls());
            } catch (Throwable failure) {
                OracleDump.value(out, key + ".throws", failure.getClass().getName());
            }
        }

        // The bottom bar, including its duplicated left soft key.
        java.lang.reflect.Method bottom = Hud.class.getDeclaredMethod("drawBottomHud");
        bottom.setAccessible(true);
        for (int radio = 0; radio < 2; radio++) {
            for (int map = 0; map < 2; map++) {
                for (int slot = 0; slot < 4; slot++) {
                    for (int ammo : new int[]{0, 9, 10, 99}) {
                        GameState.radioAvailable = radio == 1;
                        GameState.mapAvailable = map == 1;
                        GameState.currentWeaponSlot = (byte) slot;
                        GameState.weaponAmmoBySlot[slot] = (short) ammo;
                        javax.microedition.lcdui.Graphics.resetRecording();
                        String key = "hud.bottom." + radio + map + slot + "." + ammo;
                        try {
                            bottom.invoke(null);
                            OracleDump.value(out, key,
                                    javax.microedition.lcdui.Graphics.recordedCalls());
                        } catch (Throwable failure) {
                            OracleDump.value(out, key + ".throws",
                                    failure.getClass().getName());
                        }
                    }
                }
            }
        }

        // The decimal encoder behind every numeric readout.
        StringBuffer decimals = new StringBuffer();
        java.lang.reflect.Method encode = BitmapFont.class.getDeclaredMethod(
                "encodeUnsignedDecimalDigits", byte[].class, int.class);
        encode.setAccessible(true);
        for (int value : new int[]{0, 5, 9, 10, 99, 100, 4071, 999999, Integer.MAX_VALUE, -1, -42}) {
            byte[] digits = new byte[GlyphFormat.MAX_DECIMAL_DIGITS];
            int count = (Integer) encode.invoke(null, digits, value);
            decimals.append(value).append('=').append(count).append('[');
            for (int index = 0; index < count; index++) {
                decimals.append(digits[index]).append(' ');
            }
            decimals.append("],");
        }
        OracleDump.value(out, "hud.decimalDigits", decimals.toString());

        // Cell-spaced measurement, which adds a pixel after every glyph.
        StringBuffer spacing = new StringBuffer();
        for (int textId : new int[]{1, 2, 20, 377, 388, 389}) {
            for (int font = 0; font < 2; font++) {
                spacing.append(font).append(':').append(textId).append('=')
                       .append(BitmapFont.measureTextWithCellSpacing(font, textId))
                       .append(',');
            }
        }
        OracleDump.value(out, "hud.cellSpacing", spacing.toString());

        // The three full-screen states.
        java.lang.reflect.Method[] fullScreen = {
            Hud.class.getDeclaredMethod("drawLoadingScreen"),
            Hud.class.getDeclaredMethod("drawDeathScreen"),
            Hud.class.getDeclaredMethod("drawToBeContinuedScreen"),
        };
        String[] fullScreenNames = {"loading", "death", "toBeContinued"};
        for (int index = 0; index < fullScreen.length; index++) {
            fullScreen[index].setAccessible(true);
            javax.microedition.lcdui.Graphics.resetRecording();
            String key = "hud.screen." + fullScreenNames[index];
            try {
                fullScreen[index].invoke(null);
                OracleDump.value(out, key,
                        javax.microedition.lcdui.Graphics.recordedCalls());
            } catch (Throwable failure) {
                OracleDump.value(out, key + ".throws", failure.getClass().getName());
            }
        }

        // The money notification, including the width estimate that can never
        // be 2 and the frame budget that ends it.
        java.lang.reflect.Method money =
                Hud.class.getDeclaredMethod("drawMoneyNotification");
        money.setAccessible(true);
        java.lang.reflect.Field fps =
                PlatformUtil.class.getDeclaredField("framesPerSecond");
        fps.setAccessible(true);
        fps.setInt(null, 30);
        for (int amount : new int[]{0, 1, 99, 100, 999, 1000, 99999}) {
            GameState.moneyNotificationAmount = amount;
            Hud.startMoneyNotification();
            javax.microedition.lcdui.Graphics.resetRecording();
            String key = "hud.money." + amount;
            try {
                money.invoke(null);
                OracleDump.value(out, key,
                        javax.microedition.lcdui.Graphics.recordedCalls());
            } catch (Throwable failure) {
                OracleDump.value(out, key + ".throws", failure.getClass().getName());
            }
        }
        // The frame budget: active for exactly framesPerSecond frames.
        GameState.moneyNotificationAmount = 5;
        Hud.startMoneyNotification();
        StringBuffer budget = new StringBuffer();
        for (int tick = 0; tick < 34; tick++) {
            javax.microedition.lcdui.Graphics.resetRecording();
            money.invoke(null);
            budget.append(Hud.moneyNotificationActive ? '1' : '0');
        }
        OracleDump.value(out, "hud.money.budget", budget.toString());

        // The opening narrative and its backdated start. The exact 6000 ms
        // single-line division-by-zero boundary is tested by the injected-clock
        // Rust unit: this retail body reads System.currentTimeMillis internally,
        // so setting its start and then invoking it can cross a millisecond and
        // nondeterministically observe 6001 instead. The oracle brackets that
        // boundary with stable values rather than pretending the wall clock is
        // a controllable fixture.
        java.lang.reflect.Field narrativeStart =
                Hud.class.getDeclaredField("openingNarrativeStartedAt");
        narrativeStart.setAccessible(true);
        java.lang.reflect.Field narrativeDuration =
                Hud.class.getDeclaredField("openingNarrativeScrollDuration");
        narrativeDuration.setAccessible(true);
        java.lang.reflect.Field narrativeLines =
                Hud.class.getDeclaredField("openingNarrativeLines");
        narrativeLines.setAccessible(true);

        // Bracket the call so the backdate is checked against readings taken
        // either side of it. Subtracting a single later reading would be flaky:
        // the wrap inside initializeOpeningNarrative can straddle a millisecond
        // and report 3001.
        int clockBefore = (int) System.currentTimeMillis();
        Hud.initializeOpeningNarrative();
        int clockAfter = (int) System.currentTimeMillis();
        OracleDump.value(out, "hud.narrative.lineCount",
                ((java.util.Vector) narrativeLines.get(null)).size());
        OracleDump.value(out, "hud.narrative.scrollDuration",
                narrativeDuration.getInt(null));
        int backdate = narrativeStart.getInt(null);
        OracleDump.value(out, "hud.narrative.backdateIsExactly3000",
                clockBefore - backdate == 3000 || clockAfter - backdate == 3000);

        java.lang.reflect.Method narrative =
                Hud.class.getDeclaredMethod("drawOpeningNarrative");
        narrative.setAccessible(true);
        java.lang.reflect.Field finished =
                Hud.class.getDeclaredField("openingNarrativeFinished");
        finished.setAccessible(true);
        // A single-line narrative would make the scroll duration zero. The
        // real text wraps to many lines, so the duration is forced instead --
        // the wrapped lines stay genuine so drawWrappedText still works.
        narrativeDuration.setInt(null, 0);
        for (int offsetMillis : new int[]{0, 5999, 6001}) {
            narrativeStart.setInt(null, ((int) System.currentTimeMillis()) - offsetMillis);
            finished.setBoolean(null, false);
            javax.microedition.lcdui.Graphics.resetRecording();
            String key = "hud.narrative.at" + offsetMillis;
            try {
                narrative.invoke(null);
                OracleDump.value(out, key + ".finished", finished.getBoolean(null));
            } catch (java.lang.reflect.InvocationTargetException failure) {
                OracleDump.value(out, key + ".throws",
                        failure.getCause().getClass().getName());
            }
        }

        // render(): the dispatcher, over the modes whose branch draws are
        // ported. WORLD_MAP, DIALOGUE and the gameplay path need a loaded
        // world, so they throw here and are left for a later round rather than
        // compared against an exception.
        StringBuffer branches = new StringBuffer();
        for (short code : new short[]{-2, 0, 13, 11, 4}) {
            for (int cutscene = 0; cutscene < 2; cutscene++) {
                World.setTimedWorldMode(code, 0);
                GameState.endingCutsceneActive = cutscene == 1;
                javax.microedition.lcdui.Graphics.resetRecording();
                branches.append(code).append('c').append(cutscene).append(':')
                        .append(javax.microedition.lcdui.Graphics.recordedCalls().length)
                        .append('/');
                Hud.render();
                branches.append(javax.microedition.lcdui.Graphics.recordedCalls().length)
                        .append(',');
            }
        }
        OracleDump.value(out, "hud.renderBranches", branches.toString());

        // The speaker label table, and the radio's shifted panel.
        java.lang.reflect.Method speakerLabel =
                Hud.class.getDeclaredMethod("dialogueSpeakerTextId", short.class);
        speakerLabel.setAccessible(true);
        StringBuffer speakers = new StringBuffer();
        for (short speaker = -5; speaker < 40; speaker++) {
            speakers.append(speaker).append('=')
                    .append((Short) speakerLabel.invoke(null, speaker)).append(',');
        }
        OracleDump.value(out, "hud.speakerLabels", speakers.toString());

        // drawDialogueScreen with no dialogue loaded, then per speaker.
        java.lang.reflect.Method dialogueScreen =
                Hud.class.getDeclaredMethod("drawDialogueScreen");
        dialogueScreen.setAccessible(true);
        short[] savedTextIds = GameState.dialogueTextIds;
        byte[] savedLayout = GameState.dialogueChoiceLayout;
        GameState.dialogueTextIds = null;
        javax.microedition.lcdui.Graphics.resetRecording();
        dialogueScreen.invoke(null);
        OracleDump.value(out, "hud.dialogue.unloaded",
                javax.microedition.lcdui.Graphics.recordedCalls());
        GameState.dialogueTextIds = savedTextIds;
        GameState.dialogueChoiceLayout = savedLayout;

        // The world map's marker selection, driven from explicit tables.
        java.lang.reflect.Method worldMap = Hud.class.getDeclaredMethod("drawWorldMap");
        worldMap.setAccessible(true);
        java.lang.reflect.Method locationLabel =
                Hud.class.getDeclaredMethod("drawMapLocationLabel");
        locationLabel.setAccessible(true);

        StringBuffer labels = new StringBuffer();
        for (int location = 0; location < 17; location++) {
            World.selectedMapLocationId = location;
            javax.microedition.lcdui.Graphics.resetRecording();
            try {
                locationLabel.invoke(null);
                labels.append(location).append(':')
                      .append(javax.microedition.lcdui.Graphics.recordedCalls().length)
                      .append(',');
            } catch (Throwable failure) {
                labels.append(location).append(':')
                      .append(failure.getCause() == null
                              ? failure.getClass().getSimpleName()
                              : failure.getCause().getClass().getSimpleName())
                      .append(',');
            }
        }
        OracleDump.value(out, "hud.mapLocationLabels", labels.toString());

        // mapLocationTextIndex, which decides the label branch.
        StringBuffer textIndices = new StringBuffer();
        for (int location = 0; location < 17; location++) {
            textIndices.append(location).append('=')
                       .append(GameState.mapLocationTextIndex((byte) location)).append(',');
        }
        OracleDump.value(out, "hud.mapLocationTextIndex", textIndices.toString());

        // The weapon layer. Sprite dimensions are injected rather than decoded
        // from /g2d, so this compares the geometry and the three overlapping
        // animations rather than the packed-PNG reader (which text-render and
        // data-pack already cover).
        java.lang.reflect.Field weaponSprites =
                Hud.class.getDeclaredField("weaponSprites");
        weaponSprites.setAccessible(true);
        java.lang.reflect.Field reticleSprites =
                Hud.class.getDeclaredField("aimReticleSprites");
        reticleSprites.setAccessible(true);
        java.lang.reflect.Field muzzle = Hud.class.getDeclaredField("muzzleFlashImage");
        muzzle.setAccessible(true);

        int[][] weaponSizes = {{40, 30}, {60, 45}, {55, 40}, {50, 35}};
        javax.microedition.lcdui.Image[] weapons =
                (javax.microedition.lcdui.Image[]) weaponSprites.get(null);
        for (int slot = 0; slot < weaponSizes.length; slot++) {
            weapons[slot] = javax.microedition.lcdui.Image.createImage(
                    weaponSizes[slot][0], weaponSizes[slot][1]);
        }
        int[][] reticleSizes = {{11, 11}, {13, 13}, {15, 15}};
        javax.microedition.lcdui.Image[] reticles =
                (javax.microedition.lcdui.Image[]) reticleSprites.get(null);
        for (int index = 0; index < reticleSizes.length; index++) {
            reticles[index] = javax.microedition.lcdui.Image.createImage(
                    reticleSizes[index][0], reticleSizes[index][1]);
        }
        muzzle.set(null, javax.microedition.lcdui.Image.createImage(20, 16));

        java.lang.reflect.Method weaponDraw =
                Hud.class.getDeclaredMethod("drawWeaponAndMuzzleFlash", byte.class);
        weaponDraw.setAccessible(true);

        StringBuffer flash = new StringBuffer();
        for (int slot = 0; slot < 4; slot++) {
            for (int recoil = 0; recoil < 2; recoil++) {
                for (int pending = 0; pending < 2; pending++) {
                    World.weaponRecoilActive = recoil == 1;
                    GameState.muzzleFlashPending = pending == 1;
                    GameState.weaponReloadAnimationActive = false;
                    GameState.weaponSwitchAnimationActive = false;
                    javax.microedition.lcdui.Graphics.resetRecording();
                    weaponDraw.invoke(null, (byte) slot);
                    flash.append(slot).append(recoil).append(pending).append(':')
                         .append(javax.microedition.lcdui.Graphics.recordedCalls().length)
                         .append('/')
                         .append(GameState.muzzleFlashPending ? 1 : 0).append(';');
                    for (String call : javax.microedition.lcdui.Graphics.recordedCalls()) {
                        flash.append(call).append('|');
                    }
                    flash.append(',');
                }
            }
        }
        OracleDump.value(out, "hud.weapon.flash", flash.toString());

        StringBuffer reload = new StringBuffer();
        for (int elapsed : new int[]{0, 100, 199, 200, 201, 399, 400, 401, 1000}) {
            World.weaponRecoilActive = false;
            GameState.muzzleFlashPending = false;
            GameState.weaponReloadAnimationActive = true;
            GameState.weaponSwitchAnimationActive = false;
            GameState.weaponReloadStartedAtWorldMillis = 0;
            GameState.weaponReloadDurationMillis = (short) 400;
            World.simulationTimeMillis = elapsed;
            javax.microedition.lcdui.Graphics.resetRecording();
            weaponDraw.invoke(null, (byte) 1);
            reload.append(elapsed).append(':')
                  .append(GameState.weaponReloadAnimationActive ? 1 : 0).append(';');
            for (String call : javax.microedition.lcdui.Graphics.recordedCalls()) {
                reload.append(call).append('|');
            }
            reload.append(',');
        }
        OracleDump.value(out, "hud.weapon.reload", reload.toString());

        StringBuffer weaponSwitch = new StringBuffer();
        for (int elapsed : new int[]{0, 100, 199, 200, 201, 399, 400, 401, 1000}) {
            World.weaponRecoilActive = false;
            GameState.muzzleFlashPending = false;
            GameState.weaponReloadAnimationActive = false;
            GameState.weaponSwitchAnimationActive = true;
            GameState.weaponSwitchStartedAtWorldMillis = 0;
            GameState.weaponSwitchDurationMillis = (short) 400;
            GameState.previousWeaponSlot = (byte) 2;
            World.simulationTimeMillis = elapsed;
            javax.microedition.lcdui.Graphics.resetRecording();
            weaponDraw.invoke(null, (byte) 1);
            weaponSwitch.append(elapsed).append(':')
                        .append(GameState.weaponSwitchAnimationActive ? 1 : 0).append(';');
            for (String call : javax.microedition.lcdui.Graphics.recordedCalls()) {
                weaponSwitch.append(call).append('|');
            }
            weaponSwitch.append(',');
        }
        OracleDump.value(out, "hud.weapon.switch", weaponSwitch.toString());

        // The `GameState` fields a new game leaves for the HUD to read.
        //
        // Only the ones `resetForNewGame` writes: `mapAvailable`,
        // `antiRadiationProtectionRemaining` and `moneyNotificationAmount` are
        // not among them and have been moved by the sweeps above, so they are
        // pinned explicitly for the render matrix instead of dumped here.
        GameState.resetForNewGame();
        OracleDump.value(out, "hud.newGame.currentHealth", GameState.currentHealth);
        OracleDump.value(out, "hud.newGame.maximumHealth", GameState.maximumHealth);
        OracleDump.value(out, "hud.newGame.currentWeaponSlot", GameState.currentWeaponSlot);
        OracleDump.value(out, "hud.newGame.weaponAmmoBySlot", GameState.weaponAmmoBySlot);
        OracleDump.value(out, "hud.newGame.radioAvailable", GameState.radioAvailable);

        // `drawMoneyNotification` over the amounts a pickup can leave in
        // `GameState.moneyNotificationAmount`. The field is an `int`, and its
        // width estimate is three unconditional `if`s -- so `i` is never 2 and
        // a 25-money pickup is positioned as if it were three digits wide.
        // Dumping the calls pins both the position and the digits drawn.
        java.lang.reflect.Method drawNotification =
                Hud.class.getDeclaredMethod("drawMoneyNotification");
        drawNotification.setAccessible(true);
        java.lang.reflect.Field notificationFrame =
                Hud.class.getDeclaredField("moneyNotificationFrame");
        notificationFrame.setAccessible(true);
        StringBuffer notificationDraws = new StringBuffer();
        for (int amount : new int[]{25, 100, 999, 1000, 5000}) {
            GameState.moneyNotificationAmount = amount;
            Hud.startMoneyNotification();
            PlatformUtil.framesPerSecond = 30;
            javax.microedition.lcdui.Graphics.resetRecording();
            drawNotification.invoke(null);
            notificationDraws.append(amount).append('=')
                    .append(notificationFrame.getByte(null)).append('/')
                    .append(Hud.moneyNotificationActive ? 1 : 0).append(';');
            for (String call : javax.microedition.lcdui.Graphics.recordedCalls()) {
                notificationDraws.append(call).append('|');
            }
            notificationDraws.append(',');
        }
        OracleDump.value(out, "hud.money.notificationDraw", notificationDraws.toString());

        // render(): the gameplay branch, driven end to end.
        //
        // The two proximity scans reach `World`'s class-initialised arrays --
        // `interactiveCountBySublevel[0]` and `viewpointCountBySublevel[0]` are
        // both zero without a loaded level -- so both return false and the
        // dispatcher reaches its third reticle state. Every other input is
        // pinned, so what varies across the matrix is only the five flags.
        World.setTimedWorldMode(World.WorldMode.PLAYING, 0);
        GameState.endingCutsceneActive = false;
        GameState.mapAvailable = false;
        GameState.antiRadiationProtectionRemaining = 20000;
        GameState.moneyNotificationAmount = 250;
        World.simulationTimeMillis = 0;
        World.weaponRecoilActive = false;
        World.radiationDamageActive = false;
        World.targetLockIconVisible = true;
        GameState.muzzleFlashPending = false;
        GameState.weaponReloadAnimationActive = false;
        GameState.weaponSwitchAnimationActive = false;
        Hud.damageOverlayActive = false;
        // The same injected-extent caveat as the weapon sprites: the stub
        // reports every image as 1x1, so the two the dispatcher can reach are
        // given placeholder sizes on both sides.
        lockImage.set(null, javax.microedition.lcdui.Image.createImage(18, 12));
        overlayImage.set(null, javax.microedition.lcdui.Image.createImage(30, 40));

        for (int zoom = 0; zoom < 2; zoom++) {
            for (int locked = 0; locked < 2; locked++) {
                for (int thirdPerson = 0; thirdPerson < 2; thirdPerson++) {
                    for (int radBar = 0; radBar < 2; radBar++) {
                        for (int notification = 0; notification < 2; notification++) {
                            GameState.weaponZoomActive = zoom == 1;
                            Hud.interactionLockVisible = locked == 1;
                            World.thirdPersonTransitionActive = thirdPerson == 1;
                            GameState.antiRadiationProtectionActive = radBar == 1;
                            if (notification == 1) {
                                // Restart it each time, so the frame counter is
                                // the same on every iteration that draws it.
                                Hud.startMoneyNotification();
                            } else {
                                Hud.moneyNotificationActive = false;
                            }
                            String key = "hud.render.playing." + zoom + locked + thirdPerson
                                    + radBar + notification;
                            javax.microedition.lcdui.Graphics.resetRecording();
                            try {
                                Hud.render();
                                OracleDump.value(out, key,
                                        javax.microedition.lcdui.Graphics.recordedCalls());
                            } catch (Throwable failure) {
                                OracleDump.value(out, key + ".throws",
                                        failure.getClass().getName());
                            }
                        }
                    }
                }
            }
        }
    }

    /**
     * Activates every framed screen at every context and dumps its routing.
     *
     * <p>Each framed screen carries a `short[4][context]` prompt table and two
     * parallel destination tables, one per soft key. This sweeps the whole
     * matrix -- prompts, both routes, and the resulting screen state -- so the
     * routing tables are compared as data rather than by inspection.</p>
     */
    private static void scenarioScreenRouting(PrintStream out) throws Exception {
        parseDataPack();
        Application.instance.initializeScreens();

        FramedScreen[] screens = {
            (FramedScreen) UiLayout.confirmationDialogScreen,
            (FramedScreen) UiLayout.informationScreen,
        };
        String[] names = {"confirmationDialog", "informationScreen"};

        for (int index = 0; index < screens.length; index++) {
            FramedScreen screen = screens[index];
            String prefix = names[index];
            OracleDump.value(out, prefix + ".promptTable",
                    screen.promptTextIdsByRoleAndContext);
            OracleDump.value(out, prefix + ".primaryContexts",
                    screen.primaryDestinationContextsByContext);
            OracleDump.value(out, prefix + ".secondaryContexts",
                    screen.secondaryDestinationContextsByContext);

            int contexts = screen.promptTextIdsByRoleAndContext[0].length;
            OracleDump.value(out, prefix + ".contextCount", contexts);
            for (byte context = 0; context < contexts; context++) {
                String key = prefix + ".context" + context;
                OracleDump.value(out, key + ".activate", screen.activate(context));
                OracleDump.value(out, key + ".title", screen.titleTextId);
                OracleDump.value(out, key + ".secondaryPrompt", screen.secondaryPromptTextId);
                OracleDump.value(out, key + ".primaryPrompt", screen.primaryPromptTextId);
                OracleDump.value(out, key + ".selectedContext", screen.selectedContext);
                OracleDump.value(out, key + ".primaryScreen",
                        screenName(screen.primaryDestinationScreensByContext, context));
                OracleDump.value(out, key + ".secondaryScreen",
                        screenName(screen.secondaryDestinationScreensByContext, context));
            }
        }
    }

    /** Names a routed screen by which UiLayout slot it is, not by identity. */
    private static String screenName(Screen[] table, int index) {
        if (table == null || index >= table.length || table[index] == null) {
            return "none";
        }
        Screen target = table[index];
        if (target == UiLayout.loadingScreen) return "Loading";
        if (target == UiLayout.listMenuScreen) return "ListMenu";
        if (target == UiLayout.settingsScreen) return "Settings";
        if (target == UiLayout.saveSlotScreen) return "SaveSlot";
        if (target == UiLayout.informationScreen) return "Information";
        if (target == UiLayout.confirmationDialogScreen) return "ConfirmationDialog";
        if (target == UiLayout.inventoryController) return "InventoryController";
        // mainMenuScreen and mainMenuScreenAlias are the same object, so they
        // cannot be told apart by identity -- both report as MainMenu.
        if (target == UiLayout.mainMenuScreen) return "MainMenu";
        return target.getClass().getName();
    }

    /**
     * Runs `GameState.update` for 120 frames and dumps the state after each.
     *
     * <p>This is the frame loop, driven deterministically: the world mode is
     * held outside `PLAYING` so `handleGameplayInput` returns immediately and
     * the second half of `update` -- which needs a loaded world -- is skipped.
     * Simulation time is advanced by hand rather than read from the wall clock,
     * so the weapon-transition timings are reproducible.</p>
     *
     * <p>The two weapon sounds both fire at the halfway point of their
     * animation and share one `weaponTransitionSoundPlayed` latch, so a reload
     * and a switch overlapping in a frame yield only one sound -- which one
     * depends on the order the checks appear in.</p>
     */

    /**
     * Experience-to-level progression.
     *
     * Sweeps experience across every band boundary and dumps the resulting
     * level, from several starting levels. The last band uses `Math.min` where
     * every other uses `Math.max`, so this is what proves the cap is real
     * rather than a misreading of the recovered source.
     */

    /**
     * The world-mode state machine.
     *
     * Drives `advanceWorldMode`, `setWorldMode`, `setTimedWorldMode` and
     * `expireTimedWorldMode` over every mode, dumping the resulting mode pair
     * and timer after each step. The heavyweight callees need a loaded level,
     * so the modes that reach them are driven only where the guard short-
     * circuits: `SUBLEVEL_CONNECTION` with matching viewpoint indices, and
     * `PLAYING` only through `setWorldMode`/`setTimedWorldMode` rather than the
     * full switch.
     */

    /**
     * `BitmapFont.wrapText` over every text record at several widths.
     *
     * <p>This is the method `docs/STATUS.md` records as able to loop forever:
     * a newline with no later space makes `min(nextSpace, nextNewline)` select
     * -1, which never equals the text length. Sweeping the whole corpus proves
     * no shipped record reaches that case, and pins the wrap points the port
     * must reproduce.</p>
     */

    /**
     * The dialogue title/option draw state machine.
     *
     * <p>Drives a real dialogue through `initializeDialogueTextCache`,
     * `drawDialogueTitle` over a scripted clock, and `drawDialogueOptions`
     * across selections and speakers. The title scroll and the option overflow
     * latch are both time- and selection-dependent, so this sweeps them rather
     * than sampling one frame.</p>
     */

    /**
     * The three self-contained screen state machines.
     *
     * <p>`PlayerNameScreen`'s glyph-grid cursor and name buffer,
     * `SettingsScreen`'s audio toggles and its dormant -1 sentinel branch, and
     * `SaveSlotScreen`'s profile append/remove. Input goes in, state comes
     * out; the drawing and list navigation live in the `FramedScreen` /
     * `ListMenuScreen` bases that `screen-routing` already covers.</p>
     */

    /**
     * Runs `BitmapFont.fitEndIndex` and records either its result or the exact
     * throwable class.
     */
    private static String probeFitEndIndex(
            final int fontIndex, final byte[] glyphs, final int first, final int maxWidth) {
        try {
            return Integer.toString(BitmapFont.fitEndIndex(fontIndex, glyphs, first, maxWidth));
        } catch (Throwable failure) {
            return failure.getClass().getSimpleName();
        }
    }

    /**
     * The `ScrollableTextScreen.renderWrappedBytes` loop shape: repeatedly
     * fit, then advance to the returned index, until the last glyph is reached.
     */
    private static String probeWrapLoop(
            final int fontIndex, final byte[] glyphs, final int maxWidth) {
        try {
            int lineStart = 0;
            int lines = 0;
            int end;
            do {
                end = BitmapFont.fitEndIndex(fontIndex, glyphs, lineStart, maxWidth);
                lines++;
                if (lineStart == end || lines > 1000) {
                    return "SPINS";
                }
                lineStart = end;
            } while (end < glyphs.length - 1);
            return "lines=" + lines;
        } catch (Throwable failure) {
            return failure.getClass().getSimpleName();
        }
    }


    /**
     * `PlatformUtil.readPackedPngImage` over the whole `/g2d` stream.
     *
     * <p>The packed format stores each image stripped of its PNG signature,
     * chunk types and IEND; the reader rebuilds all of them. This dumps the
     * reconstructed bytes for every image so the port can be compared byte for
     * byte -- the strongest form of check available for this path.</p>
     */

    /**
     * `World`'s per-frame gameplay updates over synthetic level arrays.
     *
     * <p>Radiation, sublevel-clear state, and the aim tests for connections and
     * interactives. The arrays are planted directly rather than loaded from a
     * level, so the logic is exercised without a 3D world -- these methods read
     * level *data*, not geometry.</p>
     */

    /**
     * `World.parseLevel` over all 17 location blobs.
     *
     * <p>This is the **game's own** level reader, distinct from the analysis
     * parser `level-parse` covers. Every field it fills is dumped, with floats
     * as raw bits, so the two implementations are compared value for value on
     * real data.</p>
     */
    private static void scenarioGameLevelParse(PrintStream out) throws Exception {
        bootstrapApplication();
        java.lang.reflect.Method parseLevelMethod =
                World.class.getDeclaredMethod("parseLevel", int.class);
        parseLevelMethod.setAccessible(true);

        java.lang.reflect.Field sectionHeaders =
                World.class.getDeclaredField("sectionHeaders");
        sectionHeaders.setAccessible(true);
        java.lang.reflect.Field viewpointCounts =
                World.class.getDeclaredField("viewpointCountBySublevel");
        viewpointCounts.setAccessible(true);
        java.lang.reflect.Field viewpointRecords =
                World.class.getDeclaredField("viewpointRecords");
        viewpointRecords.setAccessible(true);
        java.lang.reflect.Field sceneryCounts =
                World.class.getDeclaredField("sceneryCountBySublevel");
        sceneryCounts.setAccessible(true);
        java.lang.reflect.Field sceneryRecords =
                World.class.getDeclaredField("sceneryInstanceRecords");
        sceneryRecords.setAccessible(true);
        java.lang.reflect.Field enemyCountsField =
                World.class.getDeclaredField("enemyCountBySublevel");
        enemyCountsField.setAccessible(true);
        java.lang.reflect.Field enemyRecordsField =
                World.class.getDeclaredField("enemySpawnRecords");
        enemyRecordsField.setAccessible(true);
        java.lang.reflect.Field linkClass =
                World.class.getDeclaredField("sectionLinkTargetOrRadiationClass");
        linkClass.setAccessible(true);
        java.lang.reflect.Field subCount =
                World.class.getDeclaredField("sublevelCount");
        subCount.setAccessible(true);

        for (int location = 0; location < LevelLimits.MAX_LOCATIONS; location++) {
            parseLevelMethod.invoke(null, location);
            String prefix = "level" + location;
            OracleDump.value(out, prefix + ".sublevelCount", subCount.getByte(null));
            OracleDump.value(out, prefix + ".currentSublevelId", World.currentSublevelId);

            StringBuffer digest = new StringBuffer();
            float[][] headers = (float[][]) sectionHeaders.get(null);
            byte[] vpCounts = (byte[]) viewpointCounts.get(null);
            float[][][] vpRecords = (float[][][]) viewpointRecords.get(null);
            byte[] scCounts = (byte[]) sceneryCounts.get(null);
            float[][][] scRecords = (float[][][]) sceneryRecords.get(null);
            byte[] enCounts = (byte[]) enemyCountsField.get(null);
            float[][][] enRecords = (float[][][]) enemyRecordsField.get(null);
            byte[] links = (byte[]) linkClass.get(null);

            for (int sublevel = 0; sublevel < subCount.getByte(null); sublevel++) {
                for (float value : headers[sublevel]) {
                    digest.append(Float.floatToIntBits(value)).append(' ');
                }
                digest.append('|').append(vpCounts[sublevel]).append(':');
                for (int index = 0; index < vpCounts[sublevel]; index++) {
                    for (float value : vpRecords[sublevel][index]) {
                        digest.append(Float.floatToIntBits(value)).append(' ');
                    }
                }
                digest.append('|').append(scCounts[sublevel]).append(':');
                for (int index = 0; index < scCounts[sublevel]; index++) {
                    for (float value : scRecords[sublevel][index]) {
                        digest.append(Float.floatToIntBits(value)).append(' ');
                    }
                }
                digest.append('|').append(enCounts[sublevel]).append(':');
                for (int index = 0; index < enCounts[sublevel]; index++) {
                    for (float value : enRecords[sublevel][index]) {
                        digest.append(Float.floatToIntBits(value)).append(' ');
                    }
                }
                digest.append('|').append(links[sublevel]).append(';');
            }
            OracleDump.value(out, prefix + ".records", digest.toString());
        }

        // loadObjectRegistry over the real /objects blob, and the viewpoint
        // destinations derived from the last level parsed.
        java.lang.reflect.Method registryMethod =
                World.class.getDeclaredMethod("loadObjectRegistry");
        registryMethod.setAccessible(true);
        java.lang.reflect.Field objectsLoaded =
                World.class.getDeclaredField("objectsLoaded");
        objectsLoaded.setAccessible(true);
        java.lang.reflect.Field objectTypes =
                World.class.getDeclaredField("objectTypes");
        objectTypes.setAccessible(true);
        java.lang.reflect.Field objectSubtypes =
                World.class.getDeclaredField("objectSubtypes");
        objectSubtypes.setAccessible(true);
        java.lang.reflect.Field modelPaths =
                World.class.getDeclaredField("objectModelPaths");
        modelPaths.setAccessible(true);
        java.lang.reflect.Field texturePaths =
                World.class.getDeclaredField("objectTexturePaths");
        texturePaths.setAccessible(true);
        java.lang.reflect.Field attachmentNodes =
                World.class.getDeclaredField("characterAttachmentNodeIds");
        attachmentNodes.setAccessible(true);
        java.lang.reflect.Field animationUnits =
                World.class.getDeclaredField("characterInitialAnimationTimeUnits");
        animationUnits.setAccessible(true);
        java.lang.reflect.Field renderModes =
                World.class.getDeclaredField("objectRenderModes");
        renderModes.setAccessible(true);
        java.lang.reflect.Field objectFlags =
                World.class.getDeclaredField("objectFlags");
        objectFlags.setAccessible(true);
        java.lang.reflect.Field objectScales =
                World.class.getDeclaredField("objectScales");
        objectScales.setAccessible(true);

        objectsLoaded.setBoolean(null, false);
        registryMethod.invoke(null);

        byte[] types = (byte[]) objectTypes.get(null);
        byte[] subtypes = (byte[]) objectSubtypes.get(null);
        String[] models = (String[]) modelPaths.get(null);
        String[] textures = (String[]) texturePaths.get(null);
        byte[] nodes = (byte[]) attachmentNodes.get(null);
        byte[] units = (byte[]) animationUnits.get(null);
        byte[] modes = (byte[]) renderModes.get(null);
        byte[] flags = (byte[]) objectFlags.get(null);
        float[] scales = (float[]) objectScales.get(null);

        int registryEntries = 0;
        while (registryEntries < models.length && models[registryEntries] != null) {
            registryEntries++;
        }
        OracleDump.value(out, "objects.entryCount", registryEntries);

        StringBuffer registryDigest = new StringBuffer();
        for (int entry = 0; entry < registryEntries; entry++) {
            registryDigest.append(types[entry]).append('/')
                          .append(subtypes[entry]).append('/')
                          .append(models[entry]).append('/')
                          .append(textures[entry]).append('/')
                          .append(nodes[entry]).append('/')
                          .append(units[entry]).append('/')
                          .append(modes[entry]).append('/')
                          .append(flags[entry]).append('/')
                          .append(Float.floatToIntBits(scales[entry])).append(',');
        }
        OracleDump.value(out, "objects.entries", registryDigest.toString());

        // instantiateSublevelRuntime's ordered createRuntimeObject calls, for
        // every section of every level. The M3G construction itself needs a
        // scene, so this records the call sequence the parsed data produces --
        // which is what selects the geometry.
        java.lang.reflect.Field sceneryCountsField =
                World.class.getDeclaredField("sceneryCountBySublevel");
        sceneryCountsField.setAccessible(true);
        java.lang.reflect.Field sceneryRecordsField =
                World.class.getDeclaredField("sceneryInstanceRecords");
        sceneryRecordsField.setAccessible(true);
        java.lang.reflect.Field interactiveCountsField =
                World.class.getDeclaredField("interactiveCountBySublevel");
        interactiveCountsField.setAccessible(true);
        java.lang.reflect.Field interactiveRecordsField =
                World.class.getDeclaredField("interactiveRecords");
        interactiveRecordsField.setAccessible(true);
        java.lang.reflect.Field propCountsField =
                World.class.getDeclaredField("orientedPropCountBySublevel");
        propCountsField.setAccessible(true);
        java.lang.reflect.Field propRecordsField =
                World.class.getDeclaredField("orientedPropRecords");
        propRecordsField.setAccessible(true);
        java.lang.reflect.Field lightCountsField =
                World.class.getDeclaredField("lightCountBySublevel");
        lightCountsField.setAccessible(true);
        java.lang.reflect.Field lightRecordsField =
                World.class.getDeclaredField("lightInstanceRecords");
        lightRecordsField.setAccessible(true);

        StringBuffer runtimeCalls = new StringBuffer();
        for (int location = 0; location < LevelLimits.MAX_LOCATIONS; location++) {
            parseLevelMethod.invoke(null, location);
            int sections = subCount.getByte(null);
            byte[] scCounts2 = (byte[]) sceneryCountsField.get(null);
            float[][][] scRecords2 = (float[][][]) sceneryRecordsField.get(null);
            byte[] inCounts = (byte[]) interactiveCountsField.get(null);
            float[][][] inRecords = (float[][][]) interactiveRecordsField.get(null);
            byte[] enCounts2 = (byte[]) enemyCountsField.get(null);
            float[][][] enRecords2 = (float[][][]) enemyRecordsField.get(null);
            byte[] prCounts = (byte[]) propCountsField.get(null);
            float[][][] prRecords = (float[][][]) propRecordsField.get(null);
            byte[] liCounts = (byte[]) lightCountsField.get(null);
            float[][][] liRecords = (float[][][]) lightRecordsField.get(null);

            for (int sublevel = 0; sublevel < sections; sublevel++) {
                runtimeCalls.append('L').append(location).append('s').append(sublevel).append(':');
                for (int index = 0; index < scCounts2[sublevel]; index++) {
                    runtimeCalls.append((byte) scRecords2[sublevel][index][LevelRecord.SCENERY_OBJECT_ID])
                                .append('r').append(RuntimeObjectRole.SCENERY.serializedCode()).append(' ');
                }
                for (int index = 0; index < inCounts[sublevel]; index++) {
                    runtimeCalls.append((byte) inRecords[sublevel][index][LevelRecord.INTERACTIVE_OBJECT_ID])
                                .append('r').append(RuntimeObjectRole.INTERACTIVE.serializedCode()).append(' ');
                }
                for (int index = 0; index < enCounts2[sublevel]; index++) {
                    runtimeCalls.append((byte) enRecords2[sublevel][index][LevelRecord.ENEMY_OBJECT_ID])
                                .append('r').append(RuntimeObjectRole.ENEMY_TEMPLATE.serializedCode()).append(' ');
                }
                for (int index = 0; index < prCounts[sublevel]; index++) {
                    runtimeCalls.append((byte) prRecords[sublevel][index][LevelRecord.PROP_OBJECT_ID])
                                .append('r').append(RuntimeObjectRole.ORIENTED_PROP.serializedCode()).append(' ');
                }
                for (int index = 0; index < liCounts[sublevel]; index++) {
                    runtimeCalls.append((byte) liRecords[sublevel][index][LevelRecord.LIGHT_OBJECT_ID])
                                .append('r').append(RuntimeObjectRole.LIGHT.serializedCode()).append(' ');
                }
                runtimeCalls.append(';');
            }
        }
        OracleDump.value(out, "runtime.createCalls", runtimeCalls.toString());
    }

    private static void scenarioWorldUpdates(PrintStream out) throws Exception {
        bootstrapApplication();

        java.lang.reflect.Method radiationDue =
                World.class.getDeclaredMethod("radiationTickDue");
        radiationDue.setAccessible(true);
        java.lang.reflect.Method radiationTick =
                World.class.getDeclaredMethod("applyRadiationDamageTick");
        radiationTick.setAccessible(true);
        java.lang.reflect.Method radiationUpdate =
                World.class.getDeclaredMethod("updateRadiationDamage");
        radiationUpdate.setAccessible(true);
        java.lang.reflect.Method clearedUpdate =
                World.class.getDeclaredMethod("updateSublevelCleared");
        clearedUpdate.setAccessible(true);
        java.lang.reflect.Method connectionsUpdate =
                World.class.getDeclaredMethod("updateNearbyConnections");
        connectionsUpdate.setAccessible(true);
        java.lang.reflect.Method interactivesUpdate =
                World.class.getDeclaredMethod("updateNearbyInteractives");
        interactivesUpdate.setAccessible(true);

        java.lang.reflect.Field radiationClass =
                World.class.getDeclaredField("sectionLinkTargetOrRadiationClass");
        radiationClass.setAccessible(true);
        java.lang.reflect.Field lastTick =
                World.class.getDeclaredField("lastRadiationTickMillis");
        lastTick.setAccessible(true);
        java.lang.reflect.Field damageActive =
                World.class.getDeclaredField("radiationDamageActive");
        damageActive.setAccessible(true);

        java.lang.reflect.Field frameDelta =
                World.class.getDeclaredField("frameDeltaMillis");
        frameDelta.setAccessible(true);
        java.lang.reflect.Field visibleEnemies =
                World.class.getDeclaredField("visibleUndefeatedEnemyCount");
        visibleEnemies.setAccessible(true);
        java.lang.reflect.Field aimPitch =
                World.class.getDeclaredField("aimPitchDegrees");
        aimPitch.setAccessible(true);

        radiationClass.set(null, new byte[]{-1, 0, 1, 5});

        // radiationTickDue: only once per second, and asking consumes it.
        StringBuffer ticks = new StringBuffer();
        lastTick.setInt(null, 0);
        for (long now : new long[]{0L, 999L, 1000L, 1001L, 1999L, 2000L, 5000L}) {
            World.simulationTimeMillis = now;
            ticks.append(now).append('=')
                 .append(((Boolean) radiationDue.invoke(null)) ? 1 : 0).append('/')
                 .append(lastTick.getInt(null)).append(',');
        }
        OracleDump.value(out, "world.radiationTickDue", ticks.toString());

        // applyRadiationDamageTick: raw damage by class, mitigated by the
        // integer-averaged defences.
        StringBuffer damage = new StringBuffer();
        for (int sublevel = 1; sublevel <= 3; sublevel++) {
            for (int anomaly : new int[]{0, 50, 51, 100}) {
                for (int radiation : new int[]{0, 50, 100}) {
                    GameState.resetForNewGame();
                    World.currentSublevelId = (byte) sublevel;
                    GameState.antiRadiationProtectionActive = false;
                    GameState.anomalyDefensePercent = (byte) anomaly;
                    GameState.radiationDefensePercent = (byte) radiation;
                    short before = GameState.currentHealth;
                    radiationTick.invoke(null);
                    damage.append(sublevel).append('a').append(anomaly)
                          .append('r').append(radiation).append('=')
                          .append(before - GameState.currentHealth).append(',');
                }
            }
        }
        OracleDump.value(out, "world.radiationDamage", damage.toString());

        // updateRadiationDamage: protection drain and the 500 ms clear.
        StringBuffer drain = new StringBuffer();
        for (int remaining : new int[]{1, 100, 300, 20000}) {
            GameState.resetForNewGame();
            World.currentSublevelId = (byte) 0;
            GameState.antiRadiationProtectionActive = true;
            GameState.antiRadiationProtectionRemaining = remaining;
            frameDelta.setInt(null, 100);
            radiationUpdate.invoke(null);
            drain.append(remaining).append('=')
                 .append(GameState.antiRadiationProtectionActive ? 1 : 0).append('/')
                 .append(GameState.antiRadiationProtectionRemaining).append(',');
        }
        OracleDump.value(out, "world.protectionDrain", drain.toString());

        // updateSublevelCleared over several defeat patterns.
        java.lang.reflect.Field enemyCounts =
                World.class.getDeclaredField("enemyCountBySublevel");
        enemyCounts.setAccessible(true);
        java.lang.reflect.Field enemyDefeated =
                World.class.getDeclaredField("enemyDefeatedBySublevel");
        enemyDefeated.setAccessible(true);
        java.lang.reflect.Field clearedByLocation =
                World.class.getDeclaredField("sublevelClearedByLocation");
        clearedByLocation.setAccessible(true);

        enemyCounts.set(null, new byte[]{0, 2, 3, 1});
        enemyDefeated.set(null, new boolean[][]{
            new boolean[0],
            new boolean[]{false, false},
            new boolean[]{true, true, true},
            new boolean[]{false},
        });
        boolean[][] cleared = new boolean[17][];
        for (int index = 0; index < cleared.length; index++) {
            cleared[index] = new boolean[8];
        }
        clearedByLocation.set(null, cleared);
        World.currentLocationId = 0;

        StringBuffer clearState = new StringBuffer();
        for (int sublevel = 0; sublevel <= 3; sublevel++) {
            World.currentSublevelId = (byte) sublevel;
            clearedUpdate.invoke(null);
            clearState.append(sublevel).append('=')
                      .append(cleared[0][sublevel] ? 1 : 0).append(',');
        }
        OracleDump.value(out, "world.sublevelCleared", clearState.toString());

        // The aim scans across a yaw sweep.
        java.lang.reflect.Field viewpointCounts =
                World.class.getDeclaredField("viewpointCountBySublevel");
        viewpointCounts.setAccessible(true);
        java.lang.reflect.Field connectionYaw =
                World.class.getDeclaredField("connectionYawDegrees");
        connectionYaw.setAccessible(true);
        java.lang.reflect.Field connectionMinPitch =
                World.class.getDeclaredField("connectionMinPitchDegrees");
        connectionMinPitch.setAccessible(true);
        java.lang.reflect.Field connectionMaxPitch =
                World.class.getDeclaredField("connectionMaxPitchDegrees");
        connectionMaxPitch.setAccessible(true);
        java.lang.reflect.Field connectionNoItem =
                World.class.getDeclaredField("connectionNeedsNoItem");
        connectionNoItem.setAccessible(true);
        java.lang.reflect.Field connectionInBounds =
                World.class.getDeclaredField("connectionInsideAimBounds");
        connectionInBounds.setAccessible(true);

        viewpointCounts.set(null, new byte[]{0, 2, 2, 1});
        connectionYaw.set(null, new float[]{0.0f, 45.0f, -30.0f});
        connectionMinPitch.set(null, new float[]{-20.0f, -20.0f, -20.0f});
        connectionMaxPitch.set(null, new float[]{20.0f, 20.0f, 20.0f});
        connectionNoItem.set(null, new boolean[]{true, false, true});
        connectionInBounds.set(null, new boolean[4]);

        World.currentSublevelId = (byte) 1;
        cleared[0][1] = true;
        visibleEnemies.setByte(null, (byte) 0);

        StringBuffer aimScan = new StringBuffer();
        for (int yawTenths = -600; yawTenths <= 600; yawTenths += 25) {
            for (int pitchTenths : new int[]{-201, -200, 0, 200, 201}) {
                World.aimYawDegrees = yawTenths / 10.0f;
                aimPitch.setFloat(null, pitchTenths / 10.0f);
                Hud.interactionLockVisible = false;
                connectionsUpdate.invoke(null);
                boolean[] inBounds = (boolean[]) connectionInBounds.get(null);
                aimScan.append(inBounds[0] ? 1 : 0)
                       .append(inBounds[1] ? 1 : 0)
                       .append(Hud.interactionLockVisible ? 1 : 0)
                       .append(',');
            }
        }
        OracleDump.value(out, "world.connectionAimScan", aimScan.toString());

        java.lang.reflect.Field interactiveCounts =
                World.class.getDeclaredField("interactiveCountBySublevel");
        interactiveCounts.setAccessible(true);
        java.lang.reflect.Field interactiveYaw =
                World.class.getDeclaredField("interactiveYawDegrees");
        interactiveYaw.setAccessible(true);
        java.lang.reflect.Field interactiveMinPitch =
                World.class.getDeclaredField("interactiveMinPitchDegrees");
        interactiveMinPitch.setAccessible(true);
        java.lang.reflect.Field interactiveMaxPitch =
                World.class.getDeclaredField("interactiveMaxPitchDegrees");
        interactiveMaxPitch.setAccessible(true);
        java.lang.reflect.Field interactiveInBounds =
                World.class.getDeclaredField("interactiveInsideAimBounds");
        interactiveInBounds.setAccessible(true);

        interactiveCounts.set(null, new byte[]{0, 1, 2, 0});
        interactiveYaw.set(null, new float[]{0.0f, 60.0f});
        interactiveMinPitch.set(null, new float[]{-15.0f, -15.0f});
        interactiveMaxPitch.set(null, new float[]{15.0f, 15.0f});
        interactiveInBounds.set(null, new boolean[4]);

        StringBuffer interactiveScan = new StringBuffer();
        for (int yawTenths = -100; yawTenths <= 100; yawTenths += 5) {
            World.aimYawDegrees = yawTenths / 10.0f;
            aimPitch.setFloat(null, 0.0f);
            interactivesUpdate.invoke(null);
            boolean[] inBounds = (boolean[]) interactiveInBounds.get(null);
            interactiveScan.append(inBounds[0] ? 1 : 0).append(',');
        }
        OracleDump.value(out, "world.interactiveAimScan", interactiveScan.toString());

        // The two aim-bound solvers `configureCameraAndAimBounds` fills the
        // tables above with. Raw float bits, which is what catches the -0.0 a
        // decimal rendering would hide, and what makes the two solvers'
        // *opposite* pitch-negation tests visible: the connection form negates
        // when the target is at or below the camera, the interactive form when
        // the camera is at or below the target.
        java.lang.reflect.Method connectionBounds = World.class.getDeclaredMethod(
                "computeConnectionAimBounds", Byte.TYPE, Byte.TYPE);
        connectionBounds.setAccessible(true);
        java.lang.reflect.Method interactiveBounds = World.class.getDeclaredMethod(
                "computeInteractiveAimBounds", Byte.TYPE, Byte.TYPE);
        interactiveBounds.setAccessible(true);
        java.lang.reflect.Field aimSectionHeaders =
                World.class.getDeclaredField("sectionHeaders");
        aimSectionHeaders.setAccessible(true);
        java.lang.reflect.Field aimViewpointRecords =
                World.class.getDeclaredField("viewpointRecords");
        aimViewpointRecords.setAccessible(true);
        java.lang.reflect.Field aimCameraPosition =
                World.class.getDeclaredField("cameraPosition");
        aimCameraPosition.setAccessible(true);
        java.lang.reflect.Field aimInteractiveRecords =
                World.class.getDeclaredField("interactiveRecords");
        aimInteractiveRecords.setAccessible(true);

        float[][] aimHeaders = new float[1][8];
        aimHeaders[0][LevelRecord.SECTION_ANCHOR_X] = 10.0f;
        aimHeaders[0][LevelRecord.SECTION_ANCHOR_Z] = 20.0f;
        aimSectionHeaders.set(null, aimHeaders);
        World.currentSublevelId = (byte) 0;

        float[][][] viewpoints = new float[1][3][12];
        // Three destinations: one that goes nowhere (section 0 decrements
        // below zero, so the yaw becomes the -500 sentinel) and two real ones.
        byte[][][] destinations = new byte[1][3][2];
        destinations[0][0][0] = (byte) 0;
        destinations[0][1][0] = (byte) 2;
        destinations[0][2][0] = (byte) 3;
        World.viewpointDestinations = destinations;

        StringBuffer connectionGeometry = new StringBuffer();
        for (int index = 0; index < 3; index++) {
            for (float targetY : new float[]{-3.0f, 0.0f, 1.2f, 1.6f, 2.0f, 8.0f}) {
                viewpoints[0][index][LevelRecord.VIEWPOINT_X] = 3.0f + index;
                viewpoints[0][index][LevelRecord.VIEWPOINT_Y] = targetY;
                viewpoints[0][index][LevelRecord.VIEWPOINT_Z] = 4.0f - index;
                aimViewpointRecords.set(null, viewpoints);
                aimCameraPosition.set(null, new float[]{0.0f, 1.6f, 0.0f});
                connectionYaw.set(null, new float[3]);
                connectionMinPitch.set(null, new float[3]);
                connectionMaxPitch.set(null, new float[3]);
                connectionBounds.invoke(null, (byte) index, (byte) 0);
                connectionGeometry.append(index).append('y')
                        .append(Float.floatToRawIntBits(targetY)).append('=')
                        .append(Float.floatToRawIntBits(
                                ((float[]) connectionYaw.get(null))[index])).append('/')
                        .append(Float.floatToRawIntBits(
                                ((float[]) connectionMinPitch.get(null))[index])).append('/')
                        .append(Float.floatToRawIntBits(
                                ((float[]) connectionMaxPitch.get(null))[index])).append(',');
            }
        }
        OracleDump.value(out, "world.connectionAimGeometry", connectionGeometry.toString());

        float[][][] interactives = new float[1][2][8];
        StringBuffer interactiveGeometry = new StringBuffer();
        for (int index = 0; index < 2; index++) {
            for (float targetY : new float[]{-3.0f, 0.0f, 0.1f, 1.6f, 2.0f, 8.0f}) {
                interactives[0][index][LevelRecord.INTERACTIVE_X] = 3.0f - index;
                interactives[0][index][LevelRecord.INTERACTIVE_Y] = targetY;
                interactives[0][index][LevelRecord.INTERACTIVE_Z] = 4.0f + index;
                aimInteractiveRecords.set(null, interactives);
                aimCameraPosition.set(null, new float[]{0.0f, 1.6f, 0.0f});
                interactiveYaw.set(null, new float[2]);
                interactiveMinPitch.set(null, new float[2]);
                interactiveMaxPitch.set(null, new float[2]);
                interactiveBounds.invoke(null, (byte) index, (byte) 0);
                interactiveGeometry.append(index).append('y')
                        .append(Float.floatToRawIntBits(targetY)).append('=')
                        .append(Float.floatToRawIntBits(
                                ((float[]) interactiveYaw.get(null))[index])).append('/')
                        .append(Float.floatToRawIntBits(
                                ((float[]) interactiveMinPitch.get(null))[index])).append('/')
                        .append(Float.floatToRawIntBits(
                                ((float[]) interactiveMaxPitch.get(null))[index])).append(',');
            }
        }
        OracleDump.value(out, "world.interactiveAimGeometry", interactiveGeometry.toString());

        // findNearbyUsableSublevelConnection: the scan `Hud.render` picks the
        // interaction ring on. It skips the viewpoint underfoot, short-circuits
        // past the quest-item search for a free connection, and records the one
        // it accepted -- leaving the previous index in place when it accepts
        // none.
        java.lang.reflect.Field requiredItems =
                World.class.getDeclaredField("viewpointRequiredItemIds");
        requiredItems.setAccessible(true);
        short[][] required = new short[4][4];
        required[1][1] = (short) 130;
        requiredItems.set(null, required);
        viewpointCounts.set(null, new byte[]{0, 2, 2, 1});
        connectionNoItem.set(null, new boolean[]{true, false, true});

        StringBuffer connectionScan = new StringBuffer();
        for (int standing = 0; standing < 2; standing++) {
            for (int mask = 0; mask < 4; mask++) {
                for (int carried = 0; carried < 2; carried++) {
                    World.currentSublevelId = (byte) 1;
                    World.currentConnectionIndex = (byte) standing;
                    connectionInBounds.set(null, new boolean[]{
                        (mask & 1) != 0, (mask & 2) != 0, false, false});
                    GameState.questItemIds = carried == 1
                            ? new short[]{-1, (short) 130, -1, -1, -1}
                            : new short[]{-1, -1, -1, -1, -1};
                    World.nearbySublevelConnectionIndex = (byte) -100;
                    boolean found = World.findNearbyUsableSublevelConnection();
                    connectionScan.append(standing).append('m').append(mask)
                            .append('q').append(carried).append('=')
                            .append(found ? 1 : 0).append('/')
                            .append(World.nearbySublevelConnectionIndex).append(',');
                }
            }
        }
        OracleDump.value(out, "world.findNearbyConnection", connectionScan.toString());

        // findNearbyDialogueTrigger: the same shape with no "skip the one
        // underfoot" clause and a trigger-code test instead of an item one. The
        // code is a `(short)` narrowing of a float column, so 65536.0 reads as
        // zero -- inert -- rather than saturating.
        float[][][] triggerRecords = new float[4][2][8];
        triggerRecords[2][1][LevelRecord.INTERACTIVE_TRIGGER_CODE] = 12.0f;
        interactiveCounts.set(null, new byte[]{0, 1, 2, 0});
        World.currentSublevelId = (byte) 2;

        StringBuffer triggerScan = new StringBuffer();
        for (int mask = 0; mask < 4; mask++) {
            for (float code : new float[]{0.0f, 12.9f, -12.9f, 65536.0f}) {
                triggerRecords[2][0][LevelRecord.INTERACTIVE_TRIGGER_CODE] = code;
                aimInteractiveRecords.set(null, triggerRecords);
                interactiveInBounds.set(null, new boolean[]{
                    (mask & 1) != 0, (mask & 2) != 0, false, false});
                World.nearbyDialogueTriggerIndex = (byte) -100;
                boolean found = World.findNearbyDialogueTrigger();
                triggerScan.append(mask).append('c')
                        .append(Float.floatToRawIntBits(code)).append('=')
                        .append(found ? 1 : 0).append('/')
                        .append(World.nearbyDialogueTriggerIndex).append('/')
                        .append(World.getDialogueTriggerCode((byte) 0)).append(',');
            }
        }
        OracleDump.value(out, "world.findNearbyDialogueTrigger", triggerScan.toString());

        // `updateEnemyVisibility` tail-calls `updateEnemyRuntime`, whose final
        // loop overwrites every rendering flag using a different rule --
        // active-or-defeated rather than same-connection. With no active enemy
        // and none defeated the result is that nothing renders at all,
        // whatever the visibility pass concluded. That override is what this
        // compares; the RNG-driven movement half is skipped by keeping
        // `dyingEnemyIndex` at -1 and every spawn record's attack columns zero.
        java.lang.reflect.Method visibilityUpdate =
                World.class.getDeclaredMethod("updateEnemyVisibility");
        visibilityUpdate.setAccessible(true);
        java.lang.reflect.Field spawnRecords =
                World.class.getDeclaredField("enemySpawnRecords");
        spawnRecords.setAccessible(true);
        java.lang.reflect.Field modelGroups =
                World.class.getDeclaredField("enemyModelGroups");
        modelGroups.setAccessible(true);
        java.lang.reflect.Field visibleAtViewpoint =
                World.class.getDeclaredField("enemyVisibleAtCurrentViewpoint");
        visibleAtViewpoint.setAccessible(true);
        java.lang.reflect.Field connectionIndex =
                World.class.getDeclaredField("currentConnectionIndex");
        connectionIndex.setAccessible(true);
        java.lang.reflect.Field activeEnemyField =
                World.class.getDeclaredField("activeEnemyIndex");
        activeEnemyField.setAccessible(true);
        java.lang.reflect.Field defeatedCount =
                World.class.getDeclaredField("defeatedEnemyCount");
        defeatedCount.setAccessible(true);
        java.lang.reflect.Field dyingEnemy =
                World.class.getDeclaredField("dyingEnemyIndex");
        dyingEnemy.setAccessible(true);

        float[][][] records = new float[4][][];
        records[1] = new float[][]{
            new float[16], new float[16], new float[16],
        };
        records[1][0][LevelRecord.ENEMY_CONNECTION_INDEX] = 1.0f;
        records[1][1][LevelRecord.ENEMY_CONNECTION_INDEX] = 2.0f;
        records[1][2][LevelRecord.ENEMY_CONNECTION_INDEX] = 2.0f;
        spawnRecords.set(null, records);
        enemyCounts.set(null, new byte[]{0, 3, 0, 0});

        javax.microedition.m3g.Group[] groups = new javax.microedition.m3g.Group[8];
        for (int index = 0; index < groups.length; index++) {
            groups[index] = new javax.microedition.m3g.Group();
        }
        modelGroups.set(null, groups);
        World.currentSublevelId = (byte) 1;
        World.currentLocationId = 0;

        StringBuffer visibility = new StringBuffer();
        for (int connection = 0; connection < 3; connection++) {
            for (int active = -1; active < 3; active++) {
                for (int defeatedMask = 0; defeatedMask < 8; defeatedMask++) {
                    boolean[] defeatedFlags = new boolean[]{
                        (defeatedMask & 1) != 0,
                        (defeatedMask & 2) != 0,
                        (defeatedMask & 4) != 0,
                    };
                    int defeated = 0;
                    for (boolean flag : defeatedFlags) {
                        if (flag) {
                            defeated++;
                        }
                    }
                    connectionIndex.setByte(null, (byte) connection);
                    cleared[0][1] = false;
                    enemyDefeated.set(null, new boolean[][]{
                        new boolean[0], defeatedFlags, new boolean[0], new boolean[0],
                    });
                    visibleAtViewpoint.set(null, new boolean[8]);
                    activeEnemyField.setByte(null, (byte) active);
                    defeatedCount.setByte(null, (byte) defeated);
                    dyingEnemy.setByte(null, (byte) -1);
                    GameState.endingCutsceneActive = false;
                    for (javax.microedition.m3g.Group group : groups) {
                        group.setRenderingEnable(true);
                    }
                    try {
                        visibilityUpdate.invoke(null);
                        visibility.append(connection).append('a').append(active)
                                  .append('d').append(defeatedMask).append('=');
                        for (int index = 0; index < 3; index++) {
                            visibility.append(groups[index].isRenderingEnabled() ? 1 : 0);
                        }
                        visibility.append('/')
                                  .append(visibleEnemies.getByte(null)).append(',');
                    } catch (Throwable failure) {
                        visibility.append(connection).append('a').append(active)
                                  .append('d').append(defeatedMask).append('=')
                                  .append(failure.getCause() == null
                                          ? failure.getClass().getSimpleName()
                                          : failure.getCause().getClass().getSimpleName())
                                  .append(',');
                    }
                }
            }
        }
        OracleDump.value(out, "world.enemyVisibility", visibility.toString());

        // Java evaluates the attack condition left to right. A zero stance
        // column must therefore skip canEnemyAttack entirely: its deliberately
        // empty visibility array is never indexed, and the frame completes.
        // This catches a Rust transliteration that computes the predicate into
        // a local before applying `&&`.
        java.lang.reflect.Method enemyRuntimeUpdate =
                World.class.getDeclaredMethod("updateEnemyRuntime");
        enemyRuntimeUpdate.setAccessible(true);
        float[][][] shortCircuitRecords = new float[1][][];
        shortCircuitRecords[0] = new float[][]{new float[16]};
        spawnRecords.set(null, shortCircuitRecords);
        enemyCounts.set(null, new byte[]{1});
        enemyDefeated.set(null, new boolean[][]{new boolean[]{false}});
        visibleAtViewpoint.set(null, new boolean[0]);
        activeEnemyField.setByte(null, (byte) -1);
        defeatedCount.setByte(null, (byte) 0);
        dyingEnemy.setByte(null, (byte) -1);
        World.currentSublevelId = (byte) 0;
        World.currentLocationId = 0;
        GameState.endingCutsceneActive = false;
        groups[0].setRenderingEnable(true);
        enemyRuntimeUpdate.invoke(null);
        OracleDump.value(out, "world.enemyAttackShortCircuit",
                "ok/" + activeEnemyField.getByte(null));

        // updateActiveEnemyAimBounds: the padded pitch window and the
        // movement-direction gate.
        java.lang.reflect.Method aimBoundsUpdate =
                World.class.getDeclaredMethod("updateActiveEnemyAimBounds");
        aimBoundsUpdate.setAccessible(true);
        java.lang.reflect.Field enemyYaw =
                World.class.getDeclaredField("enemyYawDegrees");
        enemyYaw.setAccessible(true);
        java.lang.reflect.Field enemyMinPitch =
                World.class.getDeclaredField("enemyMinPitchDegrees");
        enemyMinPitch.setAccessible(true);
        java.lang.reflect.Field enemyMaxPitch =
                World.class.getDeclaredField("enemyMaxPitchDegrees");
        enemyMaxPitch.setAccessible(true);
        java.lang.reflect.Field enemyDirection =
                World.class.getDeclaredField("enemyMovementDirection");
        enemyDirection.setAccessible(true);
        java.lang.reflect.Field enemyInBounds =
                World.class.getDeclaredField("enemyInsideAimBounds");
        enemyInBounds.setAccessible(true);
        java.lang.reflect.Field activeEnemy =
                World.class.getDeclaredField("activeEnemyIndex");
        activeEnemy.setAccessible(true);

        enemyYaw.set(null, new float[]{0.0f, 45.0f, -30.0f});
        enemyMinPitch.set(null, new float[]{-10.0f, -10.0f, -10.0f});
        enemyMaxPitch.set(null, new float[]{10.0f, 10.0f, 10.0f});
        enemyDirection.set(null, new byte[]{0, -1, 1});
        enemyInBounds.set(null, new boolean[4]);

        StringBuffer enemyAim = new StringBuffer();
        for (int active = -1; active < 3; active++) {
            for (int yawTenths = -500; yawTenths <= 500; yawTenths += 50) {
                for (int pitchTenths : new int[]{-151, -150, 0, 150, 151}) {
                    activeEnemy.setByte(null, (byte) active);
                    enemyInBounds.set(null, new boolean[4]);
                    World.aimYawDegrees = yawTenths / 10.0f;
                    aimPitch.setFloat(null, pitchTenths / 10.0f);
                    aimBoundsUpdate.invoke(null);
                    boolean[] inBounds = (boolean[]) enemyInBounds.get(null);
                    enemyAim.append(inBounds[0] ? 1 : 0)
                            .append(inBounds[1] ? 1 : 0)
                            .append(inBounds[2] ? 1 : 0)
                            .append(',');
                }
            }
        }
        OracleDump.value(out, "world.enemyAimBounds", enemyAim.toString());

        // The enemy geometry helpers and the two readiness defects.
        java.lang.reflect.Method angle2d = World.class.getDeclaredMethod(
                "angleBetween2dRays", float.class, float.class, float.class,
                float.class, float.class, float.class);
        angle2d.setAccessible(true);
        java.lang.reflect.Method angle3d = World.class.getDeclaredMethod(
                "angleBetween3dRays", float.class, float.class, float.class,
                float.class, float.class, float.class, float.class, float.class,
                float.class);
        angle3d.setAccessible(true);
        java.lang.reflect.Method difference = World.class.getDeclaredMethod(
                "difference2d", float.class, float.class, float.class, float.class);
        difference.setAccessible(true);
        java.lang.reflect.Method orientation = World.class.getDeclaredMethod(
                "orientationSign", float[].class, float[].class);
        orientation.setAccessible(true);
        java.lang.reflect.Method movementReady = World.class.getDeclaredMethod(
                "isEnemyMovementReady", byte.class);
        movementReady.setAccessible(true);
        java.lang.reflect.Method enemyAttack = World.class.getDeclaredMethod(
                "canEnemyAttack", byte.class);
        enemyAttack.setAccessible(true);
        java.lang.reflect.Field cycleEnds =
                World.class.getDeclaredField("enemyMovementCycleEndsAtMillis");
        cycleEnds.setAccessible(true);

        StringBuffer angles = new StringBuffer();
        float[] axis = {-2.0f, -1.0f, 0.0f, 1.0f, 2.5f};
        for (float firstX : axis) {
            for (float firstY : axis) {
                for (float secondX : axis) {
                    float value = (Float) angle2d.invoke(null,
                            0.0f, 0.0f, firstX, firstY, secondX, 1.0f);
                    angles.append(Float.floatToIntBits(value)).append(',');
                }
            }
        }
        OracleDump.value(out, "world.angle2d", angles.toString());

        StringBuffer angles3 = new StringBuffer();
        for (float firstX : axis) {
            for (float secondY : axis) {
                float value = (Float) angle3d.invoke(null,
                        0.0f, 0.0f, 0.0f, firstX, 1.0f, 0.5f, 1.0f, secondY, -0.5f);
                angles3.append(Float.floatToIntBits(value)).append(',');
            }
        }
        OracleDump.value(out, "world.angle3d", angles3.toString());

        StringBuffer signs = new StringBuffer();
        for (float ax : axis) {
            for (float ay : axis) {
                for (float bx : axis) {
                    float[] first = (float[]) difference.invoke(null, 0.0f, 0.0f, ax, ay);
                    float[] second = (float[]) difference.invoke(null, 0.0f, 0.0f, bx, 1.0f);
                    signs.append((Byte) orientation.invoke(null, first, second)).append(',');
                }
            }
        }
        OracleDump.value(out, "world.orientationSigns", signs.toString());

        // isEnemyMovementReady: the lone-survivor extension.
        enemyCounts.set(null, new byte[]{0, 3, 0, 0});
        cycleEnds.set(null, new int[]{1000, 1000, 1000, 1000});
        World.currentSublevelId = (byte) 1;
        StringBuffer ready = new StringBuffer();
        for (int defeated = 0; defeated <= 3; defeated++) {
            for (long now : new long[]{999L, 1000L, 2999L, 3000L}) {
                for (int index = -1; index < 2; index++) {
                    defeatedCount.setByte(null, (byte) defeated);
                    World.simulationTimeMillis = now;
                    ready.append(defeated).append('t').append(now)
                         .append('i').append(index).append('=')
                         .append(((Boolean) movementReady.invoke(null, (byte) index)) ? 1 : 0)
                         .append(',');
                }
            }
        }
        OracleDump.value(out, "world.movementReady", ready.toString());

        // canEnemyAttack: readiness taken from the *active* index.
        cycleEnds.set(null, new int[]{0, 100000, 0, 0});
        visibleAtViewpoint.set(null, new boolean[]{true, true, true, false});
        enemyDefeated.set(null, new boolean[][]{
            new boolean[0],
            new boolean[]{false, false, true},
            new boolean[0], new boolean[0],
        });
        defeatedCount.setByte(null, (byte) 1);
        World.simulationTimeMillis = 1000L;
        StringBuffer attack = new StringBuffer();
        for (int active = -1; active < 3; active++) {
            for (int asked = 0; asked < 3; asked++) {
                activeEnemyField.setByte(null, (byte) active);
                attack.append(active).append('q').append(asked).append('=')
                      .append(((Boolean) enemyAttack.invoke(null, (byte) asked)) ? 1 : 0)
                      .append(',');
            }
        }
        OracleDump.value(out, "world.canEnemyAttack", attack.toString());

        // computeEnemyAimBounds over every viewpoint slot and a camera-height
        // sweep, dumped as raw float bits.
        java.lang.reflect.Method aimBounds = World.class.getDeclaredMethod(
                "computeEnemyAimBounds", byte.class, byte.class, byte.class);
        aimBounds.setAccessible(true);
        java.lang.reflect.Field sectionHeaders =
                World.class.getDeclaredField("sectionHeaders");
        sectionHeaders.setAccessible(true);
        java.lang.reflect.Field cameraPosition =
                World.class.getDeclaredField("cameraPosition");
        cameraPosition.setAccessible(true);
        java.lang.reflect.Field usesLowTarget =
                World.class.getDeclaredField("enemyAimUsesLowTarget");
        usesLowTarget.setAccessible(true);

        float[] aimRecord = new float[16];
        aimRecord[LevelRecord.ENEMY_X] = 3.0f;
        aimRecord[LevelRecord.ENEMY_Z] = 4.0f;
        aimRecord[LevelRecord.ENEMY_GROUND_Y] = 0.0f;
        aimRecord[2] = 1.0f;
        aimRecord[3] = 2.0f;
        aimRecord[4] = -1.0f;
        aimRecord[5] = 5.0f;
        float[][][] aimRecords = new float[2][][];
        aimRecords[0] = new float[][]{aimRecord};
        spawnRecords.set(null, aimRecords);
        sectionHeaders.set(null, new float[][]{{10.0f, 0.0f, 20.0f}});
        enemyYaw.set(null, new float[4]);
        enemyMinPitch.set(null, new float[4]);
        enemyMaxPitch.set(null, new float[4]);

        StringBuffer bounds = new StringBuffer();
        for (int slot = 0; slot < 5; slot++) {
            for (float height : new float[]{-5.0f, 0.0f, 1.0f, 1.8f, 2.0f, 10.0f}) {
                cameraPosition.set(null, new float[]{0.0f, height, 0.0f});
                aimBounds.invoke(null, (byte) 0, (byte) 0, (byte) slot);
                float[] yaws = (float[]) enemyYaw.get(null);
                float[] mins = (float[]) enemyMinPitch.get(null);
                float[] maxes = (float[]) enemyMaxPitch.get(null);
                bounds.append(slot).append('h').append(Float.floatToIntBits(height))
                      .append('=').append(Float.floatToIntBits(yaws[0]))
                      .append('/').append(Float.floatToIntBits(mins[0]))
                      .append('/').append(Float.floatToIntBits(maxes[0]))
                      .append('/').append(usesLowTarget.getBoolean(null) ? 1 : 0)
                      .append(',');
            }
        }
        OracleDump.value(out, "world.enemyAimGeometry", bounds.toString());

        // animateEnemyMovement across both cycle lengths, every stance, and a
        // sweep over the cycle. The M3G calls land on the recording stubs, so
        // the animate times and translations are observable.
        java.lang.reflect.Method animateMovement = World.class.getDeclaredMethod(
                "animateEnemyMovement", byte.class, byte.class);
        animateMovement.setAccessible(true);
        java.lang.reflect.Method setPosition = World.class.getDeclaredMethod(
                "setEnemyPosition", byte.class, float.class, float.class, float.class);
        setPosition.setAccessible(true);
        java.lang.reflect.Field cycleMillis =
                World.class.getDeclaredField("enemyMovementCycleMillis");
        cycleMillis.setAccessible(true);
        java.lang.reflect.Field currentPositions =
                World.class.getDeclaredField("enemyCurrentPositions");
        currentPositions.setAccessible(true);
        java.lang.reflect.Field motionStarts =
                World.class.getDeclaredField("enemyMotionStartPositions");
        motionStarts.setAccessible(true);
        java.lang.reflect.Field movementDirection =
                World.class.getDeclaredField("enemyMovementDirection");
        movementDirection.setAccessible(true);
        java.lang.reflect.Field muzzleSprite =
                World.class.getDeclaredField("muzzleFlashSprite");
        muzzleSprite.setAccessible(true);
        java.lang.reflect.Field damageWindow =
                World.class.getDeclaredField("enemyDamageWindowActive");
        damageWindow.setAccessible(true);

        float[] movementRecord = new float[16];
        movementRecord[LevelRecord.ENEMY_GROUND_Y] = 1.5f;
        spawnRecords.set(null, new float[][][]{new float[][]{movementRecord}});
        muzzleSprite.set(null, new javax.microedition.m3g.Sprite3D());
        World.currentSublevelId = (byte) 0;

        StringBuffer movement = new StringBuffer();
        for (int cycle : new int[]{2000, 500}) {
            for (int stance = 0; stance < 5; stance++) {
                for (int now = 0; now <= cycle + 200; now += 100) {
                    cycleMillis.setInt(null, cycle);
                    cycleEnds.set(null, new int[]{cycle, 0, 0, 0});
                    currentPositions.set(null, new float[][]{{4.0f, 0.0f, 8.0f}});
                    motionStarts.set(null, new float[][]{{0.0f, 0.0f, 0.0f}});
                    movementDirection.set(null, new byte[]{3, 0, 0, 0});
                    activeEnemyField.setByte(null, (byte) 0);
                    World.simulationTimeMillis = now;
                    damageWindow.setBoolean(null, false);
                    groups[0] = new javax.microedition.m3g.Group();
                    modelGroups.set(null, groups);
                    javax.microedition.m3g.Sprite3D sprite =
                            new javax.microedition.m3g.Sprite3D();
                    muzzleSprite.set(null, sprite);
                    try {
                        animateMovement.invoke(null, (byte) 0, (byte) stance);
                        byte[] directions = (byte[]) movementDirection.get(null);
                        movement.append(cycle).append('s').append(stance)
                                .append('t').append(now).append('=')
                                .append(directions[0]).append('/')
                                .append(damageWindow.getBoolean(null) ? 1 : 0).append('/')
                                .append(sprite.isRenderingEnabled() ? 1 : 0).append(',');
                    } catch (Throwable failure) {
                        movement.append(cycle).append('s').append(stance)
                                .append('t').append(now).append('=')
                                .append(failure.getCause() == null
                                        ? failure.getClass().getSimpleName()
                                        : failure.getCause().getClass().getSimpleName())
                                .append(',');
                    }
                }
            }
        }
        OracleDump.value(out, "world.enemyMovement", movement.toString());

        // animateEnemyDeath uses Java int arithmetic for every intermediate.
        // This deadline makes elapsed wrap to Integer.MIN_VALUE; the product
        // then wraps to zero and selects animation time 1500.
        java.lang.reflect.Method animateDeath = World.class.getDeclaredMethod(
                "animateEnemyDeath", byte.class, byte.class);
        animateDeath.setAccessible(true);
        java.lang.reflect.Field deathEnds =
                World.class.getDeclaredField("enemyDeathAnimationEndsAtMillis");
        deathEnds.setAccessible(true);
        javax.microedition.m3g.Group deathGroup = new javax.microedition.m3g.Group();
        groups[0] = deathGroup;
        modelGroups.set(null, groups);
        deathEnds.set(null, new int[]{Integer.MIN_VALUE + 500});
        World.simulationTimeMillis = 0L;
        animateDeath.invoke(null, (byte) 0, (byte) 0);
        OracleDump.value(out, "world.enemyDeathIntWrap", deathGroup.animateTime);

        // setEnemyPosition writes the cache and the model together.
        currentPositions.set(null, new float[][]{{0.0f, 0.0f, 0.0f}, {0.0f, 0.0f, 0.0f}});
        setPosition.invoke(null, (byte) 1, 1.0f, 2.0f, 3.0f);
        float[][] positionsAfter = (float[][]) currentPositions.get(null);
        // Raw bits, not decimals: Java renders 1.0f as "1.0" and Rust as "1".
        // drawWorld over every mode: which ones reach the renderer, and that
        // the frame counter ticks even when nothing is drawn.
        java.lang.reflect.Field frameCount =
                PlatformUtil.class.getDeclaredField("framesSinceSample");
        frameCount.setAccessible(true);
        javax.microedition.lcdui.Graphics worldGraphics =
                javax.microedition.lcdui.Image.createImage(1, 1).getGraphics();
        java.lang.reflect.Field backgroundColor =
                World.class.getDeclaredField("backgroundColor");
        backgroundColor.setAccessible(true);
        backgroundColor.setInt(null, 0x336699);

        StringBuffer worldDraw = new StringBuffer();
        for (short code : new short[]{-2, 0, 1, 2, 3, 4, 5, 9, 11, 13, 14}) {
            World.setTimedWorldMode(code, 0);
            javax.microedition.lcdui.Graphics.resetRecording();
            int before = frameCount.getInt(null);
            World.drawWorld(worldGraphics);
            worldDraw.append(code).append('=')
                     .append(javax.microedition.lcdui.Graphics.recordedCalls().length)
                     .append('/')
                     .append(frameCount.getInt(null) != before ? 1 : 0)
                     .append(',');
        }
        OracleDump.value(out, "world.drawWorld", worldDraw.toString());

        OracleDump.value(out, "world.setEnemyPosition",
                Float.floatToIntBits(positionsAfter[1][0]) + "/"
                        + Float.floatToIntBits(positionsAfter[1][1]) + "/"
                        + Float.floatToIntBits(positionsAfter[1][2]));
    }

    private static void scenarioPackedPng(PrintStream out) throws Exception {
        bootstrapApplication();
        PlatformUtil.openPackedPngStream("/g2d");

        java.lang.reflect.Field packedInput =
                PlatformUtil.class.getDeclaredField("packedPngInput");
        packedInput.setAccessible(true);

        // `readPackedPngImage` hands its bytes to Image.createImage, so call
        // the chunk writer directly to keep the reconstructed stream.
        java.lang.reflect.Method writeChunk =
                PlatformUtil.class.getDeclaredMethod("writePngChunk",
                        java.io.DataInputStream.class,
                        java.io.DataOutputStream.class,
                        int.class);
        writeChunk.setAccessible(true);

        int imageIndex = 0;
        while (true) {
            java.io.ByteArrayOutputStream bytes = new java.io.ByteArrayOutputStream();
            java.io.DataOutputStream output = new java.io.DataOutputStream(bytes);
            try {
                output.writeInt(-1991225785);
                output.writeInt(218765834);
                writeChunk.invoke(null, packedInput.get(null), output, 1229472850);
                writeChunk.invoke(null, packedInput.get(null), output, 1347179589);
                writeChunk.invoke(null, packedInput.get(null), output, 1951551059);
                writeChunk.invoke(null, packedInput.get(null), output, 1229209940);
                output.writeInt(0);
                output.writeInt(1229278788);
                output.writeInt(-1371381630);
            } catch (Throwable endOfStream) {
                break;
            }
            byte[] png = bytes.toByteArray();
            // A stream that has run dry still emits the 20 framing bytes.
            if (png.length <= 20) {
                break;
            }
            StringBuffer digest = new StringBuffer();
            for (byte value : png) {
                digest.append(value).append(' ');
            }
            OracleDump.value(out, "png" + imageIndex + ".length", png.length);
            OracleDump.value(out, "png" + imageIndex + ".bytes", digest.toString());
            imageIndex++;
            if (imageIndex > 64) {
                break;
            }
        }
        OracleDump.value(out, "png.count", imageIndex);
        PlatformUtil.closePackedPngStream();
    }

    private static void scenarioScreenState(PrintStream out) throws Exception {
        parseDataPack();
        Application.instance.initializeScreens();

        // UiLayout has no slot for it; Application builds it on demand.
        PlayerNameScreen nameScreen = new PlayerNameScreen();
        java.lang.reflect.Field nameBuffer =
                PlayerNameScreen.class.getDeclaredField("nameBuffer");
        nameBuffer.setAccessible(true);
        java.lang.reflect.Field nameLength =
                PlayerNameScreen.class.getDeclaredField("nameLength");
        nameLength.setAccessible(true);
        java.lang.reflect.Field selectedGlyph =
                PlayerNameScreen.class.getDeclaredField("selectedGlyphIndex");
        selectedGlyph.setAccessible(true);

        int glyphCount = BitmapFont.textLength(TextId.ABCDEFGHIJKLMNOPQRSTUVWXYZ_60);
        OracleDump.value(out, "screen.glyphCount", glyphCount);

        // The cursor over every key from every position.
        int[] navKeys = {KeyCode.NAV_UP, KeyCode.NAV_DOWN, KeyCode.NAV_LEFT,
                         KeyCode.NAV_RIGHT};
        StringBuffer cursor = new StringBuffer();
        for (int key : navKeys) {
            for (int start = 0; start < glyphCount; start++) {
                selectedGlyph.setByte(nameScreen, (byte) start);
                nameLength.setInt(nameScreen, 0);
                nameScreen.keyPressed(key);
                cursor.append(key).append('@').append(start).append('=')
                      .append(selectedGlyph.getByte(nameScreen)).append(',');
            }
        }
        OracleDump.value(out, "screen.glyphCursor", cursor.toString());

        // The name buffer: fill past capacity, then backspace out.
        selectedGlyph.setByte(nameScreen, (byte) 3);
        nameLength.setInt(nameScreen, 0);
        StringBuffer typing = new StringBuffer();
        for (int press = 0; press < 12; press++) {
            nameScreen.keyPressed(KeyCode.NAV_FIRE);
            typing.append(nameLength.getInt(nameScreen)).append(',');
        }
        byte[] typed = (byte[]) nameBuffer.get(nameScreen);
        StringBuffer buffer = new StringBuffer();
        for (byte glyph : typed) {
            buffer.append(glyph).append(',');
        }
        OracleDump.value(out, "screen.nameLengths", typing.toString());
        OracleDump.value(out, "screen.nameBuffer", buffer.toString());

        StringBuffer backspace = new StringBuffer();
        for (int press = 0; press < 10; press++) {
            nameScreen.keyPressed(KeyCode.SOFT_LEFT);
            backspace.append(nameLength.getInt(nameScreen)).append(',');
        }
        OracleDump.value(out, "screen.nameBackspace", backspace.toString());

        // SettingsScreen: every toggle from every starting pair.
        SettingsScreen settings = (SettingsScreen) UiLayout.settingsScreen;
        java.lang.reflect.Field settingValues =
                SettingsScreen.class.getDeclaredField("settingValues");
        settingValues.setAccessible(true);
        java.lang.reflect.Field selectedItem =
                ListMenuScreen.class.getDeclaredField("selectedItemIndex");
        selectedItem.setAccessible(true);

        StringBuffer toggles = new StringBuffer();
        for (int sound = 0; sound < 2; sound++) {
            for (int vibration = 0; vibration < 2; vibration++) {
                for (int item = 0; item < 2; item++) {
                    settingValues.set(settings, new byte[]{(byte) sound, (byte) vibration});
                    selectedItem.setInt(settings, item);
                    // ScreenAction space, not KeyCode: SettingsScreen tests
                    // `i == 3 || i == 8`, i.e. SOFT_RIGHT or FIRE.
                    settings.keyPressed(ScreenAction.FIRE);
                    byte[] values = (byte[]) settingValues.get(settings);
                    toggles.append(sound).append(vibration).append(item).append(':')
                           .append(values[0]).append('/').append(values[1]).append('/')
                           .append(AudioManager.soundEnabled ? 1 : 0).append('/')
                           .append(AudioManager.vibrationEnabled ? 1 : 0).append(',');
                }
            }
        }
        OracleDump.value(out, "screen.settingToggles", toggles.toString());

        // SaveSlotScreen: append then remove, watching the trailing entry.
        SaveSlotScreen slots = (SaveSlotScreen) UiLayout.saveSlotScreen;
        java.lang.reflect.Field profileNames =
                SaveSlotScreen.class.getDeclaredField("profileNames");
        profileNames.setAccessible(true);
        java.lang.reflect.Field itemCount =
                ListMenuScreen.class.getDeclaredField("itemCount");
        itemCount.setAccessible(true);
        java.lang.reflect.Field visibleRows =
                ListMenuScreen.class.getDeclaredField("visibleRowSpan");
        visibleRows.setAccessible(true);

        Application.instance.playerCount = 0;
        byte[][] names = (byte[][]) profileNames.get(slots);
        for (int slot = 0; slot < names.length; slot++) {
            names[slot] = null;
        }
        StringBuffer appended = new StringBuffer();
        for (int index = 0; index < 3; index++) {
            slots.appendProfileName(new byte[]{(byte) (index + 1)});
            appended.append(Application.instance.playerCount).append('/')
                    .append(itemCount.getInt(slots)).append('/')
                    .append(visibleRows.getByte(slots)).append(',');
        }
        OracleDump.value(out, "screen.profileAppend", appended.toString());

        slots.removeProfileAt((byte) 0);
        byte[][] afterRemove = (byte[][]) profileNames.get(slots);
        StringBuffer remaining = new StringBuffer();
        for (byte[] name : afterRemove) {
            remaining.append(name == null ? "null" : Byte.toString(name[0])).append(',');
        }
        OracleDump.value(out, "screen.profileAfterRemove", remaining.toString());
        OracleDump.value(out, "screen.profileCountAfterRemove",
                Application.instance.playerCount);
        OracleDump.value(out, "screen.selectedAfterRemove",
                Application.instance.selectedPlayerProfileIndex);

        // ListMenuScreen navigation: every context, every direction, from
        // every row, with the journal driven at several discovery counts.
        ListMenuScreen list = (ListMenuScreen) UiLayout.listMenuScreen;
        java.lang.reflect.Field selected =
                ListMenuScreen.class.getDeclaredField("selectedItemIndex");
        selected.setAccessible(true);
        java.lang.reflect.Field firstVisible =
                ListMenuScreen.class.getDeclaredField("firstVisibleItemIndex");
        firstVisible.setAccessible(true);
        java.lang.reflect.Field scrollY =
                ListMenuScreen.class.getDeclaredField("scrollOffsetY");
        scrollY.setAccessible(true);
        java.lang.reflect.Field span =
                ListMenuScreen.class.getDeclaredField("visibleRowSpan");
        span.setAccessible(true);
        java.lang.reflect.Field count =
                ListMenuScreen.class.getDeclaredField("itemCount");
        count.setAccessible(true);
        java.lang.reflect.Field extraHeights =
                ListMenuScreen.class.getDeclaredField("extraHeightByItem");
        extraHeights.setAccessible(true);
        java.lang.reflect.Field context =
                FramedScreen.class.getDeclaredField("selectedContext");
        context.setAccessible(true);
        java.lang.reflect.Field redraw =
                ListMenuScreen.class.getDeclaredField("redrawMode");
        redraw.setAccessible(true);

        int[] navKeysList = {ScreenAction.UP, ScreenAction.DOWN,
                             KeyCode.DIGIT_2, KeyCode.DIGIT_8};
        StringBuffer navigation = new StringBuffer();
        for (int ctx = 0; ctx < 5; ctx++) {
            for (int locations : new int[]{0, 3}) {
                for (int key : navKeysList) {
                    for (int start = 0; start < 8; start++) {
                        context.setByte(list, (byte) ctx);
                        selected.setInt(list, start);
                        firstVisible.setByte(list, (byte) 0);
                        scrollY.setInt(list, 0);
                        span.setByte(list, (byte) 3);
                        count.setInt(list, 8);
                        extraHeights.set(list, new int[16]);
                        redraw.setByte(list, (byte) 0);
                        GameState.availableMapLocationCount = (byte) locations;
                        try {
                            list.keyPressed(key);
                            navigation.append(ctx).append('l').append(locations)
                                      .append('k').append(key).append('@').append(start)
                                      .append('=').append(selected.getInt(list)).append('/')
                                      .append(firstVisible.getByte(list)).append('/')
                                      .append(scrollY.getInt(list)).append('/')
                                      .append(redraw.getByte(list)).append(',');
                        } catch (Throwable failure) {
                            navigation.append(ctx).append('l').append(locations)
                                      .append('k').append(key).append('@').append(start)
                                      .append('=').append(failure.getClass().getSimpleName())
                                      .append(',');
                        }
                    }
                }
            }
        }
        OracleDump.value(out, "screen.listNavigation", navigation.toString());

        // BitmapFont.fitEndIndex and the ScrollableTextScreen wrap loop built
        // on it. The first locks retail's catch return; the second detects a
        // non-progressing caller without relying on a timeout.
        byte[] probe = new byte[8];
        for (int index = 0; index < probe.length; index++) {
            probe[index] = (byte) index;
        }
        StringBuffer fitting = new StringBuffer();
        for (int width : new int[]{1, 2, 4, 8, 16, 32, 64, 1000}) {
            for (int first = 0; first < 4; first++) {
                fitting.append(width).append('@').append(first).append('=')
                       .append(probeFitEndIndex(1, probe, first, width)).append(',');
            }
        }
        OracleDump.value(out, "screen.fitEndIndex", fitting.toString());

        StringBuffer wrapLoop = new StringBuffer();
        for (int width : new int[]{1, 4, 16, 64, 1000}) {
            wrapLoop.append(width).append('=')
                    .append(probeWrapLoop(1, probe, width)).append(',');
        }
        OracleDump.value(out, "screen.wrapLoopTerminates", wrapLoop.toString());

        // ItemCarousel: every context, every direction, from every cursor, at
        // several item counts. The two locals in `keyPressed` are named
        // backwards in the original -- `itemCount` is the cursor -- so this
        // pins the movement rather than trusting the names.
        ItemCarousel carousel = new ItemCarousel(0, 0, 60, 40);
        java.lang.reflect.Field carouselContext =
                ItemCarousel.class.getDeclaredField("context");
        carouselContext.setAccessible(true);
        java.lang.reflect.Field offsetX =
                ItemCarousel.class.getDeclaredField("selectedItemOffsetX");
        offsetX.setAccessible(true);
        java.lang.reflect.Field scrollX =
                ItemCarousel.class.getDeclaredField("scrollOffsetX");
        scrollX.setAccessible(true);
        java.lang.reflect.Field contentWidth =
                ItemCarousel.class.getDeclaredField("contentWidth");
        contentWidth.setAccessible(true);

        GameState.inventoryItemIds = new short[]{10, 11, 12, 13, 0, 0, 0, 0};
        GameState.pickupItemIds = new short[]{20, 21, 0, 0};
        GameState.merchantItemIds = new short[]{30, 31, 32, 0};

        int[] carouselContexts = {CarouselContext.EQUIPMENT, CarouselContext.TRANSFER_PLAYER,
                                  CarouselContext.TRANSFER_PICKUP, CarouselContext.TRADE_PLAYER,
                                  CarouselContext.TRADE_MERCHANT, 2};
        int[] carouselKeys = {ScreenAction.LEFT, ScreenAction.RIGHT};
        StringBuffer strip = new StringBuffer();
        for (int ctx : carouselContexts) {
            for (int items = 1; items <= 4; items++) {
                for (int key : carouselKeys) {
                    for (int at = 0; at < 4; at++) {
                        carouselContext.setInt(null, ctx);
                        ItemCarousel.playerSelectedIndex = at;
                        ItemCarousel.counterpartySelectedIndex = at;
                        carousel.playerItemCount = items;
                        ItemCarousel.counterpartyItemCount = items;
                        offsetX.setInt(carousel, 0);
                        scrollX.setInt(carousel, 0);
                        contentWidth.setInt(carousel, 80);
                        try {
                            carousel.keyPressed(key);
                            strip.append(ctx).append('n').append(items)
                                 .append('k').append(key).append('@').append(at)
                                 .append('=').append(ItemCarousel.playerSelectedIndex)
                                 .append('/').append(ItemCarousel.counterpartySelectedIndex)
                                 .append('/').append(offsetX.getInt(carousel))
                                 .append('/').append(scrollX.getInt(carousel)).append(',');
                        } catch (Throwable failure) {
                            strip.append(ctx).append('n').append(items)
                                 .append('k').append(key).append('@').append(at)
                                 .append('=').append(failure.getClass().getSimpleName())
                                 .append(',');
                        }
                    }
                }
            }
        }
        OracleDump.value(out, "screen.carousel", strip.toString());

        // MainMenuScreen: the label carousel and its animation guards. The
        // `activate` contexts are driven separately below because several of
        // them tear the application down.
        MainMenuScreen mainMenu = (MainMenuScreen) UiLayout.mainMenuScreen;
        java.lang.reflect.Field menuSelected =
                MainMenuScreen.class.getDeclaredField("selectedIndex");
        menuSelected.setAccessible(true);
        java.lang.reflect.Field menuPrevious =
                MainMenuScreen.class.getDeclaredField("previousSelectedIndex");
        menuPrevious.setAccessible(true);
        java.lang.reflect.Field firstSelectable =
                MainMenuScreen.class.getDeclaredField("firstSelectableIndex");
        firstSelectable.setAccessible(true);
        java.lang.reflect.Field menuCount =
                MainMenuScreen.class.getDeclaredField("menuItemCount");
        menuCount.setAccessible(true);
        java.lang.reflect.Field animation =
                MainMenuScreen.class.getDeclaredField("animationState");
        animation.setAccessible(true);
        java.lang.reflect.Field outgoingX =
                MainMenuScreen.class.getDeclaredField("outgoingLabelX");
        outgoingX.setAccessible(true);
        java.lang.reflect.Field incomingX =
                MainMenuScreen.class.getDeclaredField("incomingLabelX");
        incomingX.setAccessible(true);
        java.lang.reflect.Method moveNext =
                MainMenuScreen.class.getDeclaredMethod("moveNext");
        moveNext.setAccessible(true);
        java.lang.reflect.Method movePrevious =
                MainMenuScreen.class.getDeclaredMethod("movePrevious");
        movePrevious.setAccessible(true);

        StringBuffer carouselTrace = new StringBuffer();
        for (int state : new int[]{MenuAnimationState.SCROLL_FORWARD,
                                   MenuAnimationState.SCROLL_BACKWARD,
                                   MenuAnimationState.STABLE,
                                   MenuAnimationState.DEFERRED_CONSTRUCTION}) {
            for (int first = 0; first < 2; first++) {
                for (int at = 0; at < 6; at++) {
                    for (int forward = 0; forward < 2; forward++) {
                        menuCount.setInt(mainMenu, 6);
                        firstSelectable.setInt(mainMenu, first);
                        menuSelected.setInt(mainMenu, at);
                        menuPrevious.setInt(mainMenu, -1);
                        animation.setInt(mainMenu, state);
                        outgoingX.setInt(mainMenu, 30);
                        incomingX.setInt(mainMenu, 0);
                        if (forward == 1) {
                            moveNext.invoke(mainMenu);
                        } else {
                            movePrevious.invoke(mainMenu);
                        }
                        carouselTrace.append(state).append('f').append(first)
                                     .append('@').append(at).append('d').append(forward)
                                     .append('=').append(menuSelected.getInt(mainMenu))
                                     .append('/').append(menuPrevious.getInt(mainMenu))
                                     .append('/').append(animation.getInt(mainMenu))
                                     .append('/').append(outgoingX.getInt(mainMenu))
                                     .append('/').append(incomingX.getInt(mainMenu))
                                     .append(',');
                    }
                }
            }
        }
        OracleDump.value(out, "screen.mainMenuCarousel", carouselTrace.toString());

        // selectMenuVariant: the entry count follows the profile table.
        java.lang.reflect.Method selectVariant =
                MainMenuScreen.class.getDeclaredMethod("selectMenuVariant", boolean.class);
        selectVariant.setAccessible(true);
        selectVariant.invoke(mainMenu, false);
        OracleDump.value(out, "screen.menuCountWithoutProfiles", menuCount.getInt(mainMenu));
        selectVariant.invoke(mainMenu, true);
        OracleDump.value(out, "screen.menuCountWithProfiles", menuCount.getInt(mainMenu));

        // InventoryController: which child each of the eight contexts selects,
        // and what an out-of-range context does.
        InventoryController inventory = (InventoryController) UiLayout.inventoryController;
        java.lang.reflect.Field activeScreen =
                InventoryController.class.getDeclaredField("activeScreen");
        activeScreen.setAccessible(true);
        StringBuffer routing = new StringBuffer();
        for (int ctx = -1; ctx <= 8; ctx++) {
            try {
                inventory.activate((byte) ctx);
                routing.append(ctx).append('=')
                       .append(activeScreen.get(inventory).getClass().getSimpleName())
                       .append(',');
            } catch (Throwable failure) {
                routing.append(ctx).append('=')
                       .append(failure.getClass().getSimpleName()).append(',');
            }
        }
        OracleDump.value(out, "screen.inventoryRouting", routing.toString());

        // CharacterScreen's attribute cursor.
        CharacterScreen character = new CharacterScreen(inventory);
        java.lang.reflect.Field attributeIndex =
                CharacterScreen.class.getDeclaredField("selectedAttributeIndex");
        attributeIndex.setAccessible(true);
        StringBuffer attributes = new StringBuffer();
        for (int key : new int[]{ScreenAction.UP, ScreenAction.DOWN}) {
            for (int start = -1; start <= 3; start++) {
                attributeIndex.setByte(character, (byte) start);
                character.keyPressed(key);
                attributes.append(key).append('@').append(start).append('=')
                          .append(attributeIndex.getByte(character)).append(',');
            }
        }
        OracleDump.value(out, "screen.attributeCursor", attributes.toString());

        // CharacterScreen's activation key, rather than calling
        // GameState.upgradeAttribute directly. SOFT_LEFT spends one point;
        // FIRE is deliberately inert even though Equipment accepts both.
        StringBuffer characterUpgrades = new StringBuffer();
        for (int key : new int[]{ScreenAction.SOFT_LEFT, ScreenAction.FIRE}) {
            for (int attribute = 0; attribute < CharacterAttribute.COUNT; attribute++) {
                // An earlier carousel probe intentionally installs an
                // eight-slot fixture. resetForNewGame requires the retail
                // fixed-capacity 100-slot inventory, so restore that explicit
                // precondition rather than inheriting unrelated probe state.
                GameState.inventoryItemIds = new short[100];
                GameState.resetForNewGame();
                GameState.playerLevel = (short) 1;
                attributeIndex.setByte(character, (byte) attribute);
                character.keyPressed(key);
                characterUpgrades.append(key).append('@').append(attribute).append('=')
                                 .append(GameState.attributeUpgradeCounts[0]).append('/')
                                 .append(GameState.attributeUpgradeCounts[1]).append('/')
                                 .append(GameState.attributeUpgradeCounts[2]).append('/')
                                 .append(GameState.weaponAccuracyPercent).append('/')
                                 .append(GameState.maximumHealth).append('/')
                                 .append(GameState.maximumCarryWeightTenths).append(',');
            }
        }
        OracleDump.value(out, "screen.characterUpgrade", characterUpgrades.toString());

        // The equip toggle: both keys, equipped and not.
        EquipmentScreen equipment = new EquipmentScreen(inventory);
        GameState.inventoryItemIds = new short[]{101, 102, 110, 0, 0, 0, 0, 0};
        StringBuffer equipping = new StringBuffer();
        for (int key : new int[]{ScreenAction.SOFT_LEFT, ScreenAction.FIRE}) {
            for (int at = 0; at < 3; at++) {
                ItemCarousel.playerSelectedIndex = at;
                short item = GameState.inventoryItemIds[at];
                boolean before = GameState.isItemEquipped(item);
                try {
                    equipment.keyPressed(key);
                    equipping.append(key).append('@').append(at).append('=')
                             .append(before ? 1 : 0).append("->")
                             .append(GameState.isItemEquipped(item) ? 1 : 0).append(',');
                } catch (Throwable failure) {
                    equipping.append(key).append('@').append(at).append('=')
                             .append(failure.getClass().getSimpleName()).append(',');
                }
            }
        }
        OracleDump.value(out, "screen.equipToggle", equipping.toString());

        // ItemTransferScreen / TradeScreen: the confirm case's inner
        // `else if (activePanel == playerItemsCarousel)` sits inside a branch
        // that already required the counterparty panel, so it is unreachable.
        // Driven here by watching whether the player's inventory changes while
        // the counterparty panel has focus.
        ItemTransferScreen transfer = new ItemTransferScreen(inventory);
        java.lang.reflect.Field activePanel =
                ItemTransferScreen.class.getDeclaredField("activePanel");
        activePanel.setAccessible(true);

        StringBuffer exchange = new StringBuffer();
        for (int panel = 0; panel < 2; panel++) {
            for (int key : new int[]{ScreenAction.SOFT_LEFT, ScreenAction.FIRE}) {
                // Full reset: addInventoryItem picks its slot from state the
                // array alone does not carry, so reusing it across iterations
                // makes the probe order-dependent.
                // `inventoryItemIds` is a fixed 100-slot array with -1 for
                // empty, which is what resetForNewGame clears; `pickupItemIds`
                // really is variable-length, because removeShortAt reallocates.
                GameState.inventoryItemIds = new short[100];
                GameState.resetForNewGame();
                GameState.inventoryItemIds = new short[100];
                for (int slot = 0; slot < 100; slot++) {
                    GameState.inventoryItemIds[slot] = (short) -1;
                }
                GameState.inventoryItemIds[0] = 101;
                GameState.inventoryItemIds[1] = 110;
                GameState.inventoryItemIds[2] = 117;
                GameState.inventoryItemCount = 3;
                GameState.pickupItemIds = new short[]{102, 120};
                // Slot 2 holds a rifle, which really is removable -- slot 0's
                // consumable is not, so it would hide the difference.
                ItemCarousel.playerSelectedIndex = 2;
                ItemCarousel.counterpartySelectedIndex = 0;
                activePanel.set(transfer, panel == 0
                        ? inventory.playerItemsCarousel
                        : inventory.counterpartyItemsCarousel);
                try {
                    transfer.keyPressed(key);
                    // Contents, not lengths: addInventoryItem writes into a
                    // fixed-capacity array, so its length never moves.
                    exchange.append(panel).append('k').append(key).append("=inv[");
                    for (int slot = 0; slot < 6; slot++) {
                        exchange.append(GameState.inventoryItemIds[slot]).append(' ');
                    }
                    exchange.append("]pick[");
                    for (short item : GameState.pickupItemIds) {
                        exchange.append(item).append(' ');
                    }
                    exchange.append("],");
                } catch (Throwable failure) {
                    exchange.append(panel).append('k').append(key).append('=')
                            .append(failure.getClass().getSimpleName()).append(',');
                }
            }
        }
        OracleDump.value(out, "screen.transferConfirm", exchange.toString());

        // The authored trigger-25 sequence has two items. The first FIRE must
        // leave ItemTransferScreen and the trigger alive; the second empties
        // the pile, clears the trigger and resumes GameplayScreen.
        GameState.inventoryItemIds = new short[100];
        GameState.resetForNewGame();
        GameState.pickupItemIds = new short[]{ItemId.HOLLOW, ItemId.AKS_74U_MAGAZINE};
        GameState.interactionWorldEntityIndex = (byte) 0;
        World.currentSublevelId = (byte) 0;
        World.interactiveRecords = new float[LevelLimits.MAX_SECTIONS]
                [LevelLimits.MAX_INTERACTIVES_PER_SECTION]
                [LevelLimits.INTERACTIVE_RECORD_FIELDS];
        World.interactiveRecords[0][0][LevelRecord.INTERACTIVE_TRIGGER_CODE] =
                DialogueTriggerCode.PICKUP_HOLLOW_AND_MAGAZINE;
        inventory.activate(InventoryContext.ITEM_TRANSFER);
        GameCanvas.instance.activeScreen = inventory;
        inventory.keyPressed(ScreenAction.UP);
        StringBuffer transferSequence = new StringBuffer();
        for (int step = 0; step < 2; step++) {
            inventory.keyPressed(ScreenAction.FIRE);
            transferSequence.append(step).append('=')
                    .append(GameCanvas.instance.activeScreen.getClass().getSimpleName())
                    .append('/').append(GameState.inventoryItemCount).append("/inv[");
            for (int slot = 0; slot < 4; slot++) {
                transferSequence.append(GameState.inventoryItemIds[slot]).append(' ');
            }
            transferSequence.append("]pick[");
            for (short item : GameState.pickupItemIds) {
                transferSequence.append(item).append(' ');
            }
            transferSequence.append("]trigger")
                    .append(World.getDialogueTriggerCode((byte) 0)).append(',');
        }
        OracleDump.value(out, "screen.transferSequence", transferSequence.toString());

        // ItemTransferScreen removes the corpse entry even when the inventory
        // add is rejected by carry weight. Trigger 54 first tries its magazine
        // and then the Groza; at 349/350 neither fits, yet the screen exits and
        // clears the world trigger.
        GameState.inventoryItemIds = new short[100];
        GameState.resetForNewGame();
        GameState.currentCarryWeightTenths = (short) 349;
        GameState.pickupItemIds = new short[]{ItemId.GROZA_OC_14};
        GameState.interactionWorldEntityIndex = (byte) 0;
        World.currentSublevelId = (byte) 0;
        World.interactiveRecords[0][0][LevelRecord.INTERACTIVE_TRIGGER_CODE] =
                DialogueTriggerCode.PICKUP_GROZA_OC_14;
        inventory.activate(InventoryContext.ITEM_TRANSFER);
        GameCanvas.instance.activeScreen = inventory;
        inventory.keyPressed(ScreenAction.UP);
        inventory.keyPressed(ScreenAction.FIRE);
        OracleDump.value(out, "screen.transferOverweight",
                GameCanvas.instance.activeScreen.getClass().getSimpleName() + "/"
                + GameState.inventoryItemCount + "/"
                + GameState.currentCarryWeightTenths + "/"
                + World.containsItemId(ItemId.GROZA_OC_14, GameState.inventoryItemIds) + "/"
                + World.containsItemId(ItemId.GROZA_OC_14_MAGAZINE,
                        GameState.inventoryItemIds) + "/"
                + GameState.pickupItemIds.length + "/"
                + World.getDialogueTriggerCode((byte) 0));

        // TradeScreen's confirm route, including an unaffordable buy, a
        // successful buy, and selling the selected player item. The lower-
        // level inventory oracle already proves buyItem/sellItem's tables;
        // this probe proves the screen actually dispatches to them from both
        // soft-left and FIRE with the focused carousel's selection.
        TradeScreen trade = new TradeScreen(inventory);
        java.lang.reflect.Field tradeActivePanel =
                TradeScreen.class.getDeclaredField("activePanel");
        tradeActivePanel.setAccessible(true);
        StringBuffer tradeConfirm = new StringBuffer();
        for (int panel = 0; panel < 2; panel++) {
            for (int key : new int[]{ScreenAction.SOFT_LEFT, ScreenAction.FIRE}) {
                for (int balance : new int[]{0, 500}) {
                    GameState.inventoryItemIds = new short[100];
                    GameState.resetForNewGame();
                    // A rifle adds its magazine first, yielding the exact
                    // [pistol, magazine, rifle] strip selected at index two.
                    GameState.addInventoryItem((short) 117);
                    GameState.moneyBalance = (short) balance;
                    GameState.merchantItemIds = new short[]{101, 120};
                    ItemCarousel.playerSelectedIndex = 2;
                    ItemCarousel.counterpartySelectedIndex = 0;
                    tradeActivePanel.set(trade, panel == 0
                            ? inventory.playerItemsCarousel
                            : inventory.counterpartyItemsCarousel);
                    try {
                        trade.keyPressed(key);
                        tradeConfirm.append(panel).append('k').append(key)
                                .append('@').append(balance).append('=')
                                .append(GameState.moneyBalance).append('/')
                                .append(GameState.inventoryItemCount).append('/')
                                .append(GameState.currentCarryWeightTenths)
                                .append("/inv[");
                        for (int slot = 0; slot < 5; slot++) {
                            tradeConfirm.append(GameState.inventoryItemIds[slot]).append(' ');
                        }
                        tradeConfirm.append("],");
                    } catch (Throwable failure) {
                        tradeConfirm.append(panel).append('k').append(key)
                                .append('@').append(balance).append('=')
                                .append(failure.getClass().getSimpleName()).append(',');
                    }
                }
            }
        }
        OracleDump.value(out, "screen.tradeConfirm", tradeConfirm.toString());

        // The panel switch: up and down toggle between the two carousels.
        java.lang.reflect.Method switchCarousel =
                ItemTransferScreen.class.getDeclaredMethod("switchActiveCarousel");
        switchCarousel.setAccessible(true);
        activePanel.set(transfer, inventory.playerItemsCarousel);
        StringBuffer panels = new StringBuffer();
        for (int step = 0; step < 4; step++) {
            switchCarousel.invoke(transfer);
            panels.append(activePanel.get(transfer)
                    == inventory.counterpartyItemsCarousel ? 'c' : 'p').append(',');
        }
        OracleDump.value(out, "screen.panelSwitch", panels.toString());

        // LoadingScreen: the four parallel tables, and what each context
        // resolves to on activation.
        LoadingScreen loading = (LoadingScreen) UiLayout.loadingScreen;
        java.lang.reflect.Field screenMode =
                LoadingScreen.class.getDeclaredField("screenMode");
        screenMode.setAccessible(true);
        java.lang.reflect.Field resourceAction =
                LoadingScreen.class.getDeclaredField("resourceAction");
        resourceAction.setAccessible(true);
        java.lang.reflect.Field returnContext =
                LoadingScreen.class.getDeclaredField("returnContext");
        returnContext.setAccessible(true);

        StringBuffer loadingTable = new StringBuffer();
        for (int ctx = -1; ctx <= 11; ctx++) {
            screenMode.setByte(loading, (byte) 0);
            resourceAction.setByte(loading, (byte) 0);
            returnContext.setByte(loading, (byte) 99);
            try {
                loading.activate((byte) ctx);
                loadingTable.append(ctx).append('=')
                            .append(screenMode.getByte(loading)).append('/')
                            .append(resourceAction.getByte(loading)).append('/')
                            .append(returnContext.getByte(loading)).append(',');
            } catch (Throwable failure) {
                loadingTable.append(ctx).append('=')
                            .append(failure.getClass().getSimpleName()).append(',');
            }
        }
        OracleDump.value(out, "screen.loadingActivate", loadingTable.toString());

        StringBuffer loadingTables = new StringBuffer();
        for (byte value : LoadingScreen.screenModeByActivationContext) {
            loadingTables.append(value).append(' ');
        }
        loadingTables.append('|');
        for (byte value : LoadingScreen.resourceActionByActivationContext) {
            loadingTables.append(value).append(' ');
        }
        loadingTables.append('|');
        for (byte value : LoadingScreen.returnContextByActivationContext) {
            loadingTables.append(value).append(' ');
        }
        OracleDump.value(out, "screen.loadingTables", loadingTables.toString());

        // GameplayScreen.updateAndRenderFrame under the frame's own
        // `catch (Exception)`.
        //
        // With no loaded world and no initialised dialogue, `GameState.update`
        // faults first for *every* mode -- even the ones that skip the world
        // half -- so no frame paints anything. That is the behaviour under
        // test here: the catch swallows and abandons the rest of the frame,
        // including the HUD. The mode predicate itself cannot be exercised
        // until a world can be loaded; it is covered by unit tests only.
        java.lang.reflect.Method updateFrame =
                GameplayScreen.class.getDeclaredMethod("updateAndRenderFrame");
        updateFrame.setAccessible(true);
        java.lang.reflect.Field animatedLightProbe =
                World.class.getDeclaredField("animatedLightIndex");
        animatedLightProbe.setAccessible(true);

        StringBuffer frames = new StringBuffer();
        for (short code : new short[]{-2, 0, 1, 2, 3, 4, 5, 9, 11, 13, 14}) {
            for (int pending = 0; pending < 2; pending++) {
                World.setTimedWorldMode(code, 0);
                GameCanvas.resumeRepaintPending = pending == 1;
                // Give the HUD a surface and a valid light index, so a frame
                // that reaches Hud.render actually paints. Modes whose world
                // half throws never get there -- which is the catch semantics
                // under test.
                javax.microedition.lcdui.Graphics frameGraphics =
                        javax.microedition.lcdui.Image.createImage(1, 1).getGraphics();
                Hud.graphics = frameGraphics;
                GameCanvas.currentGraphics = frameGraphics;
                animatedLightProbe.setByte(null, (byte) -1);
                javax.microedition.lcdui.Graphics.resetRecording();
                updateFrame.invoke(null);
                frames.append(code).append('p').append(pending).append('=')
                      .append(javax.microedition.lcdui.Graphics.recordedCalls().length > 0
                              ? 1 : 0)
                      .append(',');
            }
        }
        GameCanvas.resumeRepaintPending = false;
        OracleDump.value(out, "screen.framePainted", frames.toString());

        // The constructor artifacts.
        GameplayScreen gameplay = new GameplayScreen();
        OracleDump.value(out, "screen.gameplayByteArtifact",
                gameplay.constructorByte8Artifact);

        // DebugScreen's registry growth. The check is
        // `debuggerCount == DebugLimits.REGISTRY_BLOCK` -- an equality against
        // the constant, not the current capacity -- so it fires exactly once.
        // Registering past the grown capacity should then throw.
        // The registry is not empty here: bootstrap and GameplayScreen's
        // constructor have already registered some. Dump the starting count so
        // the overflow point is interpretable.
        java.lang.reflect.Field debuggerCount =
                DebugScreen.class.getDeclaredField("debuggerCount");
        debuggerCount.setAccessible(true);
        OracleDump.value(out, "screen.debugRegistryStart", debuggerCount.getInt(null));
        StringBuffer registry = new StringBuffer();
        for (int index = 0; index < 24; index++) {
            try {
                DebugScreen.getOrCreate("probe" + index);
                registry.append(index).append("=ok,");
            } catch (Throwable failure) {
                registry.append(index).append('=')
                        .append(failure.getClass().getSimpleName()).append(',');
                break;
            }
        }
        OracleDump.value(out, "screen.debugRegistry", registry.toString());
    }

    /** Replaces the VM-dependent free-memory number in a debugger call trace. */
    private static String[] normalizedDebugCalls() {
        String[] calls = javax.microedition.lcdui.Graphics.recordedCalls();
        for (int index = 0; index < calls.length; index++) {
            if (calls[index].startsWith("drawString free:")) {
                calls[index] = "drawString free:* 80 30 0";
            }
        }
        return calls;
    }

    /**
     * The shipped but route-less {@link DebugScreen}: constructor registry,
     * raw-key virtual dispatch, both render branches, and destructive RMS key.
     */
    private static void scenarioDebugScreen(PrintStream out) throws Exception {
        parseDataPack();
        GameCanvas canvas = GameCanvas.instance;
        java.lang.reflect.Field debuggersField =
                declaredField(DebugScreen.class, "debuggers");
        java.lang.reflect.Field debuggerCountField =
                declaredField(DebugScreen.class, "debuggerCount");
        java.lang.reflect.Field selectedField =
                declaredField(DebugScreen.class, "selectedDebuggerIndex");
        java.lang.reflect.Field choosingField =
                declaredField(DebugScreen.class, "choosingDebugger");
        java.lang.reflect.Field titleField =
                declaredField(DebugScreen.class, "title");
        java.lang.reflect.Field linesField =
                declaredField(DebugScreen.class, "lines");
        DebugScreen[] debuggers = (DebugScreen[]) debuggersField.get(null);

        OracleDump.value(out, "debug.count", debuggerCountField.getInt(null));
        OracleDump.value(out, "debug.title0", titleField.get(debuggers[0]));
        OracleDump.value(out, "debug.title1", titleField.get(debuggers[1]));

        javax.microedition.lcdui.Graphics graphics =
                javax.microedition.lcdui.Image
                        .createImage(MainMenuScreen.logicalWidth, MainMenuScreen.logicalHeight)
                        .getGraphics();
        Application.instance.forceShowScreen(debuggers[0], (byte) 0);
        selectedField.setInt(null, 1);
        javax.microedition.lcdui.Graphics.resetRecording();
        debuggers[0].render(graphics);
        OracleDump.value(out, "debug.chooserCalls", normalizedDebugCalls());

        // The shipped developer screen logs every key to System.out. Keep
        // those diagnostics out of the key=value oracle protocol while still
        // writing OracleDump through the PrintStream captured by the caller.
        PrintStream originalStdout = System.out;
        System.setOut(new PrintStream(new java.io.ByteArrayOutputStream()));
        try {
            // DebugScreen receives the raw centre code and normalizes it itself.
            canvas.keyPressed(KeyCode.NAV_FIRE);
            OracleDump.value(out, "debug.activeAfterFire",
                    titleField.get((DebugScreen) canvas.activeScreen));
            OracleDump.value(out, "debug.choosingAfterFire", choosingField.getBoolean(null));
            javax.microedition.lcdui.Graphics.resetRecording();
            canvas.activeScreen.render(graphics);
            OracleDump.value(out, "debug.pageCalls", normalizedDebugCalls());

            // The source compares STAR against the normalized action. The compile
            // harness's device mapping returns zero, so raw '*' does not clear.
            canvas.keyPressed(KeyCode.STAR);
            String[] activeLines = (String[]) linesField.get(canvas.activeScreen);
            OracleDump.value(out, "debug.lineAfterStar", activeLines[0]);

            canvas.keyPressed(KeyCode.SOFT_LEFT);
            OracleDump.value(out, "debug.choosingAfterSoftLeft",
                    choosingField.getBoolean(null));
            canvas.keyPressed(KeyCode.NAV_UP);
            OracleDump.value(out, "debug.selectedAfterStubUp", selectedField.getInt(null));

            // MIDP returns null (not an empty array) when there are no stores.
            // DebugScreen dereferences `.length` before its per-store catch,
            // so the profile-reset assignments after the loop do not run.
            javax.microedition.rms.RecordStore.resetAll();
            Application.instance.playerCount = (byte) 2;
            Application.instance.selectedPlayerProfileIndex = (byte) 1;
            boolean emptyWipeThrew = false;
            try {
                canvas.keyPressed(KeyCode.DIGIT_0);
            } catch (NullPointerException expected) {
                emptyWipeThrew = true;
            }
            OracleDump.value(out, "debug.emptyWipeThrew", emptyWipeThrew);
            OracleDump.value(out, "debug.emptyWipePlayerCount",
                    Application.instance.playerCount);
            OracleDump.value(out, "debug.emptyWipeSelectedProfile",
                    Application.instance.selectedPlayerProfileIndex);

            // Digit zero is raw and sits outside the chooser/detail branch, so it
            // deletes every store even while the chooser is open.
            javax.microedition.rms.RecordStore.resetAll();
            String[] stores = {"qpset", "qppla", "qpmrsp"};
            for (int index = 0; index < stores.length; index++) {
                javax.microedition.rms.RecordStore store =
                        javax.microedition.rms.RecordStore.openRecordStore(stores[index], true);
                byte[] value = {(byte) (index + 1)};
                store.addRecord(value, 0, value.length);
                store.closeRecordStore();
            }
            Application.instance.playerCount = (byte) 2;
            Application.instance.selectedPlayerProfileIndex = (byte) 1;
            canvas.keyPressed(KeyCode.DIGIT_0);
            OracleDump.value(out, "debug.qpsetDeleted",
                    javax.microedition.rms.RecordStore.lastReplacedRecord("qpset") == null);
            OracleDump.value(out, "debug.qpplaDeleted",
                    javax.microedition.rms.RecordStore.lastReplacedRecord("qppla") == null);
            OracleDump.value(out, "debug.qpmrspDeleted",
                    javax.microedition.rms.RecordStore.lastReplacedRecord("qpmrsp") == null);
            OracleDump.value(out, "debug.playerCount", Application.instance.playerCount);
            OracleDump.value(out, "debug.selectedProfile",
                    Application.instance.selectedPlayerProfileIndex);
        } finally {
            System.setOut(originalStdout);
        }
    }

    private static void scenarioDialogueRender(PrintStream out) throws Exception {
        parseDataPack();
        javax.microedition.lcdui.Graphics graphics =
                javax.microedition.lcdui.Image.createImage(1, 1).getGraphics();
        GameCanvas.currentGraphics = graphics;
        Hud.graphics = graphics;

        java.lang.reflect.Field titleStart =
                Hud.class.getDeclaredField("dialogueTitleScrollStartedAt");
        titleStart.setAccessible(true);
        java.lang.reflect.Field titleOffset =
                Hud.class.getDeclaredField("dialogueTitleScrollOffset");
        titleOffset.setAccessible(true);
        java.lang.reflect.Field titleDrawY =
                Hud.class.getDeclaredField("dialogueTitleDrawY");
        titleDrawY.setAccessible(true);
        java.lang.reflect.Field titleLastStep =
                Hud.class.getDeclaredField("dialogueTitleLastStepAt");
        titleLastStep.setAccessible(true);
        java.lang.reflect.Field textLines =
                Hud.class.getDeclaredField("dialogueTextLines");
        textLines.setAccessible(true);
        java.lang.reflect.Field scrollOffset =
                Hud.class.getDeclaredField("dialogueOptionsScrollOffset");
        scrollOffset.setAccessible(true);
        java.lang.reflect.Field overflowLatched =
                Hud.class.getDeclaredField("dialogueOverflowLatched");
        overflowLatched.setAccessible(true);
        java.lang.reflect.Field previousOption =
                Hud.class.getDeclaredField("previousDialogueOption");
        previousOption.setAccessible(true);
        java.lang.reflect.Field autoScrollTicks =
                Hud.class.getDeclaredField("dialogueOptionsAutoScrollTicks");
        autoScrollTicks.setAccessible(true);
        java.lang.reflect.Method title =
                Hud.class.getDeclaredMethod("drawDialogueTitle");
        title.setAccessible(true);
        java.lang.reflect.Method options =
                Hud.class.getDeclaredMethod("drawDialogueOptions");
        options.setAccessible(true);

        java.lang.reflect.Field optionsTop =
                Hud.class.getDeclaredField("dialogueOptionsTopY");
        optionsTop.setAccessible(true);
        java.lang.reflect.Field optionsBottom =
                Hud.class.getDeclaredField("dialogueOptionsBottomY");
        optionsBottom.setAccessible(true);
        OracleDump.value(out, "dialogue.optionsTopY", optionsTop.getInt(null));
        OracleDump.value(out, "dialogue.optionsBottomY", optionsBottom.getInt(null));

        // Start a real conversation so the text ids and choice layout are the
        // ones the game actually uses.
        GameState.resetForNewGame();
        for (short speaker : new short[]{DialogueSpeaker.RUSTY, DialogueSpeaker.FENCE,
                                         DialogueSpeaker.RADIO}) {
            GameState.beginDialogue(speaker, (byte) 0);
            String prefix = "dialogue.s" + speaker;

            OracleDump.value(out, prefix + ".textIdCount", GameState.dialogueTextIds.length);
            OracleDump.value(out, prefix + ".layoutLength",
                    GameState.dialogueChoiceLayout.length);

            // The wrapped-line cache, including which slots stay null.
            Object[] cache = (Object[]) textLines.get(null);
            StringBuffer cached = new StringBuffer();
            for (int slot = 0; slot < cache.length; slot++) {
                cached.append(slot).append('=')
                      .append(cache[slot] == null
                              ? "null"
                              : Integer.toString(((java.util.Vector) cache[slot]).size()))
                      .append(',');
            }
            OracleDump.value(out, prefix + ".lineCache", cached.toString());

            // The title over a scripted clock: hold, then step every 200 ms.
            StringBuffer scroll = new StringBuffer();
            for (int elapsed : new int[]{0, 3999, 4000, 4200, 4400, 4600, 5000,
                                         8000, 20000, 60000}) {
                titleStart.setInt(null, ((int) System.currentTimeMillis()) - elapsed);
                titleOffset.setInt(null, 0);
                titleLastStep.setInt(null, 0);
                javax.microedition.lcdui.Graphics.resetRecording();
                try {
                    title.invoke(null);
                    scroll.append(elapsed).append(':')
                          .append(titleOffset.getInt(null)).append('/')
                          .append(titleDrawY.getInt(null)).append('/')
                          .append(javax.microedition.lcdui.Graphics.recordedCalls().length)
                          .append(',');
                } catch (Throwable failure) {
                    scroll.append(elapsed).append(':')
                          .append(failure.getCause() == null
                                  ? failure.getClass().getSimpleName()
                                  : failure.getCause().getClass().getSimpleName())
                          .append(',');
                }
            }
            OracleDump.value(out, prefix + ".titleScroll", scroll.toString());

            // The options across every selection, twice each so the latch's
            // effect on a repeated frame is visible.
            StringBuffer optionTrace = new StringBuffer();
            for (int selected = 0; selected < 4; selected++) {
                for (int pass = 0; pass < 2; pass++) {
                    GameState.selectedDialogueChoice = (byte) selected;
                    javax.microedition.lcdui.Graphics.resetRecording();
                    try {
                        options.invoke(null);
                        optionTrace.append(selected).append('p').append(pass).append(':')
                                   .append(javax.microedition.lcdui.Graphics
                                           .recordedCalls().length)
                                   .append('/')
                                   .append(scrollOffset.getInt(null)).append('/')
                                   .append(overflowLatched.getBoolean(null) ? 1 : 0)
                                   .append('/')
                                   .append(previousOption.getByte(null)).append(',');
                    } catch (Throwable failure) {
                        optionTrace.append(selected).append('p').append(pass).append(':')
                                   .append(failure.getCause() == null
                                           ? failure.getClass().getSimpleName()
                                           : failure.getCause().getClass().getSimpleName())
                                   .append(',');
                    }
                }
            }
            OracleDump.value(out, prefix + ".options", optionTrace.toString());
            OracleDump.value(out, prefix + ".autoScrollTicks", autoScrollTicks.getInt(null));
        }
    }

    private static void scenarioTextWrap(PrintStream out) throws Exception {
        parseDataPack();
        int recordCount = BitmapFont.textOffsets.length - 1;
        OracleDump.value(out, "wrap.recordCount", recordCount);

        for (int fontIndex = 0; fontIndex < 2; fontIndex++) {
            for (int maxWidth : new int[]{115, 150}) {
                for (int textId = 0; textId < recordCount; textId++) {
                    StringBuffer wrapped = new StringBuffer();
                    java.util.Vector lines = BitmapFont.wrapText(textId, maxWidth, fontIndex);
                    for (int line = 0; line < lines.size(); line++) {
                        int[] bounds = (int[]) lines.elementAt(line);
                        wrapped.append(bounds[0]).append(':').append(bounds[1]).append(',');
                    }
                    OracleDump.value(out,
                            "wrap.f" + fontIndex + ".w" + maxWidth + ".t" + textId,
                            wrapped.toString());
                }
            }
        }
    }

    /**
     * Drives {@code World.loadLocation}'s recovered body over real levels and
     * dumps the JSR-184 scene it builds.
     *
     * <p>The body is invoked statement by statement through reflection so the
     * oracle can pin the RNG used by {@code initializeEnemyRuntime}. All seven
     * {@code loadSublevelRuntime} stages now run in original order, including
     * {@code configureCameraAndAimBounds} and its three aim-bound loops.</p>
     *
     * <p>Four locations in sequence, because the later loads exercise paths
     * the first cannot: {@code rendererColdStart} is false from the second
     * onwards, so {@code releaseCurrentSublevelRuntime} runs and the
     * texture-pass cache is reused; locations 2 and 3 have third-person
     * transitions; and location 5 places a plain Z1 mesh as an interactive,
     * complementing location 1's interactive characters.</p>
     */
    private static void scenarioLevelLoad(PrintStream out) throws Exception {
        // `Hud.loadResources` reaches `ResourceManager.compositePartBounds`
        // through `initializeMapLocationPositions`, so the `/d` sprite tables
        // have to be parsed first -- exactly as `LoadingScreen` does before any
        // location is loaded on a device.
        parseDataPack();
        // The declaration-only M3G stubs return nothing by default; this is the
        // one scenario that needs a materialised scene graph.
        javax.microedition.m3g.Object3D.liveScene = true;


        // `initializeEnemyRuntime` rolls `PlatformUtil.randomInt` and reads the
        // simulation clock, so both sides pin them: `setSeed(s)` reaches the
        // same state as `new Random(s)`, and the candidate reseeds its
        // `stalker_jvm::Random` with the same constant.
        java.lang.reflect.Field randomField = PlatformUtil.class.getDeclaredField("random");
        randomField.setAccessible(true);
        ((java.util.Random) randomField.get(null)).setSeed(20070101L);
        World.simulationTimeMillis = 0L;
        java.util.Hashtable previousTextureCache = new java.util.Hashtable();

        for (int location : new int[]{1, 2, 3, 5}) {
            // Discriminating cross-owner precondition: the first statement of
            // World.loadLocation must clear both GameState statics. The old
            // oracle dumped only World/Z1/factory state, so omitting these
            // writes on the Rust ownership seam remained perfectly green.
            GameState.mapAvailable = true;
            GameState.questItemIds = new short[]{127, 128, 129, 130, 131};
            driveLoadLocation(location);

            String prefix = "level" + location;
            // The whole scene graph, keyed by structure rather than identity.
            OracleDump.value(out, prefix + ".scene",
                    javax.microedition.m3g.Node.digest(World.sceneWorld));
            // ...and the geometry inside it. `digest` describes where nodes are
            // and what state they draw under, not what they draw, so it could
            // not see that every `.m3g`-sourced mesh -- every human figure in
            // the game, and all the scenery -- was an empty node.
            OracleDump.value(out, prefix + ".geometry",
                    javax.microedition.m3g.Node.geometryDigest(World.sceneWorld));
            OracleDump.value(out, prefix + ".runtimeDispatch",
                    runtimeDispatchWitness());
            OracleDump.value(out, prefix + ".characterRuntime",
                    characterRuntimeWitness());
            OracleDump.value(out, prefix + ".textureCacheRuntime",
                    textureCacheRuntimeWitness(previousTextureCache));
            OracleDump.value(out, prefix + ".loadingStepCount", Hud.loadingStepCount);
            OracleDump.value(out, prefix + ".sceneNodeCount",
                    World.sceneWorld.getChildCount());
            OracleDump.value(out, prefix + ".backgroundSet",
                    World.sceneWorld.getBackground() != null);
            OracleDump.value(out, prefix + ".mapAvailable", GameState.mapAvailable);
            OracleDump.value(out, prefix + ".questItemIds", GameState.questItemIds);
        }

        // The three classes the load path owns, in full.
        OracleDump.dumpClasses(out, World.class, Z1MeshLoader.class,
                CharacterModelFactory.class);
    }

    /**
     * The cache's lifecycle and reference semantics after one real location
     * load. A value digest can prove that two textures decode alike, but not
     * that a cache hit returned the same {@code Texture2D} object or that the
     * scene actually retained that object. {@code same} compares a surviving
     * name with the preceding location; {@code bind} counts exact references
     * from reachable mesh/sprite appearances.
     */
    private static String textureCacheRuntimeWitness(java.util.Hashtable previous) {
        StringBuffer witness = new StringBuffer();
        int nullNames = 0;
        int emptyNames = 0;
        java.util.Hashtable current = new java.util.Hashtable();
        witness.append("cursor=").append(Z1MeshLoader.textureCacheInsertionIndex)
                .append(';');
        for (int slot = 0; slot < Z1MeshLoader.textureCacheNames.length; slot++) {
            String name = Z1MeshLoader.textureCacheNames[slot];
            javax.microedition.m3g.Texture2D texture = Z1MeshLoader.textureCache[slot];
            if (name == null) {
                nullNames++;
                continue;
            }
            if (name.length() == 0) {
                emptyNames++;
                continue;
            }
            Object old = previous.get(name);
            witness.append(slot).append('=').append(name)
                    .append("/reuse").append(Z1MeshLoader.textureCacheEntryReused[slot] ? 1 : 0)
                    .append("/texture").append(texture == null ? 0 : 1)
                    .append("/bind").append(texture == null ? -1
                            : countTextureBindings(World.sceneWorld, texture))
                    .append("/same").append(old == null ? 'n' : old == texture ? '1' : '0')
                    .append(';');
            if (texture != null) {
                current.put(name, texture);
            }
        }
        witness.append("null=").append(nullNames)
                .append(";empty=").append(emptyNames).append(';');
        previous.clear();
        java.util.Enumeration names = current.keys();
        while (names.hasMoreElements()) {
            Object name = names.nextElement();
            previous.put(name, current.get(name));
        }
        return witness.toString();
    }

    private static int countTextureBindings(javax.microedition.m3g.Node node,
            javax.microedition.m3g.Texture2D texture) {
        int bindings = 0;
        if (node instanceof javax.microedition.m3g.Mesh) {
            javax.microedition.m3g.Mesh mesh = (javax.microedition.m3g.Mesh) node;
            for (int index = 0; index < mesh.getSubmeshCount(); index++) {
                javax.microedition.m3g.Appearance appearance = mesh.getAppearance(index);
                if (appearance != null && appearance.getTexture(0) == texture) {
                    bindings++;
                }
            }
        } else if (node instanceof javax.microedition.m3g.Sprite3D) {
            javax.microedition.m3g.Appearance appearance =
                    ((javax.microedition.m3g.Sprite3D) node).appearance;
            if (appearance != null && appearance.getTexture(0) == texture) {
                bindings++;
            }
        }
        if (node instanceof javax.microedition.m3g.Group) {
            javax.microedition.m3g.Group group = (javax.microedition.m3g.Group) node;
            for (int index = 0; index < group.getChildCount(); index++) {
                bindings += countTextureBindings(group.getChild(index), texture);
            }
        }
        return bindings;
    }

    /**
     * Observable outputs of every createRuntimeObject call in the current
     * section. Each entry records the registry type and which concrete runtime
     * slot was populated; this is read after the real loader ran, not predicted
     * from a second dispatch table in the oracle.
     */
    private static String runtimeDispatchWitness() throws Exception {
        int sublevel = World.currentSublevelId;
        java.lang.reflect.Field sceneryCountsField =
                World.class.getDeclaredField("sceneryCountBySublevel");
        sceneryCountsField.setAccessible(true);
        java.lang.reflect.Field sceneryRecordsField =
                World.class.getDeclaredField("sceneryInstanceRecords");
        sceneryRecordsField.setAccessible(true);
        java.lang.reflect.Field interactiveCountsField =
                World.class.getDeclaredField("interactiveCountBySublevel");
        interactiveCountsField.setAccessible(true);
        java.lang.reflect.Field propCountsField =
                World.class.getDeclaredField("orientedPropCountBySublevel");
        propCountsField.setAccessible(true);
        java.lang.reflect.Field propRecordsField =
                World.class.getDeclaredField("orientedPropRecords");
        propRecordsField.setAccessible(true);
        java.lang.reflect.Field lightCountsField =
                World.class.getDeclaredField("lightCountBySublevel");
        lightCountsField.setAccessible(true);
        java.lang.reflect.Field lightRecordsField =
                World.class.getDeclaredField("lightInstanceRecords");
        lightRecordsField.setAccessible(true);
        byte[] sceneryCounts = (byte[]) sceneryCountsField.get(null);
        float[][][] sceneryRecords = (float[][][]) sceneryRecordsField.get(null);
        byte[] interactiveCounts = (byte[]) interactiveCountsField.get(null);
        byte[] propCounts = (byte[]) propCountsField.get(null);
        float[][][] propRecords = (float[][][]) propRecordsField.get(null);
        byte[] lightCounts = (byte[]) lightCountsField.get(null);
        float[][][] lightRecords = (float[][][]) lightRecordsField.get(null);
        StringBuffer witness = new StringBuffer();
        for (int index = 0; index < sceneryCounts[sublevel]; index++) {
            int objectId = (byte) sceneryRecords[sublevel][index]
                    [LevelRecord.SCENERY_OBJECT_ID];
            witness.append('s').append(World.objectTypes[objectId]).append('/')
                    .append(World.sceneryMeshModels[index] == null ? 0 : 1)
                    .append(World.scenerySpriteModels[index] == null ? 0 : 1).append(',');
        }
        for (int index = 0; index < interactiveCounts[sublevel]; index++) {
            int objectId = (byte) World.interactiveRecords[sublevel][index]
                    [LevelRecord.INTERACTIVE_OBJECT_ID];
            witness.append('i').append(World.objectTypes[objectId]).append('/')
                    .append(World.interactiveMeshModels[index] == null ? 0 : 1)
                    .append(World.interactiveModelGroups[index] == null ? 0 : 1).append(',');
        }
        for (int index = 0; index < World.enemyCountBySublevel[sublevel]; index++) {
            witness.append('e')
                    .append(World.enemyModelGroups[index] == null ? 0 : 1).append(',');
        }
        for (int index = 0; index < propCounts[sublevel]; index++) {
            int objectId = (byte) propRecords[sublevel][index]
                    [LevelRecord.PROP_OBJECT_ID];
            witness.append('p').append(World.objectTypes[objectId]).append('/')
                    .append(World.orientedPropModels[index] == null ? 0 : 1).append(',');
        }
        for (int index = 0; index < lightCounts[sublevel]; index++) {
            int objectId = (byte) lightRecords[sublevel][index]
                    [LevelRecord.LIGHT_OBJECT_ID];
            witness.append('l').append(World.objectTypes[objectId]).append('/')
                    .append(World.lightNodes[index] == null ? 0 : 1).append(',');
        }
        return witness.toString();
    }

    /**
     * Concrete products of {@code CharacterModelFactory}'s live constructor
     * calls. The full scene digest already checks the same groups' child order,
     * user IDs, visibility, animation time and appearance values. The final
     * {@code share} bit adds the one semantic fact that a value digest cannot
     * express: all twelve body meshes must reference the same newly allocated
     * {@code Appearance} object.
     */
    private static String characterRuntimeWitness() throws Exception {
        int sublevel = World.currentSublevelId;
        java.lang.reflect.Field interactiveCountsField =
                World.class.getDeclaredField("interactiveCountBySublevel");
        interactiveCountsField.setAccessible(true);
        byte[] interactiveCounts = (byte[]) interactiveCountsField.get(null);
        StringBuffer witness = new StringBuffer();
        if (World.enemyModelGroups[0] != null) {
            witness.append("d=").append(characterGroupWitness(World.enemyModelGroups[0]))
                    .append(';');
        }
        for (int index = 0; index < World.enemyCountBySublevel[sublevel]; index++) {
            if (World.enemyModelGroups[index] != null) {
                witness.append('e').append(index).append('=')
                        .append(characterGroupWitness(World.enemyModelGroups[index]))
                        .append(';');
            }
        }
        for (int index = 0; index < interactiveCounts[sublevel]; index++) {
            if (World.interactiveModelGroups[index] != null) {
                witness.append('i').append(index).append('=')
                        .append(characterGroupWitness(World.interactiveModelGroups[index]))
                        .append(';');
            }
        }
        return witness.toString();
    }

    private static String characterGroupWitness(javax.microedition.m3g.Group group) {
        StringBuffer witness = new StringBuffer();
        witness.append('r').append(group.isRenderingEnabled() ? 1 : 0)
                .append("/a").append(group.animateTime)
                .append("/c").append(group.getChildCount()).append('[');
        for (int index = 0; index < group.getChildCount(); index++) {
            if (index != 0) {
                witness.append(',');
            }
            witness.append(group.getChild(index).getUserID());
        }
        witness.append("]/share");
        javax.microedition.m3g.Appearance shared = null;
        boolean allShared = true;
        for (int userId = CharacterNodeId.BODY_PART_FIRST;
                userId <= CharacterNodeId.BODY_PART_LAST; userId++) {
            javax.microedition.m3g.Object3D found = group.find(userId);
            if (!(found instanceof javax.microedition.m3g.Mesh)
                    || ((javax.microedition.m3g.Mesh) found).getSubmeshCount() == 0) {
                allShared = false;
                continue;
            }
            javax.microedition.m3g.Appearance appearance =
                    ((javax.microedition.m3g.Mesh) found).getAppearance(0);
            if (shared == null) {
                shared = appearance;
            } else if (appearance != shared) {
                allShared = false;
            }
        }
        witness.append(allShared && shared != null ? 1 : 0);
        return witness.toString();
    }

    /**
     * The final-location path after {@code loadSublevelRuntime}: construct the
     * third-person player, attach the current weapon, and enter Kobold's phase
     * two ending dialogue. This is a separate scenario because a state oracle
     * over {@code advanceWorldMode} alone only sees that the cross-owner call
     * was requested; it cannot prove the call actually ran.
     */
    private static void scenarioEndingCutscene(PrintStream out) throws Exception {
        parseDataPack();
        javax.microedition.m3g.Object3D.liveScene = true;
        World.resetForNewGame();

        java.lang.reflect.Field randomField = PlatformUtil.class.getDeclaredField("random");
        randomField.setAccessible(true);
        ((java.util.Random) randomField.get(null)).setSeed(20070101L);
        World.simulationTimeMillis = 0L;
        driveLoadLocation(LevelLimits.MAX_LOCATIONS - 1);

        GameState.currentWeaponSlot = (byte) 3;
        World.simulationTimeMillis = 4321L;
        java.lang.reflect.Method beginEndingCutscene =
                World.class.getDeclaredMethod("beginEndingCutscene");
        beginEndingCutscene.setAccessible(true);
        beginEndingCutscene.invoke(null);

        // Finish Kobold's dialogue state directly and drive the private camera
        // method at every strict boundary. Dialogue progression itself has its
        // own exhaustive oracle; this isolates the camera method it unlocks.
        World.worldMode = World.WorldMode.PLAYING;
        GameState.endingCutsceneActive = true;
        java.lang.reflect.Method updateCameraAndEndingCutscene =
                World.class.getDeclaredMethod("updateCameraAndEndingCutscene");
        updateCameraAndEndingCutscene.setAccessible(true);
        for (int elapsed : new int[]{4999, 5000, 6000, 6001}) {
            World.simulationTimeMillis = 4321L + elapsed;
            updateCameraAndEndingCutscene.invoke(null);
            OracleDump.value(out, "ending.camera." + elapsed + ".scene",
                    javax.microedition.m3g.Node.digest(World.sceneWorld));
            OracleDump.value(out, "ending.camera." + elapsed + ".secondPhase",
                    World.endingCutsceneSecondPhase);
        }
        java.lang.reflect.Field endingSecondPhaseStartedAtMillis =
                World.class.getDeclaredField("endingSecondPhaseStartedAtMillis");
        endingSecondPhaseStartedAtMillis.setAccessible(true);
        int secondPhaseStart = endingSecondPhaseStartedAtMillis.getInt(null);
        for (int elapsed : new int[]{3750, 3751}) {
            World.simulationTimeMillis = ((long) secondPhaseStart) + elapsed;
            updateCameraAndEndingCutscene.invoke(null);
            OracleDump.value(out, "ending.camera.second." + elapsed + ".scene",
                    javax.microedition.m3g.Node.digest(World.sceneWorld));
            OracleDump.value(out, "ending.camera.second." + elapsed + ".active",
                    GameState.endingCutsceneActive);
            OracleDump.value(out, "ending.camera.second." + elapsed + ".speaker",
                    GameState.dialogueSpeakerId);
            OracleDump.value(out, "ending.camera.second." + elapsed + ".mode",
                    World.worldMode.name());
        }

        OracleDump.value(out, "ending.scene",
                javax.microedition.m3g.Node.digest(World.sceneWorld));
        OracleDump.value(out, "ending.geometry",
                javax.microedition.m3g.Node.geometryDigest(World.sceneWorld));
        OracleDump.dumpClasses(out, World.class, GameState.class,
                Z1MeshLoader.class, CharacterModelFactory.class);
    }

    /**
     * `World.loadLocation(int)`, statement for statement, through
     * reflection. Shared by `level-load` and `enemy-combat-frames`; the
     * caller pins the RNG seed and the simulation clock first, because
     * `initializeEnemyRuntime` rolls `PlatformUtil.randomInt` and reads
     * `simulationTimeMillis`.
     */
    private static void driveLoadLocation(int location) throws Exception {
        java.lang.reflect.Method resetLocationRuntimeState =
                World.class.getDeclaredMethod("resetLocationRuntimeState");
        resetLocationRuntimeState.setAccessible(true);
        java.lang.reflect.Method parseLevel =
                World.class.getDeclaredMethod("parseLevel", int.class);
        parseLevel.setAccessible(true);
        java.lang.reflect.Method resetActiveSublevelState =
                World.class.getDeclaredMethod("resetActiveSublevelState");
        resetActiveSublevelState.setAccessible(true);
        java.lang.reflect.Method releaseCurrentSublevelRuntime =
                World.class.getDeclaredMethod("releaseCurrentSublevelRuntime");
        releaseCurrentSublevelRuntime.setAccessible(true);
        java.lang.reflect.Method loadObjectRegistry =
                World.class.getDeclaredMethod("loadObjectRegistry");
        loadObjectRegistry.setAccessible(true);
        java.lang.reflect.Method instantiateSublevelRuntime =
                World.class.getDeclaredMethod("instantiateSublevelRuntime", int.class);
        instantiateSublevelRuntime.setAccessible(true);
        java.lang.reflect.Method ensureThirdPersonPlayerModel =
                World.class.getDeclaredMethod("ensureThirdPersonPlayerModel");
        ensureThirdPersonPlayerModel.setAccessible(true);
        java.lang.reflect.Method configureSublevelEnvironment =
                World.class.getDeclaredMethod("configureSublevelEnvironment", int.class);
        configureSublevelEnvironment.setAccessible(true);
        java.lang.reflect.Method positionAnimatedLights =
                World.class.getDeclaredMethod("positionAnimatedLights", int.class);
        positionAnimatedLights.setAccessible(true);
        java.lang.reflect.Method positionSceneryRuntime =
                World.class.getDeclaredMethod("positionSceneryRuntime", int.class);
        positionSceneryRuntime.setAccessible(true);
        java.lang.reflect.Method initializeEnemyRuntime =
                World.class.getDeclaredMethod("initializeEnemyRuntime", int.class);
        initializeEnemyRuntime.setAccessible(true);
        java.lang.reflect.Method positionInteractiveRuntime =
                World.class.getDeclaredMethod("positionInteractiveRuntime", int.class);
        positionInteractiveRuntime.setAccessible(true);
        java.lang.reflect.Method positionOrientedPropRuntime =
                World.class.getDeclaredMethod("positionOrientedPropRuntime", int.class);
        positionOrientedPropRuntime.setAccessible(true);
        java.lang.reflect.Method configureCameraAndAimBounds =
                World.class.getDeclaredMethod(
                        "configureCameraAndAimBounds", byte.class, byte.class);
        configureCameraAndAimBounds.setAccessible(true);

        java.lang.reflect.Field rendererColdStart =
                World.class.getDeclaredField("rendererColdStart");
        rendererColdStart.setAccessible(true);
        java.lang.reflect.Field loadedSceneryObjectIds =
                World.class.getDeclaredField("loadedSceneryObjectIds");
        loadedSceneryObjectIds.setAccessible(true);
        java.lang.reflect.Field thirdPersonPlayerGroup =
                World.class.getDeclaredField("thirdPersonPlayerGroup");
        thirdPersonPlayerGroup.setAccessible(true);

        Hud.loadingStepCount = 0;
        // World.loadLocation(int), statement for statement.
        resetLocationRuntimeState.invoke(null);
        parseLevel.invoke(null, location);
        LoadingScreen.collectGarbageAndAdvanceWorldLoadCounter();
        World.nextSublevelId = World.currentSublevelId;
        resetActiveSublevelState.invoke(null);
        if (rendererColdStart.getBoolean(null)) {
            Z1MeshLoader.initializeTextureCache();
            byte[] loadedScenery = (byte[]) loadedSceneryObjectIds.get(null);
            for (byte sublevelId = 0; sublevelId < loadedScenery.length;
                    sublevelId = (byte) (sublevelId + 1)) {
                loadedScenery[sublevelId] = -1;
            }
            rendererColdStart.setBoolean(null, false);
        } else {
            releaseCurrentSublevelRuntime.invoke(null);
        }
        loadObjectRegistry.invoke(null);
        LoadingScreen.collectGarbageAndAdvanceWorldLoadCounter();
        Hud.loadResources();
        LoadingScreen.collectGarbageAndAdvanceWorldLoadCounter();
        resetActiveSublevelState.invoke(null);
        if (World.enemyModelGroups[0] == null) {
            CharacterModelFactory.loadEnemyCharacterModel((byte) 1, (byte) 0);
        }
        instantiateSublevelRuntime.invoke(null, (int) World.currentSublevelId);
        if (World.thirdPersonTransitionByLocation[location] != 1 || World.sublevelCount <= 1) {
            World.sceneWorld.removeChild(
                    (javax.microedition.m3g.Group) thirdPersonPlayerGroup.get(null));
            thirdPersonPlayerGroup.set(null, null);
        } else {
            ensureThirdPersonPlayerModel.invoke(null);
        }
        Z1MeshLoader.finishTextureCachePass();
        // loadSublevelRuntime(currentSublevelId), all seven stages. Each stage
        // is followed by a counter advance, exactly as the original writes it.
        int sublevel = World.currentSublevelId;
        configureSublevelEnvironment.invoke(null, sublevel);
        LoadingScreen.collectGarbageAndAdvanceWorldLoadCounter();
        positionAnimatedLights.invoke(null, sublevel);
        LoadingScreen.collectGarbageAndAdvanceWorldLoadCounter();
        positionSceneryRuntime.invoke(null, sublevel);
        LoadingScreen.collectGarbageAndAdvanceWorldLoadCounter();
        initializeEnemyRuntime.invoke(null, sublevel);
        LoadingScreen.collectGarbageAndAdvanceWorldLoadCounter();
        positionInteractiveRuntime.invoke(null, sublevel);
        LoadingScreen.collectGarbageAndAdvanceWorldLoadCounter();
        positionOrientedPropRuntime.invoke(null, sublevel);
        LoadingScreen.collectGarbageAndAdvanceWorldLoadCounter();
        configureCameraAndAimBounds.invoke(
                null, World.currentSublevelId, World.currentConnectionIndex);
        LoadingScreen.collectGarbageAndAdvanceWorldLoadCounter();
        World.simulationPaused = false;
    }

    /** A static `World` field, private or not, for the per-frame dumps. */
    private static Object worldValue(String name) throws Exception {
        java.lang.reflect.Field field = World.class.getDeclaredField(name);
        field.setAccessible(true);
        return field.get(null);
    }

    /**
     * The live combat frame chain over a loaded location.
     *
     * <p>Sixty 100 ms frames of the enemy half of `advanceWorldMode`'s
     * `PLAYING` arm plus the `GameState.update` tail, over location 2 -- the
     * first level with a real enemy roster. The RNG and the clock are pinned,
     * so the promotion rolls, the stance picks, the 250-1750 ms damage window
     * and the hostile-attack rolls reproduce bit for bit. This is the coverage
     * `level-load` cannot give: the RNG-driven half of `updateEnemyRuntime`,
     * `animateEnemyMovement`'s phases, `acquireEnemyAim`'s snap and
     * `resolveHostileAttack`'s damage all run against live level data.</p>
     *
     * <p>At frame 30 a defeat is forced through `recordEnemyDefeat` whenever
     * the crosshair holds a target, driving `beginEnemyDeathAnimation`, the
     * marker refresh, the kill award, and -- on the following frames --
     * `animateEnemyDeath`'s 500 ms collapse and the release of
     * `dyingEnemyIndex`. These reflective calls prove method semantics, not
     * executable reachability; the Rust production call-graph and session
     * progression tests guard that separately.</p>
     */
    private static void scenarioEnemyCombatFrames(PrintStream out) throws Exception {
        parseDataPack();
        javax.microedition.m3g.Object3D.liveScene = true;
        GameState.resetForNewGame();

        java.lang.reflect.Field randomField = PlatformUtil.class.getDeclaredField("random");
        randomField.setAccessible(true);
        ((java.util.Random) randomField.get(null)).setSeed(20070101L);
        World.simulationTimeMillis = 0L;
        driveLoadLocation(2);

        java.lang.reflect.Method updateSublevelCleared =
                World.class.getDeclaredMethod("updateSublevelCleared");
        updateSublevelCleared.setAccessible(true);
        java.lang.reflect.Method updateEnemyVisibility =
                World.class.getDeclaredMethod("updateEnemyVisibility");
        updateEnemyVisibility.setAccessible(true);
        java.lang.reflect.Method updateActiveEnemyAimBounds =
                World.class.getDeclaredMethod("updateActiveEnemyAimBounds");
        updateActiveEnemyAimBounds.setAccessible(true);
        java.lang.reflect.Method resolveHostileAttack =
                GameState.class.getDeclaredMethod("resolveHostileAttack");
        resolveHostileAttack.setAccessible(true);
        java.lang.reflect.Method recordEnemyDefeat =
                GameState.class.getDeclaredMethod("recordEnemyDefeat");
        recordEnemyDefeat.setAccessible(true);
        java.lang.reflect.Field hostileTarget =
                GameState.class.getDeclaredField("hostileTargetInCrosshair");
        hostileTarget.setAccessible(true);

        int enemyCount = World.enemyCountBySublevel[World.currentSublevelId];
        OracleDump.value(out, "combat.enemyCount", enemyCount);
        for (int frame = 0; frame < 60; frame++) {
            World.simulationTimeMillis = frame * 100L;
            // `GameState.update`'s PLAYING tail runs first and consumes the
            // *previous* frame's damage window, exactly as
            // `GameplayScreen.updateAndRenderFrame` orders the two halves.
            hostileTarget.setBoolean(null, World.acquireEnemyAim());
            resolveHostileAttack.invoke(null);
            updateSublevelCleared.invoke(null);
            updateEnemyVisibility.invoke(null);
            updateActiveEnemyAimBounds.invoke(null);
            if (frame == 30 && World.aimedEnemyIndex >= 0) {
                recordEnemyDefeat.invoke(null);
            }

            String prefix = "combatFrame" + frame;
            OracleDump.value(out, prefix + ".activeEnemyIndex", World.activeEnemyIndex);
            OracleDump.value(out, prefix + ".aimedEnemyIndex", World.aimedEnemyIndex);
            OracleDump.value(out, prefix + ".dyingEnemyIndex", World.dyingEnemyIndex);
            OracleDump.value(out, prefix + ".defeatedEnemyCount", World.defeatedEnemyCount);
            OracleDump.value(out, prefix + ".damageWindow", World.enemyDamageWindowActive);
            OracleDump.value(out, prefix + ".aimSnapActive", worldValue("aimSnapActive"));
            OracleDump.value(out, prefix + ".hostileTargetInCrosshair",
                    hostileTarget.getBoolean(null));
            OracleDump.value(out, prefix + ".health", GameState.currentHealth);
            OracleDump.value(out, prefix + ".damageApplied",
                    GameState.damageAppliedForCurrentEnemyAction);
            OracleDump.value(out, prefix + ".damageOverlayActive", Hud.damageOverlayActive);
            OracleDump.value(out, prefix + ".aimYawBits",
                    Float.floatToRawIntBits(World.aimYawDegrees));
            OracleDump.value(out, prefix + ".aimPitchBits",
                    Float.floatToRawIntBits(((Float) worldValue("aimPitchDegrees")).floatValue()));

            byte[] directions = (byte[]) worldValue("enemyMovementDirection");
            int[] cycleEnds = (int[]) worldValue("enemyMovementCycleEndsAtMillis");
            float[][] positions = (float[][]) worldValue("enemyCurrentPositions");
            for (int enemy = 0; enemy < enemyCount; enemy++) {
                String enemyPrefix = prefix + ".enemy" + enemy;
                OracleDump.value(out, enemyPrefix + ".direction", directions[enemy]);
                OracleDump.value(out, enemyPrefix + ".cycleEndsAt", cycleEnds[enemy]);
                OracleDump.value(out, enemyPrefix + ".position", positions[enemy]);
            }
        }
    }

    private static void scenarioWorldMode(PrintStream out) throws Exception {
        // Entering OPENING_NARRATIVE wraps the narrative text, so the text
        // table has to be loaded before the mode switch is exercised.
        parseDataPack();

        short[] codes = {-2, 0, 1, 2, 3, 4, 5, 9, 11, 13, 14};

        java.lang.reflect.Field sourceViewpoint =
                World.class.getDeclaredField("sourceViewpointIndex");
        sourceViewpoint.setAccessible(true);
        java.lang.reflect.Field startViewpoint =
                World.class.getDeclaredField("transitionStartViewpointIndex");
        startViewpoint.setAccessible(true);
        java.lang.reflect.Field deadline =
                World.class.getDeclaredField("timedWorldModeDeadlineMillis");
        deadline.setAccessible(true);

        // Every code resolves to exactly one mode, and nothing else does.
        StringBuffer resolved = new StringBuffer();
        for (short code = -4; code <= 16; code++) {
            resolved.append(code).append('=');
            try {
                resolved.append(World.WorldMode.fromSerializedCode(code).name());
            } catch (IllegalArgumentException rejected) {
                resolved.append("REJECTED");
            }
            resolved.append(',');
        }
        OracleDump.value(out, "worldMode.fromSerializedCode", resolved.toString());

        // setWorldMode: the entry switch, observed through the mode pair and
        // the Hud/loading counter it resets.
        StringBuffer entered = new StringBuffer();
        for (short code : codes) {
            World.setWorldMode(World.WorldMode.PLAYING);
            Hud.loadingStepCount = 99;
            sourceViewpoint.setByte(null, (byte) 0);
            startViewpoint.setByte(null, (byte) 0);
            World.openingNarrativePending = false;
            World.setWorldMode(code);
            entered.append(code).append(':')
                   .append(World.worldMode.name()).append('/')
                   .append(World.previousWorldMode.name()).append('/')
                   .append(Hud.loadingStepCount).append(',');
        }
        OracleDump.value(out, "worldMode.setWorldMode", entered.toString());

        // setTimedWorldMode bypasses that switch, so the counter survives.
        StringBuffer timed = new StringBuffer();
        for (short code : codes) {
            for (int duration : new int[]{0, 3000, 5000, Integer.MAX_VALUE}) {
                World.setWorldMode(World.WorldMode.PLAYING);
                Hud.loadingStepCount = 99;
                World.simulationTimeMillis = 10000L;
                World.setTimedWorldMode(code, duration);
                timed.append(code).append('+').append(duration).append(':')
                     .append(World.worldMode.name()).append('/')
                     .append(deadline.getInt(null)).append('/')
                     .append(Hud.loadingStepCount).append(',');
            }
        }
        OracleDump.value(out, "worldMode.setTimedWorldMode", timed.toString());

        // The deadline check, including the modes that ignore it.
        //
        // `returnGameplayToMenu` unloads the world and shows the menu, which
        // needs a loaded scene; but `unloadWorld` sets `animatedLightIndex` to
        // -1 as its very first statement, before anything that can fail. That
        // makes it a reliable probe for whether the branch was taken, whatever
        // happens afterwards.
        java.lang.reflect.Method expire =
                World.class.getDeclaredMethod("expireTimedWorldMode");
        expire.setAccessible(true);
        java.lang.reflect.Field animatedLight =
                World.class.getDeclaredField("animatedLightIndex");
        animatedLight.setAccessible(true);
        StringBuffer expiry = new StringBuffer();
        for (short code : codes) {
            for (long now : new long[]{0L, 999L, 1000L, 1001L, 50000L}) {
                World.setWorldMode(World.WorldMode.PLAYING);
                World.setTimedWorldMode(code, 0);
                deadline.setInt(null, 1000);
                World.simulationTimeMillis = now;
                animatedLight.setByte(null, (byte) 0);
                try {
                    expire.invoke(null);
                } catch (java.lang.reflect.InvocationTargetException unloadFailed) {
                    // The world is not loaded; the probe below still tells us
                    // whether the transition was attempted.
                }
                boolean fired = animatedLight.getByte(null) == (byte) -1;
                expiry.append(code).append('@').append(now).append(':')
                      .append(fired).append(',');
            }
        }
        OracleDump.value(out, "worldMode.expireTimedWorldMode", expiry.toString());

        // advanceWorldMode, for the modes whose bodies are reachable without
        // a loaded level.
        java.lang.reflect.Method advance =
                World.class.getDeclaredMethod("advanceWorldMode");
        advance.setAccessible(true);
        StringBuffer advanced = new StringBuffer();
        for (short code : new short[]{-2, 1, 3, 4, 5, 9, 11, 14}) {
            for (int narrative = 0; narrative < 2; narrative++) {
                World.setWorldMode(World.WorldMode.PLAYING);
                World.openingNarrativePending = narrative == 1;
                sourceViewpoint.setByte(null, (byte) 0);
                startViewpoint.setByte(null, (byte) 0);
                Hud.loadingStepCount = 99;
                World.setTimedWorldMode(code, 0);
                advance.invoke(null);
                advanced.append(code).append('n').append(narrative).append(':')
                        .append(World.worldMode.name()).append('/')
                        .append(World.previousWorldMode.name()).append('/')
                        .append(Hud.loadingStepCount).append(',');
            }
        }
        OracleDump.value(out, "worldMode.advanceWorldMode", advanced.toString());
        OracleDump.dumpClass(out, World.class);
    }

    private static void scenarioProgression(PrintStream out) throws Exception {
        bootstrapApplication();
        java.lang.reflect.Method update =
                GameState.class.getDeclaredMethod("updatePlayerLevelFromExperience");
        update.setAccessible(true);

        int[] experiences = {
            0, 1, 149, 150, 151, 209, 210, 289, 290, 389, 390, 529, 530,
            669, 670, 809, 810, 1009, 1010, 1229, 1230, 1231, 2000, 5000,
            30000, -1, -500, Short.MAX_VALUE, Short.MIN_VALUE,
        };
        // Start from several levels: a raise is `max`, so the starting level
        // is observable wherever the band floor is lower than it.
        for (int startLevel : new int[]{1, 5, 9, 10, 12}) {
            StringBuffer trace = new StringBuffer();
            for (int experience : experiences) {
                GameState.playerLevel = (short) startLevel;
                GameState.experiencePoints = (short) experience;
                update.invoke(null);
                trace.append(GameState.experiencePoints)
                     .append('=')
                     .append(GameState.playerLevel)
                     .append(',');
            }
            OracleDump.value(out, "progression.from" + startLevel, trace.toString());
        }

        // Cumulative: award experience in steps and watch the level climb, so
        // the sweep above is backed by a monotonic run through the same code.
        GameState.resetForNewGame();
        StringBuffer climb = new StringBuffer();
        for (int step = 0; step < 40; step++) {
            GameState.experiencePoints = (short) (GameState.experiencePoints + 50);
            update.invoke(null);
            climb.append(GameState.playerLevel).append(',');
        }
        OracleDump.value(out, "progression.climb", climb.toString());
        OracleDump.value(out, "progression.climb.finalLevel", GameState.playerLevel);
        OracleDump.value(out, "progression.climb.finalExperience", GameState.experiencePoints);

        // `rebuildAvailableMapLocations` is private and called by the pause-menu
        // arm. This case distinguishes numeric location scan order from
        // `mapLocationOrder`, plus closed, repeatable, absent-label and current-
        // location behavior. Production reachability is covered separately by
        // the native left-soft-key Journal acceptance test.
        World.currentLocationId = 12;
        World.locationClosed = new boolean[17];
        World.locationUnlocked = new boolean[17];
        World.locationRepeatable = new boolean[17];
        World.locationUnlocked[2] = true;
        World.locationUnlocked[3] = true;
        World.locationUnlocked[4] = true;
        World.locationUnlocked[5] = true;
        World.locationUnlocked[9] = true;
        World.locationClosed[4] = true;
        World.locationClosed[12] = true;
        World.locationRepeatable[6] = true;
        java.lang.reflect.Method rebuildMap =
                GameState.class.getDeclaredMethod("rebuildAvailableMapLocations");
        rebuildMap.setAccessible(true);
        rebuildMap.invoke(null);
        StringBuffer mapTrace = new StringBuffer();
        for (int index = 0; index < GameState.availableMapLocationCount; index++) {
            mapTrace.append(GameState.availableMapLocationIds[index])
                    .append('/')
                    .append(GameState.availableMapLocationTextIds[index])
                    .append(',');
        }
        mapTrace.append("len=")
                .append(GameState.availableMapLocationIds.length)
                .append('/')
                .append(GameState.availableMapLocationTextIds.length);
        OracleDump.value(out, "progression.mapRebuild", mapTrace.toString());
        OracleDump.dumpClass(out, GameState.class);
    }

    private static void scenarioFrameTrace(PrintStream out) throws Exception {
        bootstrapApplication();
        GameState.resetForNewGame();

        java.lang.reflect.Field worldMode = worldField("worldMode");
        Object death = null;
        for (Object value : World.WorldMode.values()) {
            if (value.toString().equals("DEATH")) {
                death = value;
            }
        }
        worldMode.set(null, death);

        java.lang.reflect.Field latchField =
                GameState.class.getDeclaredField("weaponTransitionSoundPlayed");
        latchField.setAccessible(true);

        GameState.weaponReloadAnimationActive = true;
        GameState.weaponReloadStartedAtWorldMillis = 0;
        GameState.weaponSwitchAnimationActive = true;
        GameState.weaponSwitchStartedAtWorldMillis = 300;
        latchField.setBoolean(null, false);

        StringBuffer latch = new StringBuffer();
        for (int frame = 0; frame < 120; frame++) {
            World.simulationTimeMillis = frame * 16L;
            GameState.update();
            latch.append(latchField.getBoolean(null) ? '1' : '0');
        }
        OracleDump.value(out, "frameTrace.transitionLatch", latch.toString());

        // Re-run with only the switch armed, so the other branch is the one
        // that fires.
        GameState.weaponReloadAnimationActive = false;
        GameState.weaponSwitchAnimationActive = true;
        GameState.weaponSwitchStartedAtWorldMillis = 0;
        latchField.setBoolean(null, false);
        StringBuffer switchLatch = new StringBuffer();
        for (int frame = 0; frame < 120; frame++) {
            World.simulationTimeMillis = frame * 16L;
            GameState.update();
            switchLatch.append(latchField.getBoolean(null) ? '1' : '0');
        }
        OracleDump.value(out, "frameTrace.switchOnlyLatch", switchLatch.toString());

        // The full field state after the run.
        OracleDump.dumpClasses(out, GameState.class);
    }

    /** Restores the preconditions for one isolated handleGameplayInput probe. */
    private static void resetGameplayInputFixture() throws Exception {
        World.resetForNewGame();
        World.worldMode = World.WorldMode.PLAYING;
        World.previousWorldMode = World.WorldMode.PLAYING;
        World.simulationPaused = false;
        World.openingNarrativePending = false;
        World.currentLocationId = 0;
        World.currentSublevelId = (byte) 0;
        World.currentConnectionIndex = (byte) 0;
        World.simulationTimeMillis = 1000L;
        World.aimYawDegrees = 0.0f;
        World.viewpointCountBySublevel[0] = (byte) 0;
        ((byte[]) worldField("interactiveCountBySublevel").get(null))[0] = (byte) 0;
        ((float[][][]) worldField("viewpointRecords").get(null))[0][0]
                [LevelRecord.VIEWPOINT_YAW_BOUND_FIRST] = 100.0f;
        ((float[][][]) worldField("viewpointRecords").get(null))[0][0]
                [LevelRecord.VIEWPOINT_YAW_BOUND_SECOND] = 100.0f;
        worldField("aimPitchDegrees").setFloat(null, 0.0f);
        worldField("aimSnapActive").setBoolean(null, false);
        worldField("dyingEnemyIndex").setByte(null, (byte) -1);
        worldField("visibleUndefeatedEnemyCount").setByte(null, (byte) 0);

        GameState.endingCutsceneActive = false;
        GameState.weaponSwitchAnimationActive = false;
        GameState.weaponReloadAnimationActive = false;
        GameState.weaponZoomActive = false;
        java.lang.reflect.Field hostileTarget =
                GameState.class.getDeclaredField("hostileTargetInCrosshair");
        hostileTarget.setAccessible(true);
        hostileTarget.setBoolean(null, false);

        InputState.clearMappedKeyFlags();
        InputState.leftHeldPastAccelerationThreshold = false;
        InputState.rightHeldPastAccelerationThreshold = false;
        InputState.upHeldPastAccelerationThreshold = false;
        InputState.downHeldPastAccelerationThreshold = false;
        InputState.leftPressedAtMillis = -1L;
        InputState.rightPressedAtMillis = -1L;
        InputState.upPressedAtMillis = -1L;
        InputState.downPressedAtMillis = -1L;
    }

    /**
     * Drives the private input dispatcher with deterministic static fixtures.
     * Native progression tests separately prove its effects cross the host.
     */
    private static void scenarioGameplayInput(PrintStream out) throws Exception {
        bootstrapApplication();
        java.lang.reflect.Method handle =
                GameState.class.getDeclaredMethod("handleGameplayInput");
        handle.setAccessible(true);
        java.lang.reflect.Method hasInventoryItem =
                GameState.class.getDeclaredMethod("hasInventoryItem", Short.TYPE);
        hasInventoryItem.setAccessible(true);

        StringBuffer guards = new StringBuffer();
        World.WorldMode[] guardedModes = {
            World.WorldMode.SUBLEVEL_CONNECTION,
            World.WorldMode.DEATH,
            World.WorldMode.ENDING,
            World.WorldMode.FINALIZE_SUBLEVEL_CONNECTION,
            World.WorldMode.LOAD_LOCATION,
            World.WorldMode.LOAD_REQUESTED,
        };
        for (int index = 0; index < guardedModes.length; index++) {
            resetGameplayInputFixture();
            World.worldMode = guardedModes[index];
            InputState.fireKeyPressed = true;
            handle.invoke(null);
            guards.append(guardedModes[index].name()).append('=')
                    .append(InputState.fireKeyPressed).append(',');
        }
        resetGameplayInputFixture();
        GameState.endingCutsceneActive = true;
        InputState.fireKeyPressed = true;
        handle.invoke(null);
        guards.append("ENDING_CUTSCENE=").append(InputState.fireKeyPressed);
        OracleDump.value(out, "gameplayInput.guards", guards.toString());

        resetGameplayInputFixture();
        World.simulationPaused = true;
        InputState.fireKeyPressed = true;
        handle.invoke(null);
        OracleDump.value(out, "gameplayInput.pausedFireRetained",
                InputState.fireKeyPressed);

        resetGameplayInputFixture();
        InputState.leftKeyPressed = true;
        InputState.rightKeyPressed = true;
        InputState.upKeyPressed = true;
        InputState.downKeyPressed = true;
        InputState.leftPressedAtMillis = 0L;
        InputState.rightPressedAtMillis = 0L;
        InputState.upPressedAtMillis = 0L;
        InputState.downPressedAtMillis = 0L;
        handle.invoke(null);
        OracleDump.value(out, "gameplayInput.movement",
                (InputState.leftHeldPastAccelerationThreshold ? 1 : 0) + "/"
                + (InputState.rightHeldPastAccelerationThreshold ? 1 : 0) + "/"
                + (InputState.upHeldPastAccelerationThreshold ? 1 : 0) + "/"
                + (InputState.downHeldPastAccelerationThreshold ? 1 : 0) + "/"
                + Float.floatToIntBits(World.aimYawDegrees) + "/"
                + Float.floatToIntBits(worldField("aimPitchDegrees").getFloat(null)));

        resetGameplayInputFixture();
        java.lang.reflect.Field activePlayer =
                AudioManager.class.getDeclaredField("activePlayerIndex");
        activePlayer.setAccessible(true);
        activePlayer.setInt(null, -1);
        AudioManager.soundEnabled = true;
        InputState.fireKeyPressed = true;
        handle.invoke(null);
        OracleDump.value(out, "gameplayInput.fire",
                InputState.fireKeyPressed + "/"
                + GameState.weaponAmmoBySlot[0] + "/"
                + World.weaponRecoilActive + "/"
                + World.weaponRecoilStartedAtMillis + "/"
                + activePlayer.getInt(null));

        resetGameplayInputFixture();
        GameState.addInventoryItem(ItemId.ENFIELD_L85S);
        GameState.activateInventoryItem(ItemId.ENFIELD_L85S);
        GameState.weaponSwitchAnimationActive = false;
        GameState.weaponAmmoBySlot[WeaponSlot.ENFIELD_L85S] = (short) 0;
        GameState.addInventoryItem(ItemId.ENFIELD_L85S_MAGAZINE);
        InputState.digit1Pressed = true;
        handle.invoke(null);
        OracleDump.value(out, "gameplayInput.reload",
                InputState.digit1Pressed + "/"
                + GameState.weaponAmmoBySlot[WeaponSlot.ENFIELD_L85S] + "/"
                + GameState.weaponReloadAnimationActive + "/"
                + GameState.weaponReloadStartedAtWorldMillis + "/"
                + hasInventoryItem.invoke(null, ItemId.ENFIELD_L85S_MAGAZINE));

        resetGameplayInputFixture();
        GameState.currentWeaponSlot = WeaponSlot.ENFIELD_L85S;
        World.activeCamera = new javax.microedition.m3g.Camera();
        InputState.poundKeyPressed = true;
        handle.invoke(null);
        OracleDump.value(out, "gameplayInput.scope",
                InputState.poundKeyPressed + "/" + GameState.weaponZoomActive);

        resetGameplayInputFixture();
        GameState.currentHealth = (short) 50;
        GameState.addInventoryItem(ItemId.FIELD_FIRST_AID_KIT);
        GameState.addInventoryItem(ItemId.MILITARY_FIRST_AID_KIT);
        InputState.digit3Pressed = true;
        handle.invoke(null);
        OracleDump.value(out, "gameplayInput.firstAid",
                InputState.digit3Pressed + "/"
                + GameState.currentHealth + "/"
                + hasInventoryItem.invoke(null, ItemId.FIELD_FIRST_AID_KIT) + "/"
                + hasInventoryItem.invoke(null, ItemId.MILITARY_FIRST_AID_KIT));

        resetGameplayInputFixture();
        GameState.addInventoryItem(ItemId.AK_47);
        GameState.activateInventoryItem(ItemId.AK_47);
        GameState.weaponSwitchAnimationActive = false;
        GameState.activateInventoryItem(ItemId.FORT_12_PISTOL);
        GameState.weaponSwitchAnimationActive = false;
        InputState.rightSoftKeyPressed = true;
        handle.invoke(null);
        OracleDump.value(out, "gameplayInput.weaponToggle",
                InputState.rightSoftKeyPressed + "/" + GameState.currentWeaponSlot);

        resetGameplayInputFixture();
        World.worldMode = World.WorldMode.OPENING_NARRATIVE;
        World.openingNarrativePending = true;
        Hud.openingNarrativeFinished = true;
        InputState.rightSoftKeyPressed = true;
        handle.invoke(null);
        OracleDump.value(out, "gameplayInput.narrativeSkip",
                InputState.rightSoftKeyPressed + "/"
                + World.worldMode.name() + "/"
                + World.openingNarrativePending + "/"
                + Hud.openingNarrativeFinished);

        // Location 5 section 2's authored trigger 51, reached through the same
        // FIRE -> nearby-interactive scan -> dispatcher chain as gameplay.
        // It is a synchronous two-award branch: no child screen opens.
        resetGameplayInputFixture();
        ((byte[]) worldField("interactiveCountBySublevel").get(null))[0] = (byte) 1;
        World.interactiveInsideAimBounds[0] = true;
        World.interactiveRecords[0][0][LevelRecord.INTERACTIVE_TRIGGER_CODE] =
                DialogueTriggerCode.AWARD_QUEST_ITEMS_140_128;
        InputState.fireKeyPressed = true;
        handle.invoke(null);
        OracleDump.value(out, "gameplayInput.authoredTrigger51",
                InputState.fireKeyPressed + "/"
                + GameState.interactionWorldEntityIndex + "/"
                + GameState.moneyBalance + "/"
                + GameState.questItemIds[0] + "/"
                + World.getDialogueTriggerCode((byte) 0) + "/"
                + GameState.mapAvailable);

        resetGameplayInputFixture();
        InputState.starKeyPressed = true;
        handle.invoke(null);
        OracleDump.value(out, "gameplayInput.starCleared", InputState.starKeyPressed);
    }

    /**
     * Names a screen by identity against the shared registry.
     *
     * <p>{@code mainMenuScreenAlias} is assigned from {@code mainMenuScreen}, so
     * the two slots are one object and both report the same name. A routing dump
     * keyed on identity genuinely cannot tell them apart.</p>
     */
    private static String screenName(Screen screen) {
        if (screen == null) {
            return "none";
        }
        if (screen == UiLayout.mainMenuScreen || screen == UiLayout.mainMenuScreenAlias) {
            return "MainMenu";
        }
        if (screen == UiLayout.loadingScreen) {
            return "Loading";
        }
        if (screen == UiLayout.listMenuScreen) {
            return "ListMenu";
        }
        if (screen == UiLayout.settingsScreen) {
            return "Settings";
        }
        if (screen == UiLayout.saveSlotScreen) {
            return "SaveSlot";
        }
        if (screen == UiLayout.informationScreen) {
            return "Information";
        }
        if (screen == UiLayout.confirmationDialogScreen) {
            return "ConfirmationDialog";
        }
        if (screen == UiLayout.inventoryController) {
            return "InventoryController";
        }
        if (screen == Application.instance.gameplayScreen) {
            return "Gameplay";
        }
        if (screen instanceof PlayerNameScreen) {
            return "PlayerName";
        }
        return screen.getClass().getSimpleName();
    }

    private static java.lang.reflect.Field declaredField(Class<?> type, String name)
            throws Exception {
        java.lang.reflect.Field field = type.getDeclaredField(name);
        field.setAccessible(true);
        return field;
    }

    /**
     * An {@link ItemCarousel}'s constructed geometry: the four private bounds
     * `initializeSharedWidgets` derived from the inventory panel's parts.
     */
    private static String carouselGeometry(ItemCarousel carousel) throws Exception {
        return declaredField(ItemCarousel.class, "boundsX").getInt(carousel) + "/"
                + declaredField(ItemCarousel.class, "boundsY").getInt(carousel) + "/"
                + declaredField(ItemCarousel.class, "visibleWidth").getInt(carousel) + "/"
                + declaredField(ItemCarousel.class, "visibleHeight").getInt(carousel);
    }

    /**
     * The scroll and selection state an activation or a key press leaves,
     * including the two statics the strips share.
     */
    private static String carouselState(ItemCarousel carousel) throws Exception {
        return ItemCarousel.playerSelectedIndex + "/"
                + ItemCarousel.counterpartySelectedIndex + "/"
                + carousel.playerItemCount + "/"
                + ItemCarousel.counterpartyItemCount + "/"
                + carousel.contentWidth + "/"
                + declaredField(ItemCarousel.class, "selectedItemOffsetX").getInt(carousel) + "/"
                + declaredField(ItemCarousel.class, "scrollOffsetX").getInt(carousel);
    }

    /** Dumps whatever the named screen exposes after one activation attempt. */
    private static void dumpRoutedScreen(PrintStream out, String key, Screen screen)
            throws Exception {
        if (screen instanceof LoadingScreen) {
            OracleDump.value(out, key + ".screenMode",
                    declaredField(LoadingScreen.class, "screenMode").getByte(screen));
            OracleDump.value(out, key + ".resourceAction",
                    declaredField(LoadingScreen.class, "resourceAction").getByte(screen));
            OracleDump.value(out, key + ".returnContext",
                    declaredField(LoadingScreen.class, "returnContext").getByte(screen));
            OracleDump.value(out, key + ".returnScreen", screenName(
                    (Screen) declaredField(LoadingScreen.class, "returnScreen").get(screen)));
            return;
        }
        if (screen instanceof MainMenuScreen) {
            MainMenuScreen menu = (MainMenuScreen) screen;
            OracleDump.value(out, key + ".menuItemCount",
                    declaredField(MainMenuScreen.class, "menuItemCount").getInt(menu));
            OracleDump.value(out, key + ".selectedIndex", menu.selectedIndex);
            OracleDump.value(out, key + ".firstSelectableIndex", menu.firstSelectableIndex);
            byte[] contexts = (byte[]) declaredField(MainMenuScreen.class,
                    "activeDestinationContexts").get(menu);
            StringBuffer routes = new StringBuffer();
            Screen[] destinations = (Screen[]) declaredField(MainMenuScreen.class,
                    "activeDestinationScreens").get(menu);
            for (int row = 0; row < contexts.length; row++) {
                routes.append(screenName(destinations == null ? null : destinations[row]));
                routes.append('/').append(contexts[row]).append(',');
            }
            OracleDump.value(out, key + ".routes", routes.toString());
            OracleDump.value(out, key + ".textIds", UiLayout.currentMainMenuTextIds == null
                    ? "null" : encodeShorts(UiLayout.currentMainMenuTextIds));
            return;
        }
        if (screen instanceof ListMenuScreen) {
            ListMenuScreen list = (ListMenuScreen) screen;
            OracleDump.value(out, key + ".itemCount", list.itemCount);
            OracleDump.value(out, key + ".selectedItemIndex", list.selectedItemIndex);
            OracleDump.value(out, key + ".firstVisibleItemIndex", list.firstVisibleItemIndex);
            OracleDump.value(out, key + ".visibleRowSpan", list.visibleRowSpan);
            OracleDump.value(out, key + ".scrollOffsetY", list.scrollOffsetY);
            OracleDump.value(out, key + ".redrawMode", list.redrawMode);
            OracleDump.value(out, key + ".itemTextIds", list.itemTextIds == null
                    ? "null" : encodeInts(list.itemTextIds));
            OracleDump.value(out, key + ".itemContexts", list.itemDestinationContexts == null
                    ? "null" : encodeBytes(list.itemDestinationContexts));
            OracleDump.value(out, key + ".cumulativeExtraHeight",
                    encodeInts((int[]) declaredField(ListMenuScreen.class,
                            "cumulativeExtraHeightThroughItem").get(list)));
            OracleDump.value(out, key + ".extraHeightByItem",
                    encodeInts((int[]) declaredField(ListMenuScreen.class,
                            "extraHeightByItem").get(list)));
            OracleDump.value(out, key + ".sumOfCumulativeExtraHeights",
                    declaredField(ListMenuScreen.class,
                            "sumOfCumulativeExtraHeights").getInt(list));
            OracleDump.value(out, key + ".totalWrappedLineCount",
                    declaredField(ListMenuScreen.class, "totalWrappedLineCount").getInt(list));
        }
        if (screen instanceof InformationScreen) {
            InformationScreen information = (InformationScreen) screen;
            OracleDump.value(out, key + ".contentTextId", information.contentTextId);
            OracleDump.value(out, key + ".textTopY", information.textTopY);
            OracleDump.value(out, key + ".wrappedLineCount", information.wrappedLineCount);
        }
        if (screen instanceof PlayerNameScreen) {
            OracleDump.value(out, key + ".nameLength", ((PlayerNameScreen) screen).nameLength);
        }
        if (screen instanceof FramedScreen) {
            FramedScreen framed = (FramedScreen) screen;
            OracleDump.value(out, key + ".titleTextId", framed.titleTextId);
            OracleDump.value(out, key + ".secondaryPromptTextId", framed.secondaryPromptTextId);
            OracleDump.value(out, key + ".primaryPromptTextId", framed.primaryPromptTextId);
            OracleDump.value(out, key + ".selectedContext", framed.selectedContext);
            OracleDump.value(out, key + ".frameCompositeId", framed.frameCompositeId);
        }
    }

    private static String encodeInts(int[] values) {
        if (values == null) {
            return "null";
        }
        StringBuffer text = new StringBuffer();
        for (int index = 0; index < values.length; index++) {
            text.append(values[index]).append(',');
        }
        return text.toString();
    }

    private static String encodeBytes(byte[] values) {
        if (values == null) {
            return "null";
        }
        StringBuffer text = new StringBuffer();
        for (int index = 0; index < values.length; index++) {
            text.append(values[index]).append(',');
        }
        return text.toString();
    }

    private static String encodeShorts(short[] values) {
        StringBuffer text = new StringBuffer();
        for (int index = 0; index < values.length; index++) {
            text.append(values[index]).append(',');
        }
        return text.toString();
    }

    /**
     * {@code Application.showScreen} and the `GameCanvas` key path around it.
     *
     * <p>Every menu transition in the game goes through one router, and its
     * interesting property is that the pending pair is recorded whether or not
     * the destination accepts. Four main-menu contexts refuse, and two of them
     * have already changed the canvas by the time they do. So the sweep dumps
     * the activation result, the pending pair, the installed screen *and* the
     * destination's own state after each call, with the state carried forward
     * exactly as the running application carries it.</p>
     */
    private static void scenarioScreenRouter(PrintStream out) throws Exception {
        parseDataPack();
        UiLayout.font1Height = BitmapFont.fontHeight(1);
        UiLayout.font1Glyph10Width = BitmapFont.glyphAdvance(1, 10);
        Application.instance.initializeScreens();
        GameCanvas canvas = GameCanvas.instance;

        java.lang.reflect.Field playerNameField =
                declaredField(Application.class, "playerNameScreen");
        Screen playerName = (Screen) playerNameField.get(Application.instance);

        // `initializeScreens` makes eight virtual initialize calls, not one
        // blanket pass over every constructed screen. In particular,
        // SaveSlotScreen is constructed by Application() but is deliberately
        // absent from this list, so its inherited ListMenuScreen back-route
        // table remains null for the lifetime of the retail application.
        OracleDump.value(out, "initialize.loading.routes",
                declaredField(LoadingScreen.class,
                        "returnScreensByActivationContext").get(null) != null);
        OracleDump.value(out, "initialize.confirmation.primaryRoutes",
                ((FramedScreen) UiLayout.confirmationDialogScreen)
                        .primaryDestinationScreensByContext != null);
        OracleDump.value(out, "initialize.confirmation.secondaryRoutes",
                ((FramedScreen) UiLayout.confirmationDialogScreen)
                        .secondaryDestinationScreensByContext != null);
        OracleDump.value(out, "initialize.playerName.primaryRoutes",
                ((FramedScreen) playerName).primaryDestinationScreensByContext != null);
        OracleDump.value(out, "initialize.playerName.secondaryRoutes",
                ((FramedScreen) playerName).secondaryDestinationScreensByContext != null);
        OracleDump.value(out, "initialize.information.secondaryRoutes",
                ((FramedScreen) UiLayout.informationScreen)
                        .secondaryDestinationScreensByContext != null);
        OracleDump.value(out, "initialize.listMenu.secondaryRoutes",
                ((FramedScreen) UiLayout.listMenuScreen)
                        .secondaryDestinationScreensByContext != null);
        OracleDump.value(out, "initialize.settings.secondaryRoutes",
                ((FramedScreen) UiLayout.settingsScreen)
                        .secondaryDestinationScreensByContext != null);
        OracleDump.value(out, "initialize.saveSlot.secondaryRoutes",
                ((FramedScreen) UiLayout.saveSlotScreen)
                        .secondaryDestinationScreensByContext != null);
        OracleDump.value(out, "initialize.mainMenu.withProfilesRoutes",
                declaredField(MainMenuScreen.class,
                        "destinationsWithProfiles").get(UiLayout.mainMenuScreen) != null);
        OracleDump.value(out, "initialize.mainMenu.withoutProfilesRoutes",
                declaredField(MainMenuScreen.class,
                        "destinationsWithoutProfiles").get(UiLayout.mainMenuScreen) != null);

        // The shared geometry the routed screens read, so a divergence in it
        // shows up here rather than only inside a screen nobody compares.
        OracleDump.value(out, "framed.contentX", FramedScreen.contentX);
        OracleDump.value(out, "framed.contentY", FramedScreen.contentY);
        OracleDump.value(out, "framed.contentWidth", FramedScreen.contentWidth);
        OracleDump.value(out, "framed.contentHeight", FramedScreen.contentHeight);
        OracleDump.value(out, "layout.listRowHeight", UiLayout.listRowHeight);
        OracleDump.value(out, "layout.uiLineHeight", UiLayout.uiLineHeight);
        OracleDump.value(out, "layout.siteUrl", UiLayout.siteUrl == null ? "null" : UiLayout.siteUrl);

        // `normalizeKeyCode` and the `getGameAction` override across the whole
        // device key range. The fallback is LCDUI's own mapping, which the
        // compile harness stubs to zero; the three cases the build adds on top
        // are what this pins.
        StringBuffer normalized = new StringBuffer();
        StringBuffer actions = new StringBuffer();
        for (int code = -10; code <= 60; code++) {
            normalized.append(code).append('=').append(canvas.normalizeKeyCode(code)).append(',');
            actions.append(code).append('=').append(canvas.getGameAction(code)).append(',');
        }
        OracleDump.value(out, "canvas.normalizeKeyCode", normalized.toString());
        OracleDump.value(out, "canvas.getGameAction", actions.toString());

        // The journal context takes its rows from the map-travel state instead
        // of the static tables and wraps every one of them, so leaving that
        // state empty would let the whole wrapped-row branch pass untested.
        // `enterMapTravelScreen` fills these with `orderIndex + 354`.
        GameState.availableMapLocationCount = (byte) 3;
        GameState.availableMapLocationTextIds = new int[]{354, 355, 356};

        Screen[] screens = {
            UiLayout.loadingScreen,
            UiLayout.mainMenuScreen,
            UiLayout.confirmationDialogScreen,
            UiLayout.informationScreen,
            UiLayout.listMenuScreen,
            UiLayout.settingsScreen,
            UiLayout.saveSlotScreen,
            playerName,
        };
        String[] names = {
            "loading", "mainMenu", "confirmation", "information",
            "listMenu", "settings", "saveSlot", "playerName",
        };

        for (int index = 0; index < screens.length; index++) {
            for (int context = 0; context <= 16; context++) {
                String key = "show." + names[index] + "." + context;
                try {
                    Application.instance.showScreen(screens[index], (byte) context);
                } catch (Throwable failure) {
                    OracleDump.value(out, key + ".throws", failure.getClass().getName());
                }
                OracleDump.value(out, key + ".pendingScreen",
                        screenName(Application.pendingScreen));
                OracleDump.value(out, key + ".pendingContext", Application.pendingContext);
                OracleDump.value(out, key + ".activeScreen", screenName(canvas.activeScreen));
                OracleDump.value(out, key + ".listTextX", UiLayout.listTextX);
                dumpRoutedScreen(out, key, screens[index]);
            }
        }

        // What the sweep left behind in the shared audio and profile state.
        OracleDump.value(out, "audio.soundSetting", AudioManager.soundSetting);
        OracleDump.value(out, "audio.vibrationSetting", AudioManager.vibrationSetting);
        OracleDump.value(out, "audio.soundEnabled", AudioManager.soundEnabled);
        OracleDump.value(out, "audio.vibrationEnabled", AudioManager.vibrationEnabled);
        OracleDump.value(out, "audio.activePlayerIndex",
                declaredField(AudioManager.class, "activePlayerIndex").getInt(null));
        OracleDump.value(out, "app.playerCount", Application.instance.playerCount);
        OracleDump.value(out, "app.selectedPlayerProfileIndex",
                Application.instance.selectedPlayerProfileIndex);
        OracleDump.value(out, "settings.settingValues",
                encodeBytes(((SettingsScreen) UiLayout.settingsScreen).settingValues));
        OracleDump.value(out, "settings.qpset",
                encodeBytes(javax.microedition.rms.RecordStore.lastReplacedRecord("qpset")));

        // `refreshCurrentScreen` replays the pending pair verbatim, including a
        // pair whose activation threw the first time: the sweep leaves the
        // player-name screen pending at context 16, which its six-context table
        // has no slot for, so the replay throws again.
        try {
            Application.instance.refreshCurrentScreen();
            OracleDump.value(out, "refreshStale.throws", "none");
        } catch (Throwable failure) {
            OracleDump.value(out, "refreshStale.throws", failure.getClass().getName());
        }
        OracleDump.value(out, "refreshStale.pendingScreen", screenName(Application.pendingScreen));
        OracleDump.value(out, "refreshStale.pendingContext", Application.pendingContext);

        Application.instance.showScreen(UiLayout.informationScreen, (byte) 1);
        Application.instance.refreshCurrentScreen();
        OracleDump.value(out, "refresh.pendingScreen", screenName(Application.pendingScreen));
        OracleDump.value(out, "refresh.pendingContext", Application.pendingContext);
        OracleDump.value(out, "refresh.activeScreen", screenName(canvas.activeScreen));

        // `resumeGameplay` is a bare assignment: no activation, no repaint.
        Application.instance.resumeGameplay();
        OracleDump.value(out, "resume.activeScreen", screenName(canvas.activeScreen));
        OracleDump.value(out, "resume.pendingScreen", screenName(Application.pendingScreen));

        // `forceShowScreen` installs a screen whose `activate` refused.
        Application.instance.forceShowScreen(UiLayout.mainMenuScreen,
                MainMenuContext.EXIT_APPLICATION);
        OracleDump.value(out, "force.activeScreen", screenName(canvas.activeScreen));

        // The delivery path, proved by effect rather than by inspection. The
        // main menu is handed raw device codes, so the raw right key moves the
        // carousel and the *normalised* right action does nothing.
        Application.instance.showScreen(UiLayout.mainMenuScreen, MainMenuContext.SHOW_WITH_MUSIC);
        MainMenuScreen menu = (MainMenuScreen) UiLayout.mainMenuScreen;
        java.lang.reflect.Field animationState =
                declaredField(MainMenuScreen.class, "animationState");
        StringBuffer delivery = new StringBuffer();
        int[] pressed = {KeyCode.NAV_RIGHT, ScreenAction.RIGHT, KeyCode.DIGIT_6,
                KeyCode.NAV_LEFT, ScreenAction.LEFT};
        for (int slot = 0; slot < pressed.length; slot++) {
            animationState.setInt(menu, MenuAnimationState.STABLE);
            int before = menu.selectedIndex;
            canvas.keyPressed(pressed[slot]);
            delivery.append(pressed[slot]).append(':').append(before)
                    .append("->").append(menu.selectedIndex).append(',');
        }
        OracleDump.value(out, "delivery.mainMenu", delivery.toString());

        // Fire on every row. This is the whole point of the router: the menu
        // reads its own destination tables and hands the pair to `showScreen`,
        // and with no profile the table is seven long, so row 7 -- which the
        // eight-row table would have -- overruns instead of routing.
        javax.microedition.midlet.MIDlet.resetRecording();
        StringBuffer fired = new StringBuffer();
        for (int index = 0; index < 8; index++) {
            Application.instance.showScreen(UiLayout.mainMenuScreen,
                    MainMenuContext.SHOW_WITH_MUSIC);
            menu.selectedIndex = index;
            animationState.setInt(menu, MenuAnimationState.STABLE);
            fired.append(index).append('=');
            try {
                canvas.keyPressed(KeyCode.NAV_FIRE);
                fired.append(screenName(Application.pendingScreen)).append('/')
                        .append(Application.pendingContext).append('/')
                        .append(screenName(canvas.activeScreen));
            } catch (Throwable failure) {
                fired.append('!').append(failure.getClass().getName());
            }
            fired.append(',');
        }
        OracleDump.value(out, "delivery.mainMenuFire", fired.toString());
        OracleDump.value(out, "delivery.mainMenuNotifyDestroyed",
                javax.microedition.midlet.MIDlet.recordedNotifyDestroyedCount());
        OracleDump.value(out, "delivery.mainMenuPlatformRequests",
                javax.microedition.midlet.MIDlet.recordedPlatformRequestCount());

        // A framed screen is handed the *normalised* action, so the raw soft key
        // routes and the bare value 3 does not.
        Application.instance.showScreen(UiLayout.confirmationDialogScreen,
                ConfirmationContext.LEAVE_THE_GAME);
        canvas.keyPressed(ScreenAction.SOFT_RIGHT);
        OracleDump.value(out, "delivery.dialogRawThree", screenName(canvas.activeScreen));

        Application.instance.showScreen(UiLayout.confirmationDialogScreen,
                ConfirmationContext.LEAVE_THE_GAME);
        canvas.keyPressed(KeyCode.SOFT_RIGHT);
        OracleDump.value(out, "delivery.dialogSoftKey", screenName(canvas.activeScreen));
        OracleDump.value(out, "delivery.dialogSoftKeyContext", Application.pendingContext);

        // PlayerNameScreen does not touch BitmapFont's text tables for a
        // backspace.  Only FIRE, RIGHT and DOWN read the alphabet in the
        // original switch.  This distinguishes that selective dependency from
        // a port that eagerly copies the alphabet before dispatching every key.
        Screen savedActiveScreen = canvas.activeScreen;
        Screen savedPendingScreen = Application.pendingScreen;
        byte savedPendingContext = Application.pendingContext;
        short[] savedTextOffsets = BitmapFont.textOffsets;
        byte[] savedTextGlyphs = BitmapFont.textGlyphs;
        PlayerNameScreen playerNameEditor = (PlayerNameScreen) playerName;
        Application.instance.forceShowScreen(playerName, (byte) 1);
        playerNameEditor.nameLength = 1;
        playerNameEditor.nameBuffer[0] = (byte) 42;
        BitmapFont.textOffsets = null;
        BitmapFont.textGlyphs = null;
        String unloadedBackspaceFailure = "none";
        try {
            canvas.keyPressed(KeyCode.SOFT_LEFT);
        } catch (Throwable failure) {
            unloadedBackspaceFailure = failure.getClass().getName();
        }
        OracleDump.value(out, "delivery.playerNameUnloadedBackspace.throws",
                unloadedBackspaceFailure);
        OracleDump.value(out, "delivery.playerNameUnloadedBackspace.nameLength",
                playerNameEditor.nameLength);
        OracleDump.value(out, "delivery.playerNameUnloadedBackspace.activeScreen",
                screenName(canvas.activeScreen));
        BitmapFont.textOffsets = savedTextOffsets;
        BitmapFont.textGlyphs = savedTextGlyphs;
        canvas.activeScreen = savedActiveScreen;
        Application.pendingScreen = savedPendingScreen;
        Application.pendingContext = savedPendingContext;

        // N70 constructs PlayerNameScreen and SaveSlotScreen, and GameCanvas
        // has exact virtual-dispatch arms for both, but no retail destination
        // table installs either screen. Force the private screen explicitly so
        // this proves the existing method chain without inventing a menu route:
        // raw FIRE types, raw SOFT_RIGHT appends, LoadingScreen writes qppla,
        // then MainMenu context 14 resumes gameplay.
        Application.instance.playerCount = (byte) 0;
        Application.instance.selectedPlayerProfileIndex = (byte) -1;
        byte[][] forcedNames = ((SaveSlotScreen) UiLayout.saveSlotScreen).profileNames;
        for (int slot = 0; slot < forcedNames.length; slot++) {
            forcedNames[slot] = null;
        }
        Application.instance.forceShowScreen(playerName, (byte) 1);
        declaredField(PlayerNameScreen.class, "selectedGlyphIndex")
                .setByte(playerName, (byte) 3);
        canvas.keyPressed(KeyCode.NAV_FIRE);
        canvas.keyPressed(KeyCode.SOFT_RIGHT);
        OracleDump.value(out, "delivery.playerName.pendingScreen",
                screenName(Application.pendingScreen));
        OracleDump.value(out, "delivery.playerName.pendingContext", Application.pendingContext);
        OracleDump.value(out, "delivery.playerName.activeScreen", screenName(canvas.activeScreen));
        OracleDump.value(out, "delivery.playerName.playerCount",
                Application.instance.playerCount);
        OracleDump.value(out, "delivery.playerName.selectedProfile",
                Application.instance.selectedPlayerProfileIndex);
        javax.microedition.lcdui.Graphics profileLoadingGraphics =
                javax.microedition.lcdui.Image
                        .createImage(MainMenuScreen.logicalWidth, MainMenuScreen.logicalHeight)
                        .getGraphics();
        GameCanvas.currentGraphics = profileLoadingGraphics;
        Hud.graphics = profileLoadingGraphics;
        canvas.activeScreen.render(profileLoadingGraphics);
        OracleDump.value(out, "delivery.playerName.returnedScreen",
                screenName(canvas.activeScreen));
        OracleDump.value(out, "delivery.playerName.qppla", encodeBytes(
                javax.microedition.rms.RecordStore.lastReplacedRecord("qppla")));

        Application.instance.forceShowScreen(UiLayout.saveSlotScreen,
                ListMenuContext.SAVE_SLOTS);
        declaredField(ListMenuScreen.class, "selectedItemIndex")
                .setInt(UiLayout.saveSlotScreen, 0);
        canvas.keyPressed(KeyCode.NAV_FIRE);
        OracleDump.value(out, "delivery.saveSlot.selectedProfile",
                Application.instance.selectedPlayerProfileIndex);
        OracleDump.value(out, "delivery.saveSlot.pendingContext", Application.pendingContext);
        OracleDump.value(out, "delivery.saveSlot.returnedScreen",
                screenName(canvas.activeScreen));

        // `startApp` and `pauseApp` around the canvas's own hide/show pair.
        OracleDump.value(out, "lifecycle.hiddenBefore", GameCanvas.hidden);
        Application.instance.startApp();
        OracleDump.value(out, "lifecycle.startWithoutPause", GameCanvas.resumeRepaintPending);
        Application.instance.pauseApp();
        OracleDump.value(out, "lifecycle.pausedHidden", GameCanvas.hidden);
        OracleDump.value(out, "lifecycle.pausedPending", GameCanvas.resumeRepaintPending);
        OracleDump.value(out, "lifecycle.pausedSimulation", World.simulationPaused);
        Application.instance.pauseApp();
        OracleDump.value(out, "lifecycle.secondPauseHidden", GameCanvas.hidden);
        Application.instance.startApp();
        OracleDump.value(out, "lifecycle.resumedHidden", GameCanvas.hidden);
        OracleDump.value(out, "lifecycle.resumedPending", GameCanvas.resumeRepaintPending);
        OracleDump.value(out, "lifecycle.resumedSimulation", World.simulationPaused);
    }

    /** The four `FramedScreen` clip statics a render body left behind. */
    private static String clipState() {
        return FramedScreen.frameRedrawClipX + "/" + FramedScreen.frameRedrawClipY + "/"
                + FramedScreen.frameRedrawClipWidth + "/" + FramedScreen.frameRedrawClipHeight;
    }

    /**
     * Pins the list cursor's 100 ms timer at one expiration count.
     *
     * <p>{@code renderSelectionCursor} polls a repeating timer, so the sprite it
     * draws is a wall-clock read. Freezing the count sweeps all seven frames
     * deterministically instead.</p>
     */
    private static void setCursorFrame(ListMenuScreen list, int frame) throws Exception {
        IntervalTimer timer = (IntervalTimer)
                declaredField(ListMenuScreen.class, "cursorAnimationTimer").get(list);
        declaredField(IntervalTimer.class, "firstPollPending").setBoolean(timer, false);
        declaredField(IntervalTimer.class, "completed").setBoolean(timer, false);
        declaredField(IntervalTimer.class, "expirationCount").setInt(timer, frame);
        declaredField(IntervalTimer.class, "nextDeadlineMillis").setLong(timer, Long.MAX_VALUE);
    }

    /**
     * Every render body the main menu can reach, as an ordered draw-call trace.
     *
     * <p>These bodies mutate shared state while drawing -- the framed clip
     * statics, the list's redraw mode, the information page's wrapped line count
     * -- so the sweep dumps what each render left behind alongside its calls.
     * Comparing only the calls would let a body that draws correctly and then
     * corrupts the next frame's clip pass.</p>
     */
    private static void scenarioFramedRender(PrintStream out) throws Exception {
        parseDataPack();
        UiLayout.font1Height = BitmapFont.fontHeight(1);
        UiLayout.font1Glyph10Width = BitmapFont.glyphAdvance(1, 10);
        Application.instance.initializeScreens();
        // This is the next operation in LoadingScreen's real bootstrap path.
        // The old oracle skipped it and then depended on the recording stub
        // accepting null Images, so it compared an impossible live state.
        ResourceManager.loadInitialUiImages();
        javax.microedition.lcdui.Graphics graphics =
                javax.microedition.lcdui.Image.createImage(1, 1).getGraphics();
        GameCanvas.currentGraphics = graphics;
        Hud.graphics = graphics;
        // `completeCurrentTransition` drops only the splash as soon as the menu
        // is installed; the three UI atlases remain resident.
        ResourceManager.images[ImageSlot.SPLASH] = null;

        OracleDump.value(out, "layout.chromePrimaryCenterX", UiLayout.chromePrimaryCenterX);
        OracleDump.value(out, "layout.chromePrimaryCenterY", UiLayout.chromePrimaryCenterY);
        OracleDump.value(out, "layout.chromeSecondaryCenterX", UiLayout.chromeSecondaryCenterX);
        OracleDump.value(out, "layout.chromeSecondaryCenterY", UiLayout.chromeSecondaryCenterY);
        OracleDump.value(out, "layout.chromeTertiaryCenterX", UiLayout.chromeTertiaryCenterX);
        OracleDump.value(out, "layout.chromeTertiaryCenterY", UiLayout.chromeTertiaryCenterY);
        OracleDump.value(out, "font.height0", BitmapFont.fontHeight(0));
        OracleDump.value(out, "font.height1", BitmapFont.fontHeight(1));

        // ConfirmationDialog: the framed chrome plus the centred question.
        FramedScreen dialog = (FramedScreen) UiLayout.confirmationDialogScreen;
        for (int context = 0; context < 6; context++) {
            dialog.activate((byte) context);
            javax.microedition.lcdui.Graphics.resetRecording();
            dialog.render(graphics);
            OracleDump.value(out, "dialog." + context,
                    javax.microedition.lcdui.Graphics.recordedCalls());
            OracleDump.value(out, "dialog." + context + ".clip", clipState());
        }

        // PlayerNameScreen reuses that body and suppresses the question, then
        // draws the alphabet grid over the panel.
        PlayerNameScreen editor = (PlayerNameScreen)
                declaredField(Application.class, "playerNameScreen").get(Application.instance);
        editor.activate(ConfirmationContext.START_NEW_GAME);
        for (int nameLength = 0; nameLength <= 3; nameLength++) {
            for (int glyph = 0; glyph < 26; glyph += 7) {
                editor.nameLength = nameLength;
                for (int slot = 0; slot < nameLength; slot++) {
                    editor.nameBuffer[slot] = (byte) (slot + 1);
                }
                editor.selectedGlyphIndex = (byte) glyph;
                javax.microedition.lcdui.Graphics.resetRecording();
                editor.render(graphics);
                OracleDump.value(out, "playerName." + nameLength + "." + glyph,
                        javax.microedition.lcdui.Graphics.recordedCalls());
            }
        }
        OracleDump.value(out, "playerName.glyphRowStride", PlayerNameScreen.glyphRowStride);

        // InformationScreen: three wrapped pages plus the credits page, which
        // returns before the scrollbar.
        InformationScreen information = (InformationScreen) UiLayout.informationScreen;
        for (int context = 0; context < 4; context++) {
            information.activate((byte) context);
            for (int scroll = 0; scroll < 3; scroll++) {
                information.textTopY = FramedScreen.contentY - (scroll * 20);
                javax.microedition.lcdui.Graphics.resetRecording();
                String key = "information." + context + "." + scroll;
                try {
                    information.render(graphics);
                    OracleDump.value(out, key,
                            javax.microedition.lcdui.Graphics.recordedCalls());
                } catch (Throwable failure) {
                    OracleDump.value(out, key + ".throws", failure.getClass().getName());
                }
                OracleDump.value(out, key + ".wrappedLineCount", information.wrappedLineCount);
                OracleDump.value(out, key + ".contentTextId", information.contentTextId);
                OracleDump.value(out, key + ".clip", clipState());
            }
        }

        // ListMenuScreen: the settings, pause and journal lists, each in both
        // redraw modes and across every cursor frame.
        GameState.availableMapLocationCount = (byte) 3;
        GameState.availableMapLocationTextIds = new int[]{354, 355, 356};
        GameState.mapAvailable = false;
        ListMenuScreen list = (ListMenuScreen) UiLayout.listMenuScreen;
        for (int context = 1; context <= 3; context++) {
            for (int mode = 4; mode <= 5; mode++) {
                for (int frame = 0; frame <= 6; frame++) {
                    list.activate((byte) context);
                    list.redrawMode = (byte) mode;
                    setCursorFrame(list, frame);
                    javax.microedition.lcdui.Graphics.resetRecording();
                    list.render(graphics);
                    OracleDump.value(out, "list." + context + "." + mode + "." + frame,
                            javax.microedition.lcdui.Graphics.recordedCalls());
                    OracleDump.value(out, "list." + context + "." + mode + "." + frame + ".mode",
                            list.redrawMode);
                    OracleDump.value(out, "list." + context + "." + mode + "." + frame + ".clip",
                            clipState());
                }
            }
        }

        // Each concrete list object owns its own timer. Activating Settings
        // must not reset ListMenuScreen's cursor phase, and the frame-six
        // reset must be visible to a second render before the host does
        // anything. This catches a native adapter that collapses the three
        // private fields into one host timer plus reset latches.
        SettingsScreen settings = (SettingsScreen) UiLayout.settingsScreen;
        list.activate(ListMenuContext.SETTINGS);
        setCursorFrame(list, 2);
        settings.activate(ListMenuContext.SETTINGS);
        javax.microedition.lcdui.Graphics.resetRecording();
        list.render(graphics);
        OracleDump.value(out, "list.timerOwnership.listAfterSettingsActivate",
                javax.microedition.lcdui.Graphics.recordedCalls());
        javax.microedition.lcdui.Graphics.resetRecording();
        settings.render(graphics);
        OracleDump.value(out, "list.timerOwnership.settingsAfterActivate",
                javax.microedition.lcdui.Graphics.recordedCalls());

        list.activate(ListMenuContext.SETTINGS);
        setCursorFrame(list, CursorFrame.FRAME_LAST);
        javax.microedition.lcdui.Graphics.resetRecording();
        list.render(graphics);
        OracleDump.value(out, "list.timerReset.last",
                javax.microedition.lcdui.Graphics.recordedCalls());
        javax.microedition.lcdui.Graphics.resetRecording();
        list.render(graphics);
        OracleDump.value(out, "list.timerReset.next",
                javax.microedition.lcdui.Graphics.recordedCalls());

        // SettingsScreen adds the per-row on/off glyph, including the -1
        // sentinel that suppresses it.
        for (int sound = -1; sound <= 1; sound++) {
            for (int vibration = -1; vibration <= 1; vibration++) {
                settings.activate(ListMenuContext.SETTINGS);
                settings.settingValues[0] = (byte) sound;
                settings.settingValues[1] = (byte) vibration;
                setCursorFrame(settings, 0);
                javax.microedition.lcdui.Graphics.resetRecording();
                settings.render(graphics);
                OracleDump.value(out, "settings." + sound + "." + vibration,
                        javax.microedition.lcdui.Graphics.recordedCalls());
            }
        }

        // SaveSlotScreen replaces the row body with raw profile glyphs.
        Application.instance.appendPlayerNameRecord(new byte[]{1, 2, 3, 4}, (byte) 4);
        Application.instance.appendPlayerNameRecord(new byte[]{5, 6}, (byte) 2);
        SaveSlotScreen slots = (SaveSlotScreen) UiLayout.saveSlotScreen;
        for (int selected = 0; selected < 2; selected++) {
            slots.activate(ListMenuContext.SAVE_SLOTS);
            slots.selectedItemIndex = selected;
            setCursorFrame(slots, 0);
            javax.microedition.lcdui.Graphics.resetRecording();
            slots.render(graphics);
            OracleDump.value(out, "saveSlot." + selected,
                    javax.microedition.lcdui.Graphics.recordedCalls());
            OracleDump.value(out, "saveSlot." + selected + ".itemCount", slots.itemCount);
        }

        // ScrollableTextScreen with the header disabled -- `renderHeaderText`
        // cannot terminate for any other value, so -1 is the only safe one.
        ScrollableTextScreen text = new ScrollableTextScreen();
        text.initialize();
        text.setHeaderBounds(4, 100, 10);
        text.setContentBounds(4, 20, 90, 60);
        for (int bodyTextId : new int[]{-1, 30, 35, 100, 200}) {
            text.bodyTextId = bodyTextId;
            ScrollableTextScreen.resetAutoScroll();
            javax.microedition.lcdui.Graphics.resetRecording();
            text.render(graphics);
            String key = "scrollText." + bodyTextId;
            OracleDump.value(out, key, javax.microedition.lcdui.Graphics.recordedCalls());
            OracleDump.value(out, key + ".bodyTextHeight", text.bodyTextHeight);
            OracleDump.value(out, key + ".contentTopY", text.contentTopY);
            OracleDump.value(out, key + ".contentHeight", text.contentHeight);
            OracleDump.value(out, key + ".lineHeight", text.lineHeight);
            OracleDump.value(out, key + ".scrollOffset",
                    declaredField(ScrollableTextScreen.class, "scrollOffsetPixels").getInt(null));
        }

        // The auto-scroll arm, which a render issued immediately after a reset
        // never reaches: the elapsed time has to clear 3000 ms first. Backdating
        // the cycle start is the only way in, since the threshold is compared
        // against a real clock read.
        java.lang.reflect.Field cycleStart =
                declaredField(ScrollableTextScreen.class, "scrollCycleStartedAtMillis");
        for (int bodyTextId : new int[]{-1, 30, 35, 100, 200}) {
            text.bodyTextId = bodyTextId;
            ScrollableTextScreen.resetAutoScroll();
            cycleStart.setInt(null, (int) (System.currentTimeMillis() - 5000L));
            ScrollableTextScreen.lastAutoScrollElapsedMillis = 0;
            javax.microedition.lcdui.Graphics.resetRecording();
            text.render(graphics);
            String key = "scrollTextAged." + bodyTextId;
            OracleDump.value(out, key + ".scrollOffset",
                    declaredField(ScrollableTextScreen.class, "scrollOffsetPixels").getInt(null));
            OracleDump.value(out, key + ".bodyTextHeight", text.bodyTextHeight);
        }

        // InventoryController and its four live children.
        //
        // `initializeScreens` above ran `new InventoryController()`, whose
        // `initializeSharedWidgets` sized both carousels from the inventory
        // panel and built the description panel's attribute tables. The
        // renders below are the whole reachable body of the equipment,
        // character, transfer and trade screens.
        //
        // `Hud.graphics` is only reached by `drawHealthAndDamageOverlay`, and
        // that method returns immediately unless `hudFrameImage` is loaded, so
        // both are supplied here rather than calling `Hud.loadResources`.
        Hud.graphics = graphics;
        declaredField(Hud.class, "hudFrameImage")
                .set(null, javax.microedition.lcdui.Image.createImage(4, 4));
        InventoryController inventory = (InventoryController) UiLayout.inventoryController;
        OracleDump.value(out, "inventory.playerCarousel",
                carouselGeometry(inventory.playerItemsCarousel));
        OracleDump.value(out, "inventory.counterpartyCarousel",
                carouselGeometry(inventory.counterpartyItemsCarousel));
        OracleDump.value(out, "inventory.attributeLabels",
                inventory.itemDescriptionScreen.attributeLabels);
        OracleDump.value(out, "inventory.attributeSuffixes",
                inventory.itemDescriptionScreen.attributeSuffixes);
        for (short raw : new short[]{100, 101, 116, 126, 127}) {
            OracleDump.value(out, "inventory.descriptionTextId[" + raw + "]",
                    EquipmentScreen.itemDescriptionTextId(raw));
        }

        // `resetAutoScroll` is synchronous at each static call site. Observe
        // the three cross-object edges before any paint can conceal a delayed
        // implementation: ItemCarousel.activate, ItemCarousel.keyPressed and
        // ItemTransferScreen.switchActiveCarousel.
        java.lang.reflect.Field scrollOffset =
                declaredField(ScrollableTextScreen.class, "scrollOffsetPixels");
        java.lang.reflect.Field scrollStarted =
                declaredField(ScrollableTextScreen.class, "scrollCycleStartedAtMillis");
        scrollOffset.setInt(null, 777);
        scrollStarted.setInt(null, 0);
        ScrollableTextScreen.lastAutoScrollElapsedMillis = 888;
        inventory.activate(InventoryContext.EQUIPMENT);
        OracleDump.value(out, "inventory.autoScrollReset.activate",
                scrollOffset.getInt(null) + "/"
                        + ScrollableTextScreen.lastAutoScrollElapsedMillis + "/"
                        + (scrollStarted.getInt(null) != 0));

        scrollOffset.setInt(null, 777);
        scrollStarted.setInt(null, 0);
        ScrollableTextScreen.lastAutoScrollElapsedMillis = 888;
        inventory.keyPressed(ScreenAction.RIGHT);
        OracleDump.value(out, "inventory.autoScrollReset.key",
                scrollOffset.getInt(null) + "/"
                        + ScrollableTextScreen.lastAutoScrollElapsedMillis + "/"
                        + (scrollStarted.getInt(null) != 0));

        inventory.activate(InventoryContext.ITEM_TRANSFER);
        scrollOffset.setInt(null, 777);
        scrollStarted.setInt(null, 0);
        ScrollableTextScreen.lastAutoScrollElapsedMillis = 888;
        inventory.keyPressed(ScreenAction.UP);
        OracleDump.value(out, "inventory.autoScrollReset.switchPanel",
                scrollOffset.getInt(null) + "/"
                        + ScrollableTextScreen.lastAutoScrollElapsedMillis + "/"
                        + (scrollStarted.getInt(null) != 0));

        // The four otherwise-unrouted InventoryController slots still contain
        // real EmptySceneScreen instances. Force each slot through the same
        // activate -> controller render chain so an omitted placeholder body
        // cannot hide behind the fact that the retail menus never select it.
        for (int context : new int[]{0, 1, 2, 4}) {
            inventory.activate((byte) context);
            javax.microedition.lcdui.Graphics.resetRecording();
            inventory.render(graphics);
            OracleDump.value(out, "inventory.empty." + context,
                    javax.microedition.lcdui.Graphics.recordedCalls());
        }

        // One explicit state for every render below, assigned rather than
        // reached through `resetForNewGame`, so the two sides start from the
        // same values whatever ran before. The negative radiation defence is
        // deliberate: it selects `numberSpriteIds`' second digit set.
        GameState.inventoryItemIds = new short[]{116, 101, 110, 117, 120, -1, -1, -1};
        GameState.inventoryItemCount = (short) 5;
        GameState.equippedItemIdsBySlot = new short[]{117, 116, 110, 120, -1, -1, -1};
        GameState.currentCarryWeightTenths = (short) 123;
        GameState.maximumCarryWeightTenths = (short) 350;
        GameState.currentHealth = (short) 73;
        GameState.maximumHealth = (short) 100;
        GameState.playerLevel = (short) 4;
        GameState.attributeUpgradeCounts = new byte[]{1, 0, 2};
        GameState.weaponAccuracyPercent = (byte) 55;
        GameState.bulletDefensePercent = (byte) 12;
        GameState.radiationDefensePercent = (byte) -7;
        GameState.anomalyDefensePercent = (byte) 0;
        GameState.pickupItemIds = new short[]{102, 121};
        GameState.merchantItemIds = new short[]{103, 118, 125};

        for (short money : new short[]{0, 1234, -5}) {
            GameState.moneyBalance = money;
            for (int selected = 0; selected < 5; selected++) {
                inventory.activate(InventoryContext.EQUIPMENT);
                ItemCarousel.playerSelectedIndex = selected;
                String key = "inventory.equipment." + money + "." + selected;
                javax.microedition.lcdui.Graphics.resetRecording();
                try {
                    inventory.render(graphics);
                    OracleDump.value(out, key,
                            javax.microedition.lcdui.Graphics.recordedCalls());
                } catch (Throwable failure) {
                    OracleDump.value(out, key + ".throws", failure.getClass().getName());
                }
                OracleDump.value(out, key + ".carousel",
                        carouselState(inventory.playerItemsCarousel));
            }
        }
        GameState.moneyBalance = (short) 1234;

        CharacterScreen character =
                (CharacterScreen) inventory.screensByContext[InventoryContext.CHARACTER];
        for (int level : new int[]{1, 4, 10}) {
            GameState.playerLevel = (short) level;
            for (int row = 0; row < 3; row++) {
                inventory.activate(InventoryContext.CHARACTER);
                character.selectedAttributeIndex = (byte) row;
                String key = "inventory.character." + level + "." + row;
                javax.microedition.lcdui.Graphics.resetRecording();
                try {
                    inventory.render(graphics);
                    OracleDump.value(out, key,
                            javax.microedition.lcdui.Graphics.recordedCalls());
                } catch (Throwable failure) {
                    OracleDump.value(out, key + ".throws", failure.getClass().getName());
                }
            }
        }
        GameState.playerLevel = (short) 4;
        java.lang.reflect.Method allocation =
                CharacterScreen.class.getDeclaredMethod("attributeAllocationSummary");
        allocation.setAccessible(true);
        OracleDump.value(out, "inventory.allocationSummary", allocation.invoke(null));
        java.lang.reflect.Method statValues =
                CharacterScreen.class.getDeclaredMethod("characterStatValues");
        statValues.setAccessible(true);
        OracleDump.value(out, "inventory.statValues", statValues.invoke(null));

        ItemTransferScreen transfer =
                (ItemTransferScreen) inventory.screensByContext[InventoryContext.ITEM_TRANSFER];
        TradeScreen trade =
                (TradeScreen) inventory.screensByContext[InventoryContext.TRADE];
        for (int panel = 0; panel < 2; panel++) {
            for (int cursor = 0; cursor < 2; cursor++) {
                inventory.activate(InventoryContext.ITEM_TRANSFER);
                transfer.activePanel = panel == 0
                        ? inventory.playerItemsCarousel
                        : inventory.counterpartyItemsCarousel;
                ItemCarousel.playerSelectedIndex = cursor;
                ItemCarousel.counterpartySelectedIndex = cursor;
                String key = "inventory.transfer." + panel + "." + cursor;
                javax.microedition.lcdui.Graphics.resetRecording();
                try {
                    inventory.render(graphics);
                    OracleDump.value(out, key,
                            javax.microedition.lcdui.Graphics.recordedCalls());
                } catch (Throwable failure) {
                    OracleDump.value(out, key + ".throws", failure.getClass().getName());
                }
                OracleDump.value(out, key + ".counterparty",
                        carouselState(inventory.counterpartyItemsCarousel));

                inventory.activate(InventoryContext.TRADE);
                trade.activePanel = panel == 0
                        ? inventory.playerItemsCarousel
                        : inventory.counterpartyItemsCarousel;
                ItemCarousel.playerSelectedIndex = cursor;
                ItemCarousel.counterpartySelectedIndex = cursor;
                key = "inventory.trade." + panel + "." + cursor;
                javax.microedition.lcdui.Graphics.resetRecording();
                try {
                    inventory.render(graphics);
                    OracleDump.value(out, key,
                            javax.microedition.lcdui.Graphics.recordedCalls());
                } catch (Throwable failure) {
                    OracleDump.value(out, key + ".throws", failure.getClass().getName());
                }
                OracleDump.value(out, key + ".counterparty",
                        carouselState(inventory.counterpartyItemsCarousel));
            }
        }

        // The description panel's bounds after each activation, which is the
        // only place the three panels' differing part indices show up.
        for (byte context : new byte[]{InventoryContext.EQUIPMENT,
                InventoryContext.ITEM_TRANSFER, InventoryContext.TRADE}) {
            inventory.activate(context);
            OracleDump.value(out, "inventory.descriptionBounds." + context,
                    inventory.itemDescriptionScreen.headerLeftX + "/"
                            + inventory.itemDescriptionScreen.headerRightX + "/"
                            + inventory.itemDescriptionScreen.headerTopY + "/"
                            + inventory.itemDescriptionScreen.contentLeftX + "/"
                            + inventory.itemDescriptionScreen.contentTopY + "/"
                            + inventory.itemDescriptionScreen.contentWidth + "/"
                            + inventory.itemDescriptionScreen.contentHeight + "/"
                            + inventory.itemDescriptionScreen.contentBottomY);
        }

        // LoadingScreen last: its text mode runs the transition, which routes
        // through `showScreen` and changes what every other screen holds.
        LoadingScreen loading =
                new LoadingScreen(javax.microedition.lcdui.Image.createImage(4, 4));
        loading.activate(LoadingContext.STARTUP_SPLASH);
        javax.microedition.lcdui.Graphics.resetRecording();
        loading.render(graphics);
        OracleDump.value(out, "loading.splash",
                javax.microedition.lcdui.Graphics.recordedCalls());
        OracleDump.value(out, "loading.splash.paintCount", loading.startupPaintCount);
        IntervalTimer minimumSplashTimer = (IntervalTimer) declaredField(
                LoadingScreen.class, "minimumSplashDeadlineTimer").get(loading);
        OracleDump.value(out, "loading.splash.minimumMillis", declaredField(
                IntervalTimer.class, "intervalMillis").getLong(minimumSplashTimer));
        for (int context : new int[]{1, 2, 7, 8}) {
            LoadingScreen interstitial =
                    new LoadingScreen(javax.microedition.lcdui.Image.createImage(4, 4));
            interstitial.activate((byte) context);
            javax.microedition.lcdui.Graphics.resetRecording();
            interstitial.render(graphics);
            OracleDump.value(out, "loading.text." + context,
                    javax.microedition.lcdui.Graphics.recordedCalls());
        }
    }

    /** AudioManager through the GameCanvas constructor and recording MMAPI stubs. */
    private static void scenarioAudioManager(PrintStream out) throws Exception {
        javax.microedition.media.Manager.resetRecording();
        new Application();
        OracleDump.value(out, "audio.init",
                javax.microedition.media.Manager.recordedCalls());
        java.lang.reflect.Field active = declaredField(AudioManager.class, "activePlayerIndex");
        OracleDump.value(out, "audio.afterInit.active", active.getInt(null));

        javax.microedition.media.Manager.clearRecording();
        World.thirdPersonTransitionActive = false;
        World.enemyDamageWindowActive = false;
        AudioManager.play(SoundId.PISTOL_FIRE);
        OracleDump.value(out, "audio.pistol",
                javax.microedition.media.Manager.recordedCalls());
        OracleDump.value(out, "audio.afterPistol.active", active.getInt(null));

        javax.microedition.media.Manager.clearRecording();
        World.thirdPersonTransitionActive = true;
        AudioManager.play(SoundId.FOOTSTEP);
        OracleDump.value(out, "audio.duckedFootstep",
                javax.microedition.media.Manager.recordedCalls());
        OracleDump.value(out, "audio.afterFootstep.active", active.getInt(null));

        javax.microedition.media.Manager.clearRecording();
        World.thirdPersonTransitionActive = false;
        World.enemyDamageWindowActive = true;
        AudioManager.play(SoundId.MENU_MUSIC);
        OracleDump.value(out, "audio.damageDuckedMenu",
                javax.microedition.media.Manager.recordedCalls());

        javax.microedition.media.Manager.clearRecording();
        World.enemyDamageWindowActive = false;
        AudioManager.play(99);
        OracleDump.value(out, "audio.invalid",
                javax.microedition.media.Manager.recordedCalls());
        OracleDump.value(out, "audio.afterInvalid.active", active.getInt(null));

        javax.microedition.media.Manager.clearRecording();
        AudioManager.soundEnabled = false;
        AudioManager.play(SoundId.RIFLE_FIRE);
        OracleDump.value(out, "audio.disabled",
                javax.microedition.media.Manager.recordedCalls());
        OracleDump.value(out, "audio.afterDisabled.active", active.getInt(null));
    }

    public static void main(String[] arguments) throws Exception {
        String scenario = arguments.length > 0 ? arguments[0] : "data-pack";
        PrintStream out = System.out;
        out.println("# scenario=" + scenario);
        switch (scenario) {
            case "audio-manager":
                scenarioAudioManager(out);
                break;
            case "data-pack":
                scenarioDataPack(out);
                break;
            case "game-level-parse":
                scenarioGameLevelParse(out);
                break;
            case "world-updates":
                scenarioWorldUpdates(out);
                break;
            case "packed-png":
                scenarioPackedPng(out);
                break;
            case "screen-state":
                scenarioScreenState(out);
                break;
            case "debug-screen":
                scenarioDebugScreen(out);
                break;
            case "dialogue-render":
                scenarioDialogueRender(out);
                break;
            case "text-wrap":
                scenarioTextWrap(out);
                break;
            case "world-mode":
                scenarioWorldMode(out);
                break;
            case "level-load":
                scenarioLevelLoad(out);
                break;
            case "ending-cutscene":
                scenarioEndingCutscene(out);
                break;
            case "enemy-combat-frames":
                scenarioEnemyCombatFrames(out);
                break;
            case "progression":
                scenarioProgression(out);
                break;
            case "frame-trace":
                scenarioFrameTrace(out);
                break;
            case "gameplay-input":
                scenarioGameplayInput(out);
                break;
            case "screen-routing":
                scenarioScreenRouting(out);
                break;
            case "screen-router":
                scenarioScreenRouter(out);
                break;
            case "framed-render":
                scenarioFramedRender(out);
                break;
            case "main-menu-render":
                scenarioMainMenuRender(out);
                break;
            case "hud-render":
                scenarioHudRender(out);
                break;
            case "world-camera":
                scenarioWorldCamera(out);
                break;
            case "dialogue-advance":
                scenarioDialogueAdvance(out);
                break;
            case "combat-rolls":
                scenarioCombatRolls(out);
                break;
            case "new-game":
                scenarioNewGame(out);
                break;
            case "item-rules":
                scenarioItemRules(out);
                break;
            case "text-render":
                scenarioTextRender(out);
                break;
            case "save-round-trip":
                scenarioSaveRoundTrip(out);
                break;
            case "level-parse":
                scenarioLevelParse(out);
                break;
            case "text-layout":
                scenarioTextLayout(out);
                break;
            case "platform-util":
                scenarioPlatformUtil(out);
                break;
            default:
                throw new IllegalArgumentException("unknown scenario: " + scenario);
        }
    }
}
