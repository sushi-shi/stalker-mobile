package defpackage;

import javax.microedition.lcdui.Font;

/* JADX INFO: renamed from: p */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:p.class */
public final class UiLayout {
    public static short[] currentMainMenuTextIds;
    public static final short[] mainMenuTextIdsWithoutLoad = {TextId.CONTINUE_TEXT_20, TextId.NEW_GAME_21, TextId.SETTINGS_23, TextId.HELP_24, TextId.ABOUT_25, TextId.PLAY_MORE_GAMES_26, TextId.EXIT_27};
    public static final short[] mainMenuTextIdsWithLoad = {TextId.CONTINUE_TEXT_20, TextId.NEW_GAME_21, TextId.LOADING_22, TextId.SETTINGS_23, TextId.HELP_24, TextId.ABOUT_25, TextId.PLAY_MORE_GAMES_26, TextId.EXIT_27};
    public static final String siteUrl = Application.instance.getAppProperty("SiteURL");
    public static int uiLineHeight;
    public static int font1Height;
    public static int font1Glyph10Width;
    public static final int menuTextBandHeight;
    public static final int menuTransitionClipHeight;
    public static final int menuTransitionClipTopY;
    public static final int menuCenterX;
    public static final int menuBaselineY;
    public static int chromePrimaryCenterX;
    public static int chromePrimaryCenterY;
    public static int chromeTertiaryCenterX;
    public static int chromeTertiaryCenterY;
    public static int chromeSecondaryCenterX;
    public static int chromeSecondaryCenterY;
    public static int listTextX;
    public static final int listRowHeight;
    public static Screen confirmationDialogScreen;
    public static Screen informationScreen;
    public static Screen listMenuScreen;
    public static Screen settingsScreen;
    public static Screen saveSlotScreen;
    public static Screen inventoryController;
    public static Screen loadingScreen;
    public static Screen mainMenuScreen;
    /** Original duplicate main-menu reference used as the default return target. */
    public static Screen mainMenuScreenAlias;

    static {
        Font.getFont(0, 1, 8);
        uiLineHeight = 15;
        menuTextBandHeight = (uiLineHeight - 1) + 3;
        menuTransitionClipHeight = uiLineHeight + 1 + 3;
        menuTransitionClipTopY = MainMenuScreen.logicalHeight - menuTransitionClipHeight;
        menuCenterX = MainMenuScreen.logicalWidth >> 1;
        menuBaselineY = MainMenuScreen.logicalHeight - 3;
        listTextX = 60;
        listRowHeight = uiLineHeight + 6;
    }
}
