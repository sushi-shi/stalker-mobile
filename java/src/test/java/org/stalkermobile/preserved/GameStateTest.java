package org.stalkermobile.preserved;

import java.lang.reflect.Field;
import java.lang.reflect.Method;

/** Dependency-free regression test for reviewed M3G/Mascot item rules. */
public final class GameStateTest {
    private static final short[] WEIGHTS = {
        5, 10, 3, 4, 12, 3, 3, 4, 3, 30, 45, 70, 50,
        110, 80, 10, 36, 25, 50, 5, 5, 5, 5, 0, 5, 5
    };
    private static final short[] PRICES = {
        100, 250, 250, 50, 350, 0, 60, 50, 140, 200, 400, 850, 3000,
        1200, 4000, 0, 1500, 1000, 2000, 400, 500, 750, 450, 600, 800, 500
    };
    private static final String[][] DIALOGUE_LAYOUT_FIELDS = {
        {"m"}, {"k", "l"}, {"b", "c", "d", "e", "f", "g", "h"},
        {"i", "j"}, {"p"}, {"u", "v", "w", "x", "y"},
        {"q", "r", "s", "t"}, {"B", "C"}, {"H", "I", "J"},
        {"D", "E", "F", "G"}, {"K", "L", "M"}, {"o"}, {"n"},
        {"A"}, {"z"}, {"N", "O", "P"}, {"Q"}, {"R", "S"}
    };
    private static final String[][] DIALOGUE_TEXT_FIELDS = {
        {"u"}, {"s", "t"}, {"j", "k", "l", "m", "n", "o", "p"},
        {"q", "r"}, {"x"}, {"C", "D", "E", "F", "G"},
        {"y", "z", "A", "B"}, {"J", "K"}, {"P", "Q", "R"},
        {"L", "M", "N", "O"}, {"S", "T", "U"}, {"w"}, {"v"},
        {"I"}, {"H"}, {"V", "W", "X"}, {"Y"}, {"Z", "aa"}
    };

    private GameStateTest() {
    }

    public static void main(String[] arguments) throws Exception {
        ItemType[] itemTypes = ItemType.values();
        require(itemTypes.length == WEIGHTS.length, "item enum length", (short) -1);
        for (int index = 0; index < itemTypes.length; index++) {
            ItemType itemType = itemTypes[index];
            short rawItemType = (short) (101 + index);
            require(itemType.rawId() == rawItemType, "raw item ID", rawItemType);
            require(
                ItemType.fromRawIdOrNull(rawItemType) == itemType,
                "raw item lookup",
                rawItemType
            );
            require(GameState.itemWeightTenths(itemType) == WEIGHTS[index], "weight", rawItemType);
            require(GameState.itemPrice(itemType) == PRICES[index], "price", rawItemType);
            require(GameState.itemWeightTenths(rawItemType) == WEIGHTS[index], "raw weight", rawItemType);
            require(GameState.itemPrice(rawItemType) == PRICES[index], "raw price", rawItemType);
        }
        require(ItemType.fromRawIdOrNull((short) 100) == null, "unknown item ID", (short) 100);
        require(GameState.itemWeightTenths((short) 100) == 0, "unknown weight", (short) 100);
        require(GameState.itemPrice((short) 127) == 0, "unknown price", (short) 127);
        verifyArmorStats();
        verifyBalanceProfiles();
        verifyDialogueScripts();
        if (arguments.length != 0 && arguments[0].equals("compare-original")) {
            compareWithOriginalBytecode();
        } else if (
            arguments.length != 0 && arguments[0].equals("compare-original-armor")
        ) {
            compareOriginalArmorStats(Class.forName("g"));
        } else if (
            arguments.length == 2 && arguments[0].equals("compare-original-balance")
        ) {
            compareOriginalWeights(balanceProfile(arguments[1]));
        }
    }

    private static BalanceProfile balanceProfile(String id) {
        return BalanceProfile.fromId(id);
    }

    private static void compareOriginalWeights(BalanceProfile profile) throws Exception {
        Method originalWeight = Class.forName("g").getMethod("a", Short.TYPE);
        for (ItemType itemType : ItemType.values()) {
            short originalValue = ((Short) originalWeight.invoke(
                null,
                itemType.rawId()
            )).shortValue();
            require(
                GameState.itemWeightTenths(itemType, profile) == originalValue,
                "profile/original weight " + profile.id(),
                itemType.rawId()
            );
        }
        compareOriginalDialogue(Class.forName("g"));
    }

