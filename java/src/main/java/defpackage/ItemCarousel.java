package defpackage;

import javax.microedition.lcdui.Graphics;

/* JADX INFO: renamed from: i */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:i.class */
public final class ItemCarousel implements Screen {
    private int boundsX;
    private int boundsY;
    private int visibleWidth;
    private int visibleHeight;
    private int selectedItemOffsetX;
    private int scrollOffsetX;
    public ItemCarousel linkedCarousel;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    private int[] equipmentSlotX = new int[EquipmentSlot.PANEL_ANCHOR_COUNT];
    private int[] equipmentSlotY = new int[EquipmentSlot.PANEL_ANCHOR_COUNT];

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public int playerItemCount;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    public static int counterpartyItemCount;
    public static int playerSelectedIndex;
    public static int counterpartySelectedIndex;
    public int contentWidth;
    public static int context;

    public ItemCarousel(int boundsX, int boundsY, int visibleWidth, int visibleHeight) {
        this.boundsX = 10;
        this.boundsY = 10;
        this.visibleWidth = MainMenuScreen.logicalWidth - (2 * this.boundsX);
        this.visibleHeight = 30;
        this.boundsX = boundsX;
        this.boundsY = boundsY;
        this.visibleWidth = visibleWidth;
        this.visibleHeight = visibleHeight;
    }

    private void initializeEquipmentSlots() {
        byte b = 0;
        while (true) {
            byte scan2 = b;
            if (scan2 >= EquipmentSlot.PANEL_ANCHOR_COUNT) {
                return;
            }
            this.equipmentSlotX[scan2] = ResourceManager.compositePartX(SpriteId.EQUIPMENT_SLOT_PANEL, scan2);
            this.equipmentSlotY[scan2] = ResourceManager.compositePartY(SpriteId.EQUIPMENT_SLOT_PANEL, scan2);
            b = (byte) (scan2 + 1);
        }
    }

    private void drawEquippedItems(Graphics graphics) {
        graphics.setClip(0, 0, Hud.viewportWidth, Hud.viewportHeight);
        byte b = 0;
        while (true) {
            byte scan2 = b;
            if (scan2 >= EquipmentSlot.COUNT) {
                return;
            }
            if (GameState.equippedItemIdsBySlot[scan2] != -1) {
                ResourceManager.drawCompositeSprite(graphics, itemSpriteId(GameState.equippedItemIdsBySlot[scan2]), this.equipmentSlotX[scan2 * 2], this.equipmentSlotY[scan2 * 2]);
            }
            b = (byte) (scan2 + 1);
        }
    }

    private void drawEquippedItemOutline(Graphics graphics, int selectedItemId) {
        graphics.setClip(0, 0, Hud.viewportWidth, Hud.viewportHeight);
        graphics.setColor(15637809);
        graphics.setStrokeStyle(0);
        byte b = 0;
        while (true) {
            byte scan2 = b;
            if (scan2 >= EquipmentSlot.COUNT) {
                return;
            }
            if (GameState.inventoryItemIds[selectedItemId] == GameState.equippedItemIdsBySlot[scan2]) {
                int slotLeft = this.equipmentSlotX[scan2 * 2];
                int slotTop = this.equipmentSlotY[scan2 * 2];
                graphics.drawRect(slotLeft, slotTop, this.equipmentSlotX[(scan2 * 2) + 1] - slotLeft, this.equipmentSlotY[(scan2 * 2) + 1] - slotTop);
            }
            b = (byte) (scan2 + 1);
        }
    }

    /**
     * Draws the visible run of items for the active carousel context.
     *
     * <p>The original keeps three physically separate loops rather than one
     * parameterised loop, and they are not equivalent: the player-inventory
     * path (contexts 1/3/5) enters its loop with <em>no</em> array-length
     * guard, while only the pickup and merchant paths check
     * {@code arraylength} first. Merging them adds a guard the inventory path
     * never had, so the per-case structure is preserved here.</p>
     */
    private void drawItems(Graphics graphics) {
        int itemIndex = 0;
        int horizontalOffset = 0;
        switch (context) {
            case CarouselContext.EQUIPMENT:
                drawEquippedItems(graphics);
                graphics.setClip(this.boundsX, 0, Hud.viewportWidth, Hud.viewportHeight);
                // falls through to the shared player-inventory loop
            case CarouselContext.TRANSFER_PLAYER:
            case CarouselContext.TRADE_PLAYER:
                do {
                    int drawX = this.boundsX + horizontalOffset + this.scrollOffsetX;
                    ResourceManager.drawCompositeSprite(graphics, itemSpriteId(GameState.inventoryItemIds[itemIndex]), drawX, this.boundsY);
                    horizontalOffset += ResourceManager.compositeWidth(itemSpriteId(GameState.inventoryItemIds[itemIndex++]));
                } while (itemIndex < this.playerItemCount
                        && horizontalOffset + this.scrollOffsetX < this.visibleWidth);
                return;
            case CarouselContext.TRANSFER_PICKUP:
                if (GameState.pickupItemIds.length == 0) {
                    return;
                }
                do {
                    int drawX = this.boundsX + horizontalOffset + this.scrollOffsetX;
                    ResourceManager.drawCompositeSprite(graphics, itemSpriteId(GameState.pickupItemIds[itemIndex]), drawX, this.boundsY);
                    horizontalOffset += ResourceManager.compositeWidth(itemSpriteId(GameState.pickupItemIds[itemIndex++]));
                } while (itemIndex < counterpartyItemCount
                        && horizontalOffset + this.scrollOffsetX < this.visibleWidth);
                return;
            case CarouselContext.TRADE_MERCHANT:
                if (GameState.merchantItemIds.length == 0) {
                    return;
                }
                do {
                    int drawX = this.boundsX + horizontalOffset + this.scrollOffsetX;
                    ResourceManager.drawCompositeSprite(graphics, itemSpriteId(GameState.merchantItemIds[itemIndex]), drawX, this.boundsY);
                    horizontalOffset += ResourceManager.compositeWidth(itemSpriteId(GameState.merchantItemIds[itemIndex++]));
                } while (itemIndex < counterpartyItemCount
                        && horizontalOffset + this.scrollOffsetX < this.visibleWidth);
                return;
            default:
        }
    }

