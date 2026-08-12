package defpackage;

import java.io.DataInputStream;
import java.io.IOException;
import java.util.Vector;
import javax.microedition.lcdui.Image;
import javax.microedition.m3g.Appearance;
import javax.microedition.m3g.CompositingMode;
import javax.microedition.m3g.Image2D;
import javax.microedition.m3g.IndexBuffer;
import javax.microedition.m3g.Material;
import javax.microedition.m3g.Mesh;
import javax.microedition.m3g.PolygonMode;
import javax.microedition.m3g.Sprite3D;
import javax.microedition.m3g.Texture2D;
import javax.microedition.m3g.TriangleStripArray;
import javax.microedition.m3g.VertexArray;
import javax.microedition.m3g.VertexBuffer;

/* JADX INFO: renamed from: ac */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:ac.class */
public final class Z1MeshLoader {
    public static VertexArray positionVertexArray;
    public static VertexArray normalVertexArray;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static VertexBuffer vertexBuffer;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static IndexBuffer[] submeshIndexBuffers;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static short sourcePositionCount;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static short[] sourcePositions;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    public static short[] sourceNormals;
    public static short[] sourceTexCoords;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static int[] submeshVertexIndicesScratch;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static Texture2D[] textureCache;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static String[] textureCacheNames;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static byte textureCacheInsertionIndex = 0;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static boolean[] textureCacheEntryReused;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static int lastSpriteWidth;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    public static int lastSpriteHeight;

    public static void finishTextureCachePass() {
        byte scan = 0;
        while (true) {
            byte cacheSlot = scan;
            if (cacheSlot >= Z1Format.TEXTURE_CACHE_CAPACITY) {
                System.gc();
                textureCacheInsertionIndex = (byte) 0;
                return;
            } else {
                if (!textureCacheEntryReused[cacheSlot]) {
                    textureCache[cacheSlot] = null;
                    textureCacheNames[cacheSlot] = "";
                }
                scan = (byte) (cacheSlot + 1);
            }
        }
    }

    public static void initializeTextureCache() {
        textureCacheInsertionIndex = (byte) 0;
        textureCacheEntryReused = new boolean[Z1Format.TEXTURE_CACHE_CAPACITY];
        textureCache = new Texture2D[Z1Format.TEXTURE_CACHE_CAPACITY];
        textureCacheNames = new String[Z1Format.TEXTURE_CACHE_CAPACITY];
        System.gc();
    }

    private static byte findTextureCacheEntry(String textureName) {
        byte scanSlot = 0;
        while (true) {
            byte slot = scanSlot;
            if (slot >= Z1Format.TEXTURE_CACHE_CAPACITY) {
                return (byte) -1;
            }
            if (textureName.equals(textureCacheNames[slot]) && !textureName.equals("")) {
                return slot;
            }
            scanSlot = (byte) (slot + 1);
        }
    }

