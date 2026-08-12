package defpackage;

import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.util.Vector;
import javax.microedition.lcdui.Graphics;
import javax.microedition.lcdui.Image;

/* JADX INFO: renamed from: h */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:h.class */
public final class BitmapFont {
    public static short[] textOffsets;
    public static byte[] textGlyphs;
    public static final byte[][] glyphSourceX = new byte[2][];
    public static final byte[][] glyphSourceY = new byte[2][];
    public static final byte[][] glyphWidths = new byte[2][];
    public static final byte[] fontHeights = new byte[2];
    public static final byte[] fallbackGlyphWidths = new byte[2];
    public static final byte[] glyphSpacing = new byte[2];
    public static final Image[] fontAtlases = new Image[2];
    private static final int[] anchorShiftCounts = {31, 1, 0};
    public static short[] positiveDigitSpriteIds;
    public static short[] negativeDigitSpriteIds;

    private static Image decodePackedFontAtlas(DataInputStream input) throws Exception {
        ByteArrayOutputStream rebuilt = new ByteArrayOutputStream();
        DataOutputStream output = new DataOutputStream(rebuilt);
        output.writeInt(PngFormat.SIGNATURE_HIGH);
        output.writeInt(PngFormat.SIGNATURE_LOW);
        copyPngChunk(input, output, PngFormat.CHUNK_IHDR);
        copyPngChunk(input, output, PngFormat.CHUNK_PLTE);
        copyPngChunk(input, output, PngFormat.CHUNK_TRNS);
        copyPngChunk(input, output, PngFormat.CHUNK_IDAT);
        output.writeInt(0);
        output.writeInt(PngFormat.CHUNK_IEND);
        output.writeInt(PngFormat.IEND_CRC);
        System.gc();
        return Image.createImage(rebuilt.toByteArray(), 0, rebuilt.size());
    }

    /* JADX INFO: renamed from: a, reason: collision with other method in class */
    public static final void loadTextTable(DataInputStream input) throws Exception {
        textOffsets = readShortArray(input, input.readUnsignedShort());
        textGlyphs = readByteArray(input, input.readUnsignedShort());
    }

    public static final void loadFont(DataInputStream input, int fontIndex) throws Exception {
        // Legacy stream contract: an already-loaded slot consumes no bytes. Calling
        // this twice while walking the same sequential pack would desynchronize it.
        if (fontAtlases[fontIndex] == null) {
            int glyphCount = input.readUnsignedByte();
            glyphSourceX[fontIndex] = readByteArray(input, glyphCount);
            glyphSourceY[fontIndex] = readByteArray(input, glyphCount);
            glyphWidths[fontIndex] = readByteArray(input, glyphCount);
            fontHeights[fontIndex] = input.readByte();
            fallbackGlyphWidths[fontIndex] = input.readByte();
            glyphSpacing[fontIndex] = input.readByte();
            fontAtlases[fontIndex] = decodePackedFontAtlas(input);
        }
    }

    private static int anchorOffsetByShift(int anchorShift, int extent) {
        return -(extent >>> anchorShiftCounts[anchorShift]);
    }

    private static int encodeUnsignedDecimalDigits(byte[] digits, int value) {
        int quotient;
        int digitCount = 0;
        int countScan = value;
        do {
            digitCount++;
            quotient = countScan / GlyphFormat.DECIMAL_BASE;
            countScan = quotient;
        } while (quotient != 0);
        int writeIndex = digitCount;
        int remaining = value;
        do {
            writeIndex--;
            digits[writeIndex] = (byte) (remaining % GlyphFormat.DECIMAL_BASE);
            remaining /= GlyphFormat.DECIMAL_BASE;
        } while (writeIndex > 0);
        return digitCount;
    }

