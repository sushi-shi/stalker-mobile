package defpackage;

import javax.microedition.lcdui.Graphics;

/* JADX INFO: renamed from: q */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:q.class */
public final class TradeScreen implements Screen {
    public InventoryController inventoryController;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public Screen activePanel;

    public TradeScreen(InventoryController inventoryController) {
        this.inventoryController = inventoryController;
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void initialize() {
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void render(Graphics graphics) {
        short[] items;
        int index;
        if (this.activePanel == this.inventoryController.counterpartyItemsCarousel) {
            items = GameState.merchantItemIds;
            index = ItemCarousel.counterpartySelectedIndex;
        } else {
            items = GameState.inventoryItemIds;
            index = ItemCarousel.playerSelectedIndex;
        }
        ResourceManager.drawCompositeSprite(graphics, SpriteId.TRADE_PANEL, 0, 0);
        graphics.setClip(0, 0, MainMenuScreen.logicalWidth, MainMenuScreen.logicalHeight);
        if (this.activePanel instanceof ItemCarousel) {
            this.inventoryController.itemDescriptionScreen.bodyTextId = EquipmentScreen.itemDescriptionTextId(items[index]);
            this.inventoryController.itemDescriptionScreen.render(graphics);
        } else if (this.activePanel instanceof ScrollableTextScreen) {
            this.inventoryController.itemDescriptionScreen.render(graphics);
        }
        graphics.setClip(0, 0, MainMenuScreen.logicalWidth, MainMenuScreen.logicalHeight);
        ResourceManager.drawCompositeSprite(graphics, SpriteId.TRADE_PRICE_READOUT, 0, 0);
        ResourceManager.drawCompositeSprite(graphics, SpriteId.TRANSFER_WEIGHT_READOUT, 0, 0);
        if (this.activePanel == this.inventoryController.playerItemsCarousel) {
            Hud.drawSoftKeys(1, 0, 375, true);
        } else {
            Hud.drawSoftKeys(1, 0, 376, true);
        }
        Hud.drawSoftKeys(0, 1, 6, true);
        BitmapFont.drawText(1, TextId.WEIGHT_309, ResourceManager.compositePartX(SpriteId.INVENTORY_PANEL, 6), ResourceManager.compositePartY(SpriteId.INVENTORY_PANEL, 6), 5);
        BitmapFont.drawText(1, TextId.PRICE_310, ResourceManager.compositePartX(SpriteId.INVENTORY_PANEL, 10), ResourceManager.compositePartY(SpriteId.INVENTORY_PANEL, 10), 5);
        byte[] bArrA = BitmapFont.concatGlyphs(BitmapFont.concatGlyphs(BitmapFont.tenthsDecimalGlyphs(GameState.currentCarryWeightTenths), BitmapFont.copyTextGlyphs(65)), BitmapFont.concatGlyphs(BitmapFont.unsignedDecimalGlyphs(GameState.maximumCarryWeightTenths / 10), BitmapFont.copyTextGlyphs(64)));
        BitmapFont.drawGlyphRangeWithDecimalPoint(1, bArrA, 0, bArrA.length, ResourceManager.compositePartX(SpriteId.INVENTORY_PANEL, 12), ResourceManager.compositePartY(SpriteId.INVENTORY_PANEL, 12), 5);
        byte[] bArrA2 = BitmapFont.concatGlyphs(BitmapFont.tenthsDecimalGlyphs(GameState.itemWeightTenths(items[index])), BitmapFont.copyTextGlyphs(64));
        BitmapFont.drawGlyphRangeWithDecimalPoint(1, bArrA2, 0, bArrA2.length, ResourceManager.compositePartX(SpriteId.INVENTORY_PANEL, 7), ResourceManager.compositePartY(SpriteId.INVENTORY_PANEL, 7), 5);
        byte[] bArrA3 = BitmapFont.concatGlyphs(BitmapFont.unsignedDecimalGlyphs(this.activePanel == this.inventoryController.playerItemsCarousel ? GameState.itemPrice(items[index]) / 2 : GameState.itemPrice(items[index])), BitmapFont.copyTextGlyphs(66));
        BitmapFont.drawGlyphRange(1, bArrA3, 0, bArrA3.length, ResourceManager.compositePartX(SpriteId.INVENTORY_PANEL, 11), ResourceManager.compositePartY(SpriteId.INVENTORY_PANEL, 11), 5);
        short[] sArrA = BitmapFont.numberSpriteIds((int) GameState.moneyBalance, false);
        sArrA[sArrA.length - 1] = 105;
        BitmapFont.drawSpriteRun(sArrA, ResourceManager.compositePartX(SpriteId.INVENTORY_PANEL, 13), ResourceManager.compositePartY(SpriteId.INVENTORY_PANEL, 13), 3);
        ItemCarousel.context = CarouselContext.TRADE_PLAYER;
        this.inventoryController.playerItemsCarousel.render(graphics);
        if (this.activePanel == this.inventoryController.playerItemsCarousel) {
            this.inventoryController.playerItemsCarousel.drawSelectionOutline(graphics);
        }
        ItemCarousel.context = CarouselContext.TRADE_MERCHANT;
        this.inventoryController.counterpartyItemsCarousel.render(graphics);
        if (this.activePanel == this.inventoryController.counterpartyItemsCarousel) {
            this.inventoryController.counterpartyItemsCarousel.drawSelectionOutline(graphics);
        }
    }

    private void switchActiveCarousel() {
        this.activePanel = ((ItemCarousel) this.activePanel).linkedCarousel;
        ScrollableTextScreen.resetAutoScroll();
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void keyPressed(int i) {
        switch (i) {
            case ScreenAction.UP:
                if (!(this.activePanel instanceof ItemCarousel)) {
                    this.activePanel.keyPressed(i);
                } else {
                    switchActiveCarousel();
                }
                break;
            case ScreenAction.LEFT:
            case ScreenAction.RIGHT:
                if (this.activePanel == this.inventoryController.playerItemsCarousel) {
                    ItemCarousel.context = CarouselContext.TRADE_PLAYER;
                }
                if (this.activePanel == this.inventoryController.counterpartyItemsCarousel) {
                    ItemCarousel.context = CarouselContext.TRADE_MERCHANT;
                }
                this.activePanel.keyPressed(i);
                break;
            case ScreenAction.SOFT_RIGHT:
                ResourceManager.releaseUiImages();
                Application.instance.showScreen(UiLayout.mainMenuScreen, MainMenuContext.RESUME_GAMEPLAY);
                break;
            case ScreenAction.SOFT_LEFT:
            case ScreenAction.FIRE:
                if (this.activePanel == this.inventoryController.counterpartyItemsCarousel && GameState.merchantItemIds[ItemCarousel.counterpartySelectedIndex] != -1) {
                    GameState.buyItem(GameState.merchantItemIds[ItemCarousel.counterpartySelectedIndex]);
                    this.inventoryController.counterpartyItemsCarousel.activate(CarouselContext.TRADE_MERCHANT);
                    this.inventoryController.playerItemsCarousel.activate(CarouselContext.TRADE_PLAYER);
                    if (GameState.merchantItemIds.length == 0) {
                        ResourceManager.releaseUiImages();
                        Application.instance.showScreen(UiLayout.mainMenuScreen, MainMenuContext.RESUME_GAMEPLAY);
                    } else if (this.activePanel == this.inventoryController.playerItemsCarousel) {
                        GameState.sellItem(GameState.inventoryItemIds[ItemCarousel.playerSelectedIndex]);
                        this.inventoryController.playerItemsCarousel.activate(CarouselContext.TRADE_PLAYER);
                        this.inventoryController.counterpartyItemsCarousel.activate(CarouselContext.TRADE_MERCHANT);
                    }
                } else if (this.activePanel == this.inventoryController.playerItemsCarousel) {
                    GameState.sellItem(GameState.inventoryItemIds[ItemCarousel.playerSelectedIndex]);
                    this.inventoryController.playerItemsCarousel.activate(CarouselContext.TRADE_PLAYER);
                    this.inventoryController.counterpartyItemsCarousel.activate(CarouselContext.TRADE_MERCHANT);
                }
                break;
            case ScreenAction.DOWN:
                if (!(this.activePanel instanceof ItemCarousel)) {
                    this.activePanel.keyPressed(i);
                } else {
                    switchActiveCarousel();
                }
                break;
        }
        Application.instance.requestRepaint();
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final boolean activate(byte b) {
        this.inventoryController.itemDescriptionScreen.initialize();
        int iA = ResourceManager.compositePartX(SpriteId.INVENTORY_PANEL, 2);
        int iA2 = ResourceManager.compositePartX(SpriteId.INVENTORY_PANEL, 3);
        int iB = ResourceManager.compositePartY(SpriteId.INVENTORY_PANEL, 2);
        int iB2 = ResourceManager.compositePartY(SpriteId.INVENTORY_PANEL, 5);
        this.inventoryController.itemDescriptionScreen.setHeaderBounds(iA, iA2, iB);
        int iA3 = ResourceManager.compositePartX(SpriteId.INVENTORY_PANEL, 4);
        this.inventoryController.itemDescriptionScreen.setContentBounds(iA3, iB, ResourceManager.compositePartX(SpriteId.INVENTORY_PANEL, 5) - iA3, iB2 - iB);
        this.inventoryController.playerItemsCarousel.activate(CarouselContext.TRADE_PLAYER);
        this.inventoryController.playerItemsCarousel.linkedCarousel = this.inventoryController.counterpartyItemsCarousel;
        this.inventoryController.counterpartyItemsCarousel.activate(CarouselContext.TRADE_MERCHANT);
        this.inventoryController.counterpartyItemsCarousel.linkedCarousel = this.inventoryController.playerItemsCarousel;
        this.activePanel = this.inventoryController.playerItemsCarousel;
        return true;
    }
}