    /* JADX INFO: renamed from: a, reason: collision with other method in class */
    public static Mesh loadZ1Mesh(String resourcePath) throws IOException {
        PolygonMode polygonMode;
        int cullingMode;
        byte twoSidedScan;
        byte twoSidedScanIndex;
        int polygonModeIndex;
        DataInputStream input = new DataInputStream(Application.instance.getClass().getResourceAsStream(resourcePath));
        input.readInt();
        int boundsMilliX = input.readInt();
        int boundsMilliY = input.readInt();
        int boundsMilliZ = input.readInt();
        int materialCount = input.readByte();
        String[] materialTextureNames = new String[materialCount];
        float[] materialAlphaThresholdPercents = new float[materialCount];
        byte[] materialBlendModes = new byte[materialCount];
        byte[] materialTwoSidedFlags = new byte[materialCount];
        for (int materialIndex = 0; materialIndex < materialTextureNames.length; materialIndex++) {
            char[] nameChars = new char[input.readByte()];
            for (int nameCharIndex = 0; nameCharIndex < nameChars.length; nameCharIndex++) {
                nameChars[nameCharIndex] = (char) input.readByte();
            }
            materialTextureNames[materialIndex] = String.valueOf(nameChars);
            materialAlphaThresholdPercents[materialIndex] = input.readByte();
            materialBlendModes[materialIndex] = input.readByte();
            materialTwoSidedFlags[materialIndex] = input.readByte();
        }
        sourcePositionCount = input.readShort();
        sourcePositions = new short[sourcePositionCount * Z1Format.COMPONENTS_PER_VECTOR];
        for (int positionComponentIndex = 0; positionComponentIndex < sourcePositions.length; positionComponentIndex++) {
            sourcePositions[positionComponentIndex] = input.readByte();
        }
        sourceNormals = new short[input.readShort() * Z1Format.COMPONENTS_PER_VECTOR];
        for (int normalComponentIndex = 0; normalComponentIndex < sourceNormals.length; normalComponentIndex++) {
            sourceNormals[normalComponentIndex] = input.readByte();
        }
        int texCoordOriginU = input.readInt();
        int texCoordOriginV = input.readInt();
        int texCoordScaleMicro = input.readInt();
        sourceTexCoords = new short[input.readShort() * 2];
        for (int texCoordComponentIndex = 0; texCoordComponentIndex < sourceTexCoords.length; texCoordComponentIndex++) {
            if (texCoordComponentIndex % 2 == 1) {
                sourceTexCoords[texCoordComponentIndex] = (short) (input.readUnsignedByte() + texCoordOriginV);
            } else {
                sourceTexCoords[texCoordComponentIndex] = (short) (input.readUnsignedByte() + texCoordOriginU);
            }
        }
        int triangleCount = input.readShort();
        int[] trianglePositionIndices = new int[triangleCount * Z1Format.VERTICES_PER_TRIANGLE];
        int[] triangleNormalIndices = new int[triangleCount * Z1Format.VERTICES_PER_TRIANGLE];
        short[] triangleTexCoordIndices = new short[triangleCount * Z1Format.VERTICES_PER_TRIANGLE];
        short[] triangleMaterialIndices = new short[triangleCount];
        byte[] triangleRenderFlags = new byte[triangleCount];
        for (int triangleIndex = 0; triangleIndex < triangleCount; triangleIndex++) {
            triangleMaterialIndices[triangleIndex] = input.readByte();
            triangleRenderFlags[triangleIndex] = input.readByte();
        }
        for (int positionIndexSlot = 0; positionIndexSlot < triangleCount * Z1Format.VERTICES_PER_TRIANGLE; positionIndexSlot++) {
            trianglePositionIndices[positionIndexSlot] = input.readShort();
        }
        for (int normalIndexSlot = 0; normalIndexSlot < triangleCount * Z1Format.VERTICES_PER_TRIANGLE; normalIndexSlot++) {
            triangleNormalIndices[normalIndexSlot] = input.readShort();
        }
        for (int texCoordIndexSlot = 0; texCoordIndexSlot < triangleCount * Z1Format.VERTICES_PER_TRIANGLE; texCoordIndexSlot++) {
            triangleTexCoordIndices[texCoordIndexSlot] = input.readShort();
        }
        short[] expandedPositions = new short[triangleCount * Z1Format.VERTICES_PER_TRIANGLE * Z1Format.COMPONENTS_PER_VECTOR];
        short[] expandedNormals = new short[triangleCount * Z1Format.VERTICES_PER_TRIANGLE * Z1Format.COMPONENTS_PER_VECTOR];
        for (int expandedVertexIndex = 0; expandedVertexIndex < triangleCount * Z1Format.VERTICES_PER_TRIANGLE; expandedVertexIndex++) {
            int sourcePositionIndex = trianglePositionIndices[expandedVertexIndex];
            int sourceNormalIndex = triangleNormalIndices[expandedVertexIndex];
            for (int componentIndex = 0; componentIndex < Z1Format.COMPONENTS_PER_VECTOR; componentIndex++) {
                expandedPositions[(expandedVertexIndex * Z1Format.COMPONENTS_PER_VECTOR) + componentIndex] = sourcePositions[(sourcePositionIndex * Z1Format.COMPONENTS_PER_VECTOR) + componentIndex];
                expandedNormals[(expandedVertexIndex * Z1Format.COMPONENTS_PER_VECTOR) + componentIndex] = sourceNormals[(sourceNormalIndex * Z1Format.COMPONENTS_PER_VECTOR) + componentIndex];
            }
        }
        Vector texCoordValues = new Vector();
        for (int texCoordVertexIndex = 0; texCoordVertexIndex < triangleCount * Z1Format.VERTICES_PER_TRIANGLE; texCoordVertexIndex++) {
            short texCoordIndex = triangleTexCoordIndices[texCoordVertexIndex];
            texCoordValues.addElement(Short.valueOf(sourceTexCoords[(texCoordIndex * 2) + 0]));
            texCoordValues.addElement(Short.valueOf(sourceTexCoords[(texCoordIndex * 2) + 1]));
        }
        positionVertexArray = new VertexArray(expandedPositions.length / Z1Format.COMPONENTS_PER_VECTOR, Z1Format.COMPONENTS_PER_VECTOR, Z1Format.VERTEX_COMPONENT_BYTES);
        normalVertexArray = new VertexArray(expandedPositions.length / Z1Format.COMPONENTS_PER_VECTOR, Z1Format.COMPONENTS_PER_VECTOR, Z1Format.VERTEX_COMPONENT_BYTES);
        texCoordValues.trimToSize();
        short[] texCoords = new short[texCoordValues.capacity()];
        for (int texCoordSlot = 0; texCoordSlot < texCoords.length; texCoordSlot++) {
            texCoords[texCoordSlot] = ((Short) texCoordValues.elementAt(texCoordSlot)).shortValue();
        }
        VertexArray texCoordVertexArray = new VertexArray(texCoords.length / 2, 2, 2);
        texCoordVertexArray.set(0, texCoords.length / 2, texCoords);
        positionVertexArray.set(0, expandedPositions.length / Z1Format.COMPONENTS_PER_VECTOR, expandedPositions);
        normalVertexArray.set(0, expandedPositions.length / Z1Format.COMPONENTS_PER_VECTOR, expandedNormals);
        input.close();
        vertexBuffer = new VertexBuffer();
        float[] unusedBoundsScale = {boundsMilliX / 1000.0f, boundsMilliY / 1000.0f, boundsMilliZ / 1000.0f};
        vertexBuffer.setPositions(positionVertexArray, 1.0f, (float[]) null);
        vertexBuffer.setNormals(normalVertexArray);
        vertexBuffer.setTexCoords(0, texCoordVertexArray, texCoordScaleMicro / 1000000.0f, (float[]) null);
        submeshIndexBuffers = new IndexBuffer[materialCount];
        Appearance[] submeshAppearances = new Appearance[materialCount];
        for (int submeshIndex = 0; submeshIndex < materialCount; submeshIndex++) {
            Vector submeshVertexIndices = new Vector();
            Vector submeshRenderFlags = new Vector();
            short scanTriangle = 0;
            while (true) {
                short scanTriangleIndex = scanTriangle;
                if (scanTriangleIndex >= triangleCount) {
                    break;
                }
                if (submeshIndex == triangleMaterialIndices[scanTriangleIndex]) {
                    submeshVertexIndices.addElement(Short.valueOf((short) ((scanTriangleIndex * Z1Format.VERTICES_PER_TRIANGLE) + 0)));
                    submeshVertexIndices.addElement(Short.valueOf((short) ((scanTriangleIndex * Z1Format.VERTICES_PER_TRIANGLE) + 1)));
                    submeshVertexIndices.addElement(Short.valueOf((short) ((scanTriangleIndex * Z1Format.VERTICES_PER_TRIANGLE) + 2)));
                    submeshRenderFlags.addElement(Short.valueOf(triangleRenderFlags[scanTriangleIndex]));
                }
                scanTriangle = (short) (scanTriangleIndex + 1);
            }
            submeshVertexIndices.trimToSize();
            submeshVertexIndicesScratch = new int[submeshVertexIndices.capacity()];
            for (int submeshVertexSlot = 0; submeshVertexSlot < submeshVertexIndicesScratch.length; submeshVertexSlot++) {
                submeshVertexIndicesScratch[submeshVertexSlot] = ((Short) submeshVertexIndices.elementAt(submeshVertexSlot)).shortValue();
            }
            submeshRenderFlags.trimToSize();
            int[] submeshRenderFlagValues = new int[submeshRenderFlags.capacity()];
            for (int submeshFlagSlot = 0; submeshFlagSlot < submeshRenderFlagValues.length; submeshFlagSlot++) {
                submeshRenderFlagValues[submeshFlagSlot] = ((Short) submeshRenderFlags.elementAt(submeshFlagSlot)).shortValue();
            }
            submeshAppearances[submeshIndex] = new Appearance();
            CompositingMode compositingMode = new CompositingMode();
            Material material = new Material();
            submeshAppearances[submeshIndex].setMaterial(material);
            if (materialAlphaThresholdPercents[submeshIndex] == 0.0f) {
                material.setColor(Material.EMISSIVE, 16777215);
            } else {
                compositingMode.setAlphaThreshold(materialAlphaThresholdPercents[submeshIndex] / 100.0f);
            }
            if (materialBlendModes[submeshIndex] != 0) {
                compositingMode.setBlending(materialBlendModes[submeshIndex]);
            }
            submeshAppearances[submeshIndex].setCompositingMode(compositingMode);
            submeshIndexBuffers[submeshIndex] = new TriangleStripArray(submeshVertexIndicesScratch, submeshRenderFlagValues);
        }
        Mesh mesh = new Mesh(vertexBuffer, submeshIndexBuffers, submeshAppearances);
        try {
            for (int textureMaterialIndex = 0; textureMaterialIndex < materialCount; textureMaterialIndex++) {
                String materialTextureName = materialTextureNames[textureMaterialIndex];
                if (materialTextureName.length() != 0) {
                    mesh.getAppearance(textureMaterialIndex).setTexture(0, loadTexture2D(materialTextureName));
                    System.gc();
                }
            }
        } catch (Exception e) {
            e.printStackTrace();
        }
        polygonMode = new PolygonMode();
        polygonMode.setPerspectiveCorrectionEnable(true);
        if (materialTwoSidedFlags[0] == 1) {
            cullingMode = PolygonMode.CULL_NONE;
        } else {
            cullingMode = PolygonMode.CULL_BACK;
        }
        polygonMode.setCulling(cullingMode);
        twoSidedScan = 0;
        while (true) {
            twoSidedScanIndex = twoSidedScan;
            if (twoSidedScanIndex >= materialCount) {
                break;
            }
            if (materialTwoSidedFlags[twoSidedScanIndex] == 1) {
                polygonMode.setTwoSidedLightingEnable(true);
                break;
            }
            twoSidedScan = (byte) (twoSidedScanIndex + 1);
        }
        for (polygonModeIndex = 0; polygonModeIndex < materialCount; polygonModeIndex++) {
            mesh.getAppearance(polygonModeIndex).setPolygonMode(polygonMode);
        }
        mesh.setScale(0.1f, 0.1f, 0.1f);
        return mesh;
    }

