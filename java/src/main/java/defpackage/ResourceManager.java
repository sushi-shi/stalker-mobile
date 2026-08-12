package defpackage;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import javax.microedition.lcdui.Graphics;
import javax.microedition.lcdui.Image;
import javax.microedition.rms.RecordStore;
import javax.microedition.rms.RecordStoreException;
import javax.microedition.rms.RecordStoreNotFoundException;

/* JADX INFO: renamed from: s */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:s.class */
public final class ResourceManager {

    /* JADX INFO: renamed from: a */
    public static DataInputStream bootstrapInput = new DataInputStream(Application.instance.getClass().getResourceAsStream("/d"));

    /* JADX INFO: renamed from: a */
    public static Image[] images = new Image[ImageSlot.COUNT];

    /* JADX INFO: renamed from: a */
    public static int transientImageIndex = -1;
    public static int resourceOperationCode;
    public static byte[] spriteImageIndices;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static short[] spriteSourceX;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    public static short[] spriteSourceY;
    public static short[] spriteWidths;
    public static short[] spriteHeights;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    public static byte[] spriteTransforms;
    public static short[] compositePartStarts;
    public static short[] compositePartXOffsets;
    public static short[] compositePartYOffsets;
    public static short[] compositePartReferences;

    /* JADX INFO: renamed from: a */
    public static void saveSettings() {
        replaceRecordStore(new byte[]{AudioManager.soundSetting, AudioManager.vibrationSetting, Application.instance.playerCount}, "qpset");
        System.out.println("ResourceManager.saveSettings: settings saved");
    }

    /* JADX INFO: renamed from: b */
    public static void savePlayerProfiles() {
        try {
            byte[][] bArrA = Application.instance.getPlayerNameRecords();
            ByteArrayOutputStream byteArrayOutputStream = new ByteArrayOutputStream();
            DataOutputStream dataOutputStream = new DataOutputStream(byteArrayOutputStream);
            dataOutputStream.writeByte(Application.instance.playerCount);
            for (int i = 0; i < Application.instance.playerCount; i++) {
                dataOutputStream.writeByte((byte) bArrA[i].length);
                dataOutputStream.write(bArrA[i]);
            }
            replaceRecordStore(byteArrayOutputStream.toByteArray(), "qppla");
            byteArrayOutputStream.close();
        } catch (IOException e2) {
            e2.printStackTrace();
        }
    }

    private static void replaceRecordStore(byte[] record, String storeName) {
        try {
            try {
                RecordStore.deleteRecordStore(storeName);
            } catch (RecordStoreException e2) {
                System.out.println(new StringBuffer().append("Saving data/ delating old store/ exception: there is no store").append(storeName).toString());
                e2.printStackTrace();
            }
            RecordStore recordStoreOpenRecordStore = RecordStore.openRecordStore(storeName, true);
            recordStoreOpenRecordStore.addRecord(record, 0, record.length);
            recordStoreOpenRecordStore.closeRecordStore();
        } catch (RecordStoreException e3) {
            e3.printStackTrace();
        }
    }

