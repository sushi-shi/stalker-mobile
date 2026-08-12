package defpackage;

import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.util.Random;
import javax.microedition.lcdui.Image;

/* JADX INFO: renamed from: e */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:e.class */
public final class PlatformUtil {
    public static float[] sineAnglesDegrees = {0.0f, 0.001f, 0.0025f, 0.005f, 0.0075f, 0.01f, 0.0125f, 0.015f, 0.0175f, 0.02f, 0.025f, 0.05f, 0.075f, 0.1f, 0.25f, 0.5f, 0.75f, 1.0f, 1.25f, 1.5f, 1.75f, 2.0f, 2.25f, 2.5f, 2.75f, 3.0f, 3.25f, 3.5f, 3.75f, 4.0f, 4.25f, 4.5f, 5.0f, 5.5f, 6.0f, 6.5f, 7.0f, 7.5f, 8.0f, 8.5f, 9.0f, 9.5f, 10.0f, 11.0f, 12.0f, 13.0f, 14.0f, 15.0f, 16.0f, 17.0f, 18.0f, 19.0f, 20.0f, 21.0f, 22.0f, 23.0f, 24.0f, 25.0f, 26.0f, 27.0f, 28.0f, 29.0f, 30.0f, 31.0f, 32.0f, 33.0f, 34.0f, 35.0f, 36.0f, 37.0f, 38.0f, 39.0f, 40.0f, 41.0f, 42.0f, 43.0f, 44.0f, 45.0f, 46.0f, 47.0f, 48.0f, 49.0f, 50.0f, 51.0f, 52.0f, 53.0f, 54.0f, 55.0f, 56.0f, 57.0f, 58.0f, 59.0f, 60.0f, 61.0f, 62.0f, 63.0f, 64.0f, 65.0f, 66.0f, 67.0f, 68.0f, 69.0f, 70.0f, 71.0f, 72.0f, 73.0f, 74.0f, 75.0f, 76.0f, 77.0f, 78.0f, 79.0f, 80.0f, 81.0f, 81.25f, 81.5f, 81.75f, 82.0f, 82.25f, 82.5f, 82.75f, 83.0f, 83.25f, 83.5f, 83.75f, 84.0f, 84.25f, 84.5f, 84.75f, 85.0f, 85.25f, 85.5f, 85.75f, 86.0f, 86.25f, 86.5f, 86.75f, 87.0f, 87.25f, 87.5f, 87.75f, 89.0f, 89.25f, 89.5f, 89.75f};
    public static float[] sineValues = {0.0f, 1.7E-5f, 4.4E-5f, 8.7E-5f, 1.3E-4f, 1.7E-4f, 2.18E-4f, 2.61E-4f, 3.05E-4f, 3.49E-4f, 4.3E-4f, 8.7E-4f, 0.0013f, 0.0017f, 0.0043f, 0.0087f, 0.013f, 0.017f, 0.022f, 0.026f, 0.03f, 0.035f, 0.039f, 0.043f, 0.048f, 0.052f, 0.057f, 0.061f, 0.065f, 0.069f, 0.074f, 0.078f, 0.087f, 0.095845f, 0.1f, 0.1132f, 0.122f, 0.1305f, 0.139f, 0.1478f, 0.156f, 0.165f, 0.17f, 0.19f, 0.21f, 0.2249f, 0.24f, 0.26f, 0.28f, 0.292f, 0.309f, 0.325f, 0.34f, 0.358f, 0.37f, 0.39f, 0.41f, 0.42f, 0.44f, 0.454f, 0.47f, 0.485f, 0.5f, 0.515f, 0.52f, 0.544639f, 0.56f, 0.57f, 0.59f, 0.601815f, 0.62f, 0.62932f, 0.64f, 0.65606f, 0.67f, 0.681998f, 0.7f, 0.71f, 0.72f, 0.73135f, 0.73f, 0.75471f, 0.77f, 0.777146f, 0.788f, 0.7986f, 0.81f, 0.81915f, 0.83f, 0.83867f, 0.85f, 0.857161f, 0.87f, 0.8746f, 0.88f, 0.891f, 0.89879f, 0.9063f, 0.91f, 0.9205f, 0.93f, 0.93358f, 0.94f, 0.9455f, 0.95f, 0.9563f, 0.96f, 0.9659f, 0.97f, 0.97437f, 0.97814f, 0.981627f, 0.9848f, 0.9877f, 0.98836f, 0.989f, 0.98965f, 0.99f, 0.99086f, 0.99144f, 0.992f, 0.9925f, 0.993f, 0.99357f, 0.994f, 0.995f, 0.994968f, 0.995396f, 0.9958f, 0.99619f, 0.9969f, 0.9969f, 0.99725f, 0.997f, 0.99786f, 0.99813f, 0.998392f, 0.9986f, 0.998848f, 0.999048f, 0.999229f, 0.9998f, 0.999914f, 0.999962f, 0.99999f};

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    private static final Random random = new Random(System.currentTimeMillis());

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static int framesSinceSample = 0;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static long fpsSampleStartMillis = System.currentTimeMillis();

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    public static int framesPerSecond = 30;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static DataInputStream packedPngInput = null;

    public static final int randomInt(int bound) {
        return (random.nextInt() & Integer.MAX_VALUE) % bound;
    }

    public static final DataInputStream openResource(String resourcePath) {
        return new DataInputStream(Application.instance.getClass().getResourceAsStream(resourcePath));
    }