    private static void verifyDialogueScripts() {
        int phaseCount = 0;
        for (short speakerId = 4; speakerId <= 21; speakerId++) {
            DialogueScripts.Script script = DialogueScripts.forSpeakerId(speakerId);
            require(script != null, "dialogue script", speakerId);
            require(script.speakerId() == speakerId, "dialogue speaker ID", speakerId);
            require(
                script.phaseCount() == DIALOGUE_LAYOUT_FIELDS[speakerId - 4].length,
                "dialogue phase count",
                speakerId
            );
            phaseCount += script.phaseCount();
        }
        require(phaseCount == 44, "dialogue corpus phase count", (short) -1);
        require(DialogueScripts.forSpeakerId((short) 3) == null, "unknown speaker", (short) 3);
    }

    private static void compareOriginalDialogue(Class<?> original) throws Exception {
        for (short speakerId = 4; speakerId <= 21; speakerId++) {
            DialogueScripts.Script script = DialogueScripts.forSpeakerId(speakerId);
            String[] layoutFields = DIALOGUE_LAYOUT_FIELDS[speakerId - 4];
            String[] textFields = DIALOGUE_TEXT_FIELDS[speakerId - 4];
            for (int phase = 0; phase < layoutFields.length; phase++) {
                byte[] originalLayout = (byte[]) findPublicField(
                    original,
                    layoutFields[phase],
                    byte[].class
                ).get(null);
                short[] originalTexts = (short[]) findPublicField(
                    original,
                    textFields[phase],
                    short[].class
                ).get(null);
                DialogueScripts.Phase named = script.phase(phase);
                require(
                    equal(originalLayout, named.choiceLayout()),
                    "original dialogue layout phase " + phase,
                    speakerId
                );
                require(
                    equal(originalTexts, named.textIds()),
                    "original dialogue text phase " + phase,
                    speakerId
                );
            }
        }
    }

    private static boolean equal(byte[] left, byte[] right) {
        if (left.length != right.length) {
            return false;
        }
        for (int index = 0; index < left.length; index++) {
            if (left[index] != right[index]) {
                return false;
            }
        }
        return true;
    }

    private static boolean equal(short[] left, short[] right) {
        if (left.length != right.length) {
            return false;
        }
        for (int index = 0; index < left.length; index++) {
            if (left[index] != right[index]) {
                return false;
            }
        }
        return true;
    }

    private static void verifyBalanceProfiles() {
        require(
            GameState.itemWeightTenths(
                ItemType.SEVA_FLAK_JACKET,
                BalanceProfile.M3G
            ) == 50,
            "M3G item 113 weight",
            (short) 113
        );
        require(
            GameState.itemWeightTenths(
                ItemType.SEVA_FLAK_JACKET,
                BalanceProfile.M3G_CZECH_N70
            ) == 110,
            "Czech N70 item 113 weight",
            (short) 113
        );
        require(
            GameState.itemWeightTenths(
                ItemType.STALKER_OVERALLS,
                BalanceProfile.M3G_CZECH_N70
            ) == 50,
            "Czech N70 item 114 weight",
            (short) 114
        );
        require(BalanceProfile.M3G.hostileDamage(0) == 3, "M3G hostile damage", (short) 0);
        require(BalanceProfile.MASCOT.hostileDamage(0) == 5, "Mascot hostile damage", (short) 0);
        require(BalanceProfile.M3G.pistolAccuracyPercent() == 60, "M3G pistol accuracy", (short) 0);
        require(BalanceProfile.MASCOT.pistolAccuracyPercent() == 30, "Mascot pistol accuracy", (short) 0);
        require(BalanceProfile.M3G.enemyExperience(12) == 16, "M3G enemy XP", (short) 12);
        require(BalanceProfile.MASCOT.enemyExperience(12) == 24, "Mascot enemy XP", (short) 12);
    }

