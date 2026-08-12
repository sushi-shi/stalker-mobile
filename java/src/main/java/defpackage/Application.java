package defpackage;

import javax.microedition.lcdui.Display;
import javax.microedition.midlet.MIDlet;
import javax.microedition.midlet.MIDletStateChangeException;

/* JADX INFO: renamed from: Main */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:Main.class */
public class Application extends MIDlet {

    /* JADX INFO: renamed from: a */
    public static Application instance;

    /* JADX INFO: renamed from: a */
    public static Display display;
    public Screen mainMenuScreen;
    public Screen loadingScreen;
    public Screen gameplayScreen;
    public Screen inventoryController;

    /* JADX INFO: renamed from: a */
    private GameCanvas canvas;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    private FramedScreen confirmationDialog;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    private FramedScreen playerNameScreen;

    /* JADX INFO: renamed from: c, reason: collision with other field name */
    private FramedScreen informationScreen;

    /* JADX INFO: renamed from: d, reason: collision with other field name */
    private FramedScreen listMenuScreen;
    private FramedScreen settingsScreen;
    private FramedScreen saveSlotScreen;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public byte selectedPlayerProfileIndex = -1;

    /* JADX INFO: renamed from: b */
    public byte playerCount;

    /* JADX INFO: renamed from: e */
    public static Screen pendingScreen;

    /* JADX INFO: renamed from: c */
    public static byte pendingContext;

    public Application() {
        DebugScreen.getOrCreate("players");
        instance = this;
        display = Display.getDisplay(instance);
        this.canvas = new GameCanvas();
        LoadingScreen loadingScreen = new LoadingScreen(ResourceManager.images[ImageSlot.SPLASH]);
        this.loadingScreen = loadingScreen;
        UiLayout.loadingScreen = loadingScreen;
        SaveSlotScreen saveSlotScreen = new SaveSlotScreen();
        this.saveSlotScreen = saveSlotScreen;
        UiLayout.saveSlotScreen = saveSlotScreen;
        SettingsScreen settingsScreen = new SettingsScreen();
        this.settingsScreen = settingsScreen;
        UiLayout.settingsScreen = settingsScreen;
        new Placeholder();
        this.gameplayScreen = new GameplayScreen();
        display.setCurrent(this.canvas);
        showScreen(this.loadingScreen, LoadingContext.STARTUP_SPLASH);
        requestRepaint();
    }

    /* JADX INFO: renamed from: a */
    public final void initializeScreens() {
        ConfirmationDialog confirmationDialog = new ConfirmationDialog();
        this.confirmationDialog = confirmationDialog;
        UiLayout.confirmationDialogScreen = confirmationDialog;
        this.playerNameScreen = new PlayerNameScreen();
        InformationScreen informationScreen = new InformationScreen();
        this.informationScreen = informationScreen;
        UiLayout.informationScreen = informationScreen;
        ListMenuScreen listMenuScreen = new ListMenuScreen();
        this.listMenuScreen = listMenuScreen;
        UiLayout.listMenuScreen = listMenuScreen;
        InventoryController inventoryController = new InventoryController();
        this.inventoryController = inventoryController;
        UiLayout.inventoryController = inventoryController;
        MainMenuScreen mainMenuScreen = new MainMenuScreen();
        this.mainMenuScreen = mainMenuScreen;
        UiLayout.mainMenuScreen = mainMenuScreen;
        UiLayout.mainMenuScreenAlias = UiLayout.mainMenuScreen;
        this.loadingScreen.initialize();
        this.confirmationDialog.initialize();
        this.playerNameScreen.initialize();
        this.informationScreen.initialize();
        this.listMenuScreen.initialize();
        this.settingsScreen.initialize();
        this.inventoryController.initialize();
        this.mainMenuScreen.initialize();
    }

    public final void startApp() {
        if (GameCanvas.resumeRepaintPending) {
            GameCanvas.hidden = false;
            GameCanvas.resumeRepaintPending = false;
            World.simulationPaused = false;
            System.gc();
            instance.requestRepaint();
        }
    }

    public final void pauseApp() {
        if (GameCanvas.hidden) {
            return;
        }
        GameCanvas.resumeRepaintPending = true;
        World.simulationPaused = true;
        AudioManager.stop();
        GameCanvas.hidden = true;
        System.gc();
        InputState.clearMappedKeyFlags();
    }

    public final void destroyApp(boolean z) throws MIDletStateChangeException {
        ResourceManager.saveSettings();
        notifyDestroyed();
    }

    /* JADX INFO: renamed from: a */
    public final void showScreen(Screen screen, byte b) {
        pendingScreen = screen;
        pendingContext = b;
        if (screen.activate(b)) {
            this.canvas.activeScreen = screen;
            this.canvas.repaint();
            System.gc();
        }
    }

    /* JADX INFO: renamed from: b */
    public final void refreshCurrentScreen() {
        showScreen(pendingScreen, pendingContext);
    }

    public final void resumeGameplay() {
        this.canvas.activeScreen = this.gameplayScreen;
    }

    public final void forceShowScreen(Screen screen, byte b) {
        screen.activate(b);
        this.canvas.activeScreen = screen;
        this.canvas.repaint();
        System.gc();
    }

    public final void appendPlayerNameRecord(byte[] nameBytes, byte length) {
        byte[] copied = new byte[length];
        System.arraycopy(nameBytes, 0, copied, 0, length);
        ((SaveSlotScreen) this.saveSlotScreen).appendProfileName(copied);
    }

    public final byte[][] getPlayerNameRecords() {
        return ((SaveSlotScreen) this.saveSlotScreen).profileNames;
    }

    /* JADX INFO: renamed from: d */
    public final void requestRepaint() {
        this.canvas.repaint();
    }
}
