package defpackage;

import javax.microedition.lcdui.Graphics;

/* JADX INFO: renamed from: l */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:l.class */
public final class EquipmentScreen implements Screen {
    public ScrollableTextScreen itemDescriptionScreen;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public ItemCarousel itemCarousel;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public InventoryController inventoryController;

    public EquipmentScreen(InventoryController inventoryController) {
        this.inventoryController = inventoryController;
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void initialize() {
    }

    public static short itemDescriptionTextId(short s) {
        return (short) (TextId.FIELD_FIRST_AID_SET_311 + (s - ItemId.FIELD_FIRST_AID_KIT));
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void render(Graphics graphics) {
        ResourceManager.drawCompositeSprite(graphics, SpriteId.EQUIPMENT_BACKGROUND, 0, 0);
        graphics.setClip(0, 0, MainMenuScreen.logicalWidth, MainMenuScreen.logicalHeight);
        Hud.drawSoftKeys(0, 1, 6, true);
        ResourceManager.drawCompositeSprite(GameCanvas.currentGraphics, 77, 0, 0);
        ResourceManager.drawCompositeSprite(GameCanvas.currentGraphics, 79, 0, 0);
        byte[] weightGlyphs = BitmapFont.concatGlyphs(BitmapFont.concatGlyphs(BitmapFont.tenthsDecimalGlyphs(GameState.currentCarryWeightTenths), BitmapFont.copyTextGlyphs(65)), BitmapFont.concatGlyphs(BitmapFont.unsignedDecimalGlyphs(GameState.maximumCarryWeightTenths / 10), BitmapFont.copyTextGlyphs(64)));
        BitmapFont.drawGlyphRangeWithDecimalPoint(1, weightGlyphs, 0, weightGlyphs.length, ResourceManager.compositePartX(SpriteId.EQUIPMENT_SLOT_PANEL, 20), ResourceManager.compositePartY(SpriteId.EQUIPMENT_SLOT_PANEL, 20), 5);
        byte[] itemWeightGlyphs = BitmapFont.concatGlyphs(BitmapFont.tenthsDecimalGlyphs(GameState.itemWeightTenths(GameState.inventoryItemIds[ItemCarousel.playerSelectedIndex])), BitmapFont.copyTextGlyphs(64));
        BitmapFont.drawGlyphRangeWithDecimalPoint(1, itemWeightGlyphs, 0, itemWeightGlyphs.length, ResourceManager.compositePartX(SpriteId.EQUIPMENT_SLOT_PANEL, 19), ResourceManager.compositePartY(SpriteId.EQUIPMENT_SLOT_PANEL, 19), 5);
        short[] sArrA = BitmapFont.numberSpriteIds((int) GameState.moneyBalance, false);
        sArrA[sArrA.length - 1] = 105;
        BitmapFont.drawSpriteRun(sArrA, ResourceManager.compositePartX(SpriteId.EQUIPMENT_SLOT_PANEL, 21), ResourceManager.compositePartY(SpriteId.EQUIPMENT_SLOT_PANEL, 21), 3);
        Hud.drawHealthAndDamageOverlay(true);
        if (!GameState.isItemEquipped(GameState.inventoryItemIds[ItemCarousel.playerSelectedIndex]) || GameState.inventoryItemIds[ItemCarousel.playerSelectedIndex] == 116) {
            Hud.drawSoftKeys(1, 0, 373, true);
        } else {
            Hud.drawSoftKeys(1, 0, 374, true);
        }
        this.inventoryController.itemDescriptionScreen.bodyTextId = itemDescriptionTextId(GameState.inventoryItemIds[ItemCarousel.playerSelectedIndex]);
        this.inventoryController.itemDescriptionScreen.render(graphics);
        ItemCarousel.context = CarouselContext.EQUIPMENT;
        this.inventoryController.playerItemsCarousel.render(graphics);
        this.inventoryController.playerItemsCarousel.drawSelectionOutline(graphics);
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void keyPressed(int i) {
        switch (i) {
            case ScreenAction.LEFT:
                this.itemCarousel.keyPressed(2);
                break;
            case ScreenAction.SOFT_RIGHT:
                Application.instance.showScreen(UiLayout.listMenuScreen, ListMenuContext.PAUSE_MENU);
                break;
            case ScreenAction.SOFT_LEFT:
            case ScreenAction.FIRE:
                if (GameState.isItemEquipped(GameState.inventoryItemIds[ItemCarousel.playerSelectedIndex])) {
                    GameState.deactivateInventoryItem(GameState.inventoryItemIds[ItemCarousel.playerSelectedIndex]);
                } else {
                    GameState.activateInventoryItem(GameState.inventoryItemIds[ItemCarousel.playerSelectedIndex]);
                }
                this.inventoryController.playerItemsCarousel.activate((byte) 1);
                break;
            case ScreenAction.RIGHT:
                this.itemCarousel.keyPressed(5);
                break;
        }
        Application.instance.requestRepaint();
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final boolean activate(byte b) {
        this.itemDescriptionScreen = this.inventoryController.itemDescriptionScreen;
        this.itemDescriptionScreen.initialize();
        int iA = ResourceManager.compositePartX(SpriteId.EQUIPMENT_SLOT_PANEL, 15);
        int iA2 = ResourceManager.compositePartX(SpriteId.EQUIPMENT_SLOT_PANEL, 16);
        int iB = ResourceManager.compositePartY(SpriteId.EQUIPMENT_SLOT_PANEL, 15);
        int iB2 = ResourceManager.compositePartY(SpriteId.EQUIPMENT_SLOT_PANEL, 18);
        this.itemDescriptionScreen.setHeaderBounds(iA, iA2, iB);
        int iA3 = ResourceManager.compositePartX(SpriteId.EQUIPMENT_SLOT_PANEL, 17);
        this.itemDescriptionScreen.setContentBounds(iA3, iB, ResourceManager.compositePartX(SpriteId.EQUIPMENT_SLOT_PANEL, 18) - iA3, iB2 - iB);
        this.itemCarousel = this.inventoryController.playerItemsCarousel;
        this.itemCarousel.activate((byte) 1);
        return true;
    }
}