    public final void drawSelectionOutline(Graphics graphics) {
        int selectedSlot = playerSelectedIndex;
        short[] items = GameState.inventoryItemIds;
        switch (context) {
            case CarouselContext.EQUIPMENT:
            case CarouselContext.TRANSFER_PLAYER:
            case CarouselContext.TRADE_PLAYER:
                items = GameState.inventoryItemIds;
                selectedSlot = playerSelectedIndex;
                break;
            case CarouselContext.TRANSFER_PICKUP:
                items = GameState.pickupItemIds;
                selectedSlot = counterpartySelectedIndex;
                break;
            case CarouselContext.TRADE_MERCHANT:
                items = GameState.merchantItemIds;
                selectedSlot = counterpartySelectedIndex;
                break;
        }
        int outlineColor = 1106120;
        if (context == CarouselContext.EQUIPMENT && GameState.isItemEquipped(GameState.inventoryItemIds[selectedSlot])) {
            outlineColor = 15637809;
            drawEquippedItemOutline(graphics, selectedSlot);
        }
        if (context == CarouselContext.TRADE_PLAYER || context == CarouselContext.TRADE_MERCHANT || context == CarouselContext.TRANSFER_PLAYER || context == CarouselContext.TRANSFER_PICKUP) {
            outlineColor = 15637809;
        }
        graphics.setColor(outlineColor);
        graphics.setStrokeStyle(0);
        int iC = ResourceManager.compositeWidth(itemSpriteId(items[selectedSlot]));
        int iMin = Math.min(ResourceManager.compositeHeight(itemSpriteId(items[selectedSlot])), ResourceManager.compositeHeight(SpriteId.ITEM_SELECTION_OUTLINE) - 10);
        graphics.setClip(this.boundsX, 0, Hud.viewportWidth, Hud.viewportHeight);
        graphics.drawRect(this.boundsX + this.selectedItemOffsetX + this.scrollOffsetX, this.boundsY, iC, iMin);
    }

    /** Original serialized-ID boundary retained for inventory arrays and saves. */
    private static int itemSpriteId(short rawItemType) {
        return itemSpriteId(ItemType.fromRawIdOrNull(rawItemType));
    }