    private static int drawGlyph(int fontIndex, int glyphIndex, int x, int y) {
        if (glyphIndex <= GlyphFormat.WRAPPED_GLYPH_THRESHOLD) {
            glyphIndex &= GlyphFormat.GLYPH_INDEX_MASK;
        }
        if (glyphIndex >= 0) {
            GameCanvas.currentGraphics.drawRegion(fontAtlases[fontIndex], glyphSourceX[fontIndex][glyphIndex], glyphSourceY[fontIndex][glyphIndex], glyphWidths[fontIndex][glyphIndex], fontHeights[fontIndex], 0, x, y, 20);
        }
        return glyphAdvance(fontIndex, glyphIndex);
    }

    private static int measureTightGlyphRange(int fontIndex, byte[] glyphs, int first, int last) {
        return measureGlyphRange(fontIndex, glyphs, first, last) - glyphSpacing[fontIndex];
    }

    public static final int fontHeight(int fontIndex) {
        return fontHeights[fontIndex];
    }

    public static final void drawText(int fontIndex, int textId, int x, int y, int anchor) {
        drawGlyphRange(fontIndex, textGlyphs, textOffsets[textId], textOffsets[textId + 1], x, y, anchor);
    }

    public static final void drawGlyphRange(int fontIndex, byte[] glyphs, int first, int last, int x, int y, int anchor) {
        if ((anchor & GlyphFormat.ANCHOR_HORIZONTAL_MASK) != 0) {
            x += anchorOffsetByShift(anchor & GlyphFormat.ANCHOR_HORIZONTAL_MASK, measureTightGlyphRange(fontIndex, glyphs, first, last));
        }
        if (anchor > GlyphFormat.ANCHOR_HORIZONTAL_MASK) {
            y += anchorOffsetByShift(anchor >>> GlyphFormat.ANCHOR_VERTICAL_SHIFT, fontHeight(fontIndex));
        }
        for (int glyphSlot = first; glyphSlot < last; glyphSlot++) {
            x += drawGlyph(fontIndex, glyphs[glyphSlot], x, y);
        }
    }

    public static final void drawGlyphRangeWithDecimalPoint(int fontIndex, byte[] glyphs, int first, int last, int x, int y, int anchor) {
        if ((anchor & GlyphFormat.ANCHOR_HORIZONTAL_MASK) != 0) {
            x += anchorOffsetByShift(anchor & GlyphFormat.ANCHOR_HORIZONTAL_MASK, measureTightGlyphRange(fontIndex, glyphs, first, last));
        }
        if (anchor > GlyphFormat.ANCHOR_HORIZONTAL_MASK) {
            y += anchorOffsetByShift(anchor >>> GlyphFormat.ANCHOR_VERTICAL_SHIFT, fontHeight(fontIndex));
        }
        for (int glyphSlot = first; glyphSlot < last; glyphSlot++) {
            // The original branches rather than using a conditional expression:
            // its bytecode has two separate `iadd`/`istore` sequences joined by
            // a goto, where a ternary would produce one.
            if (glyphs[glyphSlot] == GlyphFormat.DECIMAL_POINT_GLYPH) {
                x += drawGlyph(fontIndex, 63, x, y);
            } else {
                x += drawGlyph(fontIndex, glyphs[glyphSlot], x, y);
            }
        }
    }

    public static final void drawUnsignedInteger(int fontIndex, int value, int x, int y, int anchor) {
        byte[] digits = new byte[GlyphFormat.MAX_DECIMAL_DIGITS];
        drawGlyphRange(fontIndex, digits, 0, encodeUnsignedDecimalDigits(digits, value), x, y, anchor);
    }

    /* JADX INFO: renamed from: a, reason: collision with other method in class */
    private static short[] readShortArray(DataInputStream input, int count) throws Exception {
        short[] values = new short[count];
        for (int index = 0; index < count; index++) {
            values[index] = input.readShort();
        }
        return values;
    }

    /* JADX INFO: renamed from: a, reason: collision with other method in class */
    private static byte[] readByteArray(DataInputStream input, int count) throws Exception {
        byte[] bytes = new byte[count];
        // Original bytecode performs one read and ignores its result. Keep this
        // preservation helper bytecode-faithful; strict ports should use readFully.
        input.read(bytes);
        return bytes;
    }

