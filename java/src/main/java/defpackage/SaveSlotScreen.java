package defpackage;

/* JADX INFO: renamed from: ag */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:ag.class */
public final class SaveSlotScreen extends ListMenuScreen {
    /** Three N70 profile names, stored as encoded BitmapFont glyph bytes. */
    public byte[][] profileNames = new byte[3][];

    public SaveSlotScreen() {
        ((ListMenuScreen) this).itemTextIds = new int[3];
    }

    @Override // defpackage.ListMenuScreen, defpackage.FramedScreen, defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final boolean activate(byte b) {
        super.activate(b);
        ((ListMenuScreen) this).itemCount = Application.instance.playerCount;
        return true;
    }

    @Override // defpackage.ListMenuScreen
    public final void renderItemRow(int i) {
        BitmapFont.drawGlyphRange(0, this.profileNames[i], 0, this.profileNames[i].length, UiLayout.listTextX + 2, FramedScreen.contentY + (UiLayout.listRowHeight * i) + 3, 0);
    }

    /** Caller must not append when playerCount is already the three-slot capacity. */
    public final void appendProfileName(byte[] profileName) {
        this.profileNames[Application.instance.playerCount] = profileName;
        Application application = Application.instance;
        byte b = (byte) (application.playerCount + 1);
        application.playerCount = b;
        if (b > 3) {
            Application.instance.playerCount = (byte) 3;
        }
        ((ListMenuScreen) this).itemCount = Application.instance.playerCount;
        ((ListMenuScreen) this).visibleRowSpan = (byte) Math.min(FramedScreen.contentHeight / UiLayout.listRowHeight, ((ListMenuScreen) this).itemCount);
    }

    /** Compacts live entries but intentionally retains the stale trailing reference. */
    public final void removeProfileAt(byte b) {
        if (b < Application.instance.playerCount - 1) {
            System.arraycopy(this.profileNames, b + 1, this.profileNames, b, (Application.instance.playerCount - b) - 1);
        }
        Application application = Application.instance;
        application.playerCount = (byte) (application.playerCount - 1);
        ((ListMenuScreen) this).itemCount = Application.instance.playerCount;
        ((ListMenuScreen) this).visibleRowSpan = (byte) Math.min(FramedScreen.contentHeight / UiLayout.listRowHeight, ((ListMenuScreen) this).itemCount);
        Application.instance.selectedPlayerProfileIndex = (byte) -1;
    }

    @Override // defpackage.ListMenuScreen, defpackage.FramedScreen, defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void keyPressed(int i) {
        switch (i) {
            case ScreenAction.SOFT_RIGHT:
            case ScreenAction.FIRE:
                Application.instance.selectedPlayerProfileIndex = (byte) ((ListMenuScreen) this).selectedItemIndex;
                synchronized (this) {
                }
                Application.instance.showScreen(UiLayout.mainMenuScreen, MainMenuContext.RESUME_GAMEPLAY);
                return;
            case ScreenAction.SOFT_LEFT:
                synchronized (this) {
                }
                Application.instance.showScreen(UiLayout.mainMenuScreen, MainMenuContext.SHOW_WITH_MUSIC);
                Application.instance.requestRepaint();
                return;
            default:
                super.keyPressed(i);
                return;
        }
    }
}