    private static int itemSpriteId(ItemType itemType) {
        if (itemType == null) {
            return SpriteId.MISSING;
        }
        switch (itemType) {
            case FIELD_FIRST_AID_KIT: return 73;
            case MILITARY_FIRST_AID_KIT: return 74;
            case ANTI_RADIATION_COMPLEX: return 65;
            case UNRESOLVED_104: return 58;
            case UNRESOLVED_105: return SpriteId.MISSING;
            case UNRESOLVED_106: return 57;
            case AKS_74U_MAGAZINE: return 54;
            case GROZA_OC_14_MAGAZINE: return 55;
            case ENFIELD_L85S_MAGAZINE: return 56;
            case LEATHER_JACKET: return 61;
            case CHAIN_ARMOR_JACKET: return 63;
            case MERCENARY_OVERALLS: return 64;
            case SEVA_FLAK_JACKET: return 62;
            case STALKER_OVERALLS: return 59;
            case ECOLOGIST_SSP_99: return 60;
            case FORT_12_PISTOL: return 53;
            case AK_47: return 50;
            case GROZA_OC_14: return 51;
            case ENFIELD_L85S: return 52;
            case JELLYFISH: return 71;
            case FIREBALL: return 67;
            case CRYSTAL: return 70;
            case FLASH: return 69;
            case MOONLIGHT: return 68;
            case BATTERY: return 66;
            case HOLLOW: return 72;
            default: return SpriteId.MISSING;
        }
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void keyPressed(int gameAction) {
        int itemCount = 0;
        int selectedIndex = 0;
        short[] items = GameState.inventoryItemIds;
        ScrollableTextScreen.resetAutoScroll();
        switch (context) {
            case CarouselContext.EQUIPMENT:
            case CarouselContext.TRANSFER_PLAYER:
            case CarouselContext.TRADE_PLAYER:
                itemCount = playerSelectedIndex;
                selectedIndex = this.playerItemCount;
                items = GameState.inventoryItemIds;
                break;
            case CarouselContext.TRANSFER_PICKUP:
                itemCount = counterpartySelectedIndex;
                selectedIndex = counterpartyItemCount;
                items = GameState.pickupItemIds;
                break;
            case CarouselContext.TRADE_MERCHANT:
                itemCount = counterpartySelectedIndex;
                selectedIndex = counterpartyItemCount;
                items = GameState.merchantItemIds;
                break;
        }
        switch (gameAction) {
            case ScreenAction.LEFT:
                itemCount--;
                if (itemCount >= 0) {
                    this.selectedItemOffsetX -= ResourceManager.compositeWidth(itemSpriteId(items[itemCount]));
                    if ((-this.scrollOffsetX) > this.selectedItemOffsetX) {
                        this.scrollOffsetX = -this.selectedItemOffsetX;
                    }
                } else {
                    itemCount = selectedIndex - 1;
                    if (selectedIndex - 1 > 0) {
                        this.selectedItemOffsetX = this.contentWidth - ResourceManager.compositeWidth(itemSpriteId(items[selectedIndex - 1]));
                        this.scrollOffsetX = this.contentWidth < this.visibleWidth ? 0 : this.visibleWidth - this.contentWidth;
                    }
                }
                break;
            case ScreenAction.SOFT_RIGHT:
                if (context != CarouselContext.EQUIPMENT) {
                    Application.instance.showScreen(UiLayout.mainMenuScreen, MainMenuContext.RESUME_GAMEPLAY);
                    World.setDialogueTriggerCode(GameState.interactionWorldEntityIndex, DialogueTriggerCode.NONE);
                } else {
                    Application.instance.refreshCurrentScreen();
                }
                break;
            case ScreenAction.RIGHT:
                if (itemCount < items.length) {
                    this.selectedItemOffsetX += ResourceManager.compositeWidth(itemSpriteId(items[itemCount]));
                }
                itemCount++;
                if (itemCount >= selectedIndex) {
                    itemCount = 0;
                    this.scrollOffsetX = 0;
                    this.selectedItemOffsetX = 0;
                } else if (itemCount < items.length && (-this.scrollOffsetX) + this.visibleWidth < this.selectedItemOffsetX + ResourceManager.compositeWidth(itemSpriteId(items[itemCount]))) {
                    this.scrollOffsetX = ((-this.selectedItemOffsetX) - ResourceManager.compositeWidth(itemSpriteId(items[itemCount]))) + this.visibleWidth;
                }
                break;
        }
        switch (context) {
            case CarouselContext.EQUIPMENT:
            case CarouselContext.TRANSFER_PLAYER:
            case CarouselContext.TRADE_PLAYER:
                playerSelectedIndex = itemCount;
                this.playerItemCount = selectedIndex;
                break;
            case CarouselContext.TRANSFER_PICKUP:
            case CarouselContext.TRADE_MERCHANT:
                counterpartySelectedIndex = itemCount;
                counterpartyItemCount = selectedIndex;
                break;
        }
        Application.instance.requestRepaint();
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final boolean activate(byte context) {
        ScrollableTextScreen.resetAutoScroll();
        System.gc();
        this.scrollOffsetX = 0;
        this.selectedItemOffsetX = 0;
        this.contentWidth = 0;
        int i = 0;
        try {
            switch (context) {
                case CarouselContext.EQUIPMENT:
                    initializeEquipmentSlots();
                case CarouselContext.TRANSFER_PLAYER:
                case CarouselContext.TRADE_PLAYER:
                    playerSelectedIndex = 0;
                    this.playerItemCount = 0;
                    while (i < GameState.inventoryItemCount) {
                        this.playerItemCount++;
                        int index3 = i;
                        i++;
                        this.contentWidth += ResourceManager.compositeWidth(itemSpriteId(GameState.inventoryItemIds[index3]));
                    }
                    break;
                case CarouselContext.TRANSFER_PICKUP:
                    counterpartyItemCount = 0;
                    counterpartySelectedIndex = 0;
                    while (i < GameState.pickupItemIds.length) {
                        counterpartyItemCount++;
                        int index4 = i;
                        i++;
                        this.contentWidth += ResourceManager.compositeWidth(itemSpriteId(GameState.pickupItemIds[index4]));
                    }
                    break;
                case CarouselContext.TRADE_MERCHANT:
                    counterpartyItemCount = 0;
                    counterpartySelectedIndex = 0;
                    while (i < GameState.merchantItemIds.length) {
                        counterpartyItemCount++;
                        int index5 = i;
                        i++;
                        this.contentWidth += ResourceManager.compositeWidth(itemSpriteId(GameState.merchantItemIds[index5]));
                    }
                    break;
            }
        } catch (Exception e) {
            e.printStackTrace();
        }
        Application.instance.requestRepaint();
        return true;
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void initialize() {
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void render(Graphics graphics) {
        graphics.setClip(this.boundsX, this.boundsY, this.visibleWidth, this.visibleHeight);
        drawItems(graphics);
    }
}
