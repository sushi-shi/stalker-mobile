package defpackage;

import javax.microedition.media.Manager;
import javax.microedition.media.Player;
import javax.microedition.media.control.VolumeControl;

/* JADX INFO: renamed from: v */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:v.class */
public final class AudioManager {
    public static boolean soundEnabled = true;
    public static boolean vibrationEnabled = true;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static byte soundSetting = 1;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    public static byte vibrationSetting = 1;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    private static final Player[] players = new Player[6];

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    private static int activePlayerIndex = -1;

    public static final void initializePlayers() {
        for (int i = 0; i < 6; i++) {
            if (i == 0) {
                try {
                    players[i] = Manager.createPlayer(PlatformUtil.openResource(new StringBuffer().append("/").append(i).append(".mid").toString()), "audio/midi");
                } catch (Exception unused) {
                    players[i] = null;
                }
            } else {
                players[i] = Manager.createPlayer(PlatformUtil.openResource(new StringBuffer().append("/").append(i).append(".amr").toString()), "audio/amr");
            }
            players[i].realize();
            if (i != 0) {
                players[i].prefetch();
            }
            ((VolumeControl) players[i].getControl("VolumeControl")).setLevel(80);
        }
    }

    public static final void play(int trackIndex) {
        if (trackIndex >= 0 && soundEnabled) {
            stop();
            try {
                VolumeControl control = (VolumeControl) players[trackIndex].getControl("VolumeControl");
                if ((trackIndex == 5 && World.thirdPersonTransitionActive) || World.enemyDamageWindowActive) {
                    control.setLevel(50);
                } else {
                    control.setLevel(80);
                }
                players[trackIndex].start();
            } catch (Exception unused) {
            }
            activePlayerIndex = trackIndex;
        }
    }

    public static void vibrate(int durationMillis) {
        if (!vibrationEnabled || durationMillis == 0) {
            return;
        }
        try {
            Application.display.vibrate(durationMillis);
        } catch (Exception unused) {
        }
    }

    public static final void stop() {
        try {
            players[activePlayerIndex].stop();
            players[activePlayerIndex].setMediaTime(0L);
        } catch (Exception unused) {
        }
    }

    static {
        int[] trackVibrationMillis = {0, 0, 0, 250, 0};
    }
}
