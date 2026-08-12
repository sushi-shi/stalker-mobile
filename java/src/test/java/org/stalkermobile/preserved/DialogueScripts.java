package org.stalkermobile.preserved;

/**
 * Immutable dialogue graphs shared by all 29 M3G/Mascot builds.
 *
 * <p>Generated from the completely named N70 evidence tree. The original
 * static initializer has one normalized shape across the entire rich-build
 * corpus; generated values are checked against every original class.</p>
 */
public final class DialogueScripts {
    public static final class Phase {
        private final byte[] choiceLayout;
        private final short[] textIds;

        private Phase(byte[] choiceLayout, short[] textIds) {
            this.choiceLayout = choiceLayout;
            this.textIds = textIds;
        }

        public byte[] choiceLayout() { return choiceLayout; }
        public short[] textIds() { return textIds; }
    }

    public static final class Script {
        private final short speakerId;
        private final String speakerName;
        private final Phase[] phases;

        private Script(int speakerId, String speakerName, Phase[] phases) {
            this.speakerId = (short) speakerId;
            this.speakerName = speakerName;
            this.phases = phases;
        }

        public short speakerId() { return speakerId; }
        public String speakerName() { return speakerName; }
        public int phaseCount() { return phases.length; }
        public Phase phase(int index) { return phases[index]; }
    }

    private static Phase phase(byte[] layout, short[] textIds) {
        return new Phase(layout, textIds);
    }

    private static Script script(int id, String name, Phase[] phases) {
        return new Script(id, name, phases);
    }

    private static final Script[] BY_SPEAKER_ID = new Script[22];

    public static final Script WONK = script(
        4, "wonk", new Phase[]{
            phase(new byte[]{1, 1, 1, 1}, new short[]{144, 145, 146, 147, 148, 149, 150, 151, 152}),
        }
    );

    public static final Script FENCE = script(
        5, "fence", new Phase[]{
            phase(new byte[]{1, 1, 2, 1, 1}, new short[]{135, 136, 137, 138, 139, 140, 141, 142}),
            phase(new byte[0], new short[]{143}),
        }
    );

    public static final Script RUSTY = script(
        6, "rusty", new Phase[]{
            phase(new byte[]{1, 1, 1, 3, 1, 1, 1}, new short[]{78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 90}),
            phase(new byte[]{2, 3, 1, 1, 1, 1}, new short[]{91, 92, 93, 94, 95, 96, 97, 98, 99, 100, 101}),
            phase(new byte[0], new short[]{102}),
            phase(new byte[]{1, 1, 3, 2, 1, 1, 1, 1}, new short[]{103, 104, 105, 106, 107, 108, 109, 110, -1, 111, -1, 112, 113, 114, 115}),
            phase(new byte[0], new short[]{116}),
            phase(new byte[]{2, 1, 2, 1, 1}, new short[]{117, 118, 119, 120, 121, 122, 123, 124, 125}),
            phase(new byte[0], new short[]{126}),
        }
    );

    public static final Script GALOSH = script(
        7, "galosh", new Phase[]{
            phase(new byte[]{5, 1, 1, 1, 1, 1}, new short[]{127, 128, 129, 130, 131, 132, 133, 134, 153, 154}),
            phase(new byte[]{1}, new short[]{155, 156, 157}),
        }
    );

    public static final Script MOLE = script(
        8, "mole", new Phase[]{
            phase(new byte[]{3, 4, 1, 1, 1, 1, 1, 1}, new short[]{169, 170, 171, 172, 173, 174, 175, 176, 177, 178, -1, 179, 180, 181}),
        }
    );

    public static final Script PARENT = script(
        9, "parent", new Phase[]{
            phase(new byte[]{1, 1, 3, 1, 1, 1}, new short[]{193, 194, 195, 196, 197, 198, 199, 200, 201, 202, 203}),
            phase(new byte[]{2, 1, 1}, new short[]{204, 205, 206, 207}),
            phase(new byte[]{3, 1, 1, 1}, new short[]{208, 209, 210, 211, 212, 394}),
            phase(new byte[0], new short[]{213}),
            phase(new byte[]{1, 1}, new short[]{214, 215, 216, 217}),
        }
    );

    public static final Script MUZZLE = script(
        10, "muzzle", new Phase[]{
            phase(new byte[]{3, 1, 1, 1}, new short[]{182, 183, 184, 185, 186, 187}),
            phase(new byte[]{1}, new short[]{188, 189, 190}),
            phase(new byte[0], new short[]{191}),
            phase(new byte[0], new short[]{192}),
        }
    );

