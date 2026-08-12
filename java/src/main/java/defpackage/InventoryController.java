package defpackage;

import javax.microedition.lcdui.Graphics;

/* JADX INFO: renamed from: f */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:f.class */
public final class InventoryController implements Screen {
    public Screen activeScreen;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public Screen[] screensByContext = new Screen[InventoryContext.COUNT];

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public ItemCarousel playerItemsCarousel;
    public ItemCarousel counterpartyItemsCarousel;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public ScrollableTextScreen itemDescriptionScreen;

    private void initializeSharedWidgets() {
        int iA = ResourceManager.compositePartX(SpriteId.INVENTORY_PANEL, 14);
        int iB = ResourceManager.compositePartY(SpriteId.INVENTORY_PANEL, 14);
        this.playerItemsCarousel = new ItemCarousel(iA, iB + 2, ResourceManager.compositePartX(SpriteId.INVENTORY_PANEL, 15) - iA, ResourceManager.compositePartY(SpriteId.INVENTORY_PANEL, 15) - iB);
        int iA2 = ResourceManager.compositePartX(SpriteId.INVENTORY_PANEL, 0);
        int iB2 = ResourceManager.compositePartY(SpriteId.INVENTORY_PANEL, 0);
        this.counterpartyItemsCarousel = new ItemCarousel(iA2, iB2, ResourceManager.compositePartX(SpriteId.INVENTORY_PANEL, 1) - iA2, ResourceManager.compositePartY(SpriteId.INVENTORY_PANEL, 1) - iB2);
        this.itemDescriptionScreen = new ScrollableTextScreen();
        this.itemDescriptionScreen.attributeLabels = new byte[][]{BitmapFont.copyTextGlyphs(68), BitmapFont.copyTextGlyphs(69), BitmapFont.copyTextGlyphs(70), BitmapFont.copyTextGlyphs(71), BitmapFont.copyTextGlyphs(72), BitmapFont.copyTextGlyphs(73), BitmapFont.copyTextGlyphs(74), BitmapFont.copyTextGlyphs(75)};
        byte[] percentGlyph = {BitmapFont.textGlyphs[BitmapFont.textOffsets[TextId.ABCDEFGHIJKLMNOPQRSTUVWXYZ_60] + 18]};
        this.itemDescriptionScreen.attributeSuffixes = new byte[][]{BitmapFont.copyTextGlyphs(76), BitmapFont.copyTextGlyphs(76), percentGlyph, BitmapFont.copyTextGlyphs(76), BitmapFont.copyTextGlyphs(76), BitmapFont.copyTextGlyphs(76), BitmapFont.copyTextGlyphs(63), BitmapFont.copyTextGlyphs(63)};
    }

    public InventoryController() {
        this.screensByContext[0] = new EmptySceneScreen(this);
        this.screensByContext[1] = new EmptySceneScreen(this);
        this.screensByContext[2] = new EmptySceneScreen(this);
        this.screensByContext[3] = new EquipmentScreen(this);
        this.screensByContext[4] = new EmptySceneScreen(this);
        this.screensByContext[5] = new CharacterScreen(this);
        this.screensByContext[6] = new ItemTransferScreen(this);
        this.screensByContext[7] = new TradeScreen(this);
        initializeSharedWidgets();
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void initialize() {
        for (int i = 0; i < this.screensByContext.length; i++) {
            this.screensByContext[i].initialize();
        }
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void render(Graphics graphics) {
        graphics.setColor(0);
        graphics.fillRect(0, 0, MainMenuScreen.logicalWidth, MainMenuScreen.logicalHeight);
        this.activeScreen.render(graphics);
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void keyPressed(int i) {
        this.activeScreen.keyPressed(i);
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final boolean activate(byte b) {
        this.activeScreen = this.screensByContext[b];
        this.activeScreen.activate(b);
        return true;
    }
}
