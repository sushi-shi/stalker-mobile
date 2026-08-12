package defpackage;

import javax.microedition.lcdui.Graphics;

/* JADX INFO: renamed from: ad */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:ad.class */
public class FramedScreen implements Screen {
    public byte frameCompositeId;
    public short[][] promptTextIdsByRoleAndContext;

    /* JADX INFO: renamed from: d, reason: collision with other field name */
    public Screen[] primaryDestinationScreensByContext;
    public byte[] primaryDestinationContextsByContext;

    /* JADX INFO: renamed from: e, reason: collision with other field name */
    public Screen[] secondaryDestinationScreensByContext;
    public byte[] secondaryDestinationContextsByContext;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public short titleTextId;
    public short secondaryPromptTextId;
    public short primaryPromptTextId;

    /* JADX INFO: renamed from: e, reason: collision with other field name */
    public byte selectedContext;

    /* JADX INFO: renamed from: d, reason: collision with other field name */
    public static int contentX;

    /* JADX INFO: renamed from: e, reason: collision with other field name */
    public static int contentY;

    /* JADX INFO: renamed from: f, reason: collision with other field name */
    public static int contentWidth;
    public static int contentHeight;
    public static int frameRedrawClipX;
    public static int frameRedrawClipY;
    public static int frameRedrawClipWidth;
    public static int frameRedrawClipHeight;

    public FramedScreen() {
        initializeContentBounds();
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public boolean activate(byte b) {
        this.titleTextId = this.promptTextIdsByRoleAndContext[0][b];
        this.secondaryPromptTextId = this.promptTextIdsByRoleAndContext[1][b];
        this.primaryPromptTextId = this.promptTextIdsByRoleAndContext[2][b];
        this.selectedContext = b;
        return true;
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public void initialize() {
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public void render(Graphics graphics) {
        graphics.setClip(frameRedrawClipX, frameRedrawClipY, frameRedrawClipWidth, frameRedrawClipHeight);
        graphics.setColor(0);
        graphics.fillRect(0, 0, MainMenuScreen.logicalWidth, MainMenuScreen.logicalHeight);
        ResourceManager.drawCompositeSprite(graphics, this.frameCompositeId, 0, 0);
        if ((this instanceof SaveSlotScreen) || (this instanceof SettingsScreen)) {
            ResourceManager.drawSprite(graphics, SpriteId.SETTINGS_ROW_MARKER, 2, 187, 20);
        }
        graphics.setColor(15637809);
        BitmapFont.drawText(0, this.titleTextId, UiLayout.chromePrimaryCenterX, UiLayout.chromePrimaryCenterY, 9);
        BitmapFont.drawText(0, this.secondaryPromptTextId, UiLayout.chromeSecondaryCenterX, UiLayout.chromeSecondaryCenterY, 5);
        BitmapFont.drawText(0, this.primaryPromptTextId, UiLayout.chromeTertiaryCenterX, UiLayout.chromeTertiaryCenterY, 5);
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public void keyPressed(int gameAction) {
    }

    private static void initializeContentBounds() {
        contentX = 35;
        contentY = 45;
        contentWidth = 105;
        contentHeight = 125;
    }
}