    public static final Script GUTALIN = script(
        11, "gutalin", new Phase[]{
            phase(new byte[]{2, 1, 1}, new short[]{228, 229, 230, 231, 232}),
            phase(new byte[0], new short[]{233}),
        }
    );

    public static final Script HOSE = script(
        12, "hose", new Phase[]{
            phase(new byte[]{1, 2, 1, 1}, new short[]{249, 250, 251, 252, 253, 254, 255}),
            phase(new byte[]{1}, new short[]{256, 257}),
            phase(new byte[]{1}, new short[]{258, 259, 260}),
        }
    );

    public static final Script BELOMOR = script(
        13, "belomor", new Phase[]{
            phase(new byte[]{1, 1, 1, 2, 1, 1}, new short[]{234, 235, 236, 237, 238, 239, 240, 241, -1, 242, -1}),
            phase(new byte[0], new short[]{248}),
            phase(new byte[]{1, 1}, new short[]{243, 244, 245, 246}),
            phase(new byte[0], new short[]{247}),
        }
    );

    public static final Script KAINAZOVSKIY = script(
        14, "kainazovskiy", new Phase[]{
            phase(new byte[]{1, 2, 1, 1, 1, 1, 1}, new short[]{261, 262, 263, 264, -1, 265, 266, 267, 268, 269, 270, 271}),
            phase(new byte[]{1, 1}, new short[]{272, 273, 274, 275}),
            phase(new byte[]{1}, new short[]{289, 290}),
        }
    );

    public static final Script COWARD = script(
        15, "coward", new Phase[]{
            phase(new byte[]{1, 1}, new short[]{165, 166, 167, 168}),
        }
    );

    public static final Script WHISTLER = script(
        16, "whistler", new Phase[]{
            phase(new byte[]{1, 2, 1, 1}, new short[]{158, 159, 160, 161, 162, 163, 164}),
        }
    );

    public static final Script MANIKOVSKIY = script(
        17, "manikovskiy", new Phase[]{
            phase(new byte[]{2, 1, 1}, new short[]{224, 225, -1, 226, 227}),
        }
    );

    public static final Script CAP = script(
        18, "cap", new Phase[]{
            phase(new byte[]{1, 1, 1}, new short[]{218, 219, 220, 221, 222, 223}),
        }
    );

    public static final Script KOBOLD = script(
        19, "kobold", new Phase[]{
            phase(new byte[]{1, 1}, new short[]{276, 277, 278, 279}),
            phase(new byte[]{1, 1, 1, 1}, new short[]{280, 281, 282, 283, 284, 285, 286, 287}),
            phase(new byte[0], new short[]{288}),
        }
    );

    public static final Script GHOST = script(
        20, "ghost", new Phase[]{
            phase(new byte[]{1, 1, 1, 1, 1}, new short[]{291, 292, 293, 294, 295, 296, 297, 298, 299, 300}),
        }
    );

    public static final Script RADIO = script(
        21, "radio", new Phase[]{
            phase(new byte[]{1}, new short[]{301, 302, 303}),
            phase(new byte[]{1, 1}, new short[]{304, 305, 306, 307, 308}),
        }
    );

    static {
        BY_SPEAKER_ID[4] = WONK;
        BY_SPEAKER_ID[5] = FENCE;
        BY_SPEAKER_ID[6] = RUSTY;
        BY_SPEAKER_ID[7] = GALOSH;
        BY_SPEAKER_ID[8] = MOLE;
        BY_SPEAKER_ID[9] = PARENT;
        BY_SPEAKER_ID[10] = MUZZLE;
        BY_SPEAKER_ID[11] = GUTALIN;
        BY_SPEAKER_ID[12] = HOSE;
        BY_SPEAKER_ID[13] = BELOMOR;
        BY_SPEAKER_ID[14] = KAINAZOVSKIY;
        BY_SPEAKER_ID[15] = COWARD;
        BY_SPEAKER_ID[16] = WHISTLER;
        BY_SPEAKER_ID[17] = MANIKOVSKIY;
        BY_SPEAKER_ID[18] = CAP;
        BY_SPEAKER_ID[19] = KOBOLD;
        BY_SPEAKER_ID[20] = GHOST;
        BY_SPEAKER_ID[21] = RADIO;
    }

    private DialogueScripts() { }

    public static Script forSpeakerId(short speakerId) {
        if (speakerId < 0 || speakerId >= BY_SPEAKER_ID.length) {
            return null;
        }
        return BY_SPEAKER_ID[speakerId];
    }
}
