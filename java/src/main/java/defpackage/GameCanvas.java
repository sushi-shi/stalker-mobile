package defpackage;

import javax.microedition.lcdui.Canvas;
import javax.microedition.lcdui.Graphics;
import javax.microedition.m3g.Graphics3D;

/* JADX INFO: renamed from: b */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:b.class */
public final class GameCanvas extends Canvas {

    /* JADX INFO: renamed from: a */
    public static GameCanvas instance;

    /* JADX INFO: renamed from: a */
    public Screen activeScreen;

    /* JADX INFO: renamed from: a */
    public static Graphics currentGraphics;

    /* JADX INFO: renamed from: a */
    public static boolean resumeRepaintPending;

    /* JADX INFO: renamed from: b */
    public static boolean hidden;

    public GameCanvas() {
        setFullScreenMode(true);
        instance = this;
        World.graphics3D = Graphics3D.getInstance();
        AudioManager.initializePlayers();
    }

    public final void keyPressed(int i) {
        if (this.activeScreen instanceof GameplayScreen) {
            InputState.setRawKeyPressed(i, true);
        } else if ((this.activeScreen instanceof MainMenuScreen) || (this.activeScreen instanceof PlayerNameScreen) || (this.activeScreen instanceof DebugScreen)) {
            this.activeScreen.keyPressed(i);
        } else {
            this.activeScreen.keyPressed(normalizeKeyCode(i));
        }
    }

    public final void keyReleased(int i) {
        if (this.activeScreen instanceof GameplayScreen) {
            normalizeKeyCode(i);
        }
        InputState.setRawKeyPressed(i, false);
    }

    public final void paint(Graphics graphics) {
        Hud.graphics = graphics;
        currentGraphics = graphics;
        this.activeScreen.render(graphics);
        Thread.yield();
    }

    /* JADX INFO: renamed from: a */
    public final int normalizeKeyCode(int i) {
        switch (i) {
            case KeyCode.SOFT_RIGHT:
                return ScreenAction.SOFT_RIGHT;
            case KeyCode.SOFT_LEFT:
                return ScreenAction.SOFT_LEFT;
            case KeyCode.NAV_FIRE:
                return ScreenAction.FIRE;
            default:
                return super.getGameAction(i);
        }
    }

    public final int getGameAction(int i) {
        if (i == KeyCode.SOFT_RIGHT || i == KeyCode.SOFT_LEFT) {
            return i == KeyCode.SOFT_RIGHT ? ScreenAction.SOFT_RIGHT : ScreenAction.SOFT_LEFT;
        }
        return super.getGameAction(i);
    }

    public final void hideNotify() {
        if (hidden) {
            return;
        }
        resumeRepaintPending = true;
        World.simulationPaused = true;
        if (AudioManager.soundEnabled) {
            AudioManager.stop();
        }
        hidden = true;
        InputState.clearMappedKeyFlags();
        System.gc();
        super.hideNotify();
    }

    public final void showNotify() {
        hidden = false;
        World.simulationPaused = false;
        resumeRepaintPending = false;
        System.gc();
        super.showNotify();
        Application.instance.requestRepaint();
    }
}