    private static final void copyPngChunk(DataInputStream input, DataOutputStream output, int chunkType) throws Exception {
        short payloadLength = input.readShort();
        if (payloadLength == -1) {
            return;
        }
        byte[] payloadAndCrc = new byte[payloadLength + PngFormat.CHUNK_TYPE_BYTES];
        // As above, this is the original single-read behavior rather than a
        // guarantee that all chunk data and CRC bytes were consumed.
        input.read(payloadAndCrc);
        output.writeInt(payloadLength);
        output.writeInt(chunkType);
        output.write(payloadAndCrc);
    }

    public static final int glyphAdvance(int fontIndex, int glyphIndex) {
        if (glyphIndex <= GlyphFormat.WRAPPED_GLYPH_THRESHOLD) {
            glyphIndex &= GlyphFormat.GLYPH_INDEX_MASK;
        }
        return (glyphIndex < 0 ? fallbackGlyphWidths[fontIndex] : glyphWidths[fontIndex][glyphIndex]) + glyphSpacing[fontIndex];
    }

    public static final int measureGlyphRange(int fontIndex, byte[] glyphs, int first, int last) {
        int width = 0;
        for (int glyphSlot = first; glyphSlot < last; glyphSlot++) {
            width += glyphAdvance(fontIndex, (int) glyphs[glyphSlot]);
        }
        return width;
    }

    public static int fitEndIndex(int fontIndex, byte[] glyphs, int first, int maxWidth) {
        // The catch exits the loop in retail bytecode and returns the last
        // array index. Earlier source reconstruction accidentally placed it
        // inside an endless loop, contradicting the exception-handler goto.
        int width = 0;
        int glyphSlot = first;
        try {
            while (true) {
                int nextWidth = width + glyphAdvance(fontIndex, (int) glyphs[glyphSlot]);
                width = nextWidth;
                if (nextWidth >= maxWidth) {
                    return glyphSlot - 1;
                }
                glyphSlot++;
            }
        } catch (Exception unused) {
            return glyphs.length - 1;
        }
    }

    public static final int textLength(int textId) {
        return textOffsets[textId + 1] - textOffsets[textId];
    }

    /* JADX INFO: renamed from: a, reason: collision with other method in class */
    public static byte textGlyphAt(int textId, int offset) {
        return textGlyphs[textOffsets[textId] + offset];
    }

    public static int lastIndexOfTextGlyph(int textId, byte glyph, int fromOffset) {
        short textStart = textOffsets[textId];
        if (textOffsets[textId + 1] <= textStart + fromOffset) {
            return -1;
        }
        // Index zero is intentionally excluded by the original loop condition.
        for (int scan = textStart + fromOffset; scan > textStart; scan--) {
            if (glyph == textGlyphs[scan]) {
                return scan - textStart;
            }
        }
        return -1;
    }

    public static int lastIndexOfGlyph(byte[] glyphs, byte glyph, int fromIndex) {
        // Index zero is intentionally excluded by the original loop condition.
        for (int scan = fromIndex; scan > 0; scan--) {
            if (glyph == glyphs[scan]) {
                return scan;
            }
        }
        return -1;
    }

    /* JADX INFO: renamed from: a, reason: collision with other method in class */
    public static byte[] copyTextGlyphs(int textId) {
        if (textId == -1) {
            return null;
        }
        short textStart = textOffsets[textId];
        byte[] glyphs = new byte[textOffsets[textId + 1] - textStart];
        for (int index = 0; index < glyphs.length; index++) {
            glyphs[index] = textGlyphs[textStart + index];
        }
        return glyphs;
    }

    public static byte[] concatGlyphs(byte[] left, byte[] right) {
        byte[] joined = new byte[left.length + right.length];
        for (int index = 0; index < left.length; index++) {
            joined[index] = left[index];
        }
        int length = left.length;
        for (int length2 = left.length; length2 < joined.length; length2++) {
            joined[length2] = right[length2 - length];
        }
        return joined;
    }

