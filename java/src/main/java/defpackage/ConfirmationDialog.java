package defpackage;

import javax.microedition.lcdui.Graphics;

/* JADX INFO: renamed from: r */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:r.class */
public class ConfirmationDialog extends FramedScreen {
    public ConfirmationDialog() {
        ((FramedScreen) this).promptTextIdsByRoleAndContext = new short[][]{new short[]{TextId.BLANK_0, TextId.NEW_GAME_21, TextId.BLANK_18, TextId.EXIT_27, TextId.BLANK_19, TextId.REWRITE_16}, new short[]{TextId.BLANK_0, TextId.CANCEL_7, TextId.NO_4, TextId.NO_4, TextId.NO_4, TextId.CANCEL_7}, new short[]{TextId.BLANK_0, TextId.OK_2, TextId.YES_3, TextId.YES_3, TextId.YES_3, TextId.OK_2}, new short[]{TextId.BLANK_0, TextId.START_NEW_GAME_28, TextId.LEAVE_THE_GAME_33, TextId.LEAVE_APPLICATION_32, TextId.ENABLE_SOUND_34, TextId.REWRITE_16}};
        ((FramedScreen) this).primaryDestinationContextsByContext = new byte[]{0, 1, 1, 10, 1, 2};
        this.secondaryDestinationContextsByContext = new byte[]{0, 1, 14, 1, 16, 2};
    }

    @Override // defpackage.FramedScreen, defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void initialize() {
        ((FramedScreen) this).primaryDestinationScreensByContext = new Screen[]{UiLayout.mainMenuScreenAlias, UiLayout.loadingScreen, UiLayout.mainMenuScreen, UiLayout.mainMenuScreenAlias, UiLayout.mainMenuScreen, UiLayout.loadingScreen};
        ((FramedScreen) this).secondaryDestinationScreensByContext = new Screen[]{UiLayout.mainMenuScreenAlias, UiLayout.mainMenuScreen, UiLayout.mainMenuScreenAlias, UiLayout.mainMenuScreen, UiLayout.mainMenuScreen, UiLayout.listMenuScreen};
    }

    @Override // defpackage.FramedScreen, defpackage.Screen
    /* JADX INFO: renamed from: a */
    public boolean activate(byte b) {
        super.activate(b);
        ((FramedScreen) this).frameCompositeId = (byte) SpriteId.DIALOG_FRAME;
        return true;
    }

    @Override // defpackage.FramedScreen, defpackage.Screen
    /* JADX INFO: renamed from: a */
    public void render(Graphics graphics) {
        FramedScreen.frameRedrawClipX = 0;
        FramedScreen.frameRedrawClipY = 0;
        FramedScreen.frameRedrawClipWidth = MainMenuScreen.logicalWidth;
        FramedScreen.frameRedrawClipHeight = MainMenuScreen.logicalHeight;
        super.render(graphics);
        graphics.setColor(0);
        graphics.fillRect(MainMenuScreen.logicalWidth / 4, (MainMenuScreen.logicalHeight / 4) - 5, (2 * MainMenuScreen.logicalWidth) / 4, ((2 * MainMenuScreen.logicalHeight) / 4) + 5);
        if (this instanceof PlayerNameScreen) {
            return;
        }
        BitmapFont.drawText(0, ((FramedScreen) this).promptTextIdsByRoleAndContext[3][((FramedScreen) this).selectedContext], FramedScreen.contentX + (FramedScreen.contentWidth >> 1), FramedScreen.contentY + (FramedScreen.contentHeight >> 1), 9);
    }

    @Override // defpackage.FramedScreen, defpackage.Screen
    /* JADX INFO: renamed from: a */
    public void keyPressed(int i) {
        if (i == 4) {
            Application.instance.showScreen(((FramedScreen) this).secondaryDestinationScreensByContext[((FramedScreen) this).selectedContext], this.secondaryDestinationContextsByContext[((FramedScreen) this).selectedContext]);
        } else if (i == 3) {
            Application.instance.showScreen(((FramedScreen) this).primaryDestinationScreensByContext[((FramedScreen) this).selectedContext], ((FramedScreen) this).primaryDestinationContextsByContext[((FramedScreen) this).selectedContext]);
        }
    }
}
