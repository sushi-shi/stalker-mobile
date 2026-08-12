package defpackage;

import javax.microedition.lcdui.Graphics;

/* JADX INFO: renamed from: a */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:a.class */
public final class EmptySceneScreen implements Screen {
    public EmptySceneScreen(InventoryController inventoryController) {
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void initialize() {
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void render(Graphics graphics) {
        ResourceManager.drawCompositeSprite(graphics, SpriteId.DIALOG_FRAME, 0, 0);
        graphics.setClip(0, 0, MainMenuScreen.logicalWidth, MainMenuScreen.logicalHeight);
        graphics.drawString("Empty scene", MainMenuScreen.logicalWidth / 2, MainMenuScreen.logicalHeight / 2, 17);
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void keyPressed(int i) {
        switch (i) {
            case ScreenAction.SOFT_RIGHT:
                Application.instance.showScreen(UiLayout.listMenuScreen, ListMenuContext.PAUSE_MENU);
                break;
        }
        Application.instance.requestRepaint();
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final boolean activate(byte b) {
        return true;
    }
}
