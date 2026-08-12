package defpackage;

import java.util.Vector;
import javax.microedition.lcdui.Graphics;

/* JADX INFO: renamed from: d */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:d.class */
public final class ScrollableTextScreen implements Screen {
    public int headerLeftX;
    public int headerRightX;
    public int headerTopY;
    public int contentBottomY;
    public int contentLeftX;
    public int contentWidth;
    public int contentTopY;
    public int contentHeight;
    public int textYOffset;
    public int wrappedLineCountScratch;
    public int bodyTextHeight;
    public int lineHeight;
    public int headerTextId;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public byte[] attributeValues;
    public int bodyTextId;
    private static int scrollOffsetPixels;
    private static int scrollCycleStartedAtMillis;
    public static int lastAutoScrollElapsedMillis;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public byte[][] attributeLabels;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    public byte[][] attributeSuffixes;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static Vector wrappedLinesScratch = new Vector();

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void initialize() {
        this.headerTextId = -1;
        this.attributeValues = null;
        this.bodyTextId = -1;
    }

    public static void resetAutoScroll() {
        scrollOffsetPixels = 0;
        scrollCycleStartedAtMillis = (int) System.currentTimeMillis();
        lastAutoScrollElapsedMillis = 0;
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void render(Graphics graphics) {
        int iCurrentTimeMillis;
        this.contentTopY = this.headerTopY + renderHeaderText(0, this.headerTextId);
        this.contentHeight = this.contentBottomY - this.contentTopY;
        int iA = renderAttributeRows(this.attributeValues);
        this.bodyTextHeight = renderLocalizedText(1, this.bodyTextId, iA, true)[0];
        if (this.bodyTextHeight >= this.contentHeight && (iCurrentTimeMillis = (int) (System.currentTimeMillis() - ((long) scrollCycleStartedAtMillis))) >= 3000 && iCurrentTimeMillis - lastAutoScrollElapsedMillis >= 200) {
            lastAutoScrollElapsedMillis = iCurrentTimeMillis;
            scrollOffsetPixels += this.lineHeight / 4;
            if ((iA - scrollOffsetPixels) + this.bodyTextHeight < iA + (this.contentHeight / 2)) {
                resetAutoScroll();
            }
        }
        Application.instance.requestRepaint();
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final void keyPressed(int gameAction) {
    }

    @Override // defpackage.Screen
    /* JADX INFO: renamed from: a */
    public final boolean activate(byte context) {
        return true;
    }

    public final void setHeaderBounds(int leftX, int rightX, int topY) {
        this.headerLeftX = leftX;
        this.headerRightX = rightX;
        this.headerTopY = topY;
    }

    public final void setContentBounds(int leftX, int topY, int width, int height) {
        this.contentLeftX = leftX;
        this.contentTopY = topY;
        this.contentWidth = width;
        this.contentHeight = height;
        this.contentBottomY = height + topY;
    }

    private int renderAttributeRows(byte[] values) {
        if (values == null) {
            return 0;
        }
        int iA = BitmapFont.fontHeight(1) + 0;
        int rowIndex = 0;
        for (int rowY = 0; rowY < values.length; rowY++) {
            if (values[rowY] != -1) {
                int[] iArrA = renderWrappedBytes(1, this.attributeLabels[rowY], rowIndex, true);
                int rowTop = rowIndex + iArrA[0];
                byte[] bArrA = BitmapFont.concatGlyphs(BitmapFont.unsignedDecimalGlyphs((int) values[rowY]), this.attributeSuffixes[rowY]);
                if (this.contentWidth - iArrA[1] <= BitmapFont.measureGlyphRange(1, bArrA, 0, bArrA.length)) {
                    rowTop += iA;
                }
                renderWrappedBytes(1, bArrA, rowTop, false);
                rowIndex = rowTop + iA;
            }
        }
        return rowIndex + iA;
    }

    private int[] renderWrappedBytes(int fontIndex, byte[] glyphs, int topY, boolean measureOnly) {
        int iB;
        if (glyphs == null) {
            return new int[]{0, 0};
        }
        this.lineHeight = BitmapFont.fontHeight(fontIndex) + 0;
        GameCanvas.currentGraphics.setClip(this.contentLeftX, this.contentTopY, this.contentWidth, this.contentHeight);
        int lineY = 0;
        this.wrappedLineCountScratch = 0;
        byte bM35a = BitmapFont.textGlyphAt(63, 0);
        int[] result = new int[2];
        do {
            iB = BitmapFont.fitEndIndex(fontIndex, glyphs, lineY, this.contentWidth);
            if (glyphs[iB] != bM35a && iB < glyphs.length - 1) {
                int iA = BitmapFont.lastIndexOfGlyph(glyphs, bM35a, iB);
                iB = (iA == -1 || iA == lineY) ? iB : iA;
            }
            BitmapFont.drawGlyphRange(fontIndex, glyphs, lineY, iB + 1, measureOnly ? this.contentLeftX : this.contentLeftX + this.contentWidth, this.contentTopY + topY + (this.wrappedLineCountScratch * this.lineHeight) + this.textYOffset, measureOnly ? 0 : 10);
            if (iB == glyphs.length - 1) {
                result[1] = BitmapFont.measureGlyphRange(fontIndex, glyphs, lineY, iB);
            }
            this.wrappedLineCountScratch++;
            lineY = iB;
        } while (iB < glyphs.length - 1);
        result[0] = this.lineHeight * this.wrappedLineCountScratch;
        return result;
    }

    private int[] renderLocalizedText(int fontIndex, int textId, int topY, boolean measureOnly) {
        if (textId == -1) {
            return new int[]{0, 0};
        }
        wrappedLinesScratch = BitmapFont.wrapText(textId, this.contentWidth, fontIndex);
        this.lineHeight = BitmapFont.fontHeight(fontIndex) + 0;
        GameCanvas.currentGraphics.setClip(this.contentLeftX, this.contentTopY, this.contentWidth, this.contentHeight);
        int[] result = new int[2];
        BitmapFont.drawWrappedText(textId, measureOnly ? this.contentLeftX : this.contentLeftX + this.contentWidth, (((this.contentTopY + topY) + (this.wrappedLineCountScratch * this.lineHeight)) + this.textYOffset) - scrollOffsetPixels, 0, fontIndex, GameCanvas.currentGraphics, 0, -1, wrappedLinesScratch);
        result[0] = BitmapFont.fontHeight(fontIndex) * wrappedLinesScratch.size();
        return result;
    }

    private int renderHeaderText(int fontIndex, int textId) {
        int iB;
        if (textId == -1) {
            return 0;
        }
        byte[] bArrM36a = BitmapFont.copyTextGlyphs(textId);
        int lineIndex = 0;
        int lineY = 0;
        byte bM35a = BitmapFont.textGlyphAt(63, 0);
        do {
            iB = BitmapFont.fitEndIndex(fontIndex, bArrM36a, lineIndex, this.headerRightX - this.headerLeftX);
            if (bArrM36a[iB] != bM35a && iB < bArrM36a.length - 1) {
                int iA = BitmapFont.lastIndexOfTextGlyph(textId, bM35a, iB);
                iB = iA == -1 ? iB : iA;
            }
            BitmapFont.drawGlyphRange(fontIndex, bArrM36a, lineIndex, iB + 1, this.headerLeftX, this.headerTopY + (lineY * (BitmapFont.fontHeight(fontIndex) + 0)), 0);
            lineY++;
            lineIndex = iB;
        } while (iB < bArrM36a.length - 1);
        return lineY * (BitmapFont.fontHeight(fontIndex) + 0);
    }
}
