package defpackage;

import java.io.IOException;
import javax.microedition.m3g.Appearance;
import javax.microedition.m3g.CompositingMode;
import javax.microedition.m3g.Group;
import javax.microedition.m3g.Light;
import javax.microedition.m3g.Loader;
import javax.microedition.m3g.Material;
import javax.microedition.m3g.Mesh;
import javax.microedition.m3g.Object3D;

/* JADX INFO: renamed from: z */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:z.class */
public final class CharacterModelFactory {

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    private static Mesh scratchMesh;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    private static Light scratchLight;

    /** 0=unarmed, 1=AK74, 2=Groza, 3=L85; consumed by enemy attack logic. */
    public static byte[] enemyWeaponTypeBySlot = new byte[LevelLimits.MAX_ENEMIES_PER_SECTION];

    /** Raw character body/weapon variant ID (0..12) for each enemy slot. */
    private static final byte[] enemyVariantIdBySlot = new byte[LevelLimits.MAX_ENEMIES_PER_SECTION];

    public static void loadEnemyCharacterModel(byte variantId, byte slotIndex) {
        if (World.characterTemplateWorld == null) {
            try {
                Object3D[] objects = Loader.load("/pers.m3g");
                for (int i = 0; i < objects.length; i++) {
                    if (objects[i] instanceof javax.microedition.m3g.World) {
                        World.characterTemplateWorld = (javax.microedition.m3g.World) objects[i];
                    }
                }
            } catch (IOException failure) {
                failure.printStackTrace();
            }
        }
        enemyVariantIdBySlot[slotIndex] = variantId;
        if (World.enemyModelGroups[slotIndex] != null) {
            attachEnemyWeaponModel(variantId, slotIndex);
            applyEnemyBodyTexture(variantId, slotIndex);
            return;
        }
        if (World.enemyModelGroups[0] == null) {
            World.enemyModelGroups[0] = new Group();
            byte scan4 = 0;
            while (true) {
                byte bodyPartIndex = scan4;
                if (bodyPartIndex >= CharacterNodeId.BODY_PART_COUNT) {
                    break;
                }
                scratchMesh = (Mesh) World.characterTemplateWorld.find(bodyPartIndex + 1);
                World.enemyModelGroups[0].addChild((Mesh) scratchMesh.duplicate());
                scratchMesh = null;
                System.gc();
                scan4 = (byte) (bodyPartIndex + 1);
            }
            byte scan6 = CharacterNodeId.TARGET_ANCHOR_FIRST;
            while (true) {
                byte anchorMeshId = scan6;
                if (anchorMeshId >= CharacterNodeId.TARGET_ANCHOR_END) {
                    break;
                }
                scratchMesh = (Mesh) World.characterTemplateWorld.find(anchorMeshId);
                Mesh meshDuplicate = (Mesh) scratchMesh.duplicate();
                meshDuplicate.setRenderingEnable(false);
                World.enemyModelGroups[0].addChild(meshDuplicate);
                scratchMesh = null;
                System.gc();
                scan6 = (byte) (anchorMeshId + 1);
            }
            scratchLight = (Light) World.characterTemplateWorld.find(CharacterNodeId.MUZZLE_FLASH_LIGHT);
            Light lightDuplicate = (Light) scratchLight.duplicate();
            lightDuplicate.setRenderingEnable(false);
            World.enemyModelGroups[0].addChild(lightDuplicate);
            scratchLight = null;
            System.gc();
        } else {
            World.enemyModelGroups[slotIndex] = (Group) World.enemyModelGroups[0].duplicate();
        }
        World.enemyModelGroups[slotIndex].setRenderingEnable(false);
        World.sceneWorld.addChild(World.enemyModelGroups[slotIndex]);
        attachEnemyWeaponModel(variantId, slotIndex);
        applyEnemyBodyTexture(variantId, slotIndex);
    }