    /* JADX INFO: renamed from: b, reason: collision with other method in class */
    public static byte[] unsignedDecimalGlyphs(int value) {
        byte[] digits = new byte[GlyphFormat.MAX_DECIMAL_DIGITS];
        int iA = encodeUnsignedDecimalDigits(digits, value);
        byte[] glyphs = new byte[iA];
        System.arraycopy(digits, 0, glyphs, 0, iA);
        return glyphs;
    }

    public static byte[] tenthsDecimalGlyphs(int tenths) {
        byte[] digits = new byte[GlyphFormat.MAX_DECIMAL_DIGITS];
        int iA = encodeUnsignedDecimalDigits(digits, tenths);
        byte[] glyphs = new byte[iA == 1 ? iA + 2 : iA + 1];
        System.arraycopy(digits, 0, glyphs, 0, iA);
        if (iA == 1) {
            glyphs[iA + 1] = glyphs[0];
            glyphs[iA] = -1;
            glyphs[iA - 1] = 0;
        } else {
            glyphs[iA] = glyphs[iA - 1];
            glyphs[iA - 1] = -1;
        }
        return glyphs;
    }

    public static int drawSpriteRun(short[] spriteIds, int x, int y, int anchor) {
        switch (anchor) {
            case SpriteRunAnchor.HORIZONTAL_CENTER:
                int totalWidth = 0;
                for (short spriteId : spriteIds) {
                    totalWidth += ResourceManager.spriteWidth((int) spriteId);
                }
                int penX = x - (totalWidth / 2);
                ResourceManager.drawSprite(GameCanvas.currentGraphics, spriteIds[0], penX, y, anchor);
                for (int spriteSlot = 1; spriteSlot < spriteIds.length; spriteSlot++) {
                    Graphics graphics = GameCanvas.currentGraphics;
                    short spriteId2 = spriteIds[spriteSlot];
                    int nextPenX = penX + ResourceManager.spriteWidth((int) spriteIds[spriteSlot - 1]) + 1;
                    penX = nextPenX;
                    ResourceManager.drawSprite(graphics, spriteId2, nextPenX, y, anchor);
                }
                break;
            case SpriteRunAnchor.LEFT:
                ResourceManager.drawSprite(GameCanvas.currentGraphics, spriteIds[0], x, y, anchor);
                for (int spriteSlot6 = 1; spriteSlot6 < spriteIds.length; spriteSlot6++) {
                    Graphics graphics2 = GameCanvas.currentGraphics;
                    short spriteId3 = spriteIds[spriteSlot6];
                    int nextPenX3 = x + ResourceManager.spriteWidth((int) spriteIds[spriteSlot6 - 1]) + 1;
                    x = nextPenX3;
                    ResourceManager.drawSprite(graphics2, spriteId3, nextPenX3, y, anchor);
                }
                break;
            case SpriteRunAnchor.RIGHT:
                ResourceManager.drawSprite(GameCanvas.currentGraphics, spriteIds[spriteIds.length - 1], x, y, anchor);
                for (int reverseSlot = spriteIds.length - 2; reverseSlot >= 0; reverseSlot--) {
                    Graphics graphics3 = GameCanvas.currentGraphics;
                    short spriteId4 = spriteIds[reverseSlot];
                    int nextPenX4 = x - (ResourceManager.spriteWidth((int) spriteIds[reverseSlot + 1]) + 1);
                    x = nextPenX4;
                    ResourceManager.drawSprite(graphics3, spriteId4, nextPenX4, y, anchor);
                }
                break;
        }
        return ResourceManager.spriteHeight(spriteIds[0]);
    }

