package defpackage;

import java.util.Vector;
import javax.microedition.lcdui.Font;
import javax.microedition.lcdui.Graphics;
import javax.microedition.lcdui.Image;

/* JADX INFO: renamed from: x */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:x.class */
public final class Hud {

    /* JADX INFO: renamed from: d */
    private static Image interactionLockImage;

    /* JADX INFO: renamed from: e */
    private static Image damageOverlayImage;

    /* JADX INFO: renamed from: a */
    public static Image muzzleFlashImage;

    /* JADX INFO: renamed from: b */
    public static Image hudFrameImage;

    /* JADX INFO: renamed from: c */
    public static Image radiationIconImage;

    /* JADX INFO: renamed from: a */
    public static int[] mapLocation0Position;

    /* JADX INFO: renamed from: b */
    public static int[] mapLocation1Position;

    /* JADX INFO: renamed from: c */
    public static int[] mapLocation2Position;

    /* JADX INFO: renamed from: d */
    public static int[] mapLocation3Position;

    /* JADX INFO: renamed from: e */
    public static int[] mapLocation4Position;

    /* JADX INFO: renamed from: f */
    public static int[] mapLocation5Position;

    /* JADX INFO: renamed from: g */
    public static int[] mapLocation6Position;

    /* JADX INFO: renamed from: h */
    public static int[] mapLocation7Position;

    /* JADX INFO: renamed from: i */
    public static int[] mapLocation8Position;

    /* JADX INFO: renamed from: j */
    public static int[] mapLocation9Position;

    /* JADX INFO: renamed from: k */
    public static int[] mapLocation10Position;

    /* JADX INFO: renamed from: l */
    public static int[] mapLocation11Position;

    /* JADX INFO: renamed from: m */
    public static int[] mapLocation12Position;

    /* JADX INFO: renamed from: n */
    public static int[] mapLocation13Position;

    /* JADX INFO: renamed from: o */
    public static int[] mapLocation14Position;

    /* JADX INFO: renamed from: p */
    public static int[] mapLocation15Position;

    /* JADX INFO: renamed from: q */
    public static int[] mapLocation16Position;

    /* JADX INFO: renamed from: a */
    public static int[][] mapLocationPositions;

    /* JADX INFO: renamed from: b */
    public static boolean damageOverlayActive;

    /* JADX INFO: renamed from: c */
    public static int damageOverlayUntil;

    /* JADX INFO: renamed from: a */
    private static Vector[] dialogueTextLines;

    /* JADX INFO: renamed from: d */
    public static int dialogueOptionsAutoScrollTicks;

    /* JADX INFO: renamed from: e */
    public static int dialogueTitleScrollOffset;

    /* JADX INFO: renamed from: f */
    public static int dialogueTitleDrawY;

    /* JADX INFO: renamed from: k */
    private static int dialogueTitleScrollStartedAt;

    /* JADX INFO: renamed from: g */
    public static int dialogueTitleLastStepAt;

    /* JADX INFO: renamed from: l */
    private static final int dialogueOptionsTopY;

    /* JADX INFO: renamed from: m */
    private static final int dialogueOptionsBottomY;

    /* JADX INFO: renamed from: n */
    private static int dialogueOptionsScrollOffset;

    /* JADX INFO: renamed from: b */
    private static byte previousDialogueOption;

    /* JADX INFO: renamed from: h */
    private static boolean dialogueOverflowLatched;

    /* JADX INFO: renamed from: c */
    public static boolean mapTravelActive;

    /* JADX INFO: renamed from: d */
    public static boolean mapTravelCompletePending;

    /* JADX INFO: renamed from: h */
    public static int mapTravelStartedAt;

    /* JADX INFO: renamed from: a */
    public static byte mapTravelStartLocation;

    /* JADX INFO: renamed from: i */
    public static final int mapLabelWidth;

    /* JADX INFO: renamed from: a */
    public static Vector mapLocationLabelLines;

    /* JADX INFO: renamed from: b */
    private static Vector campLabelLines;

    /* JADX INFO: renamed from: j */
    public static int loadingStepCount;

    /* JADX INFO: renamed from: e */
    public static boolean openingNarrativeFinished;

    /* JADX INFO: renamed from: c */
    private static Vector openingNarrativeLines;

    /* JADX INFO: renamed from: o */
    private static int openingNarrativeScrollDuration;

    /* JADX INFO: renamed from: p */
    private static int openingNarrativeStartedAt;

    /* JADX INFO: renamed from: f */
    public static boolean interactionLockVisible;

    /* JADX INFO: renamed from: g */
    public static boolean moneyNotificationActive;

    /* JADX INFO: renamed from: c */
    private static byte moneyNotificationFrame;

    /* JADX INFO: renamed from: a */
    public static Graphics graphics = GameCanvas.currentGraphics;

    /* JADX INFO: renamed from: a */
    public static final int viewportWidth = MainMenuScreen.logicalWidth;

    /* JADX INFO: renamed from: b */
    public static final int viewportHeight = MainMenuScreen.logicalHeight;

    /* JADX INFO: renamed from: a */
    public static Image[] weaponSprites = new Image[WeaponSlot.COUNT];

    /* JADX INFO: renamed from: b */
    public static Image[] aimReticleSprites = new Image[SpriteId.AIM_RETICLE_FRAME_COUNT];

    /* JADX INFO: renamed from: a */
    public static boolean resourcesLoaded = false;

