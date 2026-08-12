package defpackage;

import javax.microedition.lcdui.Graphics;
import javax.microedition.lcdui.Image;

/* JADX INFO: renamed from: u */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:u.class */
public final class LoadingScreen implements Screen {

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static Screen[] returnScreensByActivationContext;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    private Image startupSplashImage;

    /* JADX INFO: renamed from: c, reason: collision with other field name */
    private byte resourceAction;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    private Screen returnScreen;
    private byte returnContext;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public byte startupPaintCount;
    public static final byte[] screenModeByActivationContext = {1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2};
    public static final byte[] resourceActionByActivationContext = {0, 3, 6, 4, 7, 5, 5, 9, 10, 11, 12};
    public static final byte[] returnContextByActivationContext = {1, 2, 2, 1, 14, 14, 1, 14, 14, 14, 14};

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    private byte screenMode = 1;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    private IntervalTimer minimumSplashDeadlineTimer = new IntervalTimer(false, 3000);

    public LoadingScreen(Image image) {
        this.startupSplashImage = image;
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final boolean activate(byte context) {
        this.screenMode = screenModeByActivationContext[context];
        this.resourceAction = resourceActionByActivationContext[context];
        if (context == 0) {
            return true;
        }
        this.returnScreen = returnScreensByActivationContext[context];
        this.returnContext = returnContextByActivationContext[context];
        return true;
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void initialize() {
        returnScreensByActivationContext = new Screen[]{UiLayout.mainMenuScreenAlias, UiLayout.listMenuScreen, UiLayout.listMenuScreen, UiLayout.mainMenuScreen, UiLayout.mainMenuScreenAlias, UiLayout.mainMenuScreen, UiLayout.settingsScreen, UiLayout.mainMenuScreen, UiLayout.mainMenuScreen, UiLayout.mainMenuScreen, UiLayout.mainMenuScreen};
    }

    public static void collectGarbageAndAdvanceWorldLoadCounter() {
        System.gc();
        Hud.loadingStepCount++;
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void render(Graphics graphics) {
        switch (this.screenMode) {
            case LoadingScreenMode.SPLASH:
                graphics.drawImage(this.startupSplashImage, 0, 0, 0);
                this.startupPaintCount = (byte) (this.startupPaintCount + 1);
                if (this.startupPaintCount <= 1) {
                    Application.instance.requestRepaint();
                } else {
                    completeCurrentTransition();
                }
                break;
            case LoadingScreenMode.TEXT_LOADING:
                graphics.setColor(0);
                graphics.fillRect(0, 0, MainMenuScreen.logicalWidth, MainMenuScreen.logicalHeight);
                BitmapFont.drawText(0, TextId.LOADING_41, (MainMenuScreen.logicalWidth / 2) - 20, (MainMenuScreen.logicalHeight / 2) - (BitmapFont.fontHeight(0) / 2), 0);
                completeCurrentTransition();
                Application.instance.requestRepaint();
                break;
        }
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void keyPressed(int i) {
    }

    private void completeCurrentTransition() {
        switch (this.screenMode) {
            case LoadingScreenMode.SPLASH:
                bootstrapResourcesAndScreens();
                ResourceManager.images[ImageSlot.SPLASH] = null;
                System.gc();
                if (AudioManager.soundSetting != 1) {
                    Application.instance.showScreen(UiLayout.mainMenuScreen, MainMenuContext.SHOW_WITH_MUSIC);
                } else {
                    Application.instance.showScreen(UiLayout.confirmationDialogScreen, ConfirmationContext.ENABLE_SOUND);
                }
                break;
            case LoadingScreenMode.TEXT_LOADING:
                performSynchronousResourceAction();
                Application.instance.showScreen(this.returnScreen, this.returnContext);
                break;
        }
    }

    private void performSynchronousResourceAction() {
        switch (this.resourceAction) {
            case ResourceAction.SAVE_SETTINGS:
                ResourceManager.saveSettings();
                break;
            case ResourceAction.SAVE_PLAYER_PROFILES:
                ResourceManager.savePlayerProfiles();
                break;
            case ResourceAction.RELEASE_TRANSIENT_IMAGE:
                ResourceManager.releaseTransientImage();
                break;
            case ResourceAction.START_NEW_GAME:
                World.setWorldMode(WorldModeCode.UNINITIALIZED);
                World.resetForNewGame();
                break;
            case ResourceAction.LOAD_SAVED_GAME:
                ResourceManager.loadGame();
                Hud.initializeMapLocationPositions();
                GameState.enterMapTravelScreen();
                break;
        }
        ResourceManager.resourceOperationCode = 0;
    }

    private void bootstrapResourcesAndScreens() {
        ResourceManager.resourceOperationCode = 1;
        if (ResourceManager.resourceOperationCode == 1) {
            try {
                BitmapFont.loadFont(ResourceManager.bootstrapInput, 0);
                BitmapFont.loadFont(ResourceManager.bootstrapInput, 1);
                BitmapFont.loadTextTable(ResourceManager.bootstrapInput);
                ResourceManager.readSpriteTables(ResourceManager.bootstrapInput);
                UiLayout.font1Height = BitmapFont.fontHeight(1);
                UiLayout.font1Glyph10Width = BitmapFont.glyphAdvance(1, 10);
            } catch (Exception e) {
                e.printStackTrace();
            }
            BitmapFont.initializeNumberSpriteIds();
            Application.instance.initializeScreens();
            ResourceManager.loadInitialUiImages();
            ResourceManager.loadSettings();
        }
        Application.instance.requestRepaint();
        while (this.minimumSplashDeadlineTimer.poll() != 0) {
            Thread.yield();
        }
        this.startupSplashImage = null;
        ResourceManager.transientImageIndex = 0;
        ResourceManager.resourceOperationCode = 8;
    }
}