    public static void initializeNumberSpriteIds() {
        positiveDigitSpriteIds = new short[GlyphFormat.MAX_DECIMAL_DIGITS];
        positiveDigitSpriteIds[0] = 94;
        positiveDigitSpriteIds[1] = 95;
        positiveDigitSpriteIds[2] = 96;
        positiveDigitSpriteIds[3] = 97;
        positiveDigitSpriteIds[4] = 98;
        positiveDigitSpriteIds[5] = 99;
        positiveDigitSpriteIds[6] = 100;
        positiveDigitSpriteIds[7] = 101;
        positiveDigitSpriteIds[8] = 102;
        positiveDigitSpriteIds[9] = 103;
        negativeDigitSpriteIds = new short[GlyphFormat.MAX_DECIMAL_DIGITS];
        negativeDigitSpriteIds[0] = 146;
        negativeDigitSpriteIds[1] = 147;
        negativeDigitSpriteIds[2] = 148;
        negativeDigitSpriteIds[3] = 149;
        negativeDigitSpriteIds[4] = 150;
        negativeDigitSpriteIds[5] = 151;
        negativeDigitSpriteIds[6] = 152;
        negativeDigitSpriteIds[7] = 153;
        negativeDigitSpriteIds[8] = 154;
        negativeDigitSpriteIds[9] = 155;
    }

    public static short[] numberSpriteIds(int value, boolean useAlternateSet) {
        short[] spriteIds;
        short spriteId;
        int digitCount;
        short[] spriteIds2 = new short[GlyphFormat.MAX_DECIMAL_DIGITS];
        int index = 9;
        if (value < 0) {
            spriteIds = negativeDigitSpriteIds;
            spriteId = 158;
        } else {
            spriteIds = positiveDigitSpriteIds;
            spriteId = 145;
        }
        int iAbs = Math.abs(value);
        do {
            int digitIndex = index;
            index = digitIndex - 1;
            spriteIds2[digitIndex] = spriteIds[iAbs % GlyphFormat.DECIMAL_BASE];
            digitCount = iAbs / GlyphFormat.DECIMAL_BASE;
            iAbs = digitCount;
        } while (digitCount > 0);
        short[] spriteIds3 = new short[(9 - index) + (useAlternateSet ? 2 : 1)];
        System.arraycopy(spriteIds2, index + 1, spriteIds3, useAlternateSet ? 1 : 0, 9 - index);
        if (useAlternateSet) {
            spriteIds3[0] = spriteId;
        }
        return spriteIds3;
    }

    public static Vector wrapText(int textId, int maxWidth, int fontIndex) {
        // The original relies on corpus invariants when choosing min(space,
        // newline): a newline with no later space can otherwise select -1.
        int breakIndex;
        Vector lines = new Vector();
        int candidateBreak = 1;
        int lineStart = 0;
        boolean forcedBreak = false;
        while (true) {
            int nextSpace = indexOfTextGlyph(textId, -1, candidateBreak);
            int nextNewline = indexOfTextGlyph(textId, -2, candidateBreak);
            breakIndex = textLength(textId);
            if (nextNewline > 0) {
                breakIndex = Math.min(nextSpace, nextNewline);
            } else if (nextSpace > 0) {
                breakIndex = nextSpace;
            }
            if (candidateBreak == lineStart + 1) {
                candidateBreak = breakIndex;
            }
            if (forcedBreak || measureTextSliceWithCellSpacing(fontIndex, textId, lineStart, breakIndex - 1) > maxWidth) {
                lines.addElement(new int[]{lineStart, candidateBreak - lineStart});
                lineStart = candidateBreak;
                candidateBreak++;
                if (forcedBreak) {
                    candidateBreak = breakIndex + 1;
                }
                forcedBreak = false;
            } else {
                candidateBreak = breakIndex + 1;
            }
            if (breakIndex == textLength(textId)) {
                break;
            }
            if (nextNewline > 0 && nextNewline < nextSpace) {
                forcedBreak = true;
            }
        }
        if (breakIndex - lineStart > 0) {
            lines.addElement(new int[]{lineStart, breakIndex - lineStart});
        }
        return lines;
    }

