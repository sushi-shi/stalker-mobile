package defpackage;

import javax.microedition.lcdui.Graphics;
import javax.microedition.rms.RecordStore;
import javax.microedition.rms.RecordStoreException;

/* JADX INFO: renamed from: t */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:t.class */
public final class PlayerNameScreen extends ConfirmationDialog {
    public static final int glyphRowStride = UiLayout.uiLineHeight + 4;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public byte[] nameBuffer = new byte[PlayerNameLimits.MAX_NAME_LENGTH];
    public int nameLength;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public byte selectedGlyphIndex;

    @Override // defpackage.ConfirmationDialog, defpackage.FramedScreen, defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final boolean activate(byte b) {
        if (Application.instance.playerCount == 3) {
            try {
                RecordStore.deleteRecordStore("qpmrsp");
            } catch (RecordStoreException e) {
                e.printStackTrace();
            }
            ((SaveSlotScreen) UiLayout.saveSlotScreen).removeProfileAt((byte) 0);
            ResourceManager.savePlayerProfiles();
        }
        super.activate(b);
        this.nameLength = 0;
        return true;
    }

    @Override // defpackage.ConfirmationDialog, defpackage.FramedScreen, defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void render(Graphics graphics) {
        super.render(graphics);
        BitmapFont.drawGlyphRange(0, this.nameBuffer, 0, this.nameLength, FramedScreen.contentX + (FramedScreen.contentWidth >> 1), FramedScreen.contentY, 9);
        graphics.setColor(0);
        graphics.fillRect(MainMenuScreen.logicalWidth / 4, (MainMenuScreen.logicalHeight / 4) - 5, (2 * MainMenuScreen.logicalWidth) / 4, ((2 * MainMenuScreen.logicalHeight) / 4) + 5);
        short s = BitmapFont.textOffsets[TextId.ABCDEFGHIJKLMNOPQRSTUVWXYZ_60];
        for (int i = 0; i < BitmapFont.textLength(TextId.ABCDEFGHIJKLMNOPQRSTUVWXYZ_60); i++) {
            BitmapFont.drawGlyphRange(0, BitmapFont.textGlyphs, s + i, s + i + 1, FramedScreen.contentX + ((i % 5) * (FramedScreen.contentWidth / 5)) + 3, FramedScreen.contentY + ((i / 5) * glyphRowStride) + 3, 0);
        }
        graphics.setColor(8421504);
        graphics.drawRect(FramedScreen.contentX + ((this.selectedGlyphIndex % 5) * (FramedScreen.contentWidth / 5)), FramedScreen.contentY + ((this.selectedGlyphIndex / PlayerNameLimits.GLYPH_GRID_COLUMNS) * glyphRowStride), UiLayout.font1Glyph10Width + 6, UiLayout.font1Height + 6);
    }

    @Override // defpackage.ConfirmationDialog, defpackage.FramedScreen, defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void keyPressed(int gameAction) {
        switch (gameAction) {
            case KeyCode.SOFT_RIGHT:
                Application.instance.appendPlayerNameRecord(this.nameBuffer, (byte) this.nameLength);
                Application.instance.selectedPlayerProfileIndex = (byte) (Application.instance.playerCount - 1);
                Application.instance.showScreen(UiLayout.loadingScreen, LoadingContext.SAVE_PROFILES_TO_GAMEPLAY);
                break;
            case KeyCode.SOFT_LEFT:
                if (this.nameLength <= 0) {
                    Application.instance.showScreen(UiLayout.mainMenuScreen, MainMenuContext.SHOW_WITH_MUSIC);
                } else {
                    this.nameLength = Math.max(0, this.nameLength - 1);
                }
                break;
            case KeyCode.NAV_FIRE:
            case KeyCode.DIGIT_5:
                if (this.nameLength >= PlayerNameLimits.MAX_NAME_LENGTH) {
                    return;
                }
                byte b = BitmapFont.textGlyphs[BitmapFont.textOffsets[TextId.ABCDEFGHIJKLMNOPQRSTUVWXYZ_60] + this.selectedGlyphIndex];
                byte[] nameBytes = this.nameBuffer;
                int index = this.nameLength;
                this.nameLength = index + 1;
                nameBytes[index] = b;
                break;
            case KeyCode.NAV_RIGHT:
                if (this.selectedGlyphIndex < BitmapFont.textLength(TextId.ABCDEFGHIJKLMNOPQRSTUVWXYZ_60) - 1) {
                    this.selectedGlyphIndex = (byte) (this.selectedGlyphIndex + 1);
                }
                break;
            case KeyCode.NAV_LEFT:
                if (this.selectedGlyphIndex > 0) {
                    this.selectedGlyphIndex = (byte) (this.selectedGlyphIndex - 1);
                }
                break;
            case KeyCode.NAV_DOWN:
                if (this.selectedGlyphIndex / PlayerNameLimits.GLYPH_GRID_COLUMNS < BitmapFont.textLength(TextId.ABCDEFGHIJKLMNOPQRSTUVWXYZ_60) / PlayerNameLimits.GLYPH_GRID_COLUMNS) {
                    this.selectedGlyphIndex = (byte) (this.selectedGlyphIndex + PlayerNameLimits.GLYPH_GRID_COLUMNS);
                }
                if (this.selectedGlyphIndex >= BitmapFont.textLength(TextId.ABCDEFGHIJKLMNOPQRSTUVWXYZ_60)) {
                    this.selectedGlyphIndex = (byte) (this.selectedGlyphIndex - PlayerNameLimits.GLYPH_GRID_COLUMNS);
                }
                break;
            case KeyCode.NAV_UP:
                if (this.selectedGlyphIndex / PlayerNameLimits.GLYPH_GRID_COLUMNS > 0) {
                    this.selectedGlyphIndex = (byte) (this.selectedGlyphIndex - PlayerNameLimits.GLYPH_GRID_COLUMNS);
                }
                break;
        }
        Application.instance.requestRepaint();
    }
}
