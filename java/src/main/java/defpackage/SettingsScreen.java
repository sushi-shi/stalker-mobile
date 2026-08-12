package defpackage;

import javax.microedition.rms.RecordStore;
import javax.microedition.rms.RecordStoreException;

/* JADX INFO: renamed from: k */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:k.class */
public final class SettingsScreen extends ListMenuScreen {
    /** Per-row persisted values: sound and vibration, encoded as 0=off/1=on. */
    public byte[] settingValues = {1, 1};

    public final void syncFromAudioSettings() {
        this.settingValues[0] = AudioManager.soundSetting;
        this.settingValues[1] = AudioManager.vibrationSetting;
        AudioManager.soundEnabled = AudioManager.soundSetting == 1;
        AudioManager.vibrationEnabled = AudioManager.vibrationSetting == 1;
    }

    @Override // defpackage.ListMenuScreen, defpackage.FramedScreen, defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void keyPressed(int i) {
        if ((i == 3 || i == 8) && this.settingValues[((ListMenuScreen) this).selectedItemIndex] != -1) {
            this.settingValues[((ListMenuScreen) this).selectedItemIndex] = this.settingValues[((ListMenuScreen) this).selectedItemIndex] == 0 ? (byte) 1 : (byte) 0;
            AudioManager.soundSetting = this.settingValues[0];
            AudioManager.vibrationSetting = this.settingValues[1];
            AudioManager.soundEnabled = AudioManager.soundSetting == 1;
            AudioManager.vibrationEnabled = AudioManager.vibrationSetting == 1;
            if (!AudioManager.soundEnabled) {
                AudioManager.stop();
            }
            ((ListMenuScreen) this).redrawMode = ListRedrawMode.FULL;
        } else if ((i == 3 || i == 8) && this.settingValues[((ListMenuScreen) this).selectedItemIndex] == -1) {
            // Preserved dormant branch: no audited N70 call site writes this sentinel.
            try {
                RecordStore.deleteRecordStore("qpmrsp");
            } catch (RecordStoreException e) {
                e.printStackTrace();
            }
            ((SaveSlotScreen) UiLayout.saveSlotScreen).removeProfileAt(Application.instance.selectedPlayerProfileIndex);
            Application.instance.showScreen(UiLayout.loadingScreen, LoadingContext.SAVE_PROFILES_TO_SETTINGS);
        } else if (i == 4) {
            Application.instance.showScreen(UiLayout.loadingScreen, LoadingContext.SAVE_SETTINGS);
        } else {
            super.keyPressed(i);
        }
        Application.instance.requestRepaint();
    }

    @Override // defpackage.ListMenuScreen
    public final void renderItemRow(int i) {
        super.renderItemRow(i);
        if (this.settingValues[i] != -1) {
            BitmapFont.drawText(1, this.settingValues[i] == 0 ? 62 : 61, FramedScreen.contentX + FramedScreen.contentWidth, FramedScreen.contentY + (UiLayout.listRowHeight * i) + 3, 2);
        }
    }
}
