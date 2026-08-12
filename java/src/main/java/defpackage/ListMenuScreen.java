package defpackage;

import java.util.Vector;
import javax.microedition.lcdui.Graphics;

/* JADX INFO: renamed from: c */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:c.class */
public class ListMenuScreen extends FramedScreen {
    public int itemCount;
    public int selectedItemIndex;
    public int scrollOffsetY;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public byte firstVisibleItemIndex;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    public byte visibleRowSpan;

    /* JADX INFO: renamed from: c, reason: collision with other field name */
    public byte redrawMode;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    private IntervalTimer cursorAnimationTimer;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public Graphics currentGraphics;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public int[] itemTextIds;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public Screen[] itemDestinationScreens;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    public byte[] itemDestinationContexts;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    public static int[] settingsItemTextIds = {TextId.SOUNDS_42, TextId.VIBRA_43};

    /* JADX INFO: renamed from: c, reason: collision with other field name */
    public static byte[] settingsItemDestinationContexts = {0, 0};

    /* JADX INFO: renamed from: c, reason: collision with other field name */
    public static int[] pauseMenuItemTextIds = {TextId.RETURN_TEXT_57, TextId.MAIN_MENU_58, TextId.BLANK_0, TextId.INVENTORY_50, TextId.CHARACTER_51, TextId.MAP_56, TextId.MAGAZINE_367};
    public static byte[] pauseMenuItemDestinationContexts = {14, 1, 0, 3, 5, 14, 3};

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static int[][] itemTextIdsByActivationContext = {null, settingsItemTextIds, pauseMenuItemTextIds, null};

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static byte[][] itemDestinationContextsByActivationContext = {null, settingsItemDestinationContexts, pauseMenuItemDestinationContexts, null};

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    public static Screen[] settingsItemDestinationScreens;

    /* JADX INFO: renamed from: c, reason: collision with other field name */
    public static Screen[] pauseMenuItemDestinationScreens;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static Screen[][] itemDestinationScreensByActivationContext;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    private Vector[] wrappedItemLines;

    /* JADX INFO: renamed from: d, reason: collision with other field name */
    private int[] cumulativeExtraHeightThroughItem;
    private int[] extraHeightByItem;
    private int sumOfCumulativeExtraHeights;
    private int totalWrappedLineCount;

    public ListMenuScreen() {
        ((FramedScreen) this).promptTextIdsByRoleAndContext = new short[][]{new short[]{TextId.BLANK_0, TextId.SETTINGS_23, TextId.MENU_37, TextId.MAGAZINE_367, TextId.LOADING_41}, new short[]{TextId.BLANK_0, TextId.BACK_6, TextId.BLANK_0, TextId.BLANK_0, TextId.CANCEL_7}, new short[]{TextId.BLANK_0, TextId.SELECT_10, TextId.SELECT_10, TextId.BACK_6, TextId.LOAD_11}};
        this.secondaryDestinationContextsByContext = new byte[]{0, 1, 0, 2, 0};
        this.firstVisibleItemIndex = (byte) 0;
        this.visibleRowSpan = (byte) Math.min(FramedScreen.contentHeight / UiLayout.listRowHeight, this.itemCount);
        this.cursorAnimationTimer = new IntervalTimer(true, 100L);
        Application.instance.requestRepaint();
    }