    /* JADX INFO: renamed from: a */
    public static void initializeMapLocationPositions() {
        mapLocation0Position = new int[]{ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 4, 0)[0], ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 4, 0)[1]};
        mapLocation1Position = new int[]{ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 5, 0)[0], ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 5, 0)[1]};
        mapLocation2Position = new int[]{ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 6, 0)[0], ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 6, 0)[1]};
        mapLocation4Position = new int[]{ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 8, 0)[0], ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 8, 0)[1]};
        mapLocation3Position = new int[]{ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 7, 0)[0], ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 7, 0)[1]};
        mapLocation5Position = new int[]{ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 9, 0)[0], ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 9, 0)[1]};
        mapLocation6Position = new int[]{ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 10, 0)[0], ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 10, 0)[1]};
        mapLocation7Position = new int[]{ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 11, 0)[0], ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 11, 0)[1]};
        mapLocation8Position = new int[]{ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 12, 0)[0], ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 12, 0)[1]};
        mapLocation9Position = new int[]{ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 13, 0)[0], ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 13, 0)[1]};
        mapLocation10Position = new int[]{ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 14, 0)[0], ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 14, 0)[1]};
        mapLocation11Position = new int[]{ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 15, 0)[0], ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 15, 0)[1]};
        mapLocation12Position = new int[]{ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 16, 0)[0], ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 16, 0)[1]};
        mapLocation13Position = new int[]{ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 17, 0)[0], ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 17, 0)[1]};
        mapLocation14Position = new int[]{ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 18, 0)[0], ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 18, 0)[1]};
        mapLocation15Position = new int[]{ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 19, 0)[0], ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 19, 0)[1]};
        mapLocation16Position = new int[]{ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 19, 0)[0], ResourceManager.compositePartBounds(SpriteId.MAP_LOCATION_MARKERS, 19, 0)[1]};
        mapLocationPositions = new int[][]{mapLocation0Position, mapLocation1Position, mapLocation2Position, mapLocation3Position, mapLocation4Position, mapLocation5Position, mapLocation6Position, mapLocation7Position, mapLocation8Position, mapLocation9Position, mapLocation10Position, mapLocation11Position, mapLocation12Position, mapLocation13Position, mapLocation14Position, mapLocation15Position, mapLocation16Position};
    }

    /* JADX INFO: renamed from: b */
    public static void loadResources() {
        if (resourcesLoaded) {
            return;
        }
        initializeMapLocationPositions();
        try {
            PlatformUtil.openPackedPngStream("/g2d");
            for (int i = 0; i < WeaponSlot.COUNT; i++) {
                weaponSprites[i] = PlatformUtil.readPackedPngImage();
            }
            for (int reticleIndex = 0; reticleIndex < SpriteId.AIM_RETICLE_FRAME_COUNT; reticleIndex++) {
                aimReticleSprites[reticleIndex] = PlatformUtil.readPackedPngImage();
            }
            PlatformUtil.closePackedPngStream();
            hudFrameImage = Image.createImage("/fr_game.png");
            interactionLockImage = Image.createImage("/lock.png");
            damageOverlayImage = Image.createImage("/dmgL.png");
            muzzleFlashImage = Image.createImage("/wm.png");
            radiationIconImage = Image.createImage("/antirad.png");
            resourcesLoaded = true;
        } catch (Exception e) {
            e.printStackTrace();
        }
    }

    /* JADX INFO: renamed from: a */
    private static void drawWeaponAndMuzzleFlash(byte weaponSlot) {
        int iCompositeHeight = (viewportHeight - ResourceManager.compositeHeight(SpriteId.WEAPON_READOUT)) + 10;
        int width = viewportWidth - weaponSprites[weaponSlot].getWidth();
        int height = iCompositeHeight - weaponSprites[weaponSlot].getHeight();
        if (World.weaponRecoilActive || GameState.muzzleFlashPending) {
            int spriteId = 0;
            int x = 0;
            switch (weaponSlot) {
                case WeaponSlot.AK_47:
                    spriteId = 25;
                    x = 10;
                    break;
                case WeaponSlot.GROZA_OC_14:
                    spriteId = 10;
                    x = 25;
                    break;
                case WeaponSlot.ENFIELD_L85S:
                    spriteId = 10;
                    x = 20;
                    break;
            }
            graphics.drawImage(muzzleFlashImage, (width + spriteId) - (muzzleFlashImage.getWidth() >> 1), (height + x) - (muzzleFlashImage.getHeight() >> 1), 0);
            GameState.muzzleFlashPending = false;
        }
        if (GameState.weaponReloadAnimationActive) {
            int y = ((int) World.simulationTimeMillis) - GameState.weaponReloadStartedAtWorldMillis;
            short spriteId = GameState.weaponReloadDurationMillis;
            if (y <= spriteId) {
                height = y <= spriteId / 2 ? height + (((iCompositeHeight - weaponSprites[weaponSlot].getHeight()) * y) / spriteId) : iCompositeHeight - ((weaponSprites[weaponSlot].getHeight() * y) / spriteId);
            } else {
                GameState.weaponReloadAnimationActive = false;
            }
        }
        if (GameState.weaponSwitchAnimationActive) {
            int index4 = ((int) World.simulationTimeMillis) - GameState.weaponSwitchStartedAtWorldMillis;
            short switchDurationMillis = GameState.weaponSwitchDurationMillis;
            if (index4 > switchDurationMillis) {
                GameState.weaponSwitchAnimationActive = false;
            } else {
                if (index4 <= switchDurationMillis / 2) {
                    graphics.drawImage(weaponSprites[GameState.previousWeaponSlot], viewportWidth - weaponSprites[GameState.previousWeaponSlot].getWidth(), (iCompositeHeight - weaponSprites[GameState.previousWeaponSlot].getHeight()) + ((((iCompositeHeight - weaponSprites[GameState.previousWeaponSlot].getHeight()) - 10) * index4) / switchDurationMillis), 0);
                    return;
                }
                height = iCompositeHeight - ((weaponSprites[weaponSlot].getHeight() * index4) / switchDurationMillis);
            }
        }
        graphics.drawImage(weaponSprites[weaponSlot], width, height, 0);
    }

    /* JADX INFO: renamed from: b */
    private static void drawAimReticleAndTargetName(byte weaponSlot) {
        short sDialogueSpeakerTextId;
        int width = (viewportWidth / 2) - (aimReticleSprites[weaponSlot].getWidth() / 2);
        int height = (viewportHeight / 2) - (aimReticleSprites[weaponSlot].getHeight() / 2);
        graphics.drawImage(aimReticleSprites[weaponSlot], width, height, 0);
        if (World.findNearbyDialogueTrigger() && weaponSlot == 0 && (sDialogueSpeakerTextId = dialogueSpeakerTextId(World.getDialogueTriggerCode(World.nearbyDialogueTriggerIndex))) != -1) {
            BitmapFont.drawText(0, sDialogueSpeakerTextId, ((viewportWidth / 2) - (BitmapFont.measureTextWithCellSpacing(0, sDialogueSpeakerTextId) / 2)) + 5, height - BitmapFont.fontHeight(0), 0);
        }
    }

    /* JADX INFO: renamed from: i */
    private static void drawInteractionLock() {
        if (World.targetLockIconVisible) {
            graphics.drawImage(interactionLockImage, (viewportWidth / 2) - (interactionLockImage.getWidth() / 2), (viewportHeight / 2) - (interactionLockImage.getHeight() / 2), 0);
        }
    }

    /* JADX INFO: renamed from: a */
    public static void drawHealthAndDamageOverlay(boolean showDamageFlash) {
        int iCompositeWidth;
        int iCompositeHeight;
        if (hudFrameImage == null) {
            return;
        }
        graphics.setClip(0, 0, viewportWidth, viewportHeight);
        if (damageOverlayActive && !showDamageFlash) {
            if (World.simulationTimeMillis >= damageOverlayUntil) {
                damageOverlayActive = false;
            }
            if (World.radiationDamageActive) {
                graphics.drawImage(damageOverlayImage, 0, (viewportHeight / 2) - (damageOverlayImage.getHeight() / 2), 0);
                graphics.drawRegion(damageOverlayImage, 0, 0, damageOverlayImage.getWidth(), damageOverlayImage.getHeight(), 2, viewportWidth - damageOverlayImage.getWidth(), (viewportHeight / 2) - (damageOverlayImage.getHeight() / 2), 0);
            } else if (World.isActiveEnemyOnRight()) {
                graphics.drawImage(damageOverlayImage, 0, (viewportHeight / 2) - (damageOverlayImage.getHeight() / 2), 0);
            } else {
                graphics.drawRegion(damageOverlayImage, 0, 0, damageOverlayImage.getWidth(), damageOverlayImage.getHeight(), 2, viewportWidth - damageOverlayImage.getWidth(), (viewportHeight / 2) - (damageOverlayImage.getHeight() / 2), 0);
            }
        }
        int barWidth = (55 * GameState.currentHealth) / GameState.maximumHealth;
        if (showDamageFlash) {
            iCompositeWidth = ResourceManager.compositePartBounds(SpriteId.EQUIPMENT_BACKGROUND, 6, 0)[0] + ResourceManager.compositeWidth(SpriteId.HEALTH_OVERLAY);
            iCompositeHeight = (ResourceManager.compositePartBounds(SpriteId.EQUIPMENT_BACKGROUND, 6, 0)[1] + (ResourceManager.compositeHeight(SpriteId.HEALTH_OVERLAY) / 2)) - 1;
        } else {
            iCompositeWidth = ResourceManager.compositePartBounds(SpriteId.HEALTH_OVERLAY, 1, 0)[0] + 1;
            iCompositeHeight = (ResourceManager.compositePartBounds(SpriteId.HEALTH_OVERLAY, 1, 0)[1] + (ResourceManager.compositeHeight(SpriteId.HEALTH_OVERLAY) / 2)) - 1;
        }
        int x = 0;
        byte b = 0;
        while (true) {
            byte slotIndex = b;
            if (slotIndex >= 3) {
                return;
            }
            switch (slotIndex) {
                case HudBarRow.TOP:
                case HudBarRow.BOTTOM:
                    x = 9251614;
                    break;
                case HudBarRow.CENTER:
                    x = 15704963;
                    break;
            }
            graphics.setColor(x);
            graphics.fillRect(iCompositeWidth, iCompositeHeight + ((3 * slotIndex) / 3), barWidth, 1);
            b = (byte) (slotIndex + 1);
        }
    }

    /* JADX INFO: renamed from: j */
    private static void drawRadiationBar() {
        int barWidth = ResourceManager.compositePartBounds(SpriteId.RADIATION_BAR, 0, 0)[0];
        int iCompositeHeight = (ResourceManager.compositePartBounds(SpriteId.RADIATION_BAR, 1, 0)[1] + (ResourceManager.compositeHeight(SpriteId.RADIATION_BAR) / 2)) - 1;
        int x = ResourceManager.compositePartBounds(SpriteId.RADIATION_BAR, 1, 0)[0] + 1;
        int y = (55 * GameState.antiRadiationProtectionRemaining) / 20000;
        graphics.drawImage(radiationIconImage, barWidth, iCompositeHeight - ((ResourceManager.compositeHeight(SpriteId.RADIATION_BAR) / 2) - 1), 0);
        int index4 = 0;
        byte b = 0;
        while (true) {
            byte rowIndex = b;
            if (rowIndex >= 3) {
                return;
            }
            switch (rowIndex) {
                case HudBarRow.TOP:
                case HudBarRow.BOTTOM:
                    index4 = 1594115;
                    break;
                case HudBarRow.CENTER:
                    index4 = 2670136;
                    break;
            }
            graphics.setColor(index4);
            graphics.fillRect(x, iCompositeHeight + ((3 * rowIndex) / 3), y, 1);
            b = (byte) (rowIndex + 1);
        }
    }

    /* JADX INFO: renamed from: k */
    private static void drawBottomHud() {
        int x;
        int y;
        if (hudFrameImage == null) {
            return;
        }
        graphics.setColor(0);
        graphics.fillRect(0, viewportHeight - (ResourceManager.compositeHeight(SpriteId.SOFT_KEY_BAR) >> 1), viewportWidth, ResourceManager.compositeHeight(SpriteId.SOFT_KEY_BAR) >> 1);
        graphics.drawImage(hudFrameImage, 0, 0, 0);
        int spriteId = ((viewportWidth / 2) - 36) + 7;
        int iCompositeHeight = viewportHeight - ResourceManager.compositeHeight(SpriteId.BOTTOM_HUD);
        drawSoftKeys(1, 0, 1, true);
        if (GameState.radioAvailable) {
            x = 388;
        } else {
            x = GameState.mapAvailable ? 38 : 389;
        }
        drawSoftKeys(1, 0, 1, true);
        drawSoftKeys(0, 1, x, true);
        int iB = BitmapFont.measureTextWithCellSpacing(1, 377);
        int index4 = (spriteId + 24) - (GameState.weaponAmmoBySlot[GameState.currentWeaponSlot] / 10 > 0 ? iB * 2 : iB + 1);
        int iCompositeHeight2 = (iCompositeHeight + (ResourceManager.compositeHeight(SpriteId.BOTTOM_HUD) / 2)) - (BitmapFont.fontHeight(1) / 2);
        BitmapFont.drawUnsignedInteger(1, GameState.weaponAmmoBySlot[GameState.currentWeaponSlot], index4, iCompositeHeight2, 0);
        BitmapFont.drawText(1, TextId.SYMBOL_377, spriteId + 24, iCompositeHeight2, 0);
        int index5 = spriteId + 24 + iB;
        switch (GameState.currentWeaponSlot) {
            case WeaponSlot.PISTOL:
                y = 12;
                break;
            case WeaponSlot.AK_47:
                y = 30;
                break;
            case WeaponSlot.GROZA_OC_14:
                y = 20;
                break;
            case WeaponSlot.ENFIELD_L85S:
                y = 25;
                break;
            default:
                y = 0;
                break;
        }
        BitmapFont.drawUnsignedInteger(1, y, index5, iCompositeHeight2, 0);
    }

    /* JADX INFO: renamed from: c */
    public static void initializeDialogueTextCache() {
        dialogueOptionsAutoScrollTicks = 0;
        int length = GameState.dialogueTextIds.length;
        dialogueTextLines = new Vector[length];
        byte b = 0;
        while (true) {
            byte scan2 = b;
            if (scan2 >= length) {
                return;
            }
            if (GameState.dialogueTextIds[scan2] != -1) {
                dialogueTextLines[scan2] = BitmapFont.wrapText((int) GameState.dialogueTextIds[scan2], 150, 0);
            }
            b = (byte) (scan2 + 1);
        }
    }

    /* JADX INFO: renamed from: d */
    public static void resetDialogueTitleScroll() {
        dialogueTitleScrollStartedAt = (int) System.currentTimeMillis();
        dialogueTitleScrollOffset = 0;
        dialogueTitleLastStepAt = 0;
    }

    /* JADX INFO: renamed from: l */
    private static void drawDialogueTitle() {
        int iA = BitmapFont.fontHeight(0);
        int i = 66 / iA;
        int iA2 = BitmapFont.fontHeight(0) * dialogueTextLines[GameState.dialogueTextPairIndex * 2].size();
        if (dialogueTextLines[GameState.dialogueTextPairIndex * 2].size() > i) {
            int iCurrentTimeMillis = (int) (System.currentTimeMillis() - ((long) dialogueTitleScrollStartedAt));
            if (iCurrentTimeMillis >= 4000 && iCurrentTimeMillis - dialogueTitleLastStepAt >= 200) {
                dialogueTitleLastStepAt = iCurrentTimeMillis;
                dialogueTitleScrollOffset += iA / 4;
                dialogueTitleDrawY = (12 + iA) - dialogueTitleScrollOffset;
                if (dialogueTitleScrollOffset > iA2) {
                    dialogueTitleDrawY = 12 + iA;
                    resetDialogueTitleScroll();
                }
            }
        } else {
            dialogueTitleDrawY = 12 + iA;
        }
        graphics.setClip(10, 12 + iA, 150, 65);
        BitmapFont.drawWrappedText(GameState.dialogueTextIds[GameState.dialogueTextPairIndex * 2], 10, dialogueTitleDrawY, 0, 0, graphics, 0, -1, dialogueTextLines[GameState.dialogueTextPairIndex * 2]);
    }

    /* JADX INFO: renamed from: m */
    private static void drawDialogueOptions() {
        boolean isSelected = GameState.dialogueSpeakerId == DialogueSpeaker.RADIO;
        graphics.setClip(10, dialogueOptionsTopY, 150, 65);
        if (GameState.dialogueTerminalState || GameState.dialogueChoiceLayout.length == 0) {
            return;
        }
        int optionIndex = 0;
        int size = dialogueOptionsTopY;
        byte choiceCount = GameState.dialogueChoiceLayout[GameState.dialogueNodeIndex];
        byte choiceIndex = 0;
        while (true) {
            byte index3 = choiceIndex;
            if (index3 >= choiceCount) {
                return;
            }
            int optionY = (index3 == GameState.selectedDialogueChoice || isSelected) ? 0 : 1;
            int textId = ((GameState.dialogueTextPairIndex + optionIndex) * 2) + 1;
            byte index4 = (GameState.dialogueNodeIndex + 1) + optionIndex > GameState.dialogueChoiceLayout.length - 1 ? (byte) 0 : GameState.dialogueChoiceLayout[GameState.dialogueNodeIndex + 1 + optionIndex];
            optionIndex += index4 > 1 ? index4 + 1 : index4;
            dialogueTextLines[textId] = BitmapFont.wrapText((int) GameState.dialogueTextIds[textId], 150, optionY);
            int iA = BitmapFont.fontHeight(optionY);
            int lineCount = size;
            boolean isSelected2 = GameState.selectedDialogueChoice != previousDialogueOption;
            previousDialogueOption = GameState.selectedDialogueChoice;
            if (isSelected2) {
                dialogueOverflowLatched = false;
            }
            boolean isSelected3 = lineCount + (dialogueTextLines[textId].size() * iA) >= dialogueOptionsBottomY;
            if ((lineCount - dialogueOptionsScrollOffset < dialogueOptionsTopY) && index3 == GameState.selectedDialogueChoice && !isSelected) {
                dialogueOptionsScrollOffset = 0;
            }
            if (isSelected3 && !dialogueOverflowLatched) {
                optionY = 1;
            }
            if (isSelected) {
                optionY = 0;
            }
            if (isSelected && isSelected3) {
                dialogueOptionsAutoScrollTicks++;
                if (dialogueOptionsAutoScrollTicks >= 50) {
                    dialogueOptionsScrollOffset += iA >> 3;
                    if ((lineCount + (dialogueTextLines[textId].size() * iA)) - dialogueOptionsScrollOffset <= dialogueOptionsTopY + 33) {
                        dialogueOptionsScrollOffset = 0;
                        dialogueOptionsAutoScrollTicks = 0;
                    }
                }
            }
            BitmapFont.drawWrappedText(GameState.dialogueTextIds[textId], 10, lineCount - dialogueOptionsScrollOffset, 0, optionY, graphics, 0, -1, dialogueTextLines[textId]);
            size = lineCount + (dialogueTextLines[textId].size() * iA) + (iA / 2);
            if (isSelected3 && index3 == GameState.selectedDialogueChoice && !dialogueOverflowLatched && !isSelected) {
                dialogueOptionsScrollOffset = (lineCount + (dialogueTextLines[textId].size() * iA)) - dialogueOptionsBottomY;
                dialogueOverflowLatched = true;
                return;
            }
            choiceIndex = (byte) (index3 + 1);
        }
    }

    /* JADX INFO: renamed from: a */
    private static short currentDialogueSpeakerTextId() {
        switch (GameState.dialogueSpeakerId) {
            case DialogueSpeaker.WONK:
                return TextId.WONK_340;
            case DialogueSpeaker.FENCE:
                return TextId.FENCE_339;
            case DialogueSpeaker.RUSTY:
                return TextId.RUSTY_337;
            case DialogueSpeaker.GALOSH:
                return TextId.GALOSH_338;
            case DialogueSpeaker.MOLE:
                return TextId.MOLE_343;
            case DialogueSpeaker.PARENT:
                return TextId.PARENT_345;
            case DialogueSpeaker.MUZZLE:
                return TextId.MUZZLE_344;
            case DialogueSpeaker.GUTALIN:
                return TextId.GUTALIN_348;
            case DialogueSpeaker.HOSE:
                return TextId.HOSE_350;
            case DialogueSpeaker.BELOMOR:
                return TextId.BELOMOR_349;
            case DialogueSpeaker.KAINAZOVSKIY:
                return TextId.KAINAZOVSKIY_351;
            case DialogueSpeaker.COWARD:
                return TextId.COWARD_342;
            case DialogueSpeaker.WHISTLER:
                return TextId.WHISTLER_341;
            case DialogueSpeaker.MANIKOVSKIY:
                return TextId.MANIKOVSKIY_347;
            case DialogueSpeaker.CAP:
                return TextId.CAP_346;
            case DialogueSpeaker.KOBOLD:
                return TextId.KOBOLD_352;
            case DialogueSpeaker.GHOST:
                return TextId.GHOST_353;
            case DialogueSpeaker.RADIO:
                return TextId.RADIO_387;
            default:
                return (short) -1;
        }
    }

    /* JADX INFO: renamed from: a */
    private static short dialogueSpeakerTextId(short speakerId) {
        switch (speakerId) {
            case DialogueSpeaker.WONK:
                return TextId.WONK_340;
            case DialogueSpeaker.FENCE:
                return TextId.FENCE_339;
            case DialogueSpeaker.RUSTY:
                return TextId.RUSTY_337;
            case DialogueSpeaker.GALOSH:
                return TextId.GALOSH_338;
            case DialogueSpeaker.MOLE:
                return TextId.MOLE_343;
            case DialogueSpeaker.PARENT:
                return TextId.PARENT_345;
            case DialogueSpeaker.MUZZLE:
                return TextId.MUZZLE_344;
            case DialogueSpeaker.GUTALIN:
                return TextId.GUTALIN_348;
            case DialogueSpeaker.HOSE:
                return TextId.HOSE_350;
            case DialogueSpeaker.BELOMOR:
                return TextId.BELOMOR_349;
            case DialogueSpeaker.KAINAZOVSKIY:
                return TextId.KAINAZOVSKIY_351;
            case DialogueSpeaker.COWARD:
                return TextId.COWARD_342;
            case DialogueSpeaker.WHISTLER:
                return TextId.WHISTLER_341;
            case DialogueSpeaker.MANIKOVSKIY:
                return TextId.MANIKOVSKIY_347;
            case DialogueSpeaker.CAP:
                return TextId.CAP_346;
            case DialogueSpeaker.KOBOLD:
                return TextId.KOBOLD_352;
            case DialogueSpeaker.GHOST:
                return TextId.GHOST_353;
            case DialogueSpeaker.RADIO:
                return TextId.RADIO_387;
            default:
                return (short) -1;
        }
    }

    /* JADX INFO: renamed from: n */
    private static void drawDialogueScreen() {
        graphics.setColor(0);
        graphics.fillRect(0, 0, viewportWidth, viewportHeight);
        if (GameState.dialogueTextIds == null || GameState.dialogueChoiceLayout == null) {
            return;
        }
        ResourceManager.drawCompositeSprite(graphics, SpriteId.DIALOGUE_SPEAKER_AREA, 0, -3);
        int i = 5;
        short sCurrentDialogueSpeakerTextId = currentDialogueSpeakerTextId();
        if (sCurrentDialogueSpeakerTextId == 387) {
            i = 5 + ResourceManager.compositePartBounds(SpriteId.DIALOGUE_PANEL, 3, 0)[3] + ResourceManager.compositePartBounds(SpriteId.DIALOGUE_PANEL, 4, 0)[3] + ResourceManager.compositePartBounds(SpriteId.DIALOGUE_PANEL, 5, 0)[3];
        }
        BitmapFont.drawText(0, sCurrentDialogueSpeakerTextId, 15, i, 0);
        drawSoftKeys(0, 1, 371, true);
        drawDialogueTitle();
        drawDialogueOptions();
    }

    /* JADX INFO: renamed from: a */
    public static void drawSoftKeys(int leftTextId, int rightTextId, int centerTextId, boolean drawCenter) {
        int iCompositeWidth;
        int iCompositeHeight;
        int iCompositeWidth2;
        int iCompositeHeight2;
        if (leftTextId == 1) {
            if (drawCenter) {
                iCompositeWidth2 = ResourceManager.compositeWidth(SpriteId.SOFT_KEY_BAR) / 4;
                iCompositeHeight2 = (viewportHeight - ResourceManager.compositeHeight(SpriteId.SOFT_KEY_BAR)) + 1;
            } else {
                ResourceManager.drawCompositeSprite(graphics, SpriteId.SOFT_KEY_BAR, 0, 0);
                iCompositeWidth2 = ResourceManager.compositeWidth(SpriteId.SOFT_KEY_BAR) / 4;
                iCompositeHeight2 = (viewportHeight - ResourceManager.compositeHeight(SpriteId.SOFT_KEY_BAR)) + 2;
            }
            if (centerTextId != -1) {
                if (World.worldMode == World.WorldMode.SUBLEVEL_CONNECTION) {
                    BitmapFont.drawText(1, centerTextId, iCompositeWidth2, iCompositeHeight2, 0);
                    return;
                } else {
                    BitmapFont.drawText(0, centerTextId, iCompositeWidth2, iCompositeHeight2, 0);
                    return;
                }
            }
            return;
        }
        if (rightTextId == 1) {
            if (drawCenter) {
                iCompositeWidth = viewportWidth - ((3 * ResourceManager.compositeWidth(SpriteId.SOFT_KEY_BAR)) / 4);
                iCompositeHeight = (viewportHeight - ResourceManager.compositeHeight(SpriteId.SOFT_KEY_BAR)) + 1;
            } else {
                ResourceManager.drawCompositeSprite(graphics, SpriteId.WEAPON_READOUT, 0, 0);
                iCompositeWidth = viewportWidth - ((3 * ResourceManager.compositeWidth(SpriteId.SOFT_KEY_BAR)) / 4);
                iCompositeHeight = (viewportHeight - ResourceManager.compositeHeight(SpriteId.SOFT_KEY_BAR)) + 2;
            }
            if (centerTextId != -1) {
                if ((centerTextId != 389 || GameState.isItemEquipped((short) ItemId.AK_47) || GameState.isItemEquipped((short) ItemId.GROZA_OC_14) || GameState.isItemEquipped((short) ItemId.ENFIELD_L85S)) && World.worldMode != World.WorldMode.SUBLEVEL_CONNECTION) {
                    BitmapFont.drawText(0, centerTextId, iCompositeWidth, iCompositeHeight, 0);
                } else {
                    BitmapFont.drawText(1, centerTextId, iCompositeWidth, iCompositeHeight, 0);
                }
            }
        }
    }

    /* JADX INFO: renamed from: o */
    private static void drawWorldMap() {
        graphics.setClip(0, 0, viewportWidth, viewportHeight);
        graphics.drawImage(ResourceManager.images[ImageSlot.UI_THIRD], 0, 0, 0);
        drawMapTravelMarker();
        graphics.setColor(16711680);
        byte locationId = 0;
        while (true) {
            byte scan2 = locationId;
            if (scan2 >= 17) {
                drawMapLocationLabel();
                ResourceManager.drawCompositeSprite(graphics, SpriteId.WORLD_MAP, 0, 0);
                drawSoftKeys(0, 1, 390, true);
                return;
            }
            if (GameState.isMapLocationAvailable((int) scan2) || scan2 == World.currentLocationId || scan2 == mapTravelStartLocation) {
                if (World.locationRepeatable[scan2] || scan2 == 0) {
                    ResourceManager.drawSprite(graphics, SpriteId.MAP_MARKER_CURRENT, mapLocationPositions[scan2][0] - 5, mapLocationPositions[scan2][1] - 5, 0);
                } else {
                    ResourceManager.drawSprite(graphics, SpriteId.MAP_MARKER_UNVISITED, mapLocationPositions[scan2][0] - 5, mapLocationPositions[scan2][1] - 5, 0);
                }
            }
            locationId = (byte) (scan2 + 1);
        }
    }

    /* JADX INFO: renamed from: e */
    public static void startMapTravelAnimation() {
        mapTravelStartedAt = (int) System.currentTimeMillis();
        mapTravelStartLocation = (byte) World.currentLocationId;
        mapTravelActive = true;
    }

    /* JADX INFO: renamed from: p */
    private static void drawMapTravelMarker() {
        graphics.setColor(65280);
        if (mapTravelActive) {
            int iCurrentTimeMillis = ((int) System.currentTimeMillis()) - mapTravelStartedAt;
            int startX = mapLocationPositions[mapTravelStartLocation][0];
            int startY = mapLocationPositions[mapTravelStartLocation][1];
            int endX = mapLocationPositions[World.selectedMapLocationId][0];
            int endY = mapLocationPositions[World.selectedMapLocationId][1];
            int iSqrt = (1000 * ((int) Math.sqrt(((endX - startX) * (endX - startX)) + ((endY - startY) * (endY - startY))))) / 30;
            if (iCurrentTimeMillis > iSqrt || iSqrt <= 0) {
                graphics.drawLine(mapLocationPositions[World.selectedMapLocationId][0], 0, mapLocationPositions[World.selectedMapLocationId][0], viewportHeight);
                graphics.drawLine(0, mapLocationPositions[World.selectedMapLocationId][1], viewportWidth, mapLocationPositions[World.selectedMapLocationId][1]);
                mapTravelActive = false;
                mapTravelCompletePending = true;
                mapTravelStartLocation = (byte) -1;
            } else {
                ResourceManager.drawSprite(graphics, SpriteId.MAP_TRAVEL_MARKER, startX + (((endX - startX) * iCurrentTimeMillis) / iSqrt), startY + (((endY - startY) * iCurrentTimeMillis) / iSqrt), 0);
            }
        }
        graphics.drawLine(mapLocationPositions[World.selectedMapLocationId][0], 0, mapLocationPositions[World.selectedMapLocationId][0], viewportHeight);
        graphics.drawLine(0, mapLocationPositions[World.selectedMapLocationId][1], viewportWidth, mapLocationPositions[World.selectedMapLocationId][1]);
    }

    /* JADX INFO: renamed from: q */
    private static void drawMapLocationLabel() {
        int iCompositeHeight = (viewportHeight - ResourceManager.compositeHeight(SpriteId.SOFT_KEY_BAR)) - (BitmapFont.fontHeight(0) * (mapLocationLabelLines.size() + 1));
        int iA = GameState.mapLocationTextIndex((byte) World.selectedMapLocationId) + 354;
        if (World.selectedMapLocationId == 0) {
            mapLocationLabelLines = BitmapFont.wrapText(TextId.PLACE_OF_ACCIDENT_385, mapLabelWidth, 0);
            BitmapFont.drawWrappedText(TextId.PLACE_OF_ACCIDENT_385, 5, iCompositeHeight, 0, 0, graphics, 0, -1, mapLocationLabelLines);
        } else if (iA >= 354) {
            BitmapFont.drawWrappedText(iA, 5, iCompositeHeight, 0, 0, graphics, 0, -1, mapLocationLabelLines);
        } else if (World.selectedMapLocationId == 1 || World.selectedMapLocationId == 6 || World.selectedMapLocationId == 12) {
            campLabelLines = BitmapFont.wrapText(TextId.CAMP_386, mapLabelWidth, 0);
            BitmapFont.drawWrappedText(TextId.CAMP_386, 5, iCompositeHeight, 0, 0, graphics, 0, -1, campLabelLines);
        }
    }

    /* JADX INFO: renamed from: r */
    private static void drawToBeContinuedScreen() {
        graphics.setClip(0, 0, viewportWidth, viewportHeight);
        graphics.setColor(0);
        graphics.fillRect(0, 0, viewportWidth, viewportHeight);
        BitmapFont.drawText(0, TextId.TO_BE_368, ((viewportWidth / 2) - ((BitmapFont.glyphWidths[0][10] * 11) / 2)) - 5, (viewportHeight / 2) - BitmapFont.fontHeights[0], 0);
        BitmapFont.drawText(0, TextId.CONTINUED_369, ((viewportWidth / 2) - ((BitmapFont.glyphWidths[0][10] * 7) / 2)) - 5, (viewportHeight / 2) + BitmapFont.fontHeights[0], 0);
    }

    /* JADX INFO: renamed from: s */
    private static void drawDeathScreen() {
        graphics.setClip(0, 0, viewportWidth, viewportHeight);
        graphics.setColor(0);
        graphics.fillRect(0, 0, viewportWidth, viewportHeight);
        BitmapFont.drawText(0, TextId.YOU_ARE_KILLED_370, (viewportWidth / 2) - ((BitmapFont.glyphWidths[0][10] * 9) / 2), viewportHeight / 2, 0);
    }

    /* JADX INFO: renamed from: t */
    private static void drawLoadingScreen() {
        graphics.setColor(0);
        graphics.fillRect(0, 0, viewportWidth, viewportHeight);
        BitmapFont.drawText(0, TextId.LOADING_41, (viewportWidth / 2) - 20, (viewportHeight / 2) - (BitmapFont.fontHeight(0) / 2), 0);
    }

    /* JADX INFO: renamed from: f */
    public static void initializeOpeningNarrative() {
        openingNarrativeLines = BitmapFont.wrapText(TextId.PERIMETER_IS_LEFT_BEHIND_378, 115, 0);
        openingNarrativeScrollDuration = (openingNarrativeLines.size() - 1) * 2000;
        openingNarrativeStartedAt = ((int) System.currentTimeMillis()) - 3000;
    }

    /* JADX INFO: renamed from: u */
    private static void drawOpeningNarrative() {
        int size = openingNarrativeLines.size() * BitmapFont.fontHeight(0);
        int i = 45;
        int iCurrentTimeMillis = (int) (System.currentTimeMillis() - ((long) openingNarrativeStartedAt));
        boolean z = false;
        if (iCurrentTimeMillis >= 6000) {
            iCurrentTimeMillis -= 6000;
            z = true;
        }
        int scrollDurationMillis = openingNarrativeScrollDuration;
        if (z) {
            if (iCurrentTimeMillis > scrollDurationMillis) {
                openingNarrativeFinished = true;
                return;
            }
            i = 45 - ((size * iCurrentTimeMillis) / scrollDurationMillis);
        }
        graphics.setColor(0);
        graphics.fillRect(0, 0, viewportWidth, viewportHeight);
        ResourceManager.drawCompositeSprite(graphics, SpriteId.CONTENT_FRAME, 0, 0);
        graphics.setClip(38, 45, 115, 130);
        BitmapFont.drawWrappedText(TextId.PERIMETER_IS_LEFT_BEHIND_378, 38, i, 0, 0, graphics, 0, -1, openingNarrativeLines);
        graphics.setClip(0, 0, viewportWidth, viewportHeight);
    }

    /* JADX INFO: renamed from: g */
    public static void startMoneyNotification() {
        moneyNotificationFrame = (byte) 0;
        moneyNotificationActive = true;
    }

    /* JADX INFO: renamed from: v */
    private static void drawMoneyNotification() {
        moneyNotificationFrame = (byte) (moneyNotificationFrame + 1);
        if (moneyNotificationFrame > PlatformUtil.framesPerSecond) {
            moneyNotificationFrame = (byte) 0;
            moneyNotificationActive = false;
            return;
        }
        int i = 2;
        if (GameState.moneyNotificationAmount < 100) {
            i = 2;
        }
        if (GameState.moneyNotificationAmount < 1000) {
            i = 3;
        }
        if (GameState.moneyNotificationAmount >= 1000) {
            i = 4;
        }
        int x = viewportWidth - (6 * i);
        int y = viewportHeight / 2;
        BitmapFont.drawUnsignedInteger(0, GameState.moneyNotificationAmount, x, y, 0);
        BitmapFont.drawText(0, TextId.SYMBOL_66, viewportWidth - 6, y, 0);
    }

    /* JADX INFO: renamed from: h */
    public static void render() {
        if (World.worldMode == World.WorldMode.LOAD_LOCATION || World.worldMode == World.WorldMode.FINALIZE_SUBLEVEL_CONNECTION || World.worldMode == World.WorldMode.LOAD_REQUESTED) {
            drawLoadingScreen();
            return;
        }
        if (World.worldMode == World.WorldMode.OPENING_NARRATIVE) {
            drawOpeningNarrative();
            drawSoftKeys(0, 1, 371, true);
            return;
        }
        if (GameState.endingCutsceneActive) {
            return;
        }
        if (World.worldMode == World.WorldMode.ENDING) {
            drawToBeContinuedScreen();
            return;
        }
        if (World.worldMode == World.WorldMode.DEATH) {
            drawDeathScreen();
            return;
        }
        if (World.worldMode == World.WorldMode.WORLD_MAP) {
            drawWorldMap();
            return;
        }
        if (World.worldMode == World.WorldMode.DIALOGUE) {
            drawDialogueScreen();
            return;
        }
        if (!World.thirdPersonTransitionActive) {
            if (GameState.weaponZoomActive) {
                drawAimReticleAndTargetName((byte) 2);
            } else {
                drawWeaponAndMuzzleFlash(GameState.currentWeaponSlot);
                if (World.findNearbyDialogueTrigger() || World.findNearbyUsableSublevelConnection()) {
                    drawAimReticleAndTargetName((byte) 0);
                } else if (interactionLockVisible) {
                    drawInteractionLock();
                } else {
                    drawAimReticleAndTargetName((byte) 1);
                }
            }
        }
        drawBottomHud();
        drawHealthAndDamageOverlay(false);
        if (GameState.antiRadiationProtectionActive) {
            drawRadiationBar();
        }
        if (moneyNotificationActive) {
            drawMoneyNotification();
        }
    }

    static {
        Font.getFont(0, 2, 16);
        Font.getFont(0, 0, 8);
        Font.getFont(0, 1, 8);
        dialogueOptionsTopY = (viewportHeight / 2) + 6;
        dialogueOptionsBottomY = dialogueOptionsTopY + 66;
        mapLabelWidth = viewportWidth / 2;
        mapLocationLabelLines = new Vector();
        campLabelLines = new Vector();
        openingNarrativeLines = new Vector();
    }
}