    private static void attachEnemyWeaponModel(byte variantId, byte slotIndex) {
        byte weaponMeshId;
        if (variantId == 0) {
            weaponMeshId = CharacterNodeId.ENEMY_WEAPON_FIRST;
            enemyWeaponTypeBySlot[slotIndex] = (byte) (variantId - 0);
        } else if (variantId > 0 && variantId < EnemyVariant.KILLER_FIRST) {
            weaponMeshId = (byte) (variantId + 21);
            enemyWeaponTypeBySlot[slotIndex] = (byte) (variantId - 0);
        } else if (variantId >= EnemyVariant.KILLER_FIRST && variantId < EnemyVariant.STALKER_FIRST) {
            weaponMeshId = (byte) (variantId + 18);
            enemyWeaponTypeBySlot[slotIndex] = (byte) (variantId - 3);
        } else if (variantId < EnemyVariant.STALKER_FIRST || variantId >= EnemyVariant.SOLDIER_FIRST) {
            weaponMeshId = (byte) (variantId + 12);
            enemyWeaponTypeBySlot[slotIndex] = (byte) (variantId - 9);
        } else {
            weaponMeshId = (byte) (variantId + 15);
            enemyWeaponTypeBySlot[slotIndex] = (byte) (variantId - 6);
        }
        scratchMesh = (Mesh) World.characterTemplateWorld.find(weaponMeshId);
        World.enemyModelGroups[slotIndex].addChild((Mesh) scratchMesh.duplicate());
        scratchMesh = null;
    }

    private static void applyEnemyBodyTexture(byte variantId, byte slotIndex) {
        String textureName;
        CompositingMode compositingMode = new CompositingMode();
        if (variantId >= EnemyVariant.BANDIT_FIRST && variantId < EnemyVariant.KILLER_FIRST) {
            textureName = "pbandit.png";
        } else if (variantId < EnemyVariant.KILLER_FIRST || variantId >= EnemyVariant.STALKER_FIRST) {
            textureName = (variantId < EnemyVariant.STALKER_FIRST || variantId >= EnemyVariant.SOLDIER_FIRST)
                    ? "psoldier.png" : "pstalker.png";
        } else {
            textureName = "pkiller.png";
        }
        Appearance appearance = new Appearance();
        appearance.setTexture(0, Z1MeshLoader.loadTexture2D(textureName));
        compositingMode.setBlending(CompositingMode.REPLACE);
        Material material = new Material();
        appearance.setCompositingMode(compositingMode);
        appearance.setMaterial(material);
        byte scan4 = 0;
        while (true) {
            byte bodyPartIndex = scan4;
            if (bodyPartIndex >= CharacterNodeId.BODY_PART_COUNT) {
                return;
            }
            ((Mesh) World.enemyModelGroups[slotIndex].find(bodyPartIndex + 1)).setAppearance(0, appearance);
            System.gc();
            scan4 = (byte) (bodyPartIndex + 1);
        }
    }

    public static byte getEnemyVariantId(byte slotIndex) {
        return enemyVariantIdBySlot[slotIndex];
    }

    private static void applyInteractiveCharacterTexture(byte interactiveSlot, byte objectId) {
        CompositingMode compositingMode = new CompositingMode();
        String textureName = World.objectTexturePaths[objectId];
        Appearance appearance = new Appearance();
        appearance.setTexture(0, Z1MeshLoader.loadTexture2D(textureName));
        compositingMode.setBlending(CompositingMode.REPLACE);
        Material material = new Material();
        appearance.setCompositingMode(compositingMode);
        appearance.setMaterial(material);
        byte scan4 = 0;
        while (true) {
            byte bodyPartIndex = scan4;
            if (bodyPartIndex >= CharacterNodeId.BODY_PART_COUNT) {
                return;
            }
            ((Mesh) World.interactiveModelGroups[interactiveSlot].find(bodyPartIndex + 1)).setAppearance(0, appearance);
            System.gc();
            scan4 = (byte) (bodyPartIndex + 1);
        }
    }

    public static void loadInteractiveCharacterModel(byte interactiveSlot, byte objectId) {
        if (World.enemyModelGroups[0] != null) {
            World.interactiveModelGroups[interactiveSlot] = (Group) World.enemyModelGroups[0].duplicate();
        }
        World.interactiveModelGroups[interactiveSlot].setRenderingEnable(true);
        World.sceneWorld.addChild(World.interactiveModelGroups[interactiveSlot]);
        byte attachmentNodeId = World.characterAttachmentNodeIds[objectId];
        if (attachmentNodeId != 0) {
            scratchMesh = (Mesh) World.characterTemplateWorld.find(attachmentNodeId);
            World.interactiveModelGroups[interactiveSlot].addChild((Mesh) scratchMesh.duplicate());
            scratchMesh = null;
        }
        applyInteractiveCharacterTexture(interactiveSlot, objectId);
        World.interactiveModelGroups[interactiveSlot].animate(World.characterInitialAnimationTimeUnits[objectId] * 100);
        System.gc();
    }
}
