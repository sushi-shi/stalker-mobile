package defpackage;

/** Placement-array role passed to the original three-byte object loader. */
public enum RuntimeObjectRole {
    NONE(0),
    SCENERY(1),
    ORIENTED_PROP(2),
    LIGHT(3),
    ENEMY_TEMPLATE(4),
    INTERACTIVE(100),
    UNKNOWN(-128);

    private final byte serializedCode;

    RuntimeObjectRole(int serializedCode) {
        this.serializedCode = (byte) serializedCode;
    }

    public byte serializedCode() {
        return serializedCode;
    }

    public static RuntimeObjectRole fromSerializedCode(byte serializedCode) {
        for (int index = 0; index < values().length; index++) {
            if (values()[index] != UNKNOWN
                    && values()[index].serializedCode == serializedCode) {
                return values()[index];
            }
        }
        return UNKNOWN;
    }
}