    /* JADX INFO: renamed from: c */
    public static void saveGame() {
        Application.instance.playerCount = (byte) 1;
        try {
            ByteArrayOutputStream buffer = new ByteArrayOutputStream();
            DataOutputStream output = new DataOutputStream(buffer);
            output.writeInt(World.currentLocationId);
            for (int i = 0; i < World.locationClosed.length; i++) {
                output.writeBoolean(World.locationClosed[i]);
            }
            for (int offset = 0; offset < World.locationUnlocked.length; offset++) {
                output.writeBoolean(World.locationUnlocked[offset]);
            }
            for (int index3 = 0; index3 < World.locationRepeatable.length; index3++) {
                output.writeBoolean(World.locationRepeatable[index3]);
            }
            output.writeShort(GameState.inventoryItemCount);
            for (int index4b = 0; index4b < GameState.inventoryItemCount; index4b++) {
                output.writeShort(GameState.inventoryItemIds[index4b]);
            }
            for (int slotIndex = 0; slotIndex < GameState.equippedItemIdsBySlot.length; slotIndex++) {
                output.writeShort(GameState.equippedItemIdsBySlot[slotIndex]);
            }
            output.writeByte(GameState.currentWeaponSlot);
            output.writeShort(GameState.currentHealth);
            output.writeShort(GameState.currentCarryWeightTenths);
            output.writeShort(GameState.moneyBalance);
            output.writeShort(GameState.maximumHealth);
            output.writeShort(GameState.maximumCarryWeightTenths);
            output.writeByte(GameState.weaponAccuracyPercent);
            output.writeByte(GameState.bulletDefensePercent);
            output.writeByte(GameState.radiationDefensePercent);
            output.writeByte(GameState.anomalyDefensePercent);
            output.writeShort(GameState.playerLevel);
            output.writeShort(GameState.experiencePoints);
            for (byte scan2 = 0; scan2 < GameState.attributeUpgradeCounts.length; scan2 = (byte) (scan2 + 1)) {
                output.writeByte(GameState.attributeUpgradeCounts[scan2]);
            }
            for (byte index3b = 0; index3b < WeaponSlot.COUNT; index3b = (byte) (index3b + 1)) {
                output.writeShort(GameState.weaponAmmoBySlot[index3b]);
            }
            output.writeByte(GameState.parentDialoguePhase);
            output.writeByte(GameState.rustyDialoguePhase);
            output.writeByte(GameState.cowardDialoguePhase);
            output.writeByte(GameState.whistlerDialoguePhase);
            output.writeByte(GameState.wonkDialoguePhase);
            output.writeByte(GameState.fenceDialoguePhase);
            output.writeByte(GameState.galoshDialoguePhase);
            output.writeByte(GameState.hoseDialoguePhase);
            output.writeByte(GameState.radioDialoguePhase);
            output.writeByte(GameState.ghostDialoguePhase);
            output.writeByte(GameState.kainazovskiyDialoguePhase);
            output.writeByte(GameState.moleDialoguePhase);
            output.writeByte(GameState.muzzleDialoguePhase);
            output.writeByte(GameState.capDialoguePhase);
            output.writeByte(GameState.manikovskiyDialoguePhase);
            output.writeByte(GameState.gutalinDialoguePhase);
            output.writeByte(GameState.belomorDialoguePhase);
            output.writeByte(GameState.koboldDialoguePhase);
            output.writeBoolean(GameState.gaveFirstAidToWhistler);
            output.writeBoolean(GameState.choseToKillManikovskiy);
            output.writeByte(Hud.mapTravelStartLocation);
            replaceRecordStore(buffer.toByteArray(), "qpmrsp");
            buffer.close();
        } catch (IOException e2) {
            e2.printStackTrace();
        }
    }

    /* JADX INFO: renamed from: d */
    public static void loadSettings() {
        System.out.println("ResourceManager.loadSettings");
        try {
            RecordStore recordStoreOpenRecordStore = RecordStore.openRecordStore("qpset", false);
            byte[] record = recordStoreOpenRecordStore.getRecord(1);
            AudioManager.soundSetting = record[0];
            AudioManager.vibrationSetting = record[1];
            Application.instance.playerCount = record[2];
            System.out.println(new StringBuffer().append("Main.instance .numberOfPlayers = ").append((int) Application.instance.playerCount).toString());
            ((SettingsScreen) UiLayout.settingsScreen).syncFromAudioSettings();
            recordStoreOpenRecordStore.closeRecordStore();
        } catch (RecordStoreException e2) {
            e2.printStackTrace();
        }
    }

