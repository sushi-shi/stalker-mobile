package defpackage;

import java.util.Vector;
import javax.microedition.lcdui.Graphics;

/* JADX INFO: renamed from: ab */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:ab.class */
public final class InformationScreen extends FramedScreen {
    public short contentTextId;
    private static final short[] creditsLineTextIds = {TextId.T_A_L_K_392, TextId.VERSION_1_393, TextId.C_DEVELOPER_379, TextId.QPLAZE_380, TextId.WWW_381, TextId.C_PUBLISHER_382, TextId.NOMOC_383, TextId.WWW_384};

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public int textTopY;
    public int wrappedLineCount;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public Vector wrappedLines;

    public InformationScreen() {
        ((FramedScreen) this).promptTextIdsByRoleAndContext = new short[][]{new short[]{TextId.BLANK_0, TextId.HELP_24, TextId.ABOUT_25, TextId.MESSAGE_17}, new short[]{TextId.BLANK_0, TextId.BLANK_0, TextId.BLANK_0, TextId.BLANK_0}, new short[]{TextId.BLANK_0, TextId.MENU_1, TextId.MENU_1, TextId.MENU_1}, new short[]{TextId.BLANK_0, TextId.HELP_30, TextId.HERE_WE_ARE_31, TextId.TOO_MANY_PLAYERS_35}};
        this.textTopY = FramedScreen.contentY;
        this.wrappedLineCount = 0;
        this.wrappedLines = new Vector();
    }

    @Override // defpackage.FramedScreen, defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void initialize() {
        ((FramedScreen) this).secondaryDestinationScreensByContext = new Screen[]{UiLayout.mainMenuScreenAlias, UiLayout.mainMenuScreen, UiLayout.mainMenuScreen, UiLayout.mainMenuScreen};
    }

    @Override // defpackage.FramedScreen, defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final boolean activate(byte b) {
        super.activate(b);
        this.contentTextId = ((FramedScreen) this).promptTextIdsByRoleAndContext[3][b];
        ((FramedScreen) this).frameCompositeId = (byte) SpriteId.CONTENT_FRAME;
        this.wrappedLineCount = 0;
        this.textTopY = FramedScreen.contentY;
        return true;
    }

    private static void renderCredits() {
        byte b = 0;
        while (true) {
            byte lineIndex = b;
            if (lineIndex >= 8) {
                return;
            }
            BitmapFont.drawText(1, creditsLineTextIds[lineIndex], (MainMenuScreen.logicalWidth / 2) - (BitmapFont.measureTextWithCellSpacing(1, creditsLineTextIds[lineIndex]) / 2), FramedScreen.contentY + (UiLayout.uiLineHeight * lineIndex), 0);
            b = (byte) (lineIndex + 1);
        }
    }

    @Override // defpackage.FramedScreen, defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void render(Graphics graphics) {
        FramedScreen.frameRedrawClipX = 0;
        FramedScreen.frameRedrawClipY = 0;
        FramedScreen.frameRedrawClipWidth = MainMenuScreen.logicalWidth;
        FramedScreen.frameRedrawClipHeight = MainMenuScreen.logicalHeight;
        super.render(graphics);
        if (this.contentTextId == 31) {
            renderCredits();
            return;
        }
        this.wrappedLines = BitmapFont.wrapText((int) this.contentTextId, FramedScreen.contentWidth + 15, 1);
        this.wrappedLineCount = 0;
        graphics.setClip(FramedScreen.contentX, FramedScreen.contentY, FramedScreen.contentWidth + 15, FramedScreen.contentHeight);
        graphics.setColor(8421504);
        this.wrappedLineCount = this.wrappedLines.size();
        BitmapFont.drawWrappedText(this.contentTextId, FramedScreen.contentX + 5, this.textTopY, 0, 1, GameCanvas.currentGraphics, 0, -1, this.wrappedLines);
        graphics.setClip(0, 0, MainMenuScreen.logicalWidth, MainMenuScreen.logicalHeight);
        renderScrollbar();
    }

    private void renderScrollbar() {
        int iA = ((this.wrappedLineCount + 1) * BitmapFont.fontHeight(1)) - FramedScreen.contentHeight;
        int iB = PlatformUtil.absInt(this.textTopY - FramedScreen.contentY);
        int trackHeight = FramedScreen.contentX + FramedScreen.contentWidth + 10;
        int thumbHeight = ResourceManager.compositePartBounds(SpriteId.CONTENT_FRAME, 4, 0)[1] + 5;
        GameCanvas.currentGraphics.setColor(8421504);
        GameCanvas.currentGraphics.drawRect(trackHeight, thumbHeight, 5, 148);
        int iA2 = (148 * BitmapFont.fontHeight(1)) / iA;
        int thumbY = thumbHeight + (((148 - iA2) * iB) / iA);
        if (PlatformUtil.absInt(iA - iB) < BitmapFont.fontHeight(1)) {
            thumbY += iA - iB;
        }
        GameCanvas.currentGraphics.fillRect(trackHeight, thumbY, 5, iA2);
    }

    @Override // defpackage.FramedScreen, defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void keyPressed(int i) {
        switch (i) {
            case ScreenAction.UP:
                if (this.textTopY < FramedScreen.contentY) {
                    this.textTopY += BitmapFont.fontHeight(1);
                }
                Application.instance.requestRepaint();
                break;
            case ScreenAction.SOFT_RIGHT:
                Application.instance.showScreen(((FramedScreen) this).secondaryDestinationScreensByContext[((FramedScreen) this).selectedContext], MainMenuContext.SHOW_WITH_MUSIC);
                break;
            case ScreenAction.DOWN:
                if (this.textTopY + (this.wrappedLineCount * BitmapFont.fontHeight(1)) > FramedScreen.contentY + FramedScreen.contentHeight) {
                    this.textTopY -= BitmapFont.fontHeight(1);
                }
                Application.instance.requestRepaint();
                break;
        }
    }
}
