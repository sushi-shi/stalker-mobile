package defpackage;

import javax.microedition.lcdui.Font;
import javax.microedition.lcdui.Graphics;
import javax.microedition.rms.RecordStore;
import javax.microedition.rms.RecordStoreException;
import javax.microedition.rms.RecordStoreNotOpenException;

/* JADX INFO: renamed from: o */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:o.class */
public final class DebugScreen implements Screen {
    private static int debuggerCount;
    private static int selectedDebuggerIndex;
    private String title;
    private String[] lines = new String[DebugLimits.MAX_LINES];
    private static boolean choosingDebugger;
    private static Font debugFont = Font.getFont(0, 1, 8);
    private static final int fontHeight = debugFont.getHeight();
    public static final byte rowHeight = (byte) (fontHeight + 6);
    private static DebugScreen[] debuggers = new DebugScreen[DebugLimits.REGISTRY_BLOCK];

    private DebugScreen(String title) {
        this.title = title;
        if (debuggerCount == DebugLimits.REGISTRY_BLOCK) {
            DebugScreen[] debugScreenArr = new DebugScreen[debuggerCount + DebugLimits.REGISTRY_BLOCK];
            System.arraycopy(debuggers, 0, debugScreenArr, 0, debuggers.length);
            debuggers = debugScreenArr;
        }
        DebugScreen[] debugScreenArr2 = debuggers;
        int i = debuggerCount;
        debuggerCount = i + 1;
        debugScreenArr2[i] = this;
        setLine("Empty debugger", 0);
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void initialize() {
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void render(Graphics graphics) {
        graphics.setClip(0, 0, MainMenuScreen.logicalWidth, MainMenuScreen.logicalHeight);
        graphics.setColor(16777215);
        graphics.fillRect(0, 0, MainMenuScreen.logicalWidth, MainMenuScreen.logicalHeight);
        graphics.setColor(2105376);
        if (choosingDebugger) {
            for (int lineIndex = 0; lineIndex < debuggerCount; lineIndex++) {
                int lineY = (lineIndex * (rowHeight + 4)) + 10;
                if (lineIndex == selectedDebuggerIndex) {
                    graphics.drawRect(10, lineY, MainMenuScreen.logicalWidth - 20, rowHeight);
                }
                graphics.drawString(debuggers[lineIndex].title, 15, lineY + 3, 0);
            }
        } else {
            graphics.drawString(this.title, MainMenuScreen.logicalWidth >> 1, 13, 17);
            for (int index3 = 0; index3 < this.lines.length; index3++) {
                if (this.lines[index3] != null) {
                    int rowY = ((index3 + 1) * (rowHeight + 4)) + 10;
                    graphics.drawRect(10, rowY, MainMenuScreen.logicalWidth - 20, rowHeight);
                    graphics.drawString(this.lines[index3], 15, rowY + 3, 0);
                }
            }
        }
        graphics.drawString(new StringBuffer().append("free:").append(Runtime.getRuntime().freeMemory() / 1000).toString(), 80, 30, 0);
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void keyPressed(int gameAction) {
        System.out.println(new StringBuffer().append("Debugger.keyPressed code = ").append(gameAction).toString());
        int iNormalizeKeyCode = GameCanvas.instance.normalizeKeyCode(gameAction);
        if (choosingDebugger) {
            System.out.println(" isChoise == true");
            switch (iNormalizeKeyCode) {
                case ScreenAction.UP:
                    if (selectedDebuggerIndex != 0) {
                        selectedDebuggerIndex--;
                    } else {
                        selectedDebuggerIndex = debuggerCount - 1;
                    }
                    Application.instance.requestRepaint();
                    break;
                case ScreenAction.DOWN:
                    if (selectedDebuggerIndex != debuggerCount - 1) {
                        selectedDebuggerIndex++;
                    } else {
                        selectedDebuggerIndex = 0;
                    }
                    Application.instance.requestRepaint();
                    break;
                case ScreenAction.FIRE:
                    Application.instance.forceShowScreen(debuggers[selectedDebuggerIndex], (byte) 0);
                    choosingDebugger = false;
                    break;
            }
        } else if (iNormalizeKeyCode == ScreenAction.SOFT_LEFT) {
            choosingDebugger = true;
            Application.instance.requestRepaint();
        } else if (iNormalizeKeyCode == KeyCode.STAR) {
            for (int index2 = 0; index2 < this.lines.length; index2++) {
                this.lines[index2] = null;
            }
        }
        if (gameAction == KeyCode.DIGIT_0) {
            System.out.println("Deleting all RS in Debugger");
            String[] strArrListRecordStores = RecordStore.listRecordStores();
            for (int index3 = 0; index3 < strArrListRecordStores.length; index3++) {
                try {
                    System.out.println(new StringBuffer().append("Deleting of ").append(strArrListRecordStores[index3]).append(" recordstore").toString());
                    RecordStore recordStoreOpenRecordStore = RecordStore.openRecordStore(strArrListRecordStores[index3], false);
                    while (true) {
                        try {
                            recordStoreOpenRecordStore = recordStoreOpenRecordStore;
                            recordStoreOpenRecordStore.closeRecordStore();
                        } catch (RecordStoreNotOpenException e) {
                            e.printStackTrace();
                            RecordStore.deleteRecordStore(strArrListRecordStores[index3]);
                        }
                    }
                } catch (RecordStoreException unused) {
                }
            }
            Application.instance.playerCount = (byte) 0;
            Application.instance.selectedPlayerProfileIndex = (byte) -1;
        }
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final boolean activate(byte context) {
        choosingDebugger = true;
        return true;
    }

    private void setLine(String text, int lineIndex) {
        if (lineIndex < DebugLimits.MAX_LINES) {
            this.lines[lineIndex] = text;
        }
    }

    public static DebugScreen getOrCreate(String title) {
        DebugScreen debugScreen;
        if (debuggerCount == 0) {
            return new DebugScreen(title);
        }
        int scanIndex = 0;
        while (true) {
            try {
                if (scanIndex >= debuggerCount) {
                    debugScreen = new DebugScreen(title);
                    break;
                }
                if (debuggers[scanIndex].title.equals(title)) {
                    debugScreen = debuggers[scanIndex];
                    break;
                }
                scanIndex++;
            } catch (Exception unused) {
                debugScreen = new DebugScreen(title);
            }
        }
        return debugScreen;
    }
}