    private static void verifyArmorStats() {
        ItemType[] armors = {
            ItemType.LEATHER_JACKET,
            ItemType.CHAIN_ARMOR_JACKET,
            ItemType.MERCENARY_OVERALLS,
            ItemType.SEVA_FLAK_JACKET,
            ItemType.STALKER_OVERALLS,
            ItemType.ECOLOGIST_SSP_99
        };
        short[][] expected = {
            {10, 0, 10, 200},
            {15, 0, 0, 400},
            {25, 5, 5, 850},
            {45, 20, 30, 3000},
            {30, 15, 20, 1200},
            {20, 80, 90, 4000}
        };
        for (int index = 0; index < armors.length; index++) {
            GameState.ArmorStats stats = GameState.armorStats(armors[index]);
            require(stats != null, "armor stats", armors[index].rawId());
            require(
                stats.bulletDefensePercent() == expected[index][0],
                "bullet defense",
                armors[index].rawId()
            );
            require(
                stats.radiationDefensePercent() == expected[index][1],
                "radiation defense",
                armors[index].rawId()
            );
            require(
                stats.anomalyDefensePercent() == expected[index][2],
                "anomaly defense",
                armors[index].rawId()
            );
            require(stats.price() == expected[index][3], "armor price", armors[index].rawId());
        }
        require(GameState.armorStats(ItemType.AK_47) == null, "non-armor stats", (short) 117);
    }

    /** Compares the named methods to the original default-package g class on the classpath. */
    private static void compareWithOriginalBytecode() throws Exception {
        Class<?> original = Class.forName("g");
        Method originalWeight = original.getMethod("a", Short.TYPE);
        Method originalPrice = original.getMethod("b", Short.TYPE);
        for (short itemType = 100; itemType <= 127; itemType++) {
            short originalWeightValue = ((Short) originalWeight.invoke(null, itemType)).shortValue();
            short originalPriceValue = ((Short) originalPrice.invoke(null, itemType)).shortValue();
            require(
                GameState.itemWeightTenths(itemType) == originalWeightValue,
                "original-bytecode weight",
                itemType
            );
            require(
                GameState.itemPrice(itemType) == originalPriceValue,
                "original-bytecode price",
                itemType
            );
        }
        compareOriginalArmorStats(original);
    }

    private static void compareOriginalArmorStats(Class<?> original) throws Exception {
        String[] fieldNames = {"a", "b", "c", "d", "e", "f"};
        ItemType[] armors = {
            ItemType.LEATHER_JACKET,
            ItemType.CHAIN_ARMOR_JACKET,
            ItemType.MERCENARY_OVERALLS,
            ItemType.SEVA_FLAK_JACKET,
            ItemType.STALKER_OVERALLS,
            ItemType.ECOLOGIST_SSP_99
        };
        for (int index = 0; index < armors.length; index++) {
            Field originalField = findPublicField(
                original,
                fieldNames[index],
                short[].class
            );
            short[] originalStats = (short[]) originalField.get(null);
            GameState.ArmorStats namedStats = GameState.armorStats(armors[index]);
            require(originalStats.length == 4, "original armor slot count", armors[index].rawId());
            require(
                namedStats.bulletDefensePercent() == originalStats[0],
                "original bullet defense",
                armors[index].rawId()
            );
            require(
                namedStats.radiationDefensePercent() == originalStats[1],
                "original radiation defense",
                armors[index].rawId()
            );
            require(
                namedStats.anomalyDefensePercent() == originalStats[2],
                "original anomaly defense",
                armors[index].rawId()
            );
            require(
                namedStats.price() == originalStats[3],
                "original armor price",
                armors[index].rawId()
            );
        }
    }

    // Obfuscated class files legally reuse a field name with different JVM
    // descriptors, which Java source cannot express and getField(name) cannot
    // disambiguate. This mirrors symbols.toml's name-plus-descriptor identity.
    private static Field findPublicField(Class<?> owner, String name, Class<?> type) {
        for (Field field : owner.getFields()) {
            if (field.getName().equals(name) && field.getType() == type) {
                return field;
            }
        }
        throw new AssertionError("missing original field " + name + " " + type.getName());
    }

    private static void require(boolean condition, String rule, short itemType) {
        if (!condition) {
            throw new AssertionError(rule + " mismatch for item " + itemType);
        }
    }
}
