package defpackage;

/* JADX INFO: renamed from: af */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:af.class */
public final class InputState {
    public static boolean leftHeldPastAccelerationThreshold;
    public static boolean rightHeldPastAccelerationThreshold;
    public static boolean upHeldPastAccelerationThreshold;
    public static boolean downHeldPastAccelerationThreshold;
    public static boolean pressObservedSinceClear = false;
    public static boolean upKeyPressed = false;
    public static boolean downKeyPressed = false;
    public static boolean leftKeyPressed = false;
    public static boolean rightKeyPressed = false;
    public static boolean fireKeyPressed = false;
    public static boolean leftSoftKeyPressed = false;
    public static boolean rightSoftKeyPressed = false;
    public static boolean digit0Pressed = false;
    public static boolean digit1Pressed = false;
    public static boolean digit2Pressed = false;
    public static boolean digit3Pressed = false;
    public static boolean digit4Pressed = false;
    public static boolean digit5Pressed = false;
    public static boolean digit6Pressed = false;
    public static boolean digit8Pressed = false;
    public static boolean starKeyPressed = false;
    public static boolean poundKeyPressed = false;
    public static long leftPressedAtMillis = -1;
    public static long rightPressedAtMillis = -1;
    public static long upPressedAtMillis = -1;
    public static long downPressedAtMillis = -1;

    /** Clears the mapped key flags, but deliberately retains hold timing state. */
    public static final void clearMappedKeyFlags() {
        pressObservedSinceClear = false;
        upKeyPressed = false;
        downKeyPressed = false;
        leftKeyPressed = false;
        rightKeyPressed = false;
        fireKeyPressed = false;
        leftSoftKeyPressed = false;
        rightSoftKeyPressed = false;
        digit0Pressed = false;
        digit1Pressed = false;
        digit2Pressed = false;
        digit3Pressed = false;
        digit4Pressed = false;
        digit5Pressed = false;
        digit6Pressed = false;
        digit8Pressed = false;
        starKeyPressed = false;
        poundKeyPressed = false;
    }

    public static final void setRawKeyPressed(int rawKeyCode, boolean pressed) {
        pressObservedSinceClear |= pressed;
        switch (rawKeyCode) {
            case KeyCode.SOFT_RIGHT:
                rightSoftKeyPressed = pressed;
                break;
            case KeyCode.SOFT_LEFT:
                leftSoftKeyPressed = pressed;
                break;
            case KeyCode.NAV_FIRE:
                fireKeyPressed = pressed;
                break;
            case KeyCode.NAV_RIGHT:
                rightPressedAtMillis = pressed ? System.currentTimeMillis() : -1L;
                rightKeyPressed = pressed;
                break;
            case KeyCode.NAV_LEFT:
                leftPressedAtMillis = pressed ? System.currentTimeMillis() : -1L;
                leftKeyPressed = pressed;
                break;
            case KeyCode.NAV_DOWN:
                downPressedAtMillis = pressed ? System.currentTimeMillis() : -1L;
                downKeyPressed = pressed;
                break;
            case KeyCode.NAV_UP:
                upPressedAtMillis = pressed ? System.currentTimeMillis() : -1L;
                upKeyPressed = pressed;
                break;
            case KeyCode.POUND:
                poundKeyPressed = pressed;
                break;
            case KeyCode.STAR:
                starKeyPressed = pressed;
                break;
            case KeyCode.DIGIT_0:
                digit0Pressed = pressed;
                break;
            case KeyCode.DIGIT_1:
                digit1Pressed = pressed;
                break;
            case KeyCode.DIGIT_2:
                upPressedAtMillis = pressed ? System.currentTimeMillis() : -1L;
                digit2Pressed = pressed;
                break;
            case KeyCode.DIGIT_3:
                digit3Pressed = pressed;
                break;
            case KeyCode.DIGIT_4:
                leftPressedAtMillis = pressed ? System.currentTimeMillis() : -1L;
                digit4Pressed = pressed;
                break;
            case KeyCode.DIGIT_5:
                digit5Pressed = pressed;
                break;
            case KeyCode.DIGIT_6:
                rightPressedAtMillis = pressed ? System.currentTimeMillis() : -1L;
                digit6Pressed = pressed;
                break;
            case KeyCode.DIGIT_8:
                downPressedAtMillis = pressed ? System.currentTimeMillis() : -1L;
                digit8Pressed = pressed;
                break;
        }
    }
}
