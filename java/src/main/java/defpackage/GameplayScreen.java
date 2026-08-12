package defpackage;

import java.util.Random;
import javax.microedition.lcdui.Graphics;

/* JADX INFO: renamed from: aa */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:aa.class */
public final class GameplayScreen implements Screen {
    /** Written as 8 by the constructor and never read in the N70 corpus. */
    public byte constructorByte8Artifact;

    public GameplayScreen() {
        // Exact original allocation sequence; none of these references are
        // retained, so their timing/obfuscation purpose remains unresolved.
        new Random();
        new IntervalTimer(true, 10L);
        new IntervalTimer(true, false, 100L);
        new IntervalTimer(false, 100L);
        this.constructorByte8Artifact = (byte) 8;
        DebugScreen.getOrCreate("timers");
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void initialize() {
    }

    public static void unloadGameplayAndReturnToMenu() {
        World.unloadWorld();
        ResourceManager.loadInitialUiImages();
        Application.instance.showScreen(UiLayout.mainMenuScreen, MainMenuContext.SHOW_WITH_MUSIC);
        Application.instance.requestRepaint();
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void render(Graphics graphics) {
        updateAndRenderFrame();
        Application.instance.requestRepaint();
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void keyPressed(int i) {
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final boolean activate(byte b) {
        return true;
    }

    private static void updateAndRenderFrame() {
        if (GameCanvas.resumeRepaintPending) {
            return;
        }
        try {
            GameState.update();
            if (World.worldMode == World.WorldMode.PLAYING || World.worldMode == World.WorldMode.SUBLEVEL_CONNECTION || World.worldMode == World.WorldMode.LOAD_LOCATION || World.worldMode == World.WorldMode.LOAD_REQUESTED || World.worldMode == World.WorldMode.FINALIZE_SUBLEVEL_CONNECTION || World.worldMode == World.WorldMode.ENDING || World.worldMode == World.WorldMode.DEATH) {
                World.updateWorld();
                World.drawWorld(GameCanvas.currentGraphics);
            }
            Hud.render();
        } catch (Exception e) {
            e.printStackTrace();
        }
    }

    static {
        // Exact original write-free class-initializer artifact.
        new ArithmeticException();
    }
}