    /* JADX INFO: renamed from: e */
    public static void loadGame() {
        System.out.println("LOADING RS");
        try {
            RecordStore recordStoreOpenRecordStore = RecordStore.openRecordStore("qpmrsp", false);
            DataInputStream input = new DataInputStream(new ByteArrayInputStream(recordStoreOpenRecordStore.getRecord(1)));
            try {
                World.currentLocationId = input.readInt();
                for (int i = 0; i < World.locationClosed.length; i++) {
                    World.locationClosed[i] = input.readBoolean();
                }
                for (int offset = 0; offset < World.locationUnlocked.length; offset++) {
                    World.locationUnlocked[offset] = input.readBoolean();
                }
                for (int index3 = 0; index3 < World.locationRepeatable.length; index3++) {
                    World.locationRepeatable[index3] = input.readBoolean();
                }
                GameState.inventoryItemCount = input.readShort();
                for (int index4b = 0; index4b < GameState.inventoryItemCount; index4b++) {
                    GameState.inventoryItemIds[index4b] = input.readShort();
                }
                for (int slotIndex = 0; slotIndex < GameState.equippedItemIdsBySlot.length; slotIndex++) {
                    GameState.equippedItemIdsBySlot[slotIndex] = input.readShort();
                }
                GameState.currentWeaponSlot = input.readByte();
                GameState.selectWeaponSlot(GameState.currentWeaponSlot);
                GameState.currentHealth = input.readShort();
                GameState.currentCarryWeightTenths = input.readShort();
                GameState.moneyBalance = input.readShort();
                GameState.maximumHealth = input.readShort();
                GameState.maximumCarryWeightTenths = input.readShort();
                GameState.weaponAccuracyPercent = input.readByte();
                GameState.bulletDefensePercent = input.readByte();
                GameState.radiationDefensePercent = input.readByte();
                GameState.anomalyDefensePercent = input.readByte();
                GameState.playerLevel = input.readShort();
                GameState.experiencePoints = input.readShort();
                for (byte scan2 = 0; scan2 < GameState.attributeUpgradeCounts.length; scan2 = (byte) (scan2 + 1)) {
                    GameState.attributeUpgradeCounts[scan2] = input.readByte();
                }
                for (byte index3b = 0; index3b < WeaponSlot.COUNT; index3b = (byte) (index3b + 1)) {
                    GameState.weaponAmmoBySlot[index3b] = input.readShort();
                }
                GameState.parentDialoguePhase = input.readByte();
                GameState.rustyDialoguePhase = input.readByte();
                GameState.cowardDialoguePhase = input.readByte();
                GameState.whistlerDialoguePhase = input.readByte();
                GameState.wonkDialoguePhase = input.readByte();
                GameState.fenceDialoguePhase = input.readByte();
                GameState.galoshDialoguePhase = input.readByte();
                GameState.hoseDialoguePhase = input.readByte();
                GameState.radioDialoguePhase = input.readByte();
                GameState.ghostDialoguePhase = input.readByte();
                GameState.kainazovskiyDialoguePhase = input.readByte();
                GameState.moleDialoguePhase = input.readByte();
                GameState.muzzleDialoguePhase = input.readByte();
                GameState.capDialoguePhase = input.readByte();
                GameState.manikovskiyDialoguePhase = input.readByte();
                GameState.gutalinDialoguePhase = input.readByte();
                GameState.belomorDialoguePhase = input.readByte();
                GameState.koboldDialoguePhase = input.readByte();
                GameState.gaveFirstAidToWhistler = input.readBoolean();
                GameState.choseToKillManikovskiy = input.readBoolean();
                Hud.mapTravelStartLocation = input.readByte();
                input.close();
            } catch (IOException e2) {
                e2.printStackTrace();
            }
            recordStoreOpenRecordStore.closeRecordStore();
            System.out.println("RS LOADED");
        } catch (RecordStoreNotFoundException unused) {
        } catch (RecordStoreException unused2) {
        }
    }

    /* JADX INFO: renamed from: a */
    public static void loadImage(int imageIndex) {
        if (images[imageIndex] != null) {
            return;
        }
        try {
            images[imageIndex] = Image.createImage(new StringBuffer().append("/i").append(imageIndex).append(".png").toString());
        } catch (IOException unused) {
        } catch (NullPointerException unused2) {
        }
    }

    public static void loadInitialUiImages() {
        loadImage(ImageSlot.MENU_ONLY);
        loadImage(ImageSlot.UI_FIRST);
        loadImage(ImageSlot.UI_SECOND);
        loadImage(ImageSlot.UI_THIRD);
    }

    public static void loadInventoryUiImages() {
        loadImage(ImageSlot.UI_FIRST);
        loadImage(ImageSlot.UI_SECOND);
        loadImage(ImageSlot.UI_THIRD);
    }

    public static void releaseUiImages() {
        if (images[ImageSlot.MENU_ONLY] != null) {
            images[ImageSlot.MENU_ONLY] = null;
        }
        images[ImageSlot.UI_FIRST] = null;
        images[ImageSlot.UI_SECOND] = null;
        images[ImageSlot.UI_THIRD] = null;
        System.gc();
    }

    public static void releaseTransientImage() {
        if (transientImageIndex != -1 && images[transientImageIndex] != null) {
            images[transientImageIndex] = null;
        }
        transientImageIndex = -1;
        System.gc();
    }

    private static byte[] readBootstrapBytes(int count) throws Exception {
        byte[] bytes = new byte[count];
        bootstrapInput.read(bytes);
        return bytes;
    }

    /* JADX INFO: renamed from: a, reason: collision with other method in class */
    private static short[] readBootstrapShorts(int count) throws Exception {
        short[] values = new short[count];
        for (int index = 0; index < count; index++) {
            values[index] = bootstrapInput.readShort();
        }
        return values;
    }

    public static void drawSprite(Graphics graphics, int spriteId, int x, int y, int anchor) {
        if (spriteId == SpriteId.MISSING) {
            return;
        }
        graphics.drawRegion(images[spriteImageIndices[spriteId]], spriteSourceX[spriteId], spriteSourceY[spriteId], spriteWidths[spriteId], spriteHeights[spriteId], spriteTransforms[spriteId], x, y, anchor);
    }