    @Override // defpackage.FramedScreen, defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void initialize() {
        settingsItemDestinationScreens = new Screen[]{UiLayout.mainMenuScreenAlias, UiLayout.mainMenuScreenAlias};
        pauseMenuItemDestinationScreens = new Screen[]{UiLayout.mainMenuScreen, UiLayout.mainMenuScreen, UiLayout.mainMenuScreenAlias, UiLayout.inventoryController, UiLayout.inventoryController, UiLayout.mainMenuScreen, UiLayout.listMenuScreen};
        itemDestinationScreensByActivationContext = new Screen[][]{null, settingsItemDestinationScreens, pauseMenuItemDestinationScreens, null};
        ((FramedScreen) this).secondaryDestinationScreensByContext = new Screen[]{UiLayout.mainMenuScreenAlias, UiLayout.mainMenuScreen, UiLayout.mainMenuScreenAlias, UiLayout.listMenuScreen, UiLayout.mainMenuScreenAlias};
    }

    @Override // defpackage.FramedScreen, defpackage.Screen
    /* JADX INFO: renamed from: a */
    public boolean activate(byte b) {
        super.activate(b);
        if (b == 3) {
            this.itemCount = GameState.availableMapLocationCount;
            this.itemTextIds = GameState.availableMapLocationTextIds;
            prepareWrappedItemLayout();
        } else if (!(this instanceof SaveSlotScreen)) {
            this.itemTextIds = itemTextIdsByActivationContext[b];
            this.itemDestinationScreens = itemDestinationScreensByActivationContext[b];
            this.itemDestinationContexts = itemDestinationContextsByActivationContext[b];
            this.itemCount = this.itemTextIds.length;
        }
        ((FramedScreen) this).frameCompositeId = (byte) SpriteId.CONTENT_FRAME;
        this.selectedItemIndex = 0;
        this.firstVisibleItemIndex = (byte) 0;
        this.visibleRowSpan = (byte) Math.min(FramedScreen.contentHeight / (UiLayout.listRowHeight + (b == 3 ? BitmapFont.fontHeight(0) * 3 : 0)), this.itemCount);
        this.scrollOffsetY = 0;
        this.redrawMode = ListRedrawMode.FULL;
        this.cursorAnimationTimer.reset();
        synchronized (this) {
            notifyAll();
        }
        UiLayout.listTextX = ResourceManager.compositePartX(SpriteId.LIST_FRAME, 0);
        return true;
    }

    private void prepareWrappedItemLayout() {
        this.sumOfCumulativeExtraHeights = 0;
        this.totalWrappedLineCount = 0;
        this.cumulativeExtraHeightThroughItem = new int[GameState.availableMapLocationCount];
        this.extraHeightByItem = new int[GameState.availableMapLocationCount];
        this.wrappedItemLines = new Vector[GameState.availableMapLocationCount];
        byte scan = 0;
        while (true) {
            byte itemIndex = scan;
            if (itemIndex >= GameState.availableMapLocationCount) {
                return;
            }
            this.wrappedItemLines[itemIndex] = BitmapFont.wrapText(this.itemTextIds[itemIndex], 80, 0);
            if (itemIndex > 0) {
                this.cumulativeExtraHeightThroughItem[itemIndex] = this.cumulativeExtraHeightThroughItem[itemIndex - 1] + (BitmapFont.fontHeight(0) * (this.wrappedItemLines[itemIndex].size() - 1));
            } else {
                this.cumulativeExtraHeightThroughItem[itemIndex] = BitmapFont.fontHeight(0) * (this.wrappedItemLines[itemIndex].size() - 1);
            }
            this.extraHeightByItem[itemIndex] = BitmapFont.fontHeight(0) * (this.wrappedItemLines[itemIndex].size() - 1);
            this.sumOfCumulativeExtraHeights += this.cumulativeExtraHeightThroughItem[itemIndex];
            this.totalWrappedLineCount += this.wrappedItemLines[itemIndex].size();
            scan = (byte) (itemIndex + 1);
        }
    }

    public void renderItemRow(int itemIndex) {
        if (((FramedScreen) this).selectedContext == ListMenuContext.JOURNAL) {
            BitmapFont.drawWrappedText(this.itemTextIds[itemIndex], UiLayout.listTextX + 2, FramedScreen.contentY + this.scrollOffsetY + (UiLayout.listRowHeight * itemIndex) + 3 + (itemIndex > 0 ? this.cumulativeExtraHeightThroughItem[itemIndex - 1] : 0), 0, 0, GameCanvas.currentGraphics, 0, -1, this.wrappedItemLines[itemIndex]);
            return;
        }
        int styleIndex = 0;
        if (((FramedScreen) this).selectedContext == ListMenuContext.PAUSE_MENU && ((itemIndex == 5 && !GameState.mapAvailable) || (itemIndex == 6 && GameState.availableMapLocationCount == 0))) {
            styleIndex = 1;
        }
        BitmapFont.drawText(styleIndex, this.itemTextIds[itemIndex], UiLayout.listTextX + 2, FramedScreen.contentY + this.scrollOffsetY + (UiLayout.listRowHeight * itemIndex) + 3, 0);
    }

    public final void renderSelectionCursor() {
        int cursorY;
        int cursorSpriteId = 0;
        if (this.itemCount != 0) {
            switch (this.cursorAnimationTimer.poll()) {
                case CursorFrame.FRAME_0:
                    cursorSpriteId = 131;
                    break;
                case CursorFrame.FRAME_1:
                    cursorSpriteId = 132;
                    break;
                case CursorFrame.FRAME_2:
                    cursorSpriteId = 133;
                    break;
                case CursorFrame.FRAME_3:
                    cursorSpriteId = 134;
                    break;
                case CursorFrame.FRAME_4:
                    cursorSpriteId = 135;
                    break;
                case CursorFrame.FRAME_5:
                    cursorSpriteId = 136;
                    break;
                case CursorFrame.FRAME_LAST:
                    cursorSpriteId = 137;
                    this.cursorAnimationTimer.reset();
                    break;
            }
            if (((FramedScreen) this).selectedContext == ListMenuContext.JOURNAL) {
                cursorY = this.selectedItemIndex > 0 ? this.cumulativeExtraHeightThroughItem[this.selectedItemIndex - 1] : 0;
            } else {
                cursorY = 0;
            }
            ResourceManager.drawSprite(this.currentGraphics, cursorSpriteId, (UiLayout.listTextX - 2) - (ResourceManager.spriteWidth(131) >> 1), FramedScreen.contentY + this.scrollOffsetY + (this.selectedItemIndex * UiLayout.listRowHeight) + 3 + cursorY, 17);
        }
    }

    @Override // defpackage.FramedScreen, defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void render(Graphics graphics) {
        this.currentGraphics = graphics;
        switch (this.redrawMode) {
            case ListRedrawMode.FULL:
                FramedScreen.frameRedrawClipX = 0;
                FramedScreen.frameRedrawClipY = 0;
                FramedScreen.frameRedrawClipWidth = MainMenuScreen.logicalWidth;
                FramedScreen.frameRedrawClipHeight = MainMenuScreen.logicalHeight;
                super.render(graphics);
                if (((FramedScreen) this).selectedContext == ListMenuContext.SAVE_SLOTS) {
                    Hud.drawSoftKeys(1, 0, 6, false);
                }
                graphics.setColor(8421504);
                graphics.setClip(FramedScreen.contentX, FramedScreen.contentY, FramedScreen.contentWidth, FramedScreen.contentHeight);
                for (int i = 0; i < this.itemCount; i++) {
                    renderItemRow(i);
                }
                this.redrawMode = ListRedrawMode.ROWS_ONLY;
            case ListRedrawMode.ROWS_ONLY:
                FramedScreen.frameRedrawClipX = FramedScreen.contentX;
                FramedScreen.frameRedrawClipY = FramedScreen.contentY;
                FramedScreen.frameRedrawClipWidth = UiLayout.listTextX - FramedScreen.contentX;
                FramedScreen.frameRedrawClipHeight = FramedScreen.contentHeight;
                super.render(graphics);
                renderSelectionCursor();
                break;
        }
        Application.instance.requestRepaint();
    }

    @Override // defpackage.FramedScreen, defpackage.Screen
    /* JADX INFO: renamed from: a */
    public void keyPressed(int gameAction) {
        switch (gameAction) {
            case ScreenAction.UP:
            case KeyCode.DIGIT_2:
                if (this.selectedItemIndex != 0) {
                    this.selectedItemIndex--;
                    int index2 = ((FramedScreen) this).selectedContext == ListMenuContext.JOURNAL ? this.extraHeightByItem[this.selectedItemIndex] : 0;
                    if (this.selectedItemIndex < this.firstVisibleItemIndex) {
                        this.firstVisibleItemIndex = (byte) (this.firstVisibleItemIndex - 1);
                        this.scrollOffsetY += UiLayout.listRowHeight + index2;
                        this.redrawMode = ListRedrawMode.FULL;
                    }
                    if (((FramedScreen) this).selectedContext == ListMenuContext.PAUSE_MENU && this.selectedItemIndex == 2) {
                        this.selectedItemIndex--;
                    }
                    if (((FramedScreen) this).selectedContext == ListMenuContext.JOURNAL) {
                        this.selectedItemIndex = Math.min(GameState.availableMapLocationCount - 1, this.selectedItemIndex);
                    }
                } else {
                    this.selectedItemIndex = this.itemCount - 1;
                    if (((FramedScreen) this).selectedContext == ListMenuContext.JOURNAL) {
                        this.selectedItemIndex = Math.min(GameState.availableMapLocationCount - 1, this.selectedItemIndex);
                    }
                    this.firstVisibleItemIndex = (byte) Math.max(this.selectedItemIndex - this.visibleRowSpan, 0);
                    this.scrollOffsetY = (-this.firstVisibleItemIndex) * (UiLayout.listRowHeight + (((FramedScreen) this).selectedContext == ListMenuContext.JOURNAL ? BitmapFont.fontHeight(0) * 3 : 0));
                    this.redrawMode = ListRedrawMode.FULL;
                }
                Application.instance.requestRepaint();
                return;
            case ScreenAction.SOFT_RIGHT:
            case ScreenAction.FIRE:
            case KeyCode.DIGIT_5:
                if (this.itemTextIds[this.selectedItemIndex] == 0) {
                    return;
                }
                synchronized (this) {
                }
                if (((FramedScreen) this).selectedContext == ListMenuContext.JOURNAL) {
                    Application.instance.showScreen(((FramedScreen) this).secondaryDestinationScreensByContext[((FramedScreen) this).selectedContext], this.secondaryDestinationContextsByContext[((FramedScreen) this).selectedContext]);
                    return;
                }
                if (((FramedScreen) this).selectedContext == ListMenuContext.PAUSE_MENU && this.selectedItemIndex == 1) {
                    World.unloadWorld();
                    ResourceManager.loadImage(2);
                }
                switch (this.selectedItemIndex) {
                    case ScreenAction.NONE:
                        World.simulationPaused = false;
                        Application.instance.showScreen(this.itemDestinationScreens[this.selectedItemIndex], this.itemDestinationContexts[this.selectedItemIndex]);
                        ResourceManager.releaseUiImages();
                        return;
                    case ScreenAction.RIGHT:
                        if (GameState.mapAvailable) {
                            GameState.enterMapTravelScreen();
                            Application.instance.showScreen(this.itemDestinationScreens[this.selectedItemIndex], this.itemDestinationContexts[this.selectedItemIndex]);
                            return;
                        }
                        return;
                    case ScreenAction.DOWN:
                        if (GameState.availableMapLocationCount != 0) {
                            Application.instance.showScreen(this.itemDestinationScreens[this.selectedItemIndex], this.itemDestinationContexts[this.selectedItemIndex]);
                            return;
                        }
                        return;
                    default:
                        Application.instance.showScreen(this.itemDestinationScreens[this.selectedItemIndex], this.itemDestinationContexts[this.selectedItemIndex]);
                        Application.instance.requestRepaint();
                        return;
                }
            case ScreenAction.SOFT_LEFT:
                if (((FramedScreen) this).selectedContext == ListMenuContext.JOURNAL) {
                    return;
                }
                synchronized (this) {
                }
                Application.instance.showScreen(((FramedScreen) this).secondaryDestinationScreensByContext[((FramedScreen) this).selectedContext], this.secondaryDestinationContextsByContext[((FramedScreen) this).selectedContext]);
                return;
            case ScreenAction.DOWN:
            case KeyCode.DIGIT_8:
                if (this.selectedItemIndex != this.itemCount - 1) {
                    int index3 = 0;
                    if (((FramedScreen) this).selectedContext == ListMenuContext.JOURNAL) {
                        index3 = 1;
                    }
                    if (this.selectedItemIndex == (this.firstVisibleItemIndex + this.visibleRowSpan) - index3) {
                        this.firstVisibleItemIndex = (byte) (this.firstVisibleItemIndex + 1);
                        this.scrollOffsetY -= UiLayout.listRowHeight + (((FramedScreen) this).selectedContext == ListMenuContext.JOURNAL ? this.extraHeightByItem[this.firstVisibleItemIndex - 1] : 0);
                        this.redrawMode = ListRedrawMode.FULL;
                    }
                    this.selectedItemIndex++;
                    if (((FramedScreen) this).selectedContext == ListMenuContext.PAUSE_MENU && this.selectedItemIndex == 2) {
                        this.selectedItemIndex++;
                    }
                    if (((FramedScreen) this).selectedContext == ListMenuContext.JOURNAL) {
                        this.selectedItemIndex = Math.min(GameState.availableMapLocationCount - 1, this.selectedItemIndex);
                    }
                } else {
                    this.selectedItemIndex = 0;
                    this.firstVisibleItemIndex = (byte) this.selectedItemIndex;
                    this.scrollOffsetY = 0;
                    this.redrawMode = ListRedrawMode.FULL;
                }
                Application.instance.requestRepaint();
                return;
            default:
                return;
        }
    }
}