    /* JADX INFO: renamed from: a, reason: collision with other method in class */
    public static Texture2D loadTexture2D(String textureName) {
        Texture2D result = null;
        Texture2D texture = null;
        try {
            byte cacheSlot = findTextureCacheEntry(textureName);
            if (cacheSlot != -1) {
                texture = textureCache[cacheSlot];
                textureCacheEntryReused[cacheSlot] = true;
            } else {
                texture = new Texture2D(new Image2D(Image2D.RGBA, Image.createImage(new StringBuffer().append("/").append(textureName).toString())));
                textureCacheNames[textureCacheInsertionIndex] = textureName;
                textureCache[textureCacheInsertionIndex] = texture;
                textureCacheInsertionIndex = (byte) (textureCacheInsertionIndex + 1);
            }
            texture.setBlending(Texture2D.FUNC_MODULATE);
            texture.setBlendColor(0);
            result = texture;
            result.setFiltering(Texture2D.FILTER_BASE_LEVEL, Texture2D.FILTER_NEAREST);
        } catch (Exception e) {
            e.printStackTrace();
        }
        return texture;
    }

    public static Sprite3D createSprite(int spriteSelector) {
        Texture2D resolvedTexture;
        Image2D image = null;
        Texture2D texture = null;
        String textureName = spriteSelector > Z1Format.SPRITE_SENTINEL_MAX ? World.objectTexturePaths[spriteSelector] : "blood.png";
        if (spriteSelector == Z1Format.SPRITE_MUZZLE_FLASH) {
            textureName = "";
        }
        byte cacheSlot = findTextureCacheEntry(textureName);
        try {
            if (cacheSlot != -1) {
                Texture2D cachedTexture = textureCache[cacheSlot];
                texture = cachedTexture;
                image = cachedTexture.getImage();
                textureCacheEntryReused[cacheSlot] = true;
            } else if (spriteSelector == Z1Format.SPRITE_MUZZLE_FLASH) {
                image = new Image2D(Image2D.RGBA, Hud.muzzleFlashImage);
                Texture2D flashTexture = new Texture2D(image);
                texture = flashTexture;
            } else {
                image = new Image2D(Image2D.RGBA, Image.createImage(new StringBuffer().append("/").append(textureName).toString()));
                Texture2D loadedTexture = new Texture2D(image);
                textureCacheNames[textureCacheInsertionIndex] = textureName;
                textureCache[textureCacheInsertionIndex] = loadedTexture;
                byte nextInsertionIndex = (byte) (textureCacheInsertionIndex + 1);
                textureCacheInsertionIndex = nextInsertionIndex;
                texture = loadedTexture;
            }
            resolvedTexture = texture;
        } catch (Exception e) {
            e.printStackTrace();
            resolvedTexture = texture;
        }
        CompositingMode compositingMode = new CompositingMode();
        if (spriteSelector == Z1Format.SPRITE_BLOOD) {
            compositingMode.setBlending(CompositingMode.ALPHA);
        } else if (spriteSelector == Z1Format.SPRITE_MUZZLE_FLASH) {
            compositingMode.setBlending(CompositingMode.ALPHA_ADD);
        } else {
            compositingMode.setBlending(World.objectRenderModes[spriteSelector]);
        }
        if (spriteSelector != Z1Format.SPRITE_MUZZLE_FLASH) {
            compositingMode.setAlphaThreshold(1.0f);
        } else {
            compositingMode.setAlphaThreshold(0.6f);
        }
        Appearance appearance = new Appearance();
        appearance.setCompositingMode(compositingMode);
        appearance.setTexture(0, resolvedTexture);
        Sprite3D sprite = new Sprite3D(true, image, appearance);
        if (spriteSelector != Z1Format.SPRITE_BLOOD) {
            lastSpriteWidth = appearance.getTexture(0).getImage().getWidth();
            lastSpriteHeight = appearance.getTexture(0).getImage().getHeight();
        }
        System.gc();
        return sprite;
    }

    /* JADX INFO: renamed from: a, reason: collision with other method in class */
    public static int getLastSpriteWidth() {
        return lastSpriteWidth;
    }

    /* JADX INFO: renamed from: b, reason: collision with other method in class */
    public static int getLastSpriteHeight() {
        return lastSpriteHeight;
    }

    static {
        float[] originVector = {0.0f, 0.0f, 0.0f};
    }
}