    /* JADX INFO: renamed from: a, reason: collision with other method in class */
    private static int indexOfTextGlyph(int textId, int glyph, int fromOffset) {
        for (int scan = textOffsets[textId] + fromOffset; scan < textOffsets[textId + 1]; scan++) {
            if (textGlyphs[scan] == glyph) {
                return scan - textOffsets[textId];
            }
        }
        return -1;
    }

    private static void drawWrappedLine(int fontIndex, byte[] glyphs, int first, int last, int x, int y, int anchor) {
        int penX = x + horizontalAnchorOffset(measureGlyphRangeWithCellSpacing(fontIndex, glyphs, first, last), anchor);
        int penY = y + verticalAnchorOffset(fontHeight(fontIndex), anchor);
        for (int glyphSlot = first; glyphSlot < last; glyphSlot++) {
            penX += drawGlyph(fontIndex, glyphs[glyphSlot], penX, penY);
        }
    }

    private static void drawTextSlice(Graphics graphics, int fontIndex, int textId, int first, int last, int x, int y, int anchor) {
        // The Graphics argument is genuinely ignored by bytecode; drawing reaches
        // GameCanvas.currentGraphics through drawGlyph.
        drawWrappedLine(fontIndex, textGlyphs, textOffsets[textId] + first, textOffsets[textId] + first + last, x, y, anchor);
    }

    private static void drawTextSliceBridge(int fontIndex, int textId, int first, int last, int x, int y, int anchor, Graphics graphics) {
        drawTextSlice(graphics, anchor, fontIndex, textId, first, last, x, y);
    }

    public static final void drawWrappedText(int textId, int x, int y, int fontIndex, int anchor, Graphics graphics, int firstLine, int lastLine, Vector lines) {
        if (lastLine == -1) {
            lastLine = lines.size();
        }
        int size = y;
        if ((fontIndex & GlyphFormat.ANCHOR_BOTTOM_BIT) == GlyphFormat.ANCHOR_BOTTOM_BIT) {
            size -= lines.size() * fontHeight(anchor);
        } else if ((fontIndex & 2) == 2) {
            size -= (lines.size() * fontHeight(anchor)) / 2;
        }
        int lineIndex = firstLine + lastLine;
        int size2 = lineIndex;
        if (lineIndex > lines.size()) {
            size2 = lines.size();
        }
        for (int lineY = firstLine; lineY < size2; lineY++) {
            int[] lineRange = (int[]) lines.elementAt(lineY);
            drawTextSliceBridge(textId, lineRange[0], lineRange[1], x, size, fontIndex, anchor, graphics);
            size += fontHeight(anchor);
        }
    }

    private static int measureGlyphRangeWithCellSpacing(int fontIndex, byte[] glyphs, int first, int last) {
        int width = 0;
        for (int glyphSlot = first; glyphSlot < last; glyphSlot++) {
            width += glyphAdvance(fontIndex, (int) glyphs[glyphSlot]) + 1;
        }
        return width;
    }

    public static final int measureTextWithCellSpacing(int fontIndex, int textId) {
        return measureGlyphRangeWithCellSpacing(fontIndex, textGlyphs, textOffsets[textId], textOffsets[textId + 1]);
    }

    private static int measureTextSliceWithCellSpacing(int fontIndex, int textId, int first, int last) {
        return measureGlyphRangeWithCellSpacing(fontIndex, textGlyphs, textOffsets[textId] + first, textOffsets[textId] + last);
    }

    private static int horizontalAnchorOffset(int anchor, int width) {
        if ((width & 1) == 1) {
            return -(anchor >>> 1);
        }
        if ((width & GlyphFormat.ANCHOR_RIGHT_BIT) == GlyphFormat.ANCHOR_RIGHT_BIT) {
            return -anchor;
        }
        return 0;
    }

    private static int verticalAnchorOffset(int anchor, int height) {
        if ((height & 2) == 2) {
            return -(anchor >>> 1);
        }
        if ((height & GlyphFormat.ANCHOR_BOTTOM_BIT) == GlyphFormat.ANCHOR_BOTTOM_BIT) {
            return -anchor;
        }
        return 0;
    }
}
