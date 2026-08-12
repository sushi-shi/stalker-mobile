package defpackage;

/** Serialized object-loader kinds from the shared {@code /objects} registry. */
public enum ObjectRegistryType {
    UNUSED(-1),
    Z1_MESH(0),
    SCALED_SPRITE(1),
    M3G_LIGHT(2),
    M3G_MESH(3),
    CHARACTER(4),
    UNKNOWN(-128);

    private final byte serializedCode;

    ObjectRegistryType(int serializedCode) {
        this.serializedCode = (byte) serializedCode;
    }

    /**
     * Serialized code of {@link #CHARACTER}, exposed as a compile-time constant
     * so recovered comparisons keep their original single-instruction form.
     */
    public static final byte CHARACTER_CODE = 4;

    public byte serializedCode() {
        return serializedCode;
    }

    public static ObjectRegistryType fromSerializedCode(byte serializedCode) {
        for (int index = 0; index < values().length; index++) {
            if (values()[index] != UNKNOWN
                    && values()[index].serializedCode == serializedCode) {
                return values()[index];
            }
        }
        return UNKNOWN;
    }
}
