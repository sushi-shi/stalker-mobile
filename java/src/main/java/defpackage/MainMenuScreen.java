package defpackage;

import javax.microedition.lcdui.Graphics;
import javax.microedition.midlet.MIDletStateChangeException;

/* JADX INFO: renamed from: y */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:y.class */
public final class MainMenuScreen implements Screen {
    private int previousSelectedIndex;
    private int menuItemCount;
    private int animationState;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    private Screen[] activeDestinationScreens;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    private byte[] activeDestinationContexts;
    private int incomingLabelX;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    private static Screen[] destinationsWithProfiles;

    /* JADX INFO: renamed from: c, reason: collision with other field name */
    private static Screen[] destinationsWithoutProfiles;
    public static int logicalWidth = 176;
    public static int logicalHeight = 208;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    private static final byte[] contextsWithProfiles = {4, 9, 10, 1, 1, 2, 15, 3};

    /* JADX INFO: renamed from: c, reason: collision with other field name */
    private static final byte[] contextsWithoutProfiles = {4, 9, 1, 1, 2, 15, 3};
    public int firstSelectableIndex = 1;
    public int selectedIndex = this.firstSelectableIndex;
    private int outgoingLabelX = UiLayout.menuCenterX;

    public MainMenuScreen() {
        this.animationState = -1;
        busyWaitMillis(50L);
        this.activeDestinationContexts = contextsWithProfiles;
        this.animationState = MenuAnimationState.STABLE;
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void initialize() {
        destinationsWithoutProfiles = new Screen[]{UiLayout.loadingScreen, UiLayout.loadingScreen, UiLayout.settingsScreen, UiLayout.informationScreen, UiLayout.informationScreen, this, UiLayout.confirmationDialogScreen};
        destinationsWithProfiles = new Screen[]{UiLayout.loadingScreen, UiLayout.loadingScreen, UiLayout.loadingScreen, UiLayout.settingsScreen, UiLayout.informationScreen, UiLayout.informationScreen, this, UiLayout.confirmationDialogScreen};
        this.activeDestinationScreens = destinationsWithProfiles;
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void render(Graphics graphics) {
        switch (this.animationState) {
            case MenuAnimationState.SCROLL_FORWARD:
                renderForward(graphics);
                break;
            case MenuAnimationState.SCROLL_BACKWARD:
                renderBackward(graphics);
                break;
            case MenuAnimationState.STABLE:
                renderStable(graphics);
                break;
            case MenuAnimationState.DEFERRED_CONSTRUCTION:
                new LoadingScreen(ResourceManager.images[ImageSlot.SPLASH]);
                this.animationState = MenuAnimationState.STABLE;
                break;
        }
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void keyPressed(int i) {
        GameCanvas.instance.normalizeKeyCode(i);
        switch (i) {
            case KeyCode.NAV_FIRE:
            case KeyCode.DIGIT_5:
                Application.instance.showScreen(this.activeDestinationScreens[this.selectedIndex], this.activeDestinationContexts[this.selectedIndex]);
                break;
            case KeyCode.NAV_RIGHT:
            case KeyCode.DIGIT_6:
                moveNext();
                break;
            case KeyCode.NAV_LEFT:
            case KeyCode.DIGIT_4:
                movePrevious();
                break;
        }
        Application.instance.requestRepaint();
    }

    /* JADX INFO: Thrown type has an unknown type hierarchy: javax.microedition.midlet.MIDletStateChangeException */
    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final boolean activate(byte b) {
        switch (b) {
            case MainMenuContext.REJECT:
                return false;
            case MainMenuContext.SHOW_WITH_MUSIC:
                AudioManager.play(SoundId.MENU_MUSIC);
                break;
            case MainMenuContext.EXIT_APPLICATION:
                try {
                    Application.instance.destroyApp(false);
                } catch (MIDletStateChangeException e) {
                    e.printStackTrace();
                }
                Application.instance.notifyDestroyed();
                return false;
            case MainMenuContext.OPEN_SITE_THEN_EXIT:
                try {
                    Application.instance.platformRequest(UiLayout.siteUrl);
                    Application.instance.destroyApp(true);
                } catch (Exception e2) {
                    e2.printStackTrace();
                }
                // Original N70 bytecode falls through to resume gameplay;
                // other audited M3G/Mascot builds break after the site action.
            case MainMenuContext.RESUME_GAMEPLAY:
                Application.instance.resumeGameplay();
                return false;
        }
        selectMenuVariant(Application.instance.playerCount > 0);
        if (b != 16) {
            return true;
        }
        AudioManager.soundSetting = (byte) 0;
        ResourceManager.saveSettings();
        ((SettingsScreen) UiLayout.settingsScreen).syncFromAudioSettings();
        return true;
    }

    private void moveNext() {
        if (this.animationState == 2) {
            return;
        }
        this.previousSelectedIndex = this.selectedIndex;
        if (this.selectedIndex == this.menuItemCount - 1) {
            this.selectedIndex = this.firstSelectableIndex;
        } else {
            this.selectedIndex++;
        }
        if (this.animationState == MenuAnimationState.SCROLL_BACKWARD) {
            this.outgoingLabelX += this.incomingLabelX;
            this.incomingLabelX = this.outgoingLabelX - this.incomingLabelX;
            this.outgoingLabelX -= this.incomingLabelX;
        } else {
            this.incomingLabelX = logicalWidth + this.outgoingLabelX;
        }
        this.animationState = 2;
    }

    private void movePrevious() {
        if (this.animationState == MenuAnimationState.SCROLL_BACKWARD) {
            return;
        }
        this.previousSelectedIndex = this.selectedIndex;
        if (this.selectedIndex == this.firstSelectableIndex) {
            this.selectedIndex = this.menuItemCount - 1;
        } else {
            this.selectedIndex--;
        }
        if (this.animationState == 2) {
            this.outgoingLabelX += this.incomingLabelX;
            this.incomingLabelX = this.outgoingLabelX - this.incomingLabelX;
            this.outgoingLabelX -= this.incomingLabelX;
        } else {
            this.incomingLabelX = (-logicalWidth) + this.outgoingLabelX;
        }
        this.animationState = MenuAnimationState.SCROLL_BACKWARD;
    }

    private void renderStable(Graphics graphics) {
        graphics.setColor(0);
        graphics.fillRect(0, 0, logicalWidth, logicalHeight);
        graphics.drawImage(ResourceManager.images[ImageSlot.MENU_ONLY], logicalWidth >> 1, logicalHeight >> 1, 3);
        graphics.setColor(15637809);
        BitmapFont.drawText(0, UiLayout.currentMainMenuTextIds[this.selectedIndex], UiLayout.menuCenterX, UiLayout.menuBaselineY, 9);
    }

    private void renderForward(Graphics graphics) {
        this.incomingLabelX -= 20;
        this.outgoingLabelX -= 20;
        busyWaitMillis(1L);
        graphics.setClip(0, UiLayout.menuTransitionClipTopY, logicalWidth, UiLayout.menuTransitionClipHeight);
        graphics.drawImage(ResourceManager.images[ImageSlot.MENU_ONLY], logicalWidth >> 1, logicalHeight >> 1, 3);
        graphics.setColor(15637809);
        BitmapFont.drawText(0, UiLayout.currentMainMenuTextIds[this.selectedIndex], this.incomingLabelX, UiLayout.menuBaselineY, 9);
        BitmapFont.drawText(0, UiLayout.currentMainMenuTextIds[this.previousSelectedIndex], this.outgoingLabelX, UiLayout.menuBaselineY, 9);
        graphics.setClip(0, 0, logicalWidth, logicalHeight);
        if (this.incomingLabelX >= UiLayout.menuCenterX) {
            Application.instance.requestRepaint();
            return;
        }
        this.outgoingLabelX = UiLayout.menuCenterX;
        this.animationState = MenuAnimationState.STABLE;
        Application.instance.requestRepaint();
    }

    private void renderBackward(Graphics graphics) {
        this.incomingLabelX += 20;
        this.outgoingLabelX += 20;
        busyWaitMillis(1L);
        graphics.setClip(0, UiLayout.menuTransitionClipTopY, logicalWidth, UiLayout.menuTransitionClipHeight);
        graphics.drawImage(ResourceManager.images[ImageSlot.MENU_ONLY], logicalWidth >> 1, logicalHeight >> 1, 3);
        graphics.setColor(15637809);
        BitmapFont.drawText(0, UiLayout.currentMainMenuTextIds[this.selectedIndex], this.incomingLabelX, UiLayout.menuBaselineY, 9);
        BitmapFont.drawText(0, UiLayout.currentMainMenuTextIds[this.previousSelectedIndex], this.outgoingLabelX, UiLayout.menuBaselineY, 9);
        graphics.setClip(0, 0, logicalWidth, logicalHeight);
        if (this.incomingLabelX <= UiLayout.menuCenterX) {
            Application.instance.requestRepaint();
            return;
        }
        this.outgoingLabelX = UiLayout.menuCenterX;
        this.animationState = MenuAnimationState.STABLE;
        Application.instance.requestRepaint();
    }

    private static void busyWaitMillis(long j) {
        // Original bytecode computes the deadline once; JADX incorrectly put
        // currentTimeMillis() + j inside the condition, making the loop endless.
        long deadlineMillis = System.currentTimeMillis() + j;
        while (System.currentTimeMillis() < deadlineMillis) {
        }
    }

    private void selectMenuVariant(boolean z) {
        if (z) {
            this.activeDestinationScreens = destinationsWithProfiles;
            this.activeDestinationContexts = contextsWithProfiles;
            UiLayout.currentMainMenuTextIds = UiLayout.mainMenuTextIdsWithLoad;
            this.menuItemCount = this.activeDestinationScreens.length;
            return;
        }
        this.activeDestinationScreens = destinationsWithoutProfiles;
        this.activeDestinationContexts = contextsWithoutProfiles;
        UiLayout.currentMainMenuTextIds = UiLayout.mainMenuTextIdsWithoutLoad;
        this.menuItemCount = this.activeDestinationScreens.length;
    }
}