    public static void drawCompositeSprite(Graphics graphics, int compositeId, int x, int y) {
        short partEnd = compositePartStarts[compositeId + 1];
        for (int partSlot = compositePartStarts[compositeId]; partSlot < partEnd; partSlot++) {
            short partReference = compositePartReferences[partSlot];
            if (partReference < 0) {
                drawCompositeSprite(graphics, partReference & Short.MAX_VALUE, x + compositePartXOffsets[partSlot], y + compositePartYOffsets[partSlot]);
            } else {
                graphics.drawRegion(images[spriteImageIndices[partReference]], spriteSourceX[partReference], spriteSourceY[partReference], spriteWidths[partReference], spriteHeights[partReference], spriteTransforms[partReference], x + compositePartXOffsets[partSlot], y + compositePartYOffsets[partSlot], 0);
            }
        }
    }

    /* JADX INFO: renamed from: a */
    public static void readSpriteTables(DataInputStream input) {
        try {
            short spriteCount = input.readShort();
            spriteImageIndices = readBootstrapBytes((int) spriteCount);
            spriteSourceX = readBootstrapShorts((int) spriteCount);
            spriteSourceY = readBootstrapShorts((int) spriteCount);
            spriteWidths = readBootstrapShorts((int) spriteCount);
            spriteHeights = readBootstrapShorts((int) spriteCount);
            spriteTransforms = readBootstrapBytes((int) spriteCount);
            compositePartStarts = readBootstrapShorts((int) input.readShort());
            short compositeCount = input.readShort();
            compositePartReferences = readBootstrapShorts((int) compositeCount);
            compositePartXOffsets = readBootstrapShorts((int) compositeCount);
            compositePartYOffsets = readBootstrapShorts((int) compositeCount);
            int[] iArrA = compositePartBounds(SpriteId.DIALOG_FRAME, 2, 9);
            int[] iArrA2 = compositePartBounds(SpriteId.DIALOG_FRAME, 4, 0);
            int[] iArrA3 = compositePartBounds(SpriteId.DIALOG_FRAME, 3, 0);
            UiLayout.chromePrimaryCenterX = iArrA[0] + (iArrA[2] / 2);
            UiLayout.chromePrimaryCenterY = iArrA[1] + (iArrA[3] / 2);
            UiLayout.chromeTertiaryCenterX = iArrA3[0] + (iArrA3[2] / 2);
            UiLayout.chromeTertiaryCenterY = iArrA3[1] + (iArrA3[3] / 2);
            UiLayout.chromeSecondaryCenterX = iArrA2[0] + (iArrA2[2] / 2);
            UiLayout.chromeSecondaryCenterY = UiLayout.chromeTertiaryCenterY;
        } catch (Exception e2) {
            e2.printStackTrace();
        }
    }

    /* JADX INFO: renamed from: a */
    public static int spriteWidth(int spriteId) {
        if (spriteId == SpriteId.MISSING) {
            return 0;
        }
        return spriteWidths[spriteId];
    }

    /* JADX INFO: renamed from: b */
    public static int spriteHeight(int spriteId) {
        if (spriteId == SpriteId.MISSING) {
            return 0;
        }
        return spriteHeights[spriteId];
    }

    public static int compositeWidth(int compositeId) {
        try {
            return spriteWidths[compositePartReferences[compositePartStarts[compositeId]]];
        } catch (Exception unused) {
            return 35;
        }
    }

    public static int compositeHeight(int compositeId) {
        return spriteHeights[compositePartReferences[compositePartStarts[compositeId]]];
    }

    public static int[] compositePartBounds(int compositeId, int partIndex, int depth) {
        int partSlot = compositePartStarts[compositeId] + partIndex;
        int[] iArrA = {0, 0, 0, 0};
        int[] bounds = {compositePartXOffsets[partSlot], compositePartYOffsets[partSlot], 0, 0};
        short partEnd = compositePartReferences[partSlot];
        if (partEnd < 0) {
            // Original bounds code masks seven bits, unlike recursive drawing'partEnd 0x7fff.
            iArrA = compositePartBounds(partEnd & 127, depth, 0);
        } else {
            bounds[2] = spriteWidths[partEnd];
            bounds[3] = spriteHeights[partEnd];
        }
        bounds[0] = bounds[0] + iArrA[0];
        bounds[1] = bounds[1] + iArrA[1];
        bounds[2] = bounds[2] + iArrA[2];
        bounds[3] = bounds[3] + iArrA[3];
        return bounds;
    }

    public static int compositePartX(int compositeId, int partIndex) {
        return compositePartXOffsets[compositePartStarts[compositeId] + partIndex];
    }

    public static int compositePartY(int compositeId, int partIndex) {
        return compositePartYOffsets[compositePartStarts[compositeId] + partIndex];
    }

    static {
        try {
            images[ImageSlot.SPLASH] = Image.createImage("/i0.png");
        } catch (IOException e2) {
            e2.printStackTrace();
        }
    }
}