    private static int findSineIndex(float sine) {
        int low = 0;
        int length = sineValues.length - 1;
        while (low <= length) {
            int high = (low + length) / 2;
            float remainder = sine - sineValues[high];
            // The original tests `> 0.0f` here, not `<= 0.0f`: the bytecode is
            // `fcmpl; ifle`, and javac only selects `fcmpl` for `>`/`>=`. The
            // two forms agree on every non-NaN input, so this is kept for
            // faithfulness rather than to change a result.
            if (remainder < 0.0f) {
                length = high - 1;
            } else if (remainder > 0.0f) {
                low = high + 1;
            } else {
                return high;
            }
        }
        return low - 1;
    }

    /* JADX INFO: renamed from: a, reason: collision with other method in class */
    private static float inverseSineDegrees(float sine) {
        boolean z = sine < 0.0f;
        float fB = absFloat(sine);
        int iA = findSineIndex(fB);
        if (iA == 144) {
            return 90.0f;
        }
        try {
            return sineAnglesDegrees[iA] + (((sineAnglesDegrees[iA + 1] - sineAnglesDegrees[iA]) * (fB - sineValues[iA])) / (sineValues[iA + 1] - sineValues[iA])) + (z ? 180 : 0);
        } catch (Exception e) {
            e.printStackTrace();
            return 0.0f;
        }
    }

    /* JADX INFO: renamed from: a, reason: collision with other method in class */
    public static double acosDegrees(float cosine) {
        return absDouble(90.0f - inverseSineDegrees(cosine));
    }

    public static float distance2D(float fromX, float fromY, float toX, float toY) {
        return (float) Math.sqrt(((toX - fromX) * (toX - fromX)) + ((toY - fromY) * (toY - fromY)));
    }

    public static float distance3D(float fromX, float fromY, float fromZ, float toX, float toY, float toZ) {
        return (float) Math.sqrt(((toX - fromX) * (toX - fromX)) + ((toY - fromY) * (toY - fromY)) + ((toZ - fromZ) * (toZ - fromZ)));
    }

    public static final int absInt(int value) {
        return value >= 0 ? value : -value;
    }

    private static float absFloat(float value) {
        return value >= 0.0f ? value : -value;
    }

    private static double absDouble(double value) {
        return value >= 0.0d ? value : -value;
    }

    public static final int signum(int value) {
        if (value > 0) {
            return 1;
        }
        return value < 0 ? -1 : 0;
    }

    public static final void recordFrame() {
        long jCurrentTimeMillis = System.currentTimeMillis();
        long j = jCurrentTimeMillis - fpsSampleStartMillis;
        if (j <= 1000) {
            framesSinceSample++;
            return;
        }
        framesPerSecond = Math.max(1, (int) ((((long) framesSinceSample) * j) / 1000));
        new StringBuffer().append("fps: ").append(framesPerSecond).toString();
        framesSinceSample = 0;
        fpsSampleStartMillis = jCurrentTimeMillis;
    }

    public static final DataInputStream openPackedPngStream(String resourcePath) {
        packedPngInput = null;
        DataInputStream dataInputStream = new DataInputStream(Application.instance.getClass().getResourceAsStream(resourcePath));
        packedPngInput = dataInputStream;
        return dataInputStream;
    }

    public static final void closePackedPngStream() {
        try {
            packedPngInput.close();
        } catch (IOException e) {
            e.printStackTrace();
        }
    }

    private static final void writePngChunk(DataInputStream input, DataOutputStream output, int chunkType) throws Exception {
        short payloadLength = input.readShort();
        if (payloadLength == -1) {
            return;
        }
        byte[] payloadAndCrc = new byte[payloadLength + 4];
        input.read(payloadAndCrc);
        output.writeInt(payloadLength);
        output.writeInt(chunkType);
        output.write(payloadAndCrc);
    }

    /* JADX INFO: renamed from: a, reason: collision with other method in class */
    public static final Image readPackedPngImage() throws Exception {
        ByteArrayOutputStream byteArrayOutputStream = new ByteArrayOutputStream();
        DataOutputStream dataOutputStream = new DataOutputStream(byteArrayOutputStream);
        dataOutputStream.writeInt(-1991225785);
        dataOutputStream.writeInt(218765834);
        writePngChunk(packedPngInput, dataOutputStream, 1229472850);
        writePngChunk(packedPngInput, dataOutputStream, 1347179589);
        writePngChunk(packedPngInput, dataOutputStream, 1951551059);
        writePngChunk(packedPngInput, dataOutputStream, 1229209940);
        dataOutputStream.writeInt(0);
        dataOutputStream.writeInt(1229278788);
        dataOutputStream.writeInt(-1371381630);
        return Image.createImage(byteArrayOutputStream.toByteArray(), 0, byteArrayOutputStream.size());
    }

    public static short[] removeShortAt(short[] values, int removeIndex) {
        short[] compacted;
        int readIndex = 0;
        if (values.length == removeIndex + 1) {
            compacted = new short[removeIndex];
            System.arraycopy(values, 0, compacted, 0, removeIndex);
        } else {
            for (int writeIndex = removeIndex; writeIndex < values.length - 1; writeIndex++) {
                values[writeIndex] = values[writeIndex + 1];
                values[writeIndex + 1] = -1;
            }
            for (int liveCount = 0; liveCount < values.length; liveCount++) {
                if (values[liveCount] == -1) {
                    readIndex = liveCount;
                    break;
                }
            }
            compacted = new short[readIndex];
            System.arraycopy(values, 0, compacted, 0, readIndex);
        }
        return compacted;
    }
}
