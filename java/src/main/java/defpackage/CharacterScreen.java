package defpackage;

import javax.microedition.lcdui.Graphics;

/* JADX INFO: renamed from: m */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:m.class */
public final class CharacterScreen implements Screen {
    public byte selectedAttributeIndex;

    public CharacterScreen(InventoryController inventoryController) {
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void initialize() {
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void render(Graphics graphics) {
        ResourceManager.drawCompositeSprite(graphics, SpriteId.CHARACTER_PANEL, 0, 0);
        graphics.setClip(0, 0, MainMenuScreen.logicalWidth, MainMenuScreen.logicalHeight);
        ResourceManager.drawCompositeSprite(GameCanvas.currentGraphics, 86, 0, 0);
        ResourceManager.drawCompositeSprite(GameCanvas.currentGraphics, 85, 0, 0);
        byte[] bArrA = BitmapFont.concatGlyphs(BitmapFont.copyTextGlyphs(39), BitmapFont.unsignedDecimalGlyphs((int) GameState.playerLevel));
        BitmapFont.drawGlyphRange(0, bArrA, 0, bArrA.length, ResourceManager.compositePartX(SpriteId.CHARACTER_STAT_ROWS, 0), ResourceManager.compositePartY(SpriteId.CHARACTER_STAT_ROWS, 0), 4);
        byte[] bArrA2 = attributeAllocationSummary();
        short[] sArrM40a = characterStatValues();
        int rowIndex = this.selectedAttributeIndex == 0 ? 0 : 1;
        int rowY = rowIndex;
        BitmapFont.drawText(rowIndex, TextId.ACCURACY_68, ResourceManager.compositePartX(SpriteId.CHARACTER_STAT_ROWS, 2), ResourceManager.compositePartY(SpriteId.CHARACTER_STAT_ROWS, 2), 4);
        int iA = ResourceManager.compositePartX(SpriteId.CHARACTER_STAT_ROWS, 3);
        int iB = ResourceManager.compositePartY(SpriteId.CHARACTER_STAT_ROWS, 3);
        byte[] bArrM37b = BitmapFont.unsignedDecimalGlyphs((int) bArrA2[0]);
        BitmapFont.drawGlyphRange(rowY, bArrM37b, 0, bArrM37b.length, iA, iB, 6);
        if (this.selectedAttributeIndex == 0) {
            BitmapFont.drawText(rowY, TextId.SYMBOL_67, iA + 10, iB, 5);
        }
        int columnX = this.selectedAttributeIndex == 1 ? 0 : 1;
        int statIndex = columnX;
        BitmapFont.drawText(columnX, TextId.HEALTH_74, ResourceManager.compositePartX(SpriteId.CHARACTER_STAT_ROWS, 4), ResourceManager.compositePartY(SpriteId.CHARACTER_STAT_ROWS, 4), 4);
        int iA2 = ResourceManager.compositePartX(SpriteId.CHARACTER_STAT_ROWS, 5);
        int iB2 = ResourceManager.compositePartY(SpriteId.CHARACTER_STAT_ROWS, 5);
        byte[] bArrM37b2 = BitmapFont.unsignedDecimalGlyphs((int) bArrA2[1]);
        BitmapFont.drawGlyphRange(statIndex, bArrM37b2, 0, bArrM37b2.length, iA2, iB2, 6);
        if (this.selectedAttributeIndex == 1) {
            BitmapFont.drawText(statIndex, TextId.SYMBOL_67, iA2 + 10, iB2, 5);
        }
        int value5 = this.selectedAttributeIndex == 2 ? 0 : 1;
        int value6 = value5;
        BitmapFont.drawText(value5, TextId.STRENGTH_75, ResourceManager.compositePartX(SpriteId.CHARACTER_STAT_ROWS, 6), ResourceManager.compositePartY(SpriteId.CHARACTER_STAT_ROWS, 6), 4);
        int iA3 = ResourceManager.compositePartX(SpriteId.CHARACTER_STAT_ROWS, 7);
        int iB3 = ResourceManager.compositePartY(SpriteId.CHARACTER_STAT_ROWS, 7);
        byte[] bArrM37b3 = BitmapFont.unsignedDecimalGlyphs((int) bArrA2[2]);
        BitmapFont.drawGlyphRange(value6, bArrM37b3, 0, bArrM37b3.length, iA3, iB3, 6);
        if (this.selectedAttributeIndex == 2) {
            BitmapFont.drawText(value6, TextId.SYMBOL_67, iA3 + 10, iB3, 5);
        }
        short[] sArrA = BitmapFont.numberSpriteIds((int) sArrM40a[0], true);
        sArrA[sArrA.length - 1] = (short) (sArrM40a[0] < 0 ? SpriteId.STAT_NEGATIVE_GLYPH : SpriteId.STAT_POSITIVE_GLYPH);
        BitmapFont.drawSpriteRun(sArrA, ResourceManager.compositePartX(SpriteId.CHARACTER_STAT_ROWS, 14), ResourceManager.compositePartY(SpriteId.CHARACTER_STAT_ROWS, 14), 10);
        short[] sArrA2 = BitmapFont.numberSpriteIds((int) sArrM40a[1], true);
        sArrA2[sArrA2.length - 1] = SpriteId.MISSING;
        BitmapFont.drawSpriteRun(sArrA2, ResourceManager.compositePartX(SpriteId.CHARACTER_STAT_ROWS, 15), ResourceManager.compositePartY(SpriteId.CHARACTER_STAT_ROWS, 15), 10);
        short[] sArrA3 = BitmapFont.numberSpriteIds((int) sArrM40a[2], true);
        sArrA3[sArrA3.length - 1] = (short) (sArrM40a[2] < 0 ? SpriteId.STAT_NEGATIVE_GLYPH : SpriteId.STAT_POSITIVE_GLYPH);
        BitmapFont.drawSpriteRun(sArrA3, ResourceManager.compositePartX(SpriteId.CHARACTER_STAT_ROWS, 16), ResourceManager.compositePartY(SpriteId.CHARACTER_STAT_ROWS, 16), 10);
        short[] sArrA4 = BitmapFont.numberSpriteIds((int) sArrM40a[3], true);
        sArrA4[sArrA4.length - 1] = (short) (sArrM40a[3] < 0 ? SpriteId.STAT_NEGATIVE_GLYPH : SpriteId.STAT_POSITIVE_GLYPH);
        BitmapFont.drawSpriteRun(sArrA4, ResourceManager.compositePartX(SpriteId.CHARACTER_STAT_ROWS, 17), ResourceManager.compositePartY(SpriteId.CHARACTER_STAT_ROWS, 17), 10);
        short[] sArrA5 = BitmapFont.numberSpriteIds((int) sArrM40a[4], true);
        sArrA5[sArrA5.length - 1] = (short) (sArrM40a[4] < 0 ? SpriteId.STAT_NEGATIVE_GLYPH : SpriteId.STAT_POSITIVE_GLYPH);
        BitmapFont.drawSpriteRun(sArrA5, ResourceManager.compositePartX(SpriteId.CHARACTER_STAT_ROWS, 18), ResourceManager.compositePartY(SpriteId.CHARACTER_STAT_ROWS, 18), 10);
        byte[] bArrA3 = BitmapFont.concatGlyphs(BitmapFont.copyTextGlyphs(77), BitmapFont.unsignedDecimalGlyphs((int) bArrA2[4]));
        BitmapFont.drawGlyphRange(1, bArrA3, 0, bArrA3.length, ResourceManager.compositePartX(SpriteId.CHARACTER_STAT_ROWS, 12), ResourceManager.compositePartY(SpriteId.CHARACTER_STAT_ROWS, 12), 4);
        byte[] bArrA4 = BitmapFont.concatGlyphs(BitmapFont.unsignedDecimalGlyphs(GameState.maximumCarryWeightTenths / 10), BitmapFont.copyTextGlyphs(64));
        BitmapFont.drawGlyphRange(0, bArrA4, 0, bArrA4.length, ResourceManager.compositePartX(SpriteId.CHARACTER_STAT_ROWS, 13), ResourceManager.compositePartY(SpriteId.CHARACTER_STAT_ROWS, 13), 5);
        int index7 = ResourceManager.compositePartBounds(SpriteId.CHARACTER_PANEL, 5, 8)[2] + ResourceManager.compositePartBounds(SpriteId.CHARACTER_PANEL, 5, 9)[2] + ResourceManager.compositePartBounds(SpriteId.CHARACTER_PANEL, 5, 10)[2];
        int index8 = (ResourceManager.compositePartBounds(SpriteId.CHARACTER_PANEL, 5, 8)[3] / 3) - 1;
        int index9 = ResourceManager.compositePartBounds(SpriteId.CHARACTER_PANEL, 5, 8)[0];
        int index10 = ResourceManager.compositePartBounds(SpriteId.CHARACTER_PANEL, 5, 8)[1] + index8 + 1;
        GameCanvas.currentGraphics.setColor(1594115);
        GameCanvas.currentGraphics.fillRect(index9, index10, (index7 * GameState.playerLevel) / 10, index8 / 3);
        GameCanvas.currentGraphics.setColor(2670136);
        GameCanvas.currentGraphics.fillRect(index9, index10 + (index8 / 3), (index7 * GameState.playerLevel) / 10, index8 / 3);
        GameCanvas.currentGraphics.setColor(1594115);
        GameCanvas.currentGraphics.fillRect(index9, index10 + ((2 * index8) / 3), (index7 * GameState.playerLevel) / 10, index8 / 3);
        Hud.drawSoftKeys(1, 0, 391, true);
        Hud.drawSoftKeys(0, 1, 6, true);
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void keyPressed(int i) {
        switch (i) {
            case ScreenAction.UP:
                this.selectedAttributeIndex = (byte) (this.selectedAttributeIndex - 1);
                if (this.selectedAttributeIndex == -1) {
                    this.selectedAttributeIndex = (byte) 2;
                }
                break;
            case ScreenAction.SOFT_RIGHT:
                Application.instance.showScreen(UiLayout.listMenuScreen, ListMenuContext.PAUSE_MENU);
                break;
            case ScreenAction.SOFT_LEFT:
                GameState.upgradeAttribute(this.selectedAttributeIndex);
                break;
            case ScreenAction.DOWN:
                this.selectedAttributeIndex = (byte) (this.selectedAttributeIndex + 1);
                if (this.selectedAttributeIndex > 2) {
                    this.selectedAttributeIndex = (byte) 0;
                }
                break;
        }
        Application.instance.requestRepaint();
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final boolean activate(byte b) {
        return true;
    }

    /**
     * Upgrade panel columns: accuracy upgrades, health upgrades, carry-capacity
     * upgrades, reserved zero, unspent points, and total point budget.
     */
    private static byte[] attributeAllocationSummary() {
        return new byte[]{GameState.attributeUpgradeCounts[0], GameState.attributeUpgradeCounts[1], GameState.attributeUpgradeCounts[2], 0, (byte) (GameState.playerLevel - ((byte) ((GameState.attributeUpgradeCounts[0] + GameState.attributeUpgradeCounts[1]) + GameState.attributeUpgradeCounts[2]))), (byte) GameState.playerLevel};
    }

    /* JADX INFO: renamed from: a, reason: collision with other method in class */
    /**
     * Character panel columns: accuracy %, maximum health, bullet defense %,
     * radiation defense %, and anomaly defense %.
     */
    private static short[] characterStatValues() {
        return new short[]{GameState.weaponAccuracyPercent, GameState.maximumHealth, GameState.bulletDefensePercent, GameState.radiationDefensePercent, GameState.anomalyDefensePercent};
    }
}
