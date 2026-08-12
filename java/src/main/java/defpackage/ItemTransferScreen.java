package defpackage;

import javax.microedition.lcdui.Graphics;

/* JADX INFO: renamed from: w */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:w.class */
public final class ItemTransferScreen implements Screen {
    public InventoryController inventoryController;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public Screen activePanel;

    public ItemTransferScreen(InventoryController inventoryController) {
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
            items = GameState.pickupItemIds;
            index = ItemCarousel.counterpartySelectedIndex;
        } else {
            items = GameState.inventoryItemIds;
            index = ItemCarousel.playerSelectedIndex;
        }
        ResourceManager.drawCompositeSprite(graphics, SpriteId.TRANSFER_PANEL, 0, 0);
        graphics.setClip(0, 0, MainMenuScreen.logicalWidth, MainMenuScreen.logicalHeight);
        if (this.activePanel instanceof ItemCarousel) {
            this.inventoryController.itemDescriptionScreen.bodyTextId = EquipmentScreen.itemDescriptionTextId(items[index]);
            this.inventoryController.itemDescriptionScreen.render(graphics);
        } else if (this.activePanel instanceof ScrollableTextScreen) {
            this.inventoryController.itemDescriptionScreen.render(graphics);
        }
        graphics.setClip(0, 0, MainMenuScreen.logicalWidth, MainMenuScreen.logicalHeight);
        ResourceManager.drawCompositeSprite(graphics, SpriteId.TRANSFER_ACTION_ROW, 0, 0);
        ResourceManager.drawCompositeSprite(graphics, SpriteId.TRANSFER_WEIGHT_READOUT, 0, 0);
        if (this.activePanel == this.inventoryController.playerItemsCarousel) {
            Hud.drawSoftKeys(1, 0, 372, true);
        } else {
            Hud.drawSoftKeys(1, 0, 10, true);
        }
        Hud.drawSoftKeys(0, 1, 6, true);
        BitmapFont.drawText(1, TextId.WEIGHT_309, ResourceManager.compositePartX(SpriteId.TRANSFER_COUNTERPARTY, 6), ResourceManager.compositePartY(SpriteId.TRANSFER_COUNTERPARTY, 6), 5);
        byte[] bArrA = BitmapFont.concatGlyphs(BitmapFont.concatGlyphs(BitmapFont.tenthsDecimalGlyphs(GameState.currentCarryWeightTenths), BitmapFont.copyTextGlyphs(65)), BitmapFont.concatGlyphs(BitmapFont.unsignedDecimalGlyphs(GameState.maximumCarryWeightTenths / 10), BitmapFont.copyTextGlyphs(64)));
        BitmapFont.drawGlyphRangeWithDecimalPoint(1, bArrA, 0, bArrA.length, ResourceManager.compositePartX(SpriteId.TRANSFER_COUNTERPARTY, 10), ResourceManager.compositePartY(SpriteId.TRANSFER_COUNTERPARTY, 10), 5);
        byte[] bArrA2 = BitmapFont.concatGlyphs(BitmapFont.tenthsDecimalGlyphs(GameState.itemWeightTenths(items[index])), BitmapFont.copyTextGlyphs(64));
        BitmapFont.drawGlyphRangeWithDecimalPoint(1, bArrA2, 0, bArrA2.length, ResourceManager.compositePartX(SpriteId.TRANSFER_COUNTERPARTY, 7), ResourceManager.compositePartY(SpriteId.TRANSFER_COUNTERPARTY, 7), 5);
        ItemCarousel.context = CarouselContext.TRANSFER_PLAYER;
        this.inventoryController.playerItemsCarousel.render(graphics);
        if (this.activePanel == this.inventoryController.playerItemsCarousel) {
            this.inventoryController.playerItemsCarousel.drawSelectionOutline(graphics);
        }
        ItemCarousel.context = CarouselContext.TRANSFER_PICKUP;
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
                    ItemCarousel.context = CarouselContext.TRANSFER_PLAYER;
                }
                if (this.activePanel == this.inventoryController.counterpartyItemsCarousel) {
                    ItemCarousel.context = CarouselContext.TRANSFER_PICKUP;
                }
                this.activePanel.keyPressed(i);
                break;
            case ScreenAction.SOFT_RIGHT:
                ResourceManager.releaseUiImages();
                Application.instance.showScreen(UiLayout.mainMenuScreen, MainMenuContext.RESUME_GAMEPLAY);
                World.setDialogueTriggerCode(GameState.interactionWorldEntityIndex, DialogueTriggerCode.NONE);
                break;
            case ScreenAction.SOFT_LEFT:
            case ScreenAction.FIRE:
                if (this.activePanel == this.inventoryController.counterpartyItemsCarousel && GameState.pickupItemIds[ItemCarousel.counterpartySelectedIndex] != -1) {
                    GameState.addInventoryItem(GameState.pickupItemIds[ItemCarousel.counterpartySelectedIndex]);
                    GameState.pickupItemIds = PlatformUtil.removeShortAt(GameState.pickupItemIds, ItemCarousel.counterpartySelectedIndex);
                    this.inventoryController.counterpartyItemsCarousel.activate(CarouselContext.TRANSFER_PICKUP);
                    this.inventoryController.playerItemsCarousel.activate(CarouselContext.TRANSFER_PLAYER);
                    if (GameState.pickupItemIds.length == 0) {
                        World.setDialogueTriggerCode(GameState.interactionWorldEntityIndex, DialogueTriggerCode.NONE);
                        ResourceManager.releaseUiImages();
                        Application.instance.showScreen(UiLayout.mainMenuScreen, MainMenuContext.RESUME_GAMEPLAY);
                    } else if (this.activePanel == this.inventoryController.playerItemsCarousel) {
                        if (GameState.isItemEquipped(GameState.inventoryItemIds[ItemCarousel.playerSelectedIndex])) {
                            GameState.deactivateInventoryItem(GameState.inventoryItemIds[ItemCarousel.playerSelectedIndex]);
                        }
                        GameState.removeInventoryItem(GameState.inventoryItemIds[ItemCarousel.playerSelectedIndex]);
                        this.inventoryController.playerItemsCarousel.activate(CarouselContext.TRANSFER_PLAYER);
                        this.inventoryController.counterpartyItemsCarousel.activate(CarouselContext.TRANSFER_PICKUP);
                    }
                } else if (this.activePanel == this.inventoryController.playerItemsCarousel) {
                    if (GameState.isItemEquipped(GameState.inventoryItemIds[ItemCarousel.playerSelectedIndex])) {
                        GameState.deactivateInventoryItem(GameState.inventoryItemIds[ItemCarousel.playerSelectedIndex]);
                    }
                    GameState.removeInventoryItem(GameState.inventoryItemIds[ItemCarousel.playerSelectedIndex]);
                    this.inventoryController.playerItemsCarousel.activate(CarouselContext.TRANSFER_PLAYER);
                    this.inventoryController.counterpartyItemsCarousel.activate(CarouselContext.TRANSFER_PICKUP);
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
        int iA = ResourceManager.compositePartX(SpriteId.TRANSFER_COUNTERPARTY, 2);
        int iA2 = ResourceManager.compositePartX(SpriteId.TRANSFER_COUNTERPARTY, 3);
        int iB = ResourceManager.compositePartY(SpriteId.TRANSFER_COUNTERPARTY, 2);
        int iB2 = ResourceManager.compositePartY(SpriteId.TRANSFER_COUNTERPARTY, 5);
        this.inventoryController.itemDescriptionScreen.setHeaderBounds(iA, iA2, iB);
        int iA3 = ResourceManager.compositePartX(SpriteId.TRANSFER_COUNTERPARTY, 4);
        this.inventoryController.itemDescriptionScreen.setContentBounds(iA3, iB, ResourceManager.compositePartX(SpriteId.TRANSFER_COUNTERPARTY, 5) - iA3, iB2 - iB);
        this.inventoryController.playerItemsCarousel.activate(CarouselContext.TRANSFER_PLAYER);
        this.inventoryController.playerItemsCarousel.linkedCarousel = this.inventoryController.counterpartyItemsCarousel;
        this.inventoryController.counterpartyItemsCarousel.activate(CarouselContext.TRANSFER_PICKUP);
        this.inventoryController.counterpartyItemsCarousel.linkedCarousel = this.inventoryController.playerItemsCarousel;
        this.activePanel = this.inventoryController.playerItemsCarousel;
        return true;
    }
}
