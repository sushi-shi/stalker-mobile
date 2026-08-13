package defpackage;

import java.io.DataInputStream;
import java.io.IOException;
import javax.microedition.lcdui.Graphics;
import javax.microedition.m3g.Appearance;
import javax.microedition.m3g.Background;
import javax.microedition.m3g.Camera;
import javax.microedition.m3g.CompositingMode;
import javax.microedition.m3g.Graphics3D;
import javax.microedition.m3g.Group;
import javax.microedition.m3g.Light;
import javax.microedition.m3g.Loader;
import javax.microedition.m3g.Material;
import javax.microedition.m3g.Mesh;
import javax.microedition.m3g.Node;
import javax.microedition.m3g.Object3D;
import javax.microedition.m3g.Sprite3D;
import javax.microedition.m3g.Transform;

/* JADX INFO: renamed from: ah */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:ah.class */
public final class World {
    /** Stable world-state IDs used by the original dispatcher and save boundaries. */
    public enum WorldMode {
        LOAD_REQUESTED(-2),
        LOAD_LOCATION(0),
        SUBLEVEL_CONNECTION(1),
        PLAYING(2),
        LEGACY_LOAD_ALIAS(3),
        DEATH(4),
        WORLD_MAP(5),
        DIALOGUE(9),
        ENDING(11),
        FINALIZE_SUBLEVEL_CONNECTION(13),
        OPENING_NARRATIVE(14);

        private final short serializedCode;

        WorldMode(int serializedCode) {
            this.serializedCode = (short) serializedCode;
        }

        public short serializedCode() {
            return serializedCode;
        }

        public static WorldMode fromSerializedCode(short serializedCode) {
            for (int index = 0; index < values().length; index++) {
                if (values()[index].serializedCode == serializedCode) {
                    return values()[index];
                }
            }
            throw new IllegalArgumentException("Unknown world mode: " + serializedCode);
        }
    }

    public static int currentLocationId;
    public static int selectedMapLocationId;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static boolean simulationPaused;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static Graphics3D graphics3D;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static Camera activeCamera;
    private static float[] cameraPosition;
    private static float[] savedCameraPosition;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    private static float[][] enemyMotionStartPositions;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    private static float[][] enemyCurrentPositions;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static float aimYawDegrees;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    private static float aimPitchDegrees;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static WorldMode worldMode;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    // Original descriptor `S` is a primitive short and therefore starts at
    // serialized code 0. Preserve that state after the named enum refactor.
    public static WorldMode previousWorldMode = WorldMode.LOAD_LOCATION;
    private static int sublevelTransitionStartedAtMillis;

    /* JADX INFO: renamed from: c, reason: collision with other field name */
    /** Group C: [x, y, z, yaw, objectRegistryId, scale] per scenery instance. */
    private static float[][][] sceneryInstanceRecords;

    /* JADX INFO: renamed from: d, reason: collision with other field name */
    /** Group D (M3G builds): [x, y, z, yaw, objectRegistryId] per light. */
    private static float[][][] lightInstanceRecords;

    /** Group E: [x, y, z, rotateX, rotateY, rotateZ, objectRegistryId, scale]. */
    private static float[][][] orientedPropRecords;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    /**
     * Group G enemy records: three X/Z patrol positions in 0..5, elevation in
     * 6, heading in 7, viewpoint/navigation controls in 8..13, and the
     * character object-registry ID in 14.
     */
    public static float[][][] enemySpawnRecords;

    /* JADX INFO: renamed from: c, reason: collision with other field name */
    /**
     * Per-section [anchorX, anchorY, anchorZ, heading, tag, ambientColor,
     * ambientIntensityPercent, backgroundColor].
     */
    private static float[][] sectionHeaders;

    /**
     * Group A: [x, y, z, destinationSection, destinationViewpoint,
     * maxYaw, minYaw, requiresItem], followed by an item ID when required.
     */
    private static float[][][] viewpointRecords;

    /**
     * Group B: [endpointCode, controlX, controlZ, outboundTimeCode,
     * returnTimeCode] for scripted movement between viewpoints.
     */
    private static float[][][] transitionPathRecords;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    /**
     * Group F: position in 0..2, three transform/control values in 3..5,
     * object-registry ID in 6, and mutable dialogue/quest state in 7.
     */
    public static float[][][] interactiveRecords;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static short[][] sublevelClearRewardItemIds;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    /**
     * Dual-use serialized byte: the level schema exposes a 1-based section-link
     * target, while the Java runtime reads -1/0/positive as no/low/high radiation.
     */
    public static byte[] sectionLinkTargetOrRadiationClass;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    public static byte[] sectionLinkKind;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    public static short[][] viewpointRequiredItemIds;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static byte sublevelCount;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    public static byte currentSublevelId;

    /* JADX INFO: renamed from: c, reason: collision with other field name */
    public static byte nextSublevelId;

    /* JADX INFO: renamed from: d, reason: collision with other field name */
    public static byte mapTravelOriginSublevelId;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static boolean[][] sublevelClearedByLocation;

    /* JADX INFO: renamed from: e, reason: collision with other field name */
    public static byte currentConnectionIndex;

    /* JADX INFO: renamed from: f, reason: collision with other field name */
    public static byte transitionStartViewpointIndex;

    /* JADX INFO: renamed from: g, reason: collision with other field name */
    public static byte transitionPathEndpointCode;

    /* JADX INFO: renamed from: c, reason: collision with other field name */
    public static byte[] objectTypes;

    /* JADX INFO: renamed from: d, reason: collision with other field name */
    public static byte[] objectSubtypes;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static String[] objectModelPaths;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    public static String[] objectTexturePaths;

    /* JADX INFO: renamed from: e, reason: collision with other field name */
    public static byte[] objectRenderModes;

    /* JADX INFO: renamed from: f, reason: collision with other field name */
    public static byte[] objectFlags;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static float[] objectScales;

    /* JADX INFO: renamed from: g, reason: collision with other field name */
    /** Type-4 registry value: optional node ID copied into a character model. */
    public static byte[] characterAttachmentNodeIds;

    /** Type-4 registry value multiplied by 100 before the initial M3G animate call. */
    public static byte[] characterInitialAnimationTimeUnits;

    /* JADX INFO: renamed from: c, reason: collision with other field name */
    private static float transitionControlX;

    /* JADX INFO: renamed from: d, reason: collision with other field name */
    private static float transitionControlZ;

    /* JADX INFO: renamed from: e, reason: collision with other field name */
    private static int transitionFirstLegDurationMillis;

    /* JADX INFO: renamed from: f, reason: collision with other field name */
    private static int transitionSecondLegDurationMillis;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static byte[][][] viewpointDestinations;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    public static float[] scratchScaleVector;
    private static boolean rendererColdStart;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    public static boolean openingNarrativePending;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static Mesh[] sceneryMeshModels;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    public static Mesh[] orientedPropModels;

    /* JADX INFO: renamed from: c, reason: collision with other field name */
    public static Mesh[] interactiveMeshModels;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static Light[] lightNodes;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static Sprite3D[] scenerySpriteModels;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    private static Sprite3D enemyTargetMarkerSprite;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    private static Sprite3D muzzleFlashSprite;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static Mesh scratchMesh;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    private static Light scratchLight;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    public static javax.microedition.m3g.World transientLoadedWorld;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static Group[] interactiveModelGroups;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    public static Group[] enemyModelGroups;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    private static Group thirdPersonPlayerGroup;
    private static boolean enemyModelLoadingActive;

    /* JADX INFO: renamed from: c, reason: collision with other field name */
    public static javax.microedition.m3g.World characterTemplateWorld;
    public static byte[] viewpointCountBySublevel;
    public static byte[] transitionPathCountBySublevel;

    /* JADX INFO: renamed from: n, reason: collision with other field name */
    private static byte[] sceneryCountBySublevel;
    private static byte[] lightCountBySublevel;
    private static byte[] orientedPropCountBySublevel;

    /* JADX INFO: renamed from: k, reason: collision with other field name */
    public static byte[] enemyCountBySublevel;
    private static byte[] interactiveCountBySublevel;

    /* JADX INFO: renamed from: l, reason: collision with other field name */
    public static byte[] clearRewardCountBySublevel;

    /* JADX INFO: renamed from: d, reason: collision with other field name */
    public static boolean[] animatedScenerySpriteFlags;

    /* JADX INFO: renamed from: c, reason: collision with other field name */
    public static boolean objectsLoaded;
    private static byte[] loadedSceneryObjectIds;
    private static byte[] loadedOrientedPropObjectIds;
    private static byte[] loadedInteractiveObjectIds;

    /* JADX INFO: renamed from: g, reason: collision with other field name */
    private static int baseCameraYawDegrees;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    private static Light ambientLight;

    /* JADX INFO: renamed from: h, reason: collision with other field name */
    private static int backgroundColor;

    /* JADX INFO: renamed from: n, reason: collision with other field name */
    private static byte animatedLightIndex;

    /* JADX INFO: renamed from: i, reason: collision with other field name */
    private static boolean[] connectionNeedsNoItem;

    /* JADX INFO: renamed from: c, reason: collision with other field name */
    public static float[] connectionYawDegrees;

    /* JADX INFO: renamed from: d, reason: collision with other field name */
    public static float[] connectionMaxPitchDegrees;

    /* JADX INFO: renamed from: e, reason: collision with other field name */
    public static float[] connectionMinPitchDegrees;

    /* JADX INFO: renamed from: f, reason: collision with other field name */
    public static float[] enemyYawDegrees;

    /* JADX INFO: renamed from: g, reason: collision with other field name */
    public static float[] enemyMaxPitchDegrees;

    /* JADX INFO: renamed from: h, reason: collision with other field name */
    public static float[] enemyMinPitchDegrees;

    /* JADX INFO: renamed from: i, reason: collision with other field name */
    public static float[] interactiveYawDegrees;

    /* JADX INFO: renamed from: j, reason: collision with other field name */
    public static float[] interactiveMaxPitchDegrees;

    /* JADX INFO: renamed from: k, reason: collision with other field name */
    public static float[] interactiveMinPitchDegrees;

    /* JADX INFO: renamed from: m, reason: collision with other field name */
    private static boolean enemyAimUsesLowTarget;

    /* JADX INFO: renamed from: e, reason: collision with other field name */
    public static boolean[] connectionInsideAimBounds;

    /* JADX INFO: renamed from: f, reason: collision with other field name */
    public static boolean[] enemyInsideAimBounds;

    /* JADX INFO: renamed from: g, reason: collision with other field name */
    public static boolean[] interactiveInsideAimBounds;

    /* JADX INFO: renamed from: d, reason: collision with other field name */
    public static boolean radiationDamageActive;

    /* JADX INFO: renamed from: h, reason: collision with other field name */
    public static byte nearbySublevelConnectionIndex;

    /* JADX INFO: renamed from: i, reason: collision with other field name */
    public static byte aimedEnemyIndex;

    /* JADX INFO: renamed from: j, reason: collision with other field name */
    public static byte nearbyDialogueTriggerIndex;

    /* JADX INFO: renamed from: i, reason: collision with other field name */
    private static int lastRadiationTickMillis;

    /* JADX INFO: renamed from: j, reason: collision with other field name */
    private static int aimSnapStartedAtMillis;

    /* JADX INFO: renamed from: e, reason: collision with other field name */
    private static float aimSnapStartYawDegrees;

    /* JADX INFO: renamed from: f, reason: collision with other field name */
    private static float aimSnapStartPitchDegrees;

    /* JADX INFO: renamed from: n, reason: collision with other field name */
    private static boolean aimSnapActive;

    /* JADX INFO: renamed from: g, reason: collision with other field name */
    private static float transitionStartYawDegrees;

    /* JADX INFO: renamed from: h, reason: collision with other field name */
    private static float transitionEndYawDegrees;

    /* JADX INFO: renamed from: e, reason: collision with other field name */
    public static boolean thirdPersonTransitionActive;

    /* JADX INFO: renamed from: m, reason: collision with other field name */
    public static final byte[] thirdPersonTransitionByLocation;

    /* JADX INFO: renamed from: k, reason: collision with other field name */
    private static int timedWorldModeDeadlineMillis;

    /* JADX INFO: renamed from: l, reason: collision with other field name */
    private static int endingCutsceneStartedAtMillis;

    /* JADX INFO: renamed from: m, reason: collision with other field name */
    private static int endingSecondPhaseStartedAtMillis;

    /* JADX INFO: renamed from: f, reason: collision with other field name */
    public static boolean endingCutsceneSecondPhase;

    /* JADX INFO: renamed from: o, reason: collision with other field name */
    private static byte sourceViewpointIndex;

    /* JADX INFO: renamed from: n, reason: collision with other field name */
    private static final int viewportWidth;

    /* JADX INFO: renamed from: o, reason: collision with other field name */
    private static final int viewportHeight;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static long elapsedRealTimeMillis;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    public static long simulationTimeMillis;

    /* JADX INFO: renamed from: c, reason: collision with other field name */
    public static long lastWallClockMillis;

    /* JADX INFO: renamed from: p, reason: collision with other field name */
    private static int frameDeltaMillis;

    /* JADX INFO: renamed from: c, reason: collision with other field name */
    public static int weaponRecoilStartedAtMillis;

    /* JADX INFO: renamed from: g, reason: collision with other field name */
    public static boolean weaponRecoilActive;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static Transform scratchTransform;

    /* JADX INFO: renamed from: l, reason: collision with other field name */
    public static float[] scratchTransformMatrix;

    /* JADX INFO: renamed from: h, reason: collision with other field name */
    public static boolean targetLockIconVisible;

    /* JADX INFO: renamed from: k, reason: collision with other field name */
    public static byte dyingEnemyIndex;

    /* JADX INFO: renamed from: i, reason: collision with other field name */
    public static boolean enemyDamageWindowActive;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    private static int[] enemyMovementCycleEndsAtMillis;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    private static int[] enemyDeathAnimationEndsAtMillis;

    /* JADX INFO: renamed from: q, reason: collision with other field name */
    private static int enemyMovementCycleMillis;
    private static byte[] enemyMovementDirection;

    /* JADX INFO: renamed from: l, reason: collision with other field name */
    public static byte activeEnemyIndex;

    /* JADX INFO: renamed from: o, reason: collision with other field name */
    private static boolean singleEnemyRemaining;

    /* JADX INFO: renamed from: c, reason: collision with other field name */
    private static int[] animatedSpriteFrameWidth;

    /* JADX INFO: renamed from: d, reason: collision with other field name */
    private static int[] animatedSpriteFrameHeight;

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    public static boolean[][] enemyDefeatedBySublevel;

    /* JADX INFO: renamed from: m, reason: collision with other field name */
    public static byte defeatedEnemyCount;

    /* JADX INFO: renamed from: h, reason: collision with other field name */
    public static boolean[] enemyVisibleAtCurrentViewpoint;

    /* JADX INFO: renamed from: p, reason: collision with other field name */
    private static byte visibleUndefeatedEnemyCount;

    /* JADX INFO: renamed from: j, reason: collision with other field name */
    public static boolean worldUnloaded;

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static boolean[] locationClosed = new boolean[LevelLimits.MAX_LOCATIONS];

    /* JADX INFO: renamed from: b, reason: collision with other field name */
    public static boolean[] locationUnlocked = new boolean[LevelLimits.MAX_LOCATIONS];
    public static boolean[] locationRepeatable = new boolean[LevelLimits.MAX_LOCATIONS];

    /* JADX INFO: renamed from: a, reason: collision with other field name */
    public static javax.microedition.m3g.World sceneWorld = new javax.microedition.m3g.World();

    public static void resetForNewGame() {
        enemyMovementCycleMillis = 2000;
        currentLocationId = 0;
        selectedMapLocationId = 0;
        openingNarrativePending = true;
        locationClosed = new boolean[LevelLimits.MAX_LOCATIONS];
        locationUnlocked = new boolean[LevelLimits.MAX_LOCATIONS];
        locationRepeatable = new boolean[LevelLimits.MAX_LOCATIONS];
        locationRepeatable[1] = true;
        connectionInsideAimBounds = new boolean[LevelLimits.MAX_VIEWPOINTS_PER_SECTION];
        interactiveInsideAimBounds = new boolean[LevelLimits.MAX_INTERACTIVES_PER_SECTION];
        enemyInsideAimBounds = new boolean[RenderQuality.MIN_FPS_FOR_WEAPON_RECOIL];
        GameState.resetForNewGame();
    }

    private static void resetLocationRuntimeState() {
        GameState.mapAvailable = false;
        GameState.questItemIds = new short[]{-1, -1, -1, -1, -1};
        enemyVisibleAtCurrentViewpoint = new boolean[RenderQuality.MIN_FPS_FOR_WEAPON_RECOIL];
        enemyDefeatedBySublevel = new boolean[LevelLimits.MAX_SECTIONS][RenderQuality.MIN_FPS_FOR_WEAPON_RECOIL];
    }

    private static void loadLocation(int locationId) {
        resetLocationRuntimeState();
        parseLevel(locationId);
        LoadingScreen.collectGarbageAndAdvanceWorldLoadCounter();
        nextSublevelId = currentSublevelId;
        resetActiveSublevelState();
        if (rendererColdStart) {
            Z1MeshLoader.initializeTextureCache();
            byte scanSublevel = 0;
            while (true) {
                byte sublevelId = scanSublevel;
                if (sublevelId >= loadedSceneryObjectIds.length) {
                    break;
                }
                loadedSceneryObjectIds[sublevelId] = -1;
                scanSublevel = (byte) (sublevelId + 1);
            }
            rendererColdStart = false;
        } else {
            releaseCurrentSublevelRuntime();
        }
        loadObjectRegistry();
        LoadingScreen.collectGarbageAndAdvanceWorldLoadCounter();
        Hud.loadResources();
        LoadingScreen.collectGarbageAndAdvanceWorldLoadCounter();
        resetActiveSublevelState();
        if (enemyModelGroups[0] == null) {
            CharacterModelFactory.loadEnemyCharacterModel((byte) 1, (byte) 0);
        }
        instantiateSublevelRuntime((int) currentSublevelId);
        if (thirdPersonTransitionByLocation[locationId] != 1 || sublevelCount <= 1) {
            sceneWorld.removeChild(thirdPersonPlayerGroup);
            thirdPersonPlayerGroup = null;
            System.gc();
        } else {
            ensureThirdPersonPlayerModel();
        }
        Z1MeshLoader.finishTextureCachePass();
        loadSublevelRuntime(currentSublevelId);
        simulationPaused = false;
    }

    private static void loadSublevelRuntime(byte sublevelId) {
        configureSublevelEnvironment((int) sublevelId);
        LoadingScreen.collectGarbageAndAdvanceWorldLoadCounter();
        positionAnimatedLights(sublevelId);
        LoadingScreen.collectGarbageAndAdvanceWorldLoadCounter();
        positionSceneryRuntime(sublevelId);
        LoadingScreen.collectGarbageAndAdvanceWorldLoadCounter();
        initializeEnemyRuntime(sublevelId);
        LoadingScreen.collectGarbageAndAdvanceWorldLoadCounter();
        positionInteractiveRuntime(sublevelId);
        LoadingScreen.collectGarbageAndAdvanceWorldLoadCounter();
        positionOrientedPropRuntime(sublevelId);
        LoadingScreen.collectGarbageAndAdvanceWorldLoadCounter();
        configureCameraAndAimBounds(sublevelId, currentConnectionIndex);
        LoadingScreen.collectGarbageAndAdvanceWorldLoadCounter();
    }

    public static byte indexOfByte(byte value, byte[] values) {
        byte scan = 0;
        while (true) {
            byte index = scan;
            if (index >= values.length) {
                return (byte) -1;
            }
            if (value == values[index]) {
                return index;
            }
            scan = (byte) (index + 1);
        }
    }

    public static boolean containsItemId(int itemId, short[] itemIds) {
        for (short candidate : itemIds) {
            if (itemId == candidate) {
                return true;
            }
        }
        return false;
    }

    public static short getDialogueTriggerCode(byte interactiveIndex) {
        return (short) interactiveRecords[currentSublevelId][interactiveIndex][LevelRecord.INTERACTIVE_TRIGGER_CODE];
    }

    public static void setDialogueTriggerCode(byte interactiveIndex, short triggerCode) {
        interactiveRecords[currentSublevelId][interactiveIndex][LevelRecord.INTERACTIVE_TRIGGER_CODE] = triggerCode;
    }

    private static void createRuntimeObject(byte objectId, byte slotIndex, byte serializedRole) {
        createRuntimeObject(objectId, slotIndex, RuntimeObjectRole.fromSerializedCode(serializedRole));
    }

    private static void createRuntimeObject(byte objectId, byte slotIndex, RuntimeObjectRole role) {
        try {
            if (enemyModelLoadingActive) {
                try {
                    CharacterModelFactory.loadEnemyCharacterModel(objectId, slotIndex);
                    return;
                } catch (Exception failure) {
                    System.out.println("error enemy-model loading");
                    failure.printStackTrace();
                    return;
                }
            }
            System.gc();
            ObjectRegistryType objectType = ObjectRegistryType.fromSerializedCode(objectTypes[objectId]);
            if (objectType == ObjectRegistryType.UNUSED) {
                return;
            }
            String string = new StringBuffer().append("/").append(objectModelPaths[objectId]).toString();
            float scale = objectScales[objectId];
            switch (objectType) {
                case Z1_MESH:
                case CHARACTER:
                    switch (role) {
                        case NONE:
                            break;
                        case SCENERY:
                            if (sceneryMeshModels[slotIndex] == null) {
                                sceneryMeshModels[slotIndex] = Z1MeshLoader.loadZ1Mesh(string);
                                System.gc();
                                sceneWorld.addChild(sceneryMeshModels[slotIndex]);
                                sceneryMeshModels[slotIndex].getScale(scratchScaleVector);
                                for (byte axisScan = 0; axisScan < LevelLimits.VECTOR3_LENGTH; axisScan = (byte) (axisScan + 1)) {
                                    float[] scaleVector = scratchScaleVector;
                                    byte axis = axisScan;
                                    scaleVector[axis] = scaleVector[axis] * scale;
                                }
                                sceneryMeshModels[slotIndex].setScale(scratchScaleVector[0], scratchScaleVector[1], scratchScaleVector[2]);
                                sceneryMeshModels[slotIndex].setRenderingEnable(true);
                            } else {
                                sceneWorld.addChild(sceneryMeshModels[slotIndex]);
                                sceneryMeshModels[slotIndex].setScale(0.1f, 0.1f, 0.1f);
                            }
                            break;
                        case ORIENTED_PROP:
                            orientedPropModels[slotIndex] = Z1MeshLoader.loadZ1Mesh(string);
                            System.gc();
                            sceneWorld.addChild(orientedPropModels[slotIndex]);
                            orientedPropModels[slotIndex].getScale(scratchScaleVector);
                            for (byte axis8 = 0; axis8 < LevelLimits.VECTOR3_LENGTH; axis8 = (byte) (axis8 + 1)) {
                                float[] scaleVector2 = scratchScaleVector;
                                byte axis9 = axis8;
                                scaleVector2[axis9] = scaleVector2[axis9] * scale;
                            }
                            orientedPropModels[slotIndex].setScale(scratchScaleVector[0], scratchScaleVector[1], scratchScaleVector[2]);
                            orientedPropModels[slotIndex].setRenderingEnable(true);
                            break;
                        case INTERACTIVE:
                            if (objectType == ObjectRegistryType.CHARACTER) {
                                CharacterModelFactory.loadInteractiveCharacterModel(slotIndex, objectId);
                            } else if (interactiveMeshModels[slotIndex] == null) {
                                interactiveMeshModels[slotIndex] = Z1MeshLoader.loadZ1Mesh(string);
                                System.gc();
                                sceneWorld.addChild(interactiveMeshModels[slotIndex]);
                            } else {
                                sceneWorld.addChild(interactiveMeshModels[slotIndex]);
                                interactiveMeshModels[slotIndex].setScale(0.1f, 0.1f, 0.1f);
                            }
                            break;
                    }
                    transientLoadedWorld = null;
                    break;
                case SCALED_SPRITE:
                    sceneryMeshModels[slotIndex] = null;
                    scenerySpriteModels[slotIndex] = Z1MeshLoader.createSprite(objectId);
                    if (scenerySpriteModels[slotIndex] != null) {
                        if (objectTexturePaths[objectId].equals("sfire1.png")) {
                            animatedScenerySpriteFlags[slotIndex] = true;
                            animatedSpriteFrameWidth[slotIndex] = Z1MeshLoader.getLastSpriteWidth();
                            animatedSpriteFrameHeight[slotIndex] = Z1MeshLoader.getLastSpriteHeight();
                            updateAnimatedScenery();
                        }
                        sceneWorld.addChild(scenerySpriteModels[slotIndex]);
                        scenerySpriteModels[slotIndex].getScale(scratchScaleVector);
                        for (byte axis10 = 0; axis10 < LevelLimits.VECTOR3_LENGTH; axis10 = (byte) (axis10 + 1)) {
                            float[] scaleVector3 = scratchScaleVector;
                            byte axis11 = axis10;
                            scaleVector3[axis11] = scaleVector3[axis11] * scale;
                        }
                        scenerySpriteModels[slotIndex].setScale(scratchScaleVector[0], scratchScaleVector[1], scratchScaleVector[2]);
                        scenerySpriteModels[slotIndex].setRenderingEnable(true);
                    }
                    transientLoadedWorld = null;
                    break;
                case M3G_LIGHT:
                    try {
                        Object3D[] worldArrLoad = Loader.load(string);
                        for (int loadedIndex = 0; loadedIndex < worldArrLoad.length; loadedIndex++) {
                            if (worldArrLoad[loadedIndex] instanceof javax.microedition.m3g.World) {
                                transientLoadedWorld = (javax.microedition.m3g.World) worldArrLoad[loadedIndex];
                            }
                        }
                        scratchLight = (Light) transientLoadedWorld.find(objectFlags[objectId]);
                        lightNodes[slotIndex] = (Light) scratchLight.duplicate();
                        scratchLight = null;
                        System.gc();
                        sceneWorld.addChild(lightNodes[slotIndex]);
                        lightNodes[slotIndex].setRenderingEnable(true);
                    } catch (Exception failure3) {
                        System.out.println("error light loading");
                        failure3.printStackTrace();
                    }
                    transientLoadedWorld = null;
                    break;
                case M3G_MESH:
                    switch (role) {
                        case NONE:
                            transientLoadedWorld = null;
                            break;
                        case SCENERY:
                            try {
                                Object3D[] worldArrLoad2 = Loader.load(string);
                                for (int index3 = 0; index3 < worldArrLoad2.length; index3++) {
                                    if (worldArrLoad2[index3] instanceof javax.microedition.m3g.World) {
                                    transientLoadedWorld = (javax.microedition.m3g.World) worldArrLoad2[index3];
                                    }
                                }
                            } catch (Exception e4) {
                                System.out.println("error m3g-model loading");
                                e4.printStackTrace();
                            }
                            scratchMesh = (Mesh) transientLoadedWorld.find(objectFlags[objectId]);
                            sceneryMeshModels[slotIndex] = (Mesh) scratchMesh.duplicate();
                            scratchMesh = null;
                            System.gc();
                            sceneWorld.addChild(sceneryMeshModels[slotIndex]);
                            sceneryMeshModels[slotIndex].getScale(scratchScaleVector);
                            for (byte axis12 = 0; axis12 < LevelLimits.VECTOR3_LENGTH; axis12 = (byte) (axis12 + 1)) {
                                float[] scaleVector4 = scratchScaleVector;
                                byte axis13 = axis12;
                                scaleVector4[axis13] = scaleVector4[axis13] * scale;
                            }
                            sceneryMeshModels[slotIndex].setScale(scratchScaleVector[0], scratchScaleVector[1], scratchScaleVector[2]);
                            sceneryMeshModels[slotIndex].setRenderingEnable(true);
                            transientLoadedWorld = null;
                            break;
                        case ORIENTED_PROP:
                            try {
                                Object3D[] worldArrLoad3 = Loader.load(string);
                                for (int index4 = 0; index4 < worldArrLoad3.length; index4++) {
                                    if (worldArrLoad3[index4] instanceof javax.microedition.m3g.World) {
                                    transientLoadedWorld = (javax.microedition.m3g.World) worldArrLoad3[index4];
                                    }
                                }
                            } catch (Exception e5) {
                                System.out.println("error m3g-model loading");
                                e5.printStackTrace();
                            }
                            scratchMesh = (Mesh) transientLoadedWorld.find(objectFlags[objectId]);
                            orientedPropModels[slotIndex] = (Mesh) scratchMesh.duplicate();
                            scratchMesh = null;
                            System.gc();
                            sceneWorld.addChild(orientedPropModels[slotIndex]);
                            orientedPropModels[slotIndex].getScale(scratchScaleVector);
                            for (byte axis14 = 0; axis14 < LevelLimits.VECTOR3_LENGTH; axis14 = (byte) (axis14 + 1)) {
                                float[] scaleVector5 = scratchScaleVector;
                                byte axis15 = axis14;
                                scaleVector5[axis15] = scaleVector5[axis15] * scale;
                            }
                            orientedPropModels[slotIndex].setScale(scratchScaleVector[0], scratchScaleVector[1], scratchScaleVector[2]);
                            orientedPropModels[slotIndex].setRenderingEnable(true);
                            transientLoadedWorld = null;
                            break;
                        default:
                            transientLoadedWorld = null;
                            break;
                    }
                    break;
                default:
                    transientLoadedWorld = null;
                    break;
            }
            System.gc();
        } catch (Exception e6) {
            System.out.println(new StringBuffer().append("Type= ").append((int) objectTypes[objectId]).toString());
            System.out.println(objectModelPaths[objectId]);
            e6.printStackTrace();
        }
        System.gc();
    }

    private static String readLengthPrefixedString(DataInputStream input) {
        try {
            char[] chars = new char[input.readByte()];
            for (int index = 0; index < chars.length; index++) {
                chars[index] = (char) input.readByte();
            }
            return String.valueOf(chars);
        } catch (IOException e2) {
            e2.printStackTrace();
            return null;
        }
    }

    private static void loadObjectRegistry() {
        if (objectsLoaded) {
            return;
        }
        try {
            DataInputStream dataInputStreamB = PlatformUtil.openPackedPngStream("/objects");
            dataInputStreamB.skip(2L);
            byte objectType = dataInputStreamB.readByte();
            for (int entryCount = 0; entryCount < objectType; entryCount++) {
                objectTypes[entryCount] = dataInputStreamB.readByte();
                objectSubtypes[entryCount] = dataInputStreamB.readByte();
                objectModelPaths[entryCount] = readLengthPrefixedString(dataInputStreamB);
                objectTexturePaths[entryCount] = readLengthPrefixedString(dataInputStreamB);
                if (objectTypes[entryCount] == ObjectRegistryType.CHARACTER_CODE) {
                    characterAttachmentNodeIds[entryCount] = dataInputStreamB.readByte();
                    characterInitialAnimationTimeUnits[entryCount] = dataInputStreamB.readByte();
                } else {
                    objectRenderModes[entryCount] = dataInputStreamB.readByte();
                    objectFlags[entryCount] = dataInputStreamB.readByte();
                }
                objectScales[entryCount] = dataInputStreamB.readInt() / LevelLimits.FIXED_POINT_SCALE;
            }
            objectsLoaded = true;
            dataInputStreamB.close();
        } catch (Exception e2) {
            e2.printStackTrace();
        }
    }

    private static void parseLevel(int locationId) {
        try {
            DataInputStream input = PlatformUtil.openPackedPngStream(new StringBuffer().append("/l").append(locationId).toString());
            input.skip(2L);
            input.readByte();
            currentSublevelId = input.readByte();
            currentSublevelId = (byte) (currentSublevelId - 1);
            currentConnectionIndex = input.readByte();
            currentConnectionIndex = (byte) (currentConnectionIndex - 1);
            sublevelCount = input.readByte();
            for (int sublevelId = 0; sublevelId < sublevelCount; sublevelId++) {
                for (int headerColumn = 0; headerColumn < LevelLimits.SECTION_HEADER_FIELDS; headerColumn++) {
                    if (headerColumn == LevelLimits.SECTION_HEADER_BYTE_FIELD) {
                        sectionHeaders[sublevelId][headerColumn] = input.readByte();
                    } else if (headerColumn >= LevelLimits.SECTION_HEADER_RAW_INT_FIRST) {
                        // Columns 5-7 are raw integers, not hundredths.
                        sectionHeaders[sublevelId][headerColumn] = input.readInt();
                    } else {
                        sectionHeaders[sublevelId][headerColumn] = input.readInt() / LevelLimits.FIXED_POINT_SCALE;
                    }
                }
                viewpointCountBySublevel[sublevelId] = input.readByte();
                for (int viewpointIndex = 0; viewpointIndex < viewpointCountBySublevel[sublevelId]; viewpointIndex++) {
                    for (byte viewpointColumn = 0; viewpointColumn < LevelLimits.VIEWPOINT_RECORD_FIELDS; viewpointColumn = (byte) (viewpointColumn + 1)) {
                        if (viewpointColumn < LevelLimits.VIEWPOINT_POSITION_FIELDS) {
                            viewpointRecords[sublevelId][viewpointIndex][viewpointColumn] = input.readInt() / LevelLimits.FIXED_POINT_SCALE;
                        } else if (viewpointColumn == LevelLimits.VIEWPOINT_UNSIGNED_FIRST || viewpointColumn == LevelLimits.VIEWPOINT_UNSIGNED_LAST) {
                            viewpointRecords[sublevelId][viewpointIndex][viewpointColumn] = input.readUnsignedByte();
                        } else {
                            viewpointRecords[sublevelId][viewpointIndex][viewpointColumn] = input.readByte();
                        }
                    }
                    if (viewpointRecords[sublevelId][viewpointIndex][LevelLimits.VIEWPOINT_REQUIRED_ITEM_FLAG] != 0.0f) {
                        viewpointRequiredItemIds[sublevelId][viewpointIndex] = (short) input.readUnsignedByte();
                    }
                }
                transitionPathCountBySublevel[sublevelId] = input.readByte();
                for (byte pathIndex = 0; pathIndex < transitionPathCountBySublevel[sublevelId]; pathIndex = (byte) (pathIndex + 1)) {
                    transitionPathRecords[sublevelId][pathIndex][0] = input.readByte() + input.readByte();
                    for (byte pathColumn = 1; pathColumn < LevelLimits.TRANSITION_PATH_RECORD_FIELDS; pathColumn = (byte) (pathColumn + 1)) {
                        if (pathColumn < LevelLimits.TRANSITION_PATH_FIXED_POINT_END) {
                            transitionPathRecords[sublevelId][pathIndex][pathColumn] = input.readInt() / LevelLimits.FIXED_POINT_SCALE;
                        } else {
                            transitionPathRecords[sublevelId][pathIndex][pathColumn] = input.readByte();
                        }
                    }
                }
                sceneryCountBySublevel[sublevelId] = input.readByte();
                for (int sceneryIndex = 0; sceneryIndex < sceneryCountBySublevel[sublevelId]; sceneryIndex++) {
                    for (int sceneryColumn = 0; sceneryColumn < LevelLimits.SCENERY_RECORD_FIELDS; sceneryColumn++) {
                        if (sceneryColumn < LevelLimits.SCENERY_FIXED_POINT_FIELDS || sceneryColumn == LevelLimits.SCENERY_SCALE_FIELD) {
                            sceneryInstanceRecords[sublevelId][sceneryIndex][sceneryColumn] = input.readInt() / LevelLimits.FIXED_POINT_SCALE;
                        } else {
                            sceneryInstanceRecords[sublevelId][sceneryIndex][sceneryColumn] = input.readByte();
                        }
                    }
                }
                lightCountBySublevel[sublevelId] = input.readByte();
                for (int lightIndex = 0; lightIndex < lightCountBySublevel[sublevelId]; lightIndex++) {
                    for (int lightColumn = 0; lightColumn < LevelLimits.LIGHT_RECORD_FIELDS; lightColumn++) {
                        if (lightColumn < LevelLimits.LIGHT_FIXED_POINT_FIELDS) {
                            lightInstanceRecords[sublevelId][lightIndex][lightColumn] = input.readInt() / LevelLimits.FIXED_POINT_SCALE;
                        } else {
                            lightInstanceRecords[sublevelId][lightIndex][lightColumn] = input.readByte();
                        }
                    }
                }
                orientedPropCountBySublevel[sublevelId] = input.readByte();
                for (int propIndex = 0; propIndex < orientedPropCountBySublevel[sublevelId]; propIndex++) {
                    for (int propColumn = 0; propColumn < LevelLimits.ORIENTED_PROP_RECORD_FIELDS; propColumn++) {
                        if (propColumn == LevelLimits.ORIENTED_PROP_OBJECT_ID_FIELD) {
                            orientedPropRecords[sublevelId][propIndex][propColumn] = input.readByte();
                        } else {
                            orientedPropRecords[sublevelId][propIndex][propColumn] = input.readInt() / LevelLimits.FIXED_POINT_SCALE;
                        }
                    }
                }
                interactiveCountBySublevel[sublevelId] = input.readByte();
                for (int interactiveIndex = 0; interactiveIndex < interactiveCountBySublevel[sublevelId]; interactiveIndex++) {
                    for (int interactiveColumn = 0; interactiveColumn < LevelLimits.INTERACTIVE_RECORD_FIELDS; interactiveColumn++) {
                        if (interactiveColumn < LevelLimits.INTERACTIVE_FIXED_POINT_FIELDS) {
                            interactiveRecords[sublevelId][interactiveIndex][interactiveColumn] = input.readInt() / LevelLimits.FIXED_POINT_SCALE;
                        } else {
                            interactiveRecords[sublevelId][interactiveIndex][interactiveColumn] = input.readUnsignedByte();
                        }
                    }
                }
                enemyCountBySublevel[sublevelId] = input.readByte();
                for (byte enemyIndex = 0; enemyIndex < enemyCountBySublevel[sublevelId]; enemyIndex = (byte) (enemyIndex + 1)) {
                    for (int enemyColumn = 0; enemyColumn < LevelLimits.ENEMY_SPAWN_RECORD_FIELDS; enemyColumn++) {
                        if (enemyColumn < LevelLimits.ENEMY_FIXED_POINT_FIELDS) {
                            enemySpawnRecords[sublevelId][enemyIndex][enemyColumn] = input.readInt() / LevelLimits.FIXED_POINT_SCALE;
                        } else {
                            enemySpawnRecords[sublevelId][enemyIndex][enemyColumn] = input.readByte();
                        }
                    }
                }
                clearRewardCountBySublevel[sublevelId] = input.readByte();
                for (byte rewardIndex = 0; rewardIndex < clearRewardCountBySublevel[sublevelId]; rewardIndex = (byte) (rewardIndex + 1)) {
                    sublevelClearRewardItemIds[sublevelId][rewardIndex] = (short) input.readUnsignedByte();
                }
                if (input.readByte() != 0) {
                    sectionLinkTargetOrRadiationClass[sublevelId] = (byte) input.readUnsignedByte();
                    sectionLinkKind[sublevelId] = input.readByte();
                } else {
                    sectionLinkTargetOrRadiationClass[sublevelId] = -1;
                }
            }
            input.close();
            normalizeLevelCoordinates();
            deriveViewpointDestinations();
        } catch (Exception failure) {
            failure.printStackTrace();
        }
    }

    private static void deriveViewpointDestinations() {
        for (int sublevelId = 0; sublevelId < sublevelCount; sublevelId++) {
            for (int viewpointIndex = 0; viewpointIndex < viewpointCountBySublevel[sublevelId]; viewpointIndex++) {
                viewpointDestinations[sublevelId][viewpointIndex][0] = (byte) viewpointRecords[sublevelId][viewpointIndex][LevelRecord.VIEWPOINT_DESTINATION_SECTION];
                viewpointDestinations[sublevelId][viewpointIndex][1] = (byte) viewpointRecords[sublevelId][viewpointIndex][LevelRecord.VIEWPOINT_DESTINATION_VIEWPOINT];
            }
        }
    }

    private static void normalizeLevelCoordinates() {
        for (int sublevelId = 0; sublevelId < sublevelCount; sublevelId++) {
            float[] header = sectionHeaders[sublevelId];
            header[2] = header[2] * (-1.0f);
            for (int recordIndex = 0; recordIndex < sceneryCountBySublevel[sublevelId]; recordIndex++) {
                float[] viewpoint = sceneryInstanceRecords[sublevelId][recordIndex];
                viewpoint[2] = viewpoint[2] * (-1.0f);
            }
            for (int column = 0; column < enemyCountBySublevel[sublevelId]; column++) {
                float[] path = enemySpawnRecords[sublevelId][column];
                path[1] = path[1] * (-1.0f);
                float[] scenery = enemySpawnRecords[sublevelId][column];
                scenery[LevelRecord.SCENERY_SCALE] = scenery[LevelRecord.SCENERY_SCALE] * (-1.0f);
                float[] light = enemySpawnRecords[sublevelId][column];
                light[LevelRecord.LIGHT_YAW] = light[LevelRecord.LIGHT_YAW] * (-1.0f);
            }
            for (int index5 = 0; index5 < orientedPropCountBySublevel[sublevelId]; index5++) {
                float[] prop = orientedPropRecords[sublevelId][index5];
                prop[2] = prop[2] * (-1.0f);
            }
            for (int index6 = 0; index6 < viewpointCountBySublevel[sublevelId]; index6++) {
                float[] interactive = viewpointRecords[sublevelId][index6];
                interactive[2] = interactive[2] * (-1.0f);
            }
            for (int index7 = 0; index7 < interactiveCountBySublevel[sublevelId]; index7++) {
                float[] enemy = interactiveRecords[sublevelId][index7];
                enemy[2] = enemy[2] * (-1.0f);
            }
            for (int index8 = 0; index8 < transitionPathCountBySublevel[sublevelId]; index8++) {
                float[] record = transitionPathRecords[sublevelId][index8];
                record[2] = record[2] * (-1.0f);
            }
            for (int index9 = 0; index9 < lightCountBySublevel[sublevelId]; index9++) {
                float[] record10 = lightInstanceRecords[sublevelId][index9];
                record10[2] = record10[2] * (-1.0f);
            }
        }
    }

    private static void releaseCurrentSublevelRuntime() {
        Mesh[] retainedMeshes = new Mesh[LevelLimits.MAX_INSTANCES_PER_SECTION];
        byte[] retainedSceneryIds = new byte[LevelLimits.MAX_INSTANCES_PER_SECTION * 2];
        byte[] retainedPropIds = new byte[LevelLimits.MAX_INSTANCES_PER_SECTION * 2];
        byte scan2 = 0;
        byte index3 = 0;
        while (true) {
            byte scan4 = index3;
            if (scan4 >= retainedSceneryIds.length) {
                break;
            }
            retainedPropIds[scan4] = -1;
            retainedSceneryIds[scan4] = -1;
            index3 = (byte) (scan4 + 1);
        }
        try {
            for (byte sceneryIndex = 0; sceneryIndex < LevelLimits.MAX_INSTANCES_PER_SECTION; sceneryIndex = (byte) (sceneryIndex + 1)) {
                for (byte candidateIndex = 0; candidateIndex < sceneryCountBySublevel[nextSublevelId]; candidateIndex = (byte) (candidateIndex + 1)) {
                    if (loadedSceneryObjectIds[sceneryIndex] == sceneryInstanceRecords[nextSublevelId][candidateIndex][LevelRecord.SCENERY_OBJECT_ID]) {
                        retainedSceneryIds[scan2] = sceneryIndex;
                        retainedPropIds[scan2] = candidateIndex;
                        scan2 = (byte) (scan2 + 1);
                    }
                }
            }
            for (byte index8 = 0; index8 < retainedSceneryIds.length; index8 = (byte) (index8 + 1)) {
                if (retainedSceneryIds[index8] != -1 && sceneryMeshModels[retainedSceneryIds[index8]] != null && retainedMeshes[retainedPropIds[index8]] == null) {
                    retainedMeshes[retainedPropIds[index8]] = (Mesh) sceneryMeshModels[retainedSceneryIds[index8]].duplicate();
                }
            }
            for (byte propIndex = 0; propIndex < LevelLimits.MAX_INSTANCES_PER_SECTION; propIndex = (byte) (propIndex + 1)) {
                sceneWorld.removeChild(sceneryMeshModels[propIndex]);
                sceneryMeshModels[propIndex] = null;
                sceneWorld.removeChild(scenerySpriteModels[propIndex]);
                scenerySpriteModels[propIndex] = null;
            }
            for (byte lightIndex = 0; lightIndex < LevelLimits.MAX_INSTANCES_PER_SECTION; lightIndex = (byte) (lightIndex + 1)) {
                if (retainedMeshes[lightIndex] != null) {
                    sceneryMeshModels[lightIndex] = (Mesh) retainedMeshes[lightIndex].duplicate();
                }
            }
            for (byte index11 = 0; index11 < retainedMeshes.length; index11 = (byte) (index11 + 1)) {
                retainedMeshes[index11] = null;
            }
            System.gc();
            for (byte enemyIndex = 1; enemyIndex < RenderQuality.MIN_FPS_FOR_WEAPON_RECOIL; enemyIndex = (byte) (enemyIndex + 1)) {
                sceneWorld.removeChild(enemyModelGroups[enemyIndex]);
                enemyModelGroups[enemyIndex] = null;
            }
            for (byte spriteIndex = 0; spriteIndex < LevelLimits.MAX_INSTANCES_PER_SECTION; spriteIndex = (byte) (spriteIndex + 1)) {
                sceneWorld.removeChild(orientedPropModels[spriteIndex]);
                orientedPropModels[spriteIndex] = null;
            }
            System.gc();
            for (byte interactiveIndex = 0; interactiveIndex < LevelLimits.MAX_INTERACTIVES_PER_SECTION; interactiveIndex = (byte) (interactiveIndex + 1)) {
                sceneWorld.removeChild(interactiveMeshModels[interactiveIndex]);
                interactiveMeshModels[interactiveIndex] = null;
            }
            for (byte index15 = 0; index15 < LevelLimits.MAX_INSTANCES_PER_SECTION; index15 = (byte) (index15 + 1)) {
                sceneWorld.removeChild(lightNodes[index15]);
                lightNodes[index15] = null;
            }
            for (byte index16 = 0; index16 < LevelLimits.MAX_INTERACTIVES_PER_SECTION; index16 = (byte) (index16 + 1)) {
                sceneWorld.removeChild(interactiveModelGroups[index16]);
                interactiveModelGroups[index16] = null;
            }
            sceneWorld.removeChild(ambientLight);
            ambientLight = null;
            System.gc();
        } catch (Exception e2) {
            e2.printStackTrace();
        }
    }

    private static void instantiateSublevelRuntime(int sublevelId) {
        LoadingScreen.collectGarbageAndAdvanceWorldLoadCounter();
        loadCombatEffectSprites();
        LoadingScreen.collectGarbageAndAdvanceWorldLoadCounter();
        byte scan2 = 0;
        while (true) {
            byte sceneryIndex = scan2;
            if (sceneryIndex >= sceneryCountBySublevel[sublevelId]) {
                break;
            }
            createRuntimeObject((byte) sceneryInstanceRecords[sublevelId][sceneryIndex][LevelRecord.SCENERY_OBJECT_ID], sceneryIndex, RuntimeObjectRole.SCENERY);
            loadedSceneryObjectIds[sceneryIndex] = (byte) sceneryInstanceRecords[sublevelId][sceneryIndex][LevelRecord.SCENERY_OBJECT_ID];
            scan2 = (byte) (sceneryIndex + 1);
        }
        LoadingScreen.collectGarbageAndAdvanceWorldLoadCounter();
        byte scan4 = 0;
        while (true) {
            byte interactiveIndex = scan4;
            if (interactiveIndex >= interactiveCountBySublevel[sublevelId]) {
                break;
            }
            createRuntimeObject((byte) interactiveRecords[sublevelId][interactiveIndex][LevelRecord.INTERACTIVE_OBJECT_ID], interactiveIndex, RuntimeObjectRole.INTERACTIVE);
            loadedInteractiveObjectIds[interactiveIndex] = (byte) interactiveRecords[sublevelId][interactiveIndex][LevelRecord.INTERACTIVE_OBJECT_ID];
            scan4 = (byte) (interactiveIndex + 1);
        }
        LoadingScreen.collectGarbageAndAdvanceWorldLoadCounter();
        enemyModelLoadingActive = true;
        if (enemyCountBySublevel[sublevelId] == 0) {
            enemyModelGroups[0].setRenderingEnable(false);
        }
        byte scan6 = 0;
        while (true) {
            byte enemyIndex = scan6;
            if (enemyIndex >= enemyCountBySublevel[sublevelId]) {
                break;
            }
            createRuntimeObject((byte) enemySpawnRecords[sublevelId][enemyIndex][LevelRecord.ENEMY_OBJECT_ID], enemyIndex, RuntimeObjectRole.ENEMY_TEMPLATE);
            scan6 = (byte) (enemyIndex + 1);
        }
        enemyModelLoadingActive = false;
        LoadingScreen.collectGarbageAndAdvanceWorldLoadCounter();
        byte scan8 = 0;
        while (true) {
            byte propIndex = scan8;
            if (propIndex >= orientedPropCountBySublevel[sublevelId]) {
                break;
            }
            createRuntimeObject((byte) orientedPropRecords[sublevelId][propIndex][LevelRecord.PROP_OBJECT_ID], propIndex, RuntimeObjectRole.ORIENTED_PROP);
            loadedOrientedPropObjectIds[propIndex] = (byte) orientedPropRecords[sublevelId][propIndex][LevelRecord.PROP_OBJECT_ID];
            scan8 = (byte) (propIndex + 1);
        }
        LoadingScreen.collectGarbageAndAdvanceWorldLoadCounter();
        byte scan10 = 0;
        while (true) {
            byte lightIndex = scan10;
            if (lightIndex >= lightCountBySublevel[sublevelId]) {
                LoadingScreen.collectGarbageAndAdvanceWorldLoadCounter();
                LoadingScreen.collectGarbageAndAdvanceWorldLoadCounter();
                worldUnloaded = false;
                return;
            }
            createRuntimeObject((byte) lightInstanceRecords[sublevelId][lightIndex][LevelRecord.LIGHT_OBJECT_ID], lightIndex, RuntimeObjectRole.LIGHT);
            scan10 = (byte) (lightIndex + 1);
        }
    }

    private static void loadCombatEffectSprites() {
        if (enemyTargetMarkerSprite == null) {
            enemyTargetMarkerSprite = Z1MeshLoader.createSprite(Z1Format.SPRITE_BLOOD);
            enemyTargetMarkerSprite.setScale(0.6f, 0.6f, 0.6f);
            sceneWorld.addChild(enemyTargetMarkerSprite);
        }
        enemyTargetMarkerSprite.setRenderingEnable(false);
        LoadingScreen.collectGarbageAndAdvanceWorldLoadCounter();
        if (muzzleFlashSprite == null) {
            muzzleFlashSprite = Z1MeshLoader.createSprite(Z1Format.SPRITE_MUZZLE_FLASH);
            sceneWorld.addChild(muzzleFlashSprite);
        }
        muzzleFlashSprite.setRenderingEnable(false);
    }

    private static void configureThirdPersonPlayerEquipment(byte weaponVariant) {
        int index2 = 0;
        switch (weaponVariant) {
            case WeaponSlot.PISTOL:
                index2 = 0;
                break;
            case WeaponSlot.AK_47:
                index2 = CharacterNodeId.ENEMY_WEAPON_FIRST;
                break;
            case WeaponSlot.GROZA_OC_14:
                index2 = CharacterNodeId.ENEMY_WEAPON_FIRST + 1;
                break;
            case WeaponSlot.ENFIELD_L85S:
                index2 = CharacterNodeId.ENEMY_WEAPON_LAST;
                break;
        }
        if (index2 != 0) {
            scratchMesh = (Mesh) characterTemplateWorld.find(index2);
            thirdPersonPlayerGroup.addChild((Mesh) scratchMesh.duplicate());
            scratchMesh = null;
        }
        thirdPersonPlayerGroup.setOrientation(0.0f, 0.0f, 0.0f, 0.0f);
        thirdPersonPlayerGroup.setRenderingEnable(true);
    }

    private static void ensureThirdPersonPlayerModel() {
        if (thirdPersonPlayerGroup != null) {
            return;
        }
        thirdPersonPlayerGroup = new Group();
        if (enemyModelGroups[0] != null) {
            thirdPersonPlayerGroup = (Group) enemyModelGroups[0].duplicate();
        }
        configureThirdPersonPlayerMaterials();
        sceneWorld.addChild(thirdPersonPlayerGroup);
    }

    private static void configureThirdPersonPlayerMaterials() {
        CompositingMode compositingMode = new CompositingMode();
        Appearance appearance = new Appearance();
        appearance.setTexture(0, Z1MeshLoader.loadTexture2D("pstalker.png"));
        compositingMode.setBlending(CompositingMode.REPLACE);
        Material material = new Material();
        appearance.setCompositingMode(compositingMode);
        appearance.setMaterial(material);
        byte scan2 = 0;
        while (true) {
            byte meshIndex = scan2;
            if (meshIndex >= CharacterNodeId.BODY_PART_COUNT) {
                scratchMesh = (Mesh) characterTemplateWorld.find(CharacterNodeId.PLAYER_ATTACHMENT_MESH);
                thirdPersonPlayerGroup.addChild((Mesh) scratchMesh.duplicate());
                scratchMesh = null;
                return;
            }
            ((Mesh) thirdPersonPlayerGroup.find(meshIndex + 1)).setAppearance(0, appearance);
            System.gc();
            scan2 = (byte) (meshIndex + 1);
        }
    }

    private static void snapshotCameraPosition() {
        System.arraycopy(cameraPosition, 0, savedCameraPosition, 0, LevelLimits.VECTOR3_LENGTH);
    }

    private static void configureSublevelEnvironment(int sublevelId) {
        float ambientIntensity = sectionHeaders[sublevelId][LevelRecord.SECTION_AMBIENT_INTENSITY] / 100.0f;
        if (ambientIntensity != 0.0f) {
            ambientLight = new Light();
            ambientLight.setMode(128);
            ambientLight.setColor((int) sectionHeaders[sublevelId][LevelRecord.SECTION_AMBIENT_COLOR]);
            ambientLight.setIntensity(ambientIntensity);
            sceneWorld.addChild(ambientLight);
        }
        backgroundColor = (int) sectionHeaders[sublevelId][LevelRecord.SECTION_BACKGROUND_COLOR];
        if (sceneWorld.getBackground() == null) {
            Background background = new Background();
            background.setColorClearEnable(false);
            sceneWorld.setBackground(background);
        }
    }

    private static void positionAnimatedLights(int sublevelId) {
        animatedLightIndex = (byte) -1;
        byte scanLight = 0;
        while (true) {
            byte lightIndex = scanLight;
            if (lightIndex >= lightCountBySublevel[sublevelId]) {
                return;
            }
            lightNodes[lightIndex].setOrientation(lightInstanceRecords[sublevelId][lightIndex][LevelRecord.LIGHT_YAW], 0.0f, 1.0f, 0.0f);
            lightNodes[lightIndex].setTranslation(lightInstanceRecords[sublevelId][lightIndex][LevelRecord.LIGHT_X], lightInstanceRecords[sublevelId][lightIndex][LevelRecord.LIGHT_Y], lightInstanceRecords[sublevelId][lightIndex][LevelRecord.LIGHT_Z]);
            if (lightNodes[lightIndex].getAnimationTrackCount() != 0) {
                animatedLightIndex = lightIndex;
            }
            scanLight = (byte) (lightIndex + 1);
        }
    }

    private static void initializeEnemyRuntime(int sublevelId) {
        activeEnemyIndex = (byte) -1;
        defeatedEnemyCount = (byte) 0;
        byte scanEnemy = 0;
        while (true) {
            byte enemyIndex = scanEnemy;
            if (enemyIndex >= enemyCountBySublevel[sublevelId]) {
                break;
            }
            enemyMovementCycleEndsAtMillis[enemyIndex] = ((int) simulationTimeMillis) + enemyMovementCycleMillis;
            enemyDeathAnimationEndsAtMillis[enemyIndex] = ((int) simulationTimeMillis) + 500;
            enemyMovementDirection[enemyIndex] = 2;
            enemyModelGroups[enemyIndex].setOrientation(enemySpawnRecords[sublevelId][enemyIndex][LevelRecord.ENEMY_YAW], 0.0f, 1.0f, 0.0f);
            setEnemyPosition(enemyIndex, enemySpawnRecords[sublevelId][enemyIndex][LevelRecord.ENEMY_X], enemySpawnRecords[sublevelId][enemyIndex][LevelRecord.ENEMY_GROUND_Y], enemySpawnRecords[sublevelId][enemyIndex][LevelRecord.ENEMY_Z]);
            enemyModelGroups[enemyIndex].setTranslation(enemyCurrentPositions[enemyIndex][0], enemyCurrentPositions[enemyIndex][1], enemyCurrentPositions[enemyIndex][2]);
            scanEnemy = (byte) (enemyIndex + 1);
        }
        if (enemyCountBySublevel[sublevelId] == 0) {
            GameState.awardLevelCompletionItems();
        }
        updateEnemyVisibility();
    }

    private static void positionSceneryRuntime(int sublevelId) {
        for (int sceneryIndex = 0; sceneryIndex < sceneryCountBySublevel[sublevelId]; sceneryIndex++) {
            float x = sceneryInstanceRecords[sublevelId][sceneryIndex][LevelRecord.SCENERY_X];
            float y = sceneryInstanceRecords[sublevelId][sceneryIndex][LevelRecord.SCENERY_Y];
            float z = sceneryInstanceRecords[sublevelId][sceneryIndex][LevelRecord.SCENERY_Z];
            float scale = sceneryInstanceRecords[sublevelId][sceneryIndex][LevelRecord.SCENERY_SCALE];
            if (sceneryMeshModels[sceneryIndex] != null) {
                sceneryMeshModels[sceneryIndex].getScale(scratchScaleVector);
                byte scan2 = 0;
                while (true) {
                    byte axis = scan2;
                    if (axis >= 3) {
                        break;
                    }
                    float[] scaleVector = scratchScaleVector;
                    scaleVector[axis] = scaleVector[axis] * scale;
                    scan2 = (byte) (axis + 1);
                }
                sceneryMeshModels[sceneryIndex].setScale(scratchScaleVector[0], scratchScaleVector[1], scratchScaleVector[2]);
                sceneryMeshModels[sceneryIndex].setOrientation(sceneryInstanceRecords[sublevelId][sceneryIndex][LevelRecord.SCENERY_YAW], 0.0f, 1.0f, 0.0f);
                sceneryMeshModels[sceneryIndex].setTranslation(x, y, z);
            } else if (scenerySpriteModels[sceneryIndex] != null) {
                scenerySpriteModels[sceneryIndex].setTranslation(x, y, z);
                scenerySpriteModels[sceneryIndex].setScale(scale, scale, scale);
            }
        }
    }

    private static void positionOrientedPropRuntime(int sublevelId) {
        for (int propIndex = 0; propIndex < orientedPropCountBySublevel[sublevelId]; propIndex++) {
            if (orientedPropModels[propIndex] != null) {
                float scale = orientedPropRecords[sublevelId][propIndex][LevelRecord.PROP_SCALE];
                orientedPropModels[propIndex].getScale(scratchScaleVector);
                byte scanAxis = 0;
                while (true) {
                    byte axis = scanAxis;
                    if (axis >= 3) {
                        break;
                    }
                    float[] scaleVector = scratchScaleVector;
                    scaleVector[axis] = scaleVector[axis] * scale;
                    scanAxis = (byte) (axis + 1);
                }
                orientedPropModels[propIndex].setScale(scratchScaleVector[0], scratchScaleVector[1], scratchScaleVector[2]);
                orientedPropModels[propIndex].setTranslation(orientedPropRecords[sublevelId][propIndex][LevelRecord.PROP_X], orientedPropRecords[sublevelId][propIndex][LevelRecord.PROP_Y], orientedPropRecords[sublevelId][propIndex][LevelRecord.PROP_Z]);
                orientedPropModels[propIndex].preRotate(orientedPropRecords[sublevelId][propIndex][LevelRecord.PROP_PITCH], 1.0f, 0.0f, 0.0f);
                orientedPropModels[propIndex].preRotate(orientedPropRecords[sublevelId][propIndex][LevelRecord.PROP_ROLL], 0.0f, 0.0f, 1.0f);
                orientedPropModels[propIndex].preRotate(orientedPropRecords[sublevelId][propIndex][LevelRecord.PROP_YAW], 0.0f, 1.0f, 0.0f);
            }
        }
    }

    private static void positionInteractiveRuntime(int sublevelId) {
        for (int interactiveIndex = 0; interactiveIndex < interactiveCountBySublevel[sublevelId]; interactiveIndex++) {
            if (interactiveMeshModels[interactiveIndex] != null) {
                interactiveMeshModels[interactiveIndex].setOrientation(interactiveRecords[sublevelId][interactiveIndex][LevelRecord.INTERACTIVE_YAW], 0.0f, 1.0f, 0.0f);
                interactiveMeshModels[interactiveIndex].setTranslation(interactiveRecords[sublevelId][interactiveIndex][LevelRecord.INTERACTIVE_X], interactiveRecords[sublevelId][interactiveIndex][LevelRecord.INTERACTIVE_Y], interactiveRecords[sublevelId][interactiveIndex][LevelRecord.INTERACTIVE_Z]);
            } else if (interactiveModelGroups[interactiveIndex] != null) {
                interactiveModelGroups[interactiveIndex].setOrientation(interactiveRecords[sublevelId][interactiveIndex][LevelRecord.INTERACTIVE_YAW], 0.0f, 1.0f, 0.0f);
                interactiveModelGroups[interactiveIndex].setTranslation(interactiveRecords[sublevelId][interactiveIndex][LevelRecord.INTERACTIVE_X], interactiveRecords[sublevelId][interactiveIndex][LevelRecord.INTERACTIVE_Y], interactiveRecords[sublevelId][interactiveIndex][LevelRecord.INTERACTIVE_Z]);
            }
        }
    }

    /* JADX INFO: renamed from: a, reason: collision with other method in class */
    private static float computeSectionFacingYaw(int sublevelId) {
        float deltaX = cameraPosition[0];
        float deltaZ = cameraPosition[2];
        float anchorX = sectionHeaders[sublevelId][LevelRecord.SECTION_ANCHOR_X];
        float anchorZ = sectionHeaders[sublevelId][LevelRecord.SECTION_ANCHOR_Z];
        float value6 = deltaZ - 1.0f;
        float fA = PlatformUtil.distance2D(deltaX, deltaZ, anchorX, anchorZ);
        float fA2 = PlatformUtil.distance2D(deltaX, deltaZ, deltaX, value6);
        float fA3 = PlatformUtil.distance2D(anchorX, anchorZ, deltaX, value6);
        float value7 = (((fA * fA) + (fA2 * fA2)) - (fA3 * fA3)) / ((2.0f * fA) * fA2);
        if (value7 == -1.0f) {
            return 3.1415927f;
        }
        System.gc();
        return (float) PlatformUtil.acosDegrees(value7);
    }

    private static float angleBetween2dRays(float originX, float originY, float firstX, float firstY, float secondX, float secondY) {
        float fA = PlatformUtil.distance2D(originX, originY, firstX, firstY);
        float fA2 = PlatformUtil.distance2D(originX, originY, secondX, secondY);
        float fA3 = PlatformUtil.distance2D(firstX, firstY, secondX, secondY);
        if (fA == 0.0f || fA2 == 0.0f) {
            return -500.0f;
        }
        return (float) PlatformUtil.acosDegrees((((fA * fA) + (fA2 * fA2)) - (fA3 * fA3)) / ((2.0f * fA) * fA2));
    }

    private static float angleBetween3dRays(float originX, float originY, float originZ, float firstX, float firstY, float firstZ, float secondX, float secondY, float secondZ) {
        float fA = PlatformUtil.distance3D(originX, originY, originZ, firstX, firstY, firstZ);
        float fA2 = PlatformUtil.distance3D(originX, originY, originZ, secondX, secondY, secondZ);
        float fA3 = PlatformUtil.distance3D(firstX, firstY, firstZ, secondX, secondY, secondZ);
        return (float) PlatformUtil.acosDegrees((((fA * fA) + (fA2 * fA2)) - (fA3 * fA3)) / ((2.0f * fA) * fA2));
    }

    private static void resetActiveSublevelState() {
        byte scan2 = 0;
        while (true) {
            byte index3 = scan2;
            if (index3 >= connectionInsideAimBounds.length) {
                break;
            }
            connectionInsideAimBounds[index3] = false;
            scan2 = (byte) (index3 + 1);
        }
        byte scan4 = 0;
        while (true) {
            byte enemyIndex = scan4;
            if (enemyIndex >= RenderQuality.MIN_FPS_FOR_WEAPON_RECOIL) {
                break;
            }
            enemyInsideAimBounds[enemyIndex] = false;
            scan4 = (byte) (enemyIndex + 1);
        }
        aimYawDegrees = 0.0f;
        aimPitchDegrees = 0.0f;
        animatedScenerySpriteFlags = new boolean[LevelLimits.MAX_INSTANCES_PER_SECTION];
        lastRadiationTickMillis = (int) simulationTimeMillis;
        weaponRecoilActive = false;
        aimSnapActive = false;
        connectionNeedsNoItem = new boolean[viewpointCountBySublevel[currentSublevelId]];
        connectionInsideAimBounds = new boolean[LevelLimits.MAX_VIEWPOINTS_PER_SECTION];
        interactiveInsideAimBounds = new boolean[LevelLimits.MAX_INTERACTIVES_PER_SECTION];
        enemyInsideAimBounds = new boolean[RenderQuality.MIN_FPS_FOR_WEAPON_RECOIL];
        byte scan6 = 0;
        while (true) {
            byte connectionIndex = scan6;
            if (connectionIndex >= connectionNeedsNoItem.length) {
                dyingEnemyIndex = (byte) -1;
                GameState.clearInteractionIndicator();
                return;
            } else {
                connectionNeedsNoItem[connectionIndex] = viewpointRecords[currentSublevelId][connectionIndex][LevelRecord.VIEWPOINT_REQUIRED_ITEM_FLAG] == 0.0f;
                scan6 = (byte) (connectionIndex + 1);
            }
        }
    }

    private static void configureCameraAndAimBounds(byte sublevelId, byte viewpointIndex) {
        sceneWorld.removeChild(activeCamera);
        activeCamera = null;
        activeCamera = new Camera();
        // The original widens each canvas extent to float independently and
        // divides in float (bytecode: i2f, fstore_2, i2f, fstore_3, fdiv), so
        // the aspect ratio is 176/208 = 0.846f. Writing this as an int/int
        // expression would silently pass 0.0f, which JSR-184 rejects outright.
        float viewportAspectWidth = MainMenuScreen.logicalWidth;
        float viewportAspectHeight = MainMenuScreen.logicalHeight;
        activeCamera.setPerspective(50.0f, viewportAspectWidth / viewportAspectHeight, 0.1f, 10000.0f);
        sceneWorld.addChild(activeCamera);
        activeCamera.setRenderingEnable(true);
        sceneWorld.setActiveCamera(activeCamera);
        float[] delta = cameraPosition;
        float viewpointX = viewpointRecords[sublevelId][viewpointIndex][LevelRecord.VIEWPOINT_X];
        delta[0] = viewpointX;
        cameraPosition[1] = viewpointRecords[sublevelId][viewpointIndex][LevelRecord.VIEWPOINT_Y];
        float[] delta2 = cameraPosition;
        float viewpointY = viewpointRecords[sublevelId][viewpointIndex][LevelRecord.VIEWPOINT_Z];
        delta2[2] = viewpointY;
        baseCameraYawDegrees = orientationSign(
                difference2d(viewpointX, viewpointY, viewpointX, viewpointY - 10.0f),
                difference2d(viewpointX, viewpointY, sectionHeaders[sublevelId][LevelRecord.SECTION_ANCHOR_X], sectionHeaders[sublevelId][LevelRecord.SECTION_ANCHOR_Z]))
                * ((int) computeSectionFacingYaw((int) sublevelId));
        setCameraPosition(cameraPosition[0], cameraPosition[1], cameraPosition[2]);
        snapshotCameraPosition();
        activeCamera.setOrientation(baseCameraYawDegrees, 0.0f, 1.0f, 0.0f);
        byte scan4 = 0;
        while (true) {
            byte index5 = scan4;
            if (index5 >= viewpointCountBySublevel[sublevelId]) {
                break;
            }
            computeConnectionAimBounds(index5, sublevelId);
            scan4 = (byte) (index5 + 1);
        }
        byte scan6 = 0;
        while (true) {
            byte connectionIndex = scan6;
            if (connectionIndex >= enemyCountBySublevel[sublevelId]) {
                break;
            }
            computeEnemyAimBounds(connectionIndex, sublevelId, enemyMovementDirection[connectionIndex]);
            scan6 = (byte) (connectionIndex + 1);
        }
        byte scan8 = 0;
        while (true) {
            byte interactiveIndex = scan8;
            if (interactiveIndex >= interactiveCountBySublevel[sublevelId]) {
                return;
            }
            computeInteractiveAimBounds(interactiveIndex, sublevelId);
            scan8 = (byte) (interactiveIndex + 1);
        }
    }

    private static float[] difference2d(float fromX, float fromY, float toX, float toY) {
        return new float[]{toX - fromX, toY - fromY};
    }

    private static byte orientationSign(float[] first, float[] second) {
        return (first[1] * second[0]) - (first[0] * second[1]) > 0.0f ? (byte) 1 : (byte) -1;
    }

    private static void computeEnemyAimBounds(byte enemyIndex, byte sublevelId, byte viewpointIndex) {
        float cameraX = sectionHeaders[sublevelId][LevelRecord.SECTION_ANCHOR_X];
        float cameraZ = sectionHeaders[sublevelId][LevelRecord.SECTION_ANCHOR_Z];
        float enemyX = cameraPosition[0];
        float enemyZ = cameraPosition[1];
        float deltaX = cameraPosition[2];
        float deltaZ = cameraPosition[1] - 1.6f;
        enemyAimUsesLowTarget = viewpointIndex == 0 || viewpointIndex == 4;
        float yaw = 0.0f;
        float highTargetY = enemySpawnRecords[sublevelId][enemyIndex][LevelRecord.ENEMY_GROUND_Y] + (enemyAimUsesLowTarget ? 1.0999999f : 1.8f);
        float lowTargetY = enemyAimUsesLowTarget ? enemySpawnRecords[sublevelId][enemyIndex][LevelRecord.ENEMY_GROUND_Y] : enemySpawnRecords[sublevelId][enemyIndex][LevelRecord.ENEMY_GROUND_Y] + 0.9f;
        float spawnColumn5 = 0.0f;
        switch (viewpointIndex) {
            case ViewpointSlot.SLOT_0:
            case ViewpointSlot.SLOT_1:
                yaw = enemySpawnRecords[sublevelId][enemyIndex][2];
                spawnColumn5 = enemySpawnRecords[sublevelId][enemyIndex][3];
                break;
            case ViewpointSlot.SLOT_2:
                yaw = enemySpawnRecords[sublevelId][enemyIndex][LevelRecord.ENEMY_X];
                spawnColumn5 = enemySpawnRecords[sublevelId][enemyIndex][LevelRecord.ENEMY_Z];
                break;
            case ViewpointSlot.SLOT_3:
            case ViewpointSlot.SLOT_4:
                yaw = enemySpawnRecords[sublevelId][enemyIndex][4];
                spawnColumn5 = enemySpawnRecords[sublevelId][enemyIndex][5];
                break;
        }
        enemyYawDegrees[enemyIndex] = angleBetween2dRays(enemyX, deltaX, yaw, spawnColumn5, cameraX, cameraZ);
        byte bA = orientationSign(difference2d(enemyX, deltaX, cameraX, cameraZ), difference2d(enemyX, deltaX, yaw, spawnColumn5));
        float[] yawDegrees = enemyYawDegrees;
        yawDegrees[enemyIndex] = yawDegrees[enemyIndex] * bA;
        if (highTargetY <= enemyZ) {
            enemyMaxPitchDegrees[enemyIndex] = -(90.0f - angleBetween3dRays(enemyX, enemyZ, deltaX, yaw, highTargetY, spawnColumn5, enemyX, deltaZ, deltaX));
            enemyMinPitchDegrees[enemyIndex] = -(90.0f - angleBetween3dRays(enemyX, enemyZ, deltaX, yaw, lowTargetY, spawnColumn5, enemyX, deltaZ, deltaX));
        } else {
            enemyMaxPitchDegrees[enemyIndex] = angleBetween3dRays(enemyX, enemyZ, deltaX, yaw, highTargetY, spawnColumn5, enemyX, deltaZ, deltaX) - 90.0f;
            enemyMinPitchDegrees[enemyIndex] = angleBetween3dRays(enemyX, enemyZ, deltaX, yaw, lowTargetY, spawnColumn5, enemyX, deltaZ, deltaX) - 90.0f;
        }
    }

    private static void computeConnectionAimBounds(byte connectionIndex, byte sublevelId) {
        float cameraX = sectionHeaders[sublevelId][LevelRecord.SECTION_ANCHOR_X];
        float cameraZ = sectionHeaders[sublevelId][LevelRecord.SECTION_ANCHOR_Z];
        float eyeX = cameraPosition[0];
        float eyeY = cameraPosition[1];
        float eyeZ = cameraPosition[2];
        float viewpointX = viewpointRecords[sublevelId][connectionIndex][LevelRecord.VIEWPOINT_X];
        float viewpointY = viewpointRecords[sublevelId][connectionIndex][LevelRecord.VIEWPOINT_Y] + 0.4f;
        float targetLowY = viewpointY - 2.0f;
        float viewpointZ = viewpointRecords[sublevelId][connectionIndex][LevelRecord.VIEWPOINT_Z];
        float eyeBaseY = cameraPosition[1] - 1.6f;
        connectionYawDegrees[connectionIndex] = angleBetween2dRays(eyeX, eyeZ, viewpointX, viewpointZ, cameraX, cameraZ);
        byte turnSign = orientationSign(difference2d(eyeX, eyeZ, cameraX, cameraZ), difference2d(eyeX, eyeZ, viewpointX, viewpointZ));
        float[] yawDegrees = connectionYawDegrees;
        yawDegrees[connectionIndex] = yawDegrees[connectionIndex] * turnSign;
        if (viewpointDestinations[currentSublevelId][connectionIndex][0] - 1 < 0) {
            connectionYawDegrees[connectionIndex] = -500.0f;
        }
        if (viewpointY <= eyeY) {
            connectionMaxPitchDegrees[connectionIndex] = -(90.0f - angleBetween3dRays(eyeX, eyeY, eyeZ, viewpointX, viewpointY, viewpointZ, eyeX, eyeBaseY, eyeZ));
            connectionMinPitchDegrees[connectionIndex] = -(90.0f - angleBetween3dRays(eyeX, eyeY, eyeZ, viewpointX, targetLowY, viewpointZ, eyeX, eyeBaseY, eyeZ));
        } else {
            connectionMaxPitchDegrees[connectionIndex] = angleBetween3dRays(eyeX, eyeY, eyeZ, viewpointX, viewpointY, viewpointZ, eyeX, eyeBaseY, eyeZ) - 90.0f;
            connectionMinPitchDegrees[connectionIndex] = angleBetween3dRays(eyeX, eyeY, eyeZ, viewpointX, targetLowY, viewpointZ, eyeX, eyeBaseY, eyeZ) - 90.0f;
        }
    }

    private static float[] computeTransitionYaw(byte connectionIndex, boolean useDestination) {
        float eyeX = sectionHeaders[currentSublevelId][LevelRecord.SECTION_ANCHOR_X];
        float eyeZ = sectionHeaders[currentSublevelId][LevelRecord.SECTION_ANCHOR_Z];
        float anchorX = cameraPosition[0];
        float anchorZ = cameraPosition[2];
        float viewpointX = transitionControlX;
        float viewpointZ = transitionControlZ;
        float yaw = viewpointRecords[currentSublevelId][connectionIndex][LevelRecord.VIEWPOINT_X];
        float value9 = viewpointRecords[currentSublevelId][connectionIndex][LevelRecord.VIEWPOINT_Z];
        float value10 = viewpointRecords[currentSublevelId][transitionPathEndpointCode - 1][LevelRecord.VIEWPOINT_X];
        float value11 = viewpointRecords[currentSublevelId][transitionPathEndpointCode - 1][LevelRecord.VIEWPOINT_Z];
        thirdPersonTransitionActive = useDestination;
        return new float[]{angleBetween2dRays(anchorX, anchorZ, viewpointX, viewpointZ, eyeX, eyeZ) * orientationSign(difference2d(anchorX, anchorZ, eyeX, eyeZ), difference2d(anchorX, anchorZ, viewpointX, viewpointZ)), (180.0f - angleBetween2dRays(viewpointX, viewpointZ, value10, value11, yaw, value9)) * orientationSign(difference2d(viewpointX, viewpointZ, value10, value11), difference2d(viewpointX, viewpointZ, yaw, value9))};
    }

    private static void computeInteractiveAimBounds(byte interactiveIndex, byte sublevelId) {
        float cameraX = sectionHeaders[sublevelId][LevelRecord.SECTION_ANCHOR_X];
        float cameraZ = sectionHeaders[sublevelId][LevelRecord.SECTION_ANCHOR_Z];
        float targetX = cameraPosition[0];
        float targetY = cameraPosition[1];
        float targetZ = cameraPosition[2];
        float deltaX = interactiveRecords[sublevelId][interactiveIndex][LevelRecord.INTERACTIVE_X];
        float deltaZ = interactiveRecords[sublevelId][interactiveIndex][LevelRecord.INTERACTIVE_Y] + 1.5f;
        float yaw = deltaZ - 1.5f;
        float highY = interactiveRecords[sublevelId][interactiveIndex][LevelRecord.INTERACTIVE_Z];
        float lowY = cameraPosition[1] - 1.6f;
        interactiveYawDegrees[interactiveIndex] = angleBetween2dRays(targetX, targetZ, deltaX, highY, cameraX, cameraZ);
        byte bA = orientationSign(difference2d(targetX, targetZ, cameraX, cameraZ), difference2d(targetX, targetZ, deltaX, highY));
        float[] delta = interactiveYawDegrees;
        delta[interactiveIndex] = delta[interactiveIndex] * bA;
        if (targetY <= deltaZ) {
            interactiveMaxPitchDegrees[interactiveIndex] = -(90.0f - angleBetween3dRays(targetX, targetY, targetZ, deltaX, deltaZ, highY, targetX, lowY, targetZ));
            interactiveMinPitchDegrees[interactiveIndex] = -(90.0f - angleBetween3dRays(targetX, targetY, targetZ, deltaX, yaw, highY, targetX, lowY, targetZ));
        } else {
            interactiveMaxPitchDegrees[interactiveIndex] = angleBetween3dRays(targetX, targetY, targetZ, deltaX, deltaZ, highY, targetX, lowY, targetZ) - 90.0f;
            interactiveMinPitchDegrees[interactiveIndex] = angleBetween3dRays(targetX, targetY, targetZ, deltaX, yaw, highY, targetX, lowY, targetZ) - 90.0f;
        }
    }

    private static void updateNearbyConnections() {
        Hud.interactionLockVisible = false;
        if (!sublevelClearedByLocation[currentLocationId][currentSublevelId] && visibleUndefeatedEnemyCount != 0) {
            return;
        }
        byte scan2 = 0;
        while (true) {
            byte connectionIndex = scan2;
            if (connectionIndex >= viewpointCountBySublevel[currentSublevelId]) {
                return;
            }
            if (aimYawDegrees <= ((int) connectionYawDegrees[connectionIndex]) - 10 || aimYawDegrees >= ((int) connectionYawDegrees[connectionIndex]) + 10 || aimPitchDegrees < connectionMinPitchDegrees[connectionIndex] || aimPitchDegrees > connectionMaxPitchDegrees[connectionIndex]) {
                connectionInsideAimBounds[connectionIndex] = false;
            } else {
                connectionInsideAimBounds[connectionIndex] = true;
                Hud.interactionLockVisible = !connectionNeedsNoItem[connectionIndex];
            }
            scan2 = (byte) (connectionIndex + 1);
        }
    }

    private static void updateActiveEnemyAimBounds() {
        byte scan2 = activeEnemyIndex;
        if (scan2 < 0) {
            return;
        }
        if (aimYawDegrees <= enemyYawDegrees[scan2] - 10.0f || aimYawDegrees >= enemyYawDegrees[scan2] + 10.0f || aimPitchDegrees < enemyMinPitchDegrees[scan2] - 5.0f || aimPitchDegrees > enemyMaxPitchDegrees[scan2] + 5.0f) {
            enemyInsideAimBounds[scan2] = false;
        } else {
            enemyInsideAimBounds[scan2] = enemyMovementDirection[activeEnemyIndex] != -1;
        }
    }

    private static void updateNearbyInteractives() {
        if (!sublevelClearedByLocation[currentLocationId][currentSublevelId] && visibleUndefeatedEnemyCount != 0) {
            return;
        }
        byte scan2 = 0;
        while (true) {
            byte interactiveIndex = scan2;
            if (interactiveIndex >= interactiveCountBySublevel[currentSublevelId]) {
                return;
            }
            if (aimYawDegrees <= interactiveYawDegrees[interactiveIndex] - 5.0f || aimYawDegrees >= interactiveYawDegrees[interactiveIndex] + 5.0f || aimPitchDegrees < interactiveMinPitchDegrees[interactiveIndex] || aimPitchDegrees > interactiveMaxPitchDegrees[interactiveIndex]) {
                interactiveInsideAimBounds[interactiveIndex] = false;
            } else {
                interactiveInsideAimBounds[interactiveIndex] = true;
            }
            scan2 = (byte) (interactiveIndex + 1);
        }
    }

    /* JADX INFO: renamed from: a, reason: collision with other method in class */
    public static boolean isActiveEnemyOnRight() {
        return activeEnemyIndex >= 0 && enemyYawDegrees[activeEnemyIndex] - aimYawDegrees >= 0.0f;
    }

    private static boolean radiationTickDue() {
        if (((int) simulationTimeMillis) - lastRadiationTickMillis < 1000) {
            return false;
        }
        lastRadiationTickMillis = (int) simulationTimeMillis;
        return true;
    }

    private static void updateRadiationDamage() {
        if (GameState.antiRadiationProtectionActive) {
            GameState.antiRadiationProtectionRemaining -= frameDeltaMillis;
            if (GameState.antiRadiationProtectionRemaining <= 0) {
                GameState.antiRadiationProtectionActive = false;
                GameState.antiRadiationProtectionRemaining = 20000;
            }
        }
        if (sectionLinkTargetOrRadiationClass[currentSublevelId] == -1) {
            clearRadiationDamage();
        } else if (radiationTickDue()) {
            applyRadiationDamageTick();
        } else if (simulationTimeMillis - ((long) lastRadiationTickMillis) >= 500) {
            clearRadiationDamage();
        }
    }

    private static void applyRadiationDamageTick() {
        if (GameState.antiRadiationProtectionActive) {
            return;
        }
        int rawDamage = sectionLinkTargetOrRadiationClass[currentSublevelId] > 0 ? 7 : 4;
        radiationDamageActive = true;
        GameState.applyDamage(rawDamage - ((rawDamage * ((GameState.anomalyDefensePercent + GameState.radiationDefensePercent) / 2)) / 100));
    }

    private static void clearRadiationDamage() {
        radiationDamageActive = false;
    }

    public static boolean findNearbyUsableSublevelConnection() {
        byte scan2 = 0;
        while (true) {
            byte connectionIndex = scan2;
            if (connectionIndex >= viewpointCountBySublevel[currentSublevelId]) {
                return false;
            }
            if (connectionIndex != currentConnectionIndex && connectionInsideAimBounds[connectionIndex] && (connectionNeedsNoItem[connectionIndex] || containsItemId(viewpointRequiredItemIds[currentSublevelId][connectionIndex], GameState.questItemIds))) {
                nearbySublevelConnectionIndex = connectionIndex;
                return true;
            }
            scan2 = (byte) (connectionIndex + 1);
        }
    }

    public static boolean findNearbyDialogueTrigger() {
        byte scan2 = 0;
        while (true) {
            byte interactiveIndex = scan2;
            if (interactiveIndex >= interactiveCountBySublevel[currentSublevelId]) {
                return false;
            }
            if (interactiveInsideAimBounds[interactiveIndex] && getDialogueTriggerCode(interactiveIndex) != DialogueTriggerCode.NONE) {
                nearbyDialogueTriggerIndex = interactiveIndex;
                return true;
            }
            scan2 = (byte) (interactiveIndex + 1);
        }
    }

    /* JADX INFO: renamed from: a, reason: collision with other method in class */
    public static void beginEnemyDeathAnimation(byte enemyIndex) {
        dyingEnemyIndex = enemyIndex;
        enemyDeathAnimationEndsAtMillis[enemyIndex] = ((int) simulationTimeMillis) + 500;
    }

    public static boolean acquireEnemyAim() {
        byte scan2 = activeEnemyIndex;
        aimedEnemyIndex = (byte) -100;
        if (scan2 < 0) {
            return false;
        }
        if (!enemyInsideAimBounds[scan2] || enemyDefeatedBySublevel[currentSublevelId][scan2] || !enemyVisibleAtCurrentViewpoint[scan2] || sublevelClearedByLocation[currentLocationId][currentSublevelId]) {
            aimSnapActive = false;
            return false;
        }
        aimedEnemyIndex = scan2;
        if (!GameState.endingCutsceneActive) {
            if (aimSnapStartedAtMillis == -1) {
                aimSnapStartedAtMillis = (int) simulationTimeMillis;
                aimSnapStartYawDegrees = aimYawDegrees;
                aimSnapStartPitchDegrees = aimPitchDegrees;
            }
            if (simulationTimeMillis - ((long) aimSnapStartedAtMillis) < 300) {
                aimYawDegrees = aimSnapStartYawDegrees + (((enemyYawDegrees[scan2] - aimSnapStartYawDegrees) * (simulationTimeMillis - ((long) aimSnapStartedAtMillis))) / 300.0f);
                aimPitchDegrees = aimSnapStartPitchDegrees + ((((enemyMaxPitchDegrees[scan2] - ((enemyMaxPitchDegrees[scan2] - enemyMinPitchDegrees[scan2]) / (enemyAimUsesLowTarget ? 4 : 2))) - aimSnapStartPitchDegrees) * (simulationTimeMillis - ((long) aimSnapStartedAtMillis))) / 300.0f);
            } else {
                aimSnapStartedAtMillis = -1;
            }
        }
        aimSnapActive = true;
        return true;
    }

    /** Original short-ID boundary retained for traceability to bytecode. */
    public static void setWorldMode(short serializedMode) {
        setWorldMode(WorldMode.fromSerializedCode(serializedMode));
    }

    public static void setWorldMode(WorldMode mode) {
        previousWorldMode = worldMode;
        worldMode = mode;
        if (worldMode == WorldMode.PLAYING && previousWorldMode == WorldMode.DIALOGUE) {
            ResourceManager.releaseUiImages();
        }
        switch (worldMode) {
            case LOAD_LOCATION:
                Hud.loadingStepCount = 0;
                AudioManager.stop();
                if (!openingNarrativePending) {
                    ResourceManager.releaseUiImages();
                }
                break;
            case SUBLEVEL_CONNECTION:
                if (sourceViewpointIndex != transitionStartViewpointIndex) {
                    byte scan2 = (byte) (transitionStartViewpointIndex + 1);
                    for (byte index3 = 0; index3 < transitionPathCountBySublevel[currentSublevelId]; index3 = (byte) (index3 + 1)) {
                            transitionPathEndpointCode = (byte) (transitionPathRecords[currentSublevelId][index3][0] - scan2);
                            if (transitionPathEndpointCode == sourceViewpointIndex + 1) {
                                transitionControlX = transitionPathRecords[currentSublevelId][index3][1];
                                transitionControlZ = transitionPathRecords[currentSublevelId][index3][2];
                                if (transitionPathEndpointCode - 1 > transitionStartViewpointIndex) {
                                    transitionFirstLegDurationMillis = (((int) transitionPathRecords[currentSublevelId][index3][3]) * 1000) / 3;
                                    transitionSecondLegDurationMillis = (((int) transitionPathRecords[currentSublevelId][index3][4]) * 1000) / 3;
                                } else {
                                    transitionFirstLegDurationMillis = (((int) transitionPathRecords[currentSublevelId][index3][4]) * 1000) / 3;
                                    transitionSecondLegDurationMillis = (((int) transitionPathRecords[currentSublevelId][index3][3]) * 1000) / 3;
                                }
                                break;
                            }
                    }
                    float[] fArrA = computeTransitionYaw(transitionStartViewpointIndex, thirdPersonTransitionByLocation[currentLocationId] == 1);
                    transitionStartYawDegrees = fArrA[0] != 180.0f ? fArrA[0] : 0.0f;
                    transitionEndYawDegrees = transitionStartYawDegrees + fArrA[1];
                    sublevelTransitionStartedAtMillis = (int) simulationTimeMillis;
                    snapshotCameraPosition();
                    if (thirdPersonTransitionActive) {
                        configureThirdPersonPlayerEquipment(GameState.currentWeaponSlot);
                    }
                    break;
                }
                break;
            case DIALOGUE:
                ResourceManager.loadInventoryUiImages();
                break;
            case FINALIZE_SUBLEVEL_CONNECTION:
                Hud.loadingStepCount = 0;
                AudioManager.stop();
                break;
            case OPENING_NARRATIVE:
                Hud.initializeOpeningNarrative();
                break;
        }
    }

    /** Original short-ID boundary retained for traceability to bytecode. */
    public static void setTimedWorldMode(short serializedMode, int durationMillis) {
        setTimedWorldMode(WorldMode.fromSerializedCode(serializedMode), durationMillis);
    }

    public static void setTimedWorldMode(WorldMode mode, int durationMillis) {
        timedWorldModeDeadlineMillis = ((int) simulationTimeMillis) + durationMillis;
        previousWorldMode = worldMode;
        worldMode = mode;
    }

    private static void expireTimedWorldMode() {
        if (simulationTimeMillis >= timedWorldModeDeadlineMillis) {
            switch (worldMode) {
                case DEATH:
                    returnGameplayToMenu();
                    break;
                case ENDING:
                    returnGameplayToMenu();
                    break;
            }
        }
    }

    private static void returnGameplayToMenu() {
        GameplayScreen.unloadGameplayAndReturnToMenu();
    }

    private static void beginEndingCutscene() {
        GameState.koboldDialoguePhase = (byte) 2;
        ensureThirdPersonPlayerModel();
        configureThirdPersonPlayerEquipment(GameState.currentWeaponSlot);
        GameState.beginDialogue((short) 19, (byte) 0);
        enemyMovementCycleMillis = 500;
        endingCutsceneStartedAtMillis = (int) simulationTimeMillis;
    }

    private static void advanceWorldMode() {
        switch (worldMode) {
            case LOAD_REQUESTED:
            case LEGACY_LOAD_ALIAS:
                setWorldMode((short) 0);
                break;
            case LOAD_LOCATION:
                loadLocation(currentLocationId);
                if (!openingNarrativePending) {
                    setWorldMode((short) 2);
                } else {
                    setWorldMode(WorldModeCode.OPENING_NARRATIVE);
                }
                break;
            case SUBLEVEL_CONNECTION:
                if (sourceViewpointIndex != transitionStartViewpointIndex) {
                    updateCameraAndEndingCutscene();
                } else {
                    Hud.loadingStepCount = 0;
                    finishSublevelConnection();
                }
                break;
            case PLAYING:
                updateSublevelCleared();
                updateEnemyVisibility();
                updateActiveEnemyAimBounds();
                updateNearbyConnections();
                updateNearbyInteractives();
                updateRadiationDamage();
                if (GameState.currentHealth <= 0) {
                    setTimedWorldMode(WorldModeCode.DEATH, 3000);
                }
                updateCameraAndEndingCutscene();
                break;
            case FINALIZE_SUBLEVEL_CONNECTION:
                instantiateSublevelRuntime((int) currentSublevelId);
                Z1MeshLoader.finishTextureCachePass();
                loadSublevelRuntime(currentSublevelId);
                setWorldMode((short) 2);
                if (currentLocationId == LevelLimits.MAX_LOCATIONS - 1 && currentSublevelId == 6 && currentConnectionIndex == 0) {
                    beginEndingCutscene();
                    break;
                }
                break;
        }
    }

    private static void applyCameraOrientation() {
        activeCamera.setOrientation(baseCameraYawDegrees + aimYawDegrees, 0.0f, 1.0f, 0.0f);
        activeCamera.postRotate(aimPitchDegrees, 1.0f, 0.0f, 0.0f);
    }

    public static void tryEnterSublevelConnection(byte connectionIndex) {
        if (sublevelClearedByLocation[currentLocationId][currentSublevelId] || visibleUndefeatedEnemyCount == 0) {
            transitionStartViewpointIndex = currentConnectionIndex;
            nextSublevelId = (byte) (viewpointDestinations[currentSublevelId][connectionIndex][0] - 1);
            if (nextSublevelId < 0) {
                return;
            }
            currentConnectionIndex = (byte) (viewpointDestinations[currentSublevelId][connectionIndex][1] - 1);
            sourceViewpointIndex = connectionIndex;
            setWorldMode((short) 1);
        }
    }

    private static void setCameraPosition(float x, float y, float z) {
        activeCamera.setTranslation(x, y, z);
    }

    private static void fillWorldBackground(Graphics graphics) {
        graphics.setClip(0, 0, viewportWidth, viewportHeight);
        graphics.setColor(backgroundColor);
        graphics.fillRect(0, 0, viewportWidth, viewportHeight);
    }

    private static void updateClocks() {
        long jCurrentTimeMillis = System.currentTimeMillis();
        frameDeltaMillis = Math.min(250, (int) (jCurrentTimeMillis - lastWallClockMillis));
        if (frameDeltaMillis < 0) {
            frameDeltaMillis = 0;
        }
        elapsedRealTimeMillis += (long) frameDeltaMillis;
        lastWallClockMillis = jCurrentTimeMillis;
        if (simulationPaused) {
            return;
        }
        simulationTimeMillis += (long) frameDeltaMillis;
    }

    private static void updateM3gAnimations() {
        animateActiveLight();
        updateAnimatedScenery();
    }

    private static void animateActiveLight() {
        if (animatedLightIndex != -1) {
            lightNodes[animatedLightIndex].animate(((int) simulationTimeMillis) & 1000);
        }
    }

    private static void updateWeaponRecoilCamera() {
        if (weaponRecoilActive) {
            boolean lowFrameRate = PlatformUtil.framesPerSecond < RenderQuality.MIN_FPS_FOR_WEAPON_RECOIL;
            int elapsedMillis = ((int) simulationTimeMillis) - weaponRecoilStartedAtMillis;
            if (elapsedMillis > 200) {
                activeCamera.setOrientation(baseCameraYawDegrees + aimYawDegrees, 0.0f, 1.0f, 0.0f);
                activeCamera.postRotate(aimPitchDegrees, 1.0f, 0.0f, 0.0f);
                weaponRecoilActive = false;
                enemyTargetMarkerSprite.setRenderingEnable(false);
                return;
            }
            if (lowFrameRate) {
                return;
            }
            if (elapsedMillis <= 100) {
                float recoil = aimPitchDegrees + ((6.0f * elapsedMillis) / 200.0f);
                float value3 = (baseCameraYawDegrees + aimYawDegrees) - ((6.0f * elapsedMillis) / 200.0f);
                activeCamera.setOrientation(0.0f, 0.0f, 0.0f, 0.0f);
                activeCamera.preRotate(recoil, 1.0f, 0.0f, 0.0f);
                activeCamera.preRotate(value3, 0.0f, 1.0f, 0.0f);
                return;
            }
            float value4 = aimPitchDegrees + ((6.0f * (200 - elapsedMillis)) / 200.0f);
            float value5 = (baseCameraYawDegrees + aimYawDegrees) - ((6.0f * (200 - elapsedMillis)) / 200.0f);
            activeCamera.setOrientation(0.0f, 0.0f, 0.0f, 0.0f);
            activeCamera.preRotate(value4, 1.0f, 0.0f, 0.0f);
            activeCamera.preRotate(value5, 0.0f, 1.0f, 0.0f);
        }
    }

    /* JADX INFO: renamed from: b, reason: collision with other method in class */
    public static void updateEnemyTargetMarker() {
        switch (enemyMovementDirection[aimedEnemyIndex]) {
            case EnemyStance.STANCE_0:
            case EnemyStance.STANCE_4:
                scratchMesh = (Mesh) enemyModelGroups[aimedEnemyIndex].find(CharacterNodeId.TARGET_ANCHOR_FIRST);
                scratchMesh.getTransformTo(sceneWorld, scratchTransform);
                scratchTransform.get(scratchTransformMatrix);
                enemyTargetMarkerSprite.setTranslation(scratchTransformMatrix[3], scratchTransformMatrix[7], scratchTransformMatrix[11]);
                scratchMesh = null;
                break;
            case EnemyStance.STANCE_1:
            case EnemyStance.STANCE_2:
            case EnemyStance.STANCE_3:
                scratchMesh = (Mesh) enemyModelGroups[aimedEnemyIndex].find(CharacterNodeId.TARGET_ANCHOR_SECOND);
                scratchMesh.getTransformTo(sceneWorld, scratchTransform);
                scratchTransform.get(scratchTransformMatrix);
                enemyTargetMarkerSprite.setTranslation(scratchTransformMatrix[3], scratchTransformMatrix[7], scratchTransformMatrix[11]);
                scratchMesh = null;
                break;
        }
        enemyTargetMarkerSprite.setRenderingEnable(true);
    }

    private static void applyCameraBob() {
        int bobPhaseMillis = ((int) simulationTimeMillis) & 1000;
        if (bobPhaseMillis > 1000) {
            activeCamera.postRotate(aimPitchDegrees, 1.0f, 0.0f, 0.0f);
        } else if (bobPhaseMillis <= 500) {
            activeCamera.postRotate(aimPitchDegrees + ((2.0f * bobPhaseMillis) / 1000.0f), 1.0f, 0.0f, 0.0f);
        } else {
            activeCamera.postRotate(aimPitchDegrees + ((2.0f * (1000 - bobPhaseMillis)) / 1000.0f), 1.0f, 0.0f, 0.0f);
        }
    }

    private static void animateEnemyDeath(byte enemyIndex, byte stance) {
        int elapsedMillis = 500 - (enemyDeathAnimationEndsAtMillis[enemyIndex] - ((int) simulationTimeMillis));
        int startFrame = 0;
        int endFrame = 0;
        switch (stance) {
            case EnemyStance.STANCE_0:
            case EnemyStance.STANCE_4:
                startFrame = 1500;
                endFrame = 2000;
                break;
            case EnemyStance.STANCE_1:
            case EnemyStance.STANCE_2:
            case EnemyStance.STANCE_3:
                startFrame = 1700;
                endFrame = 2000;
                break;
        }
        if (elapsedMillis <= 500) {
            enemyModelGroups[enemyIndex].animate(startFrame + (((endFrame - startFrame) * elapsedMillis) / 500));
            targetLockIconVisible = false;
        } else {
            dyingEnemyIndex = (byte) -1;
            targetLockIconVisible = true;
            enemyTargetMarkerSprite.setRenderingEnable(false);
        }
    }

    private static void animateEnemyMovement(byte enemyIndex, byte stance) {
        int animationStartMillis = 0;
        int animationEndMillis = 0;
        switch (stance) {
            case EnemyStance.STANCE_0:
                animationStartMillis = 300;
                animationEndMillis = 500;
                break;
            case EnemyStance.STANCE_1:
                animationStartMillis = 900;
                animationEndMillis = 1100;
                break;
            case EnemyStance.STANCE_2:
                animationStartMillis = 0;
                animationEndMillis = 200;
                break;
            case EnemyStance.STANCE_3:
                animationStartMillis = 1200;
                animationEndMillis = 1400;
                break;
            case EnemyStance.STANCE_4:
                animationStartMillis = 600;
                animationEndMillis = 800;
                break;
        }
        int elapsedMillis = enemyMovementCycleMillis - (enemyMovementCycleEndsAtMillis[enemyIndex] - ((int) simulationTimeMillis));
        int cycleMillis = enemyMovementCycleMillis;
        muzzleFlashSprite.setRenderingEnable(false);
        if (elapsedMillis > (cycleMillis / 2) - 750 && elapsedMillis < (cycleMillis / 2) + 750) {
            enemyDamageWindowActive = true;
            enemyModelGroups[enemyIndex].animate(animationEndMillis);
            if (elapsedMillis % 300 > 150) {
                muzzleFlashSprite.setRenderingEnable(false);
                return;
            }
            scratchLight = (Light) enemyModelGroups[activeEnemyIndex].find(CharacterNodeId.MUZZLE_FLASH_LIGHT);
            scratchLight.getTransformTo(sceneWorld, scratchTransform);
            scratchTransform.get(scratchTransformMatrix);
            muzzleFlashSprite.setTranslation(scratchTransformMatrix[3], scratchTransformMatrix[7], scratchTransformMatrix[11]);
            scratchLight = null;
            muzzleFlashSprite.setRenderingEnable(true);
            return;
        }
        enemyDamageWindowActive = false;
        float travelledX = enemyCurrentPositions[enemyIndex][0] - enemyMotionStartPositions[enemyIndex][0];
        float travelledZ = enemyCurrentPositions[enemyIndex][2] - enemyMotionStartPositions[enemyIndex][2];
        float progress = 0.0f;
        float groundY = enemySpawnRecords[currentSublevelId][enemyIndex][LevelRecord.ENEMY_GROUND_Y];
        float stepScale = 0.0f;
        if (elapsedMillis > cycleMillis) {
            enemyMovementDirection[enemyIndex] = -1;
            return;
        }
        if (elapsedMillis <= (cycleMillis / 2) - 750) {
            progress = enemyMotionStartPositions[enemyIndex][0] + ((travelledX * elapsedMillis) / ((enemyMovementCycleMillis / 2) - 750));
            stepScale = enemyMotionStartPositions[enemyIndex][2] + ((travelledZ * elapsedMillis) / ((enemyMovementCycleMillis / 2) - 750));
            enemyModelGroups[enemyIndex].animate(animationStartMillis + (((animationEndMillis - animationStartMillis) * elapsedMillis) / ((enemyMovementCycleMillis / 2) - 750)));
        }
        if (elapsedMillis >= (cycleMillis / 2) + 750) {
            progress = enemyMotionStartPositions[enemyIndex][0] + ((travelledX * (cycleMillis - elapsedMillis)) / ((enemyMovementCycleMillis / 2) - 750));
            stepScale = enemyMotionStartPositions[enemyIndex][2] + ((travelledZ * (cycleMillis - elapsedMillis)) / ((enemyMovementCycleMillis / 2) - 750));
            enemyModelGroups[enemyIndex].animate(animationStartMillis + (((animationEndMillis - animationStartMillis) * (cycleMillis - elapsedMillis)) / ((enemyMovementCycleMillis / 2) - 750)));
        }
        enemyModelGroups[enemyIndex].setTranslation(progress, groundY, stepScale);
    }

    /* JADX INFO: renamed from: a, reason: collision with other method in class */
    private static boolean isEnemyMovementReady(byte enemyIndex) {
        if (enemyIndex == -1) {
            return true;
        }
        if (enemyCountBySublevel[currentSublevelId] - defeatedEnemyCount == 1) {
            return simulationTimeMillis >= ((long) (enemyMovementCycleEndsAtMillis[enemyIndex] + 2000));
        }
        return simulationTimeMillis >= ((long) enemyMovementCycleEndsAtMillis[enemyIndex]);
    }

    /* JADX INFO: renamed from: b, reason: collision with other method in class */
    private static boolean canEnemyAttack(byte enemyIndex) {
        return enemyVisibleAtCurrentViewpoint[enemyIndex] && !enemyDefeatedBySublevel[currentSublevelId][enemyIndex] && isEnemyMovementReady(activeEnemyIndex);
    }

    private static void updateEnemyRuntime() {
        byte scan2 = enemyCountBySublevel[currentSublevelId];
        if (scan2 == 0) {
            return;
        }
        float deltaX = 0.0f;
        float groundY = 0.0f;
        byte enemyIndex = (byte) PlatformUtil.randomInt((int) scan2);
        float deltaZ = enemySpawnRecords[currentSublevelId][enemyIndex][LevelRecord.ENEMY_GROUND_Y];
        if (enemyIndex == activeEnemyIndex) {
            enemyIndex = (byte) PlatformUtil.randomInt((int) scan2);
        }
        if (scan2 - defeatedEnemyCount == 0) {
            aimSnapActive = false;
            muzzleFlashSprite.setRenderingEnable(false);
            if (dyingEnemyIndex != -1) {
                animateEnemyDeath(dyingEnemyIndex, enemyMovementDirection[activeEnemyIndex]);
                return;
            }
        }
        byte bA2 = (byte) PlatformUtil.randomInt(4);
        singleEnemyRemaining = scan2 - defeatedEnemyCount == 1;
        if (singleEnemyRemaining) {
            byte index3 = 0;
            while (true) {
                byte scan4 = index3;
                if (scan4 >= scan2) {
                    break;
                }
                if (!enemyDefeatedBySublevel[currentSublevelId][scan4]) {
                    enemyIndex = scan4;
                    break;
                }
                index3 = (byte) (scan4 + 1);
            }
        }
        if (enemySpawnRecords[currentSublevelId][enemyIndex][9 + bA2] != 0.0f && canEnemyAttack(enemyIndex) && dyingEnemyIndex == -1) {
            switch (bA2) {
                case ViewpointSlot.SLOT_0:
                case ViewpointSlot.SLOT_1:
                    deltaX = enemySpawnRecords[currentSublevelId][enemyIndex][2];
                    groundY = enemySpawnRecords[currentSublevelId][enemyIndex][3];
                    break;
                case ViewpointSlot.SLOT_2:
                    deltaX = enemySpawnRecords[currentSublevelId][enemyIndex][LevelRecord.ENEMY_X];
                    groundY = enemySpawnRecords[currentSublevelId][enemyIndex][LevelRecord.ENEMY_Z];
                    break;
                case ViewpointSlot.SLOT_3:
                case ViewpointSlot.SLOT_4:
                    deltaX = enemySpawnRecords[currentSublevelId][enemyIndex][4];
                    groundY = enemySpawnRecords[currentSublevelId][enemyIndex][5];
                    break;
            }
            GameState.damageAppliedForCurrentEnemyAction = false;
            enemyMovementDirection[enemyIndex] = bA2;
            computeEnemyAimBounds(enemyIndex, currentSublevelId, bA2);
            activeEnemyIndex = enemyIndex;
            setEnemyPosition(enemyIndex, deltaX, deltaZ, groundY);
            enemyMotionStartPositions[enemyIndex][0] = enemySpawnRecords[currentSublevelId][enemyIndex][LevelRecord.ENEMY_X];
            enemyMotionStartPositions[enemyIndex][1] = enemySpawnRecords[currentSublevelId][enemyIndex][LevelRecord.ENEMY_GROUND_Y];
            enemyMotionStartPositions[enemyIndex][2] = enemySpawnRecords[currentSublevelId][enemyIndex][LevelRecord.ENEMY_Z];
            enemyMovementCycleEndsAtMillis[enemyIndex] = ((int) simulationTimeMillis) + enemyMovementCycleMillis;
        }
        if (activeEnemyIndex != -1 && !enemyDefeatedBySublevel[currentSublevelId][activeEnemyIndex]) {
            if (GameState.endingCutsceneActive) {
                animateEnemyMovement(activeEnemyIndex, (byte) 2);
            } else {
                animateEnemyMovement(activeEnemyIndex, enemyMovementDirection[activeEnemyIndex]);
            }
        }
        if (GameState.endingCutsceneActive) {
            for (byte index5 = 0; index5 < scan2; index5 = (byte) (index5 + 1)) {
                setEnemyPosition(index5, enemySpawnRecords[currentSublevelId][index5][LevelRecord.ENEMY_X], enemySpawnRecords[currentSublevelId][index5][LevelRecord.ENEMY_GROUND_Y], enemySpawnRecords[currentSublevelId][index5][LevelRecord.ENEMY_Z]);
                enemyModelGroups[index5].animate(200);
            }
        }
        if (dyingEnemyIndex != -1 && activeEnemyIndex != -1) {
            muzzleFlashSprite.setRenderingEnable(false);
            animateEnemyDeath(dyingEnemyIndex, enemyMovementDirection[activeEnemyIndex]);
            return;
        }
        byte index7 = 0;
        while (true) {
            byte index8 = index7;
            if (index8 >= scan2) {
                return;
            }
            if (GameState.endingCutsceneActive) {
                enemyModelGroups[index8].setRenderingEnable(true);
            } else {
                if (!enemyDefeatedBySublevel[currentSublevelId][index8] && index8 != activeEnemyIndex) {
                    enemyModelGroups[index8].setRenderingEnable(false);
                }
                if (enemyDefeatedBySublevel[currentSublevelId][index8]) {
                    enemyModelGroups[index8].animate(2000);
                }
            }
            index7 = (byte) (index8 + 1);
        }
    }

    private static void setEnemyPosition(byte enemyIndex, float x, float y, float z) {
        enemyCurrentPositions[enemyIndex][0] = x;
        enemyCurrentPositions[enemyIndex][1] = y;
        enemyCurrentPositions[enemyIndex][2] = z;
        enemyModelGroups[enemyIndex].setTranslation(x, y, z);
    }

    private static void updateAnimatedScenery() {
        byte scan2 = 0;
        while (true) {
            byte spriteIndex = scan2;
            if (spriteIndex >= LevelLimits.MAX_INSTANCES_PER_SECTION) {
                return;
            }
            if (animatedScenerySpriteFlags[spriteIndex]) {
                int frameWidth = animatedSpriteFrameWidth[spriteIndex] / 8;
                scenerySpriteModels[spriteIndex].setCrop(frameWidth * ((((int) (simulationTimeMillis + ((long) (spriteIndex * 300)))) % 1000) / 200), 0, frameWidth, animatedSpriteFrameHeight[spriteIndex]);
            }
            scan2 = (byte) (spriteIndex + 1);
        }
    }

    /* JADX INFO: renamed from: c, reason: collision with other method in class */
    public static void updateWorld() throws Exception {
        if (worldMode == WorldMode.LOAD_LOCATION
                || worldMode == WorldMode.FINALIZE_SUBLEVEL_CONNECTION
                || worldMode == WorldMode.LOAD_REQUESTED) {
            advanceWorldMode();
            return;
        }
        updateClocks();
        updateM3gAnimations();
        advanceWorldMode();
        expireTimedWorldMode();
    }

    private static void updateSublevelCleared() {
        if (enemyCountBySublevel[currentSublevelId] == 0) {
            sublevelClearedByLocation[currentLocationId][currentSublevelId] = true;
        }
        byte scan2 = 0;
        for (int rewardIndex = 0; rewardIndex < enemyCountBySublevel[currentSublevelId]; rewardIndex++) {
            if (enemyDefeatedBySublevel[currentSublevelId][rewardIndex]) {
                scan2 = (byte) (scan2 + 1);
            }
        }
        sublevelClearedByLocation[currentLocationId][currentSublevelId] = scan2 == enemyCountBySublevel[currentSublevelId];
    }

    private static void updateEnemyVisibility() {
        visibleUndefeatedEnemyCount = (byte) 0;
        for (int enemyIndex = 0; enemyIndex < enemyCountBySublevel[currentSublevelId]; enemyIndex++) {
            if (GameState.endingCutsceneActive) {
                enemyModelGroups[enemyIndex].setRenderingEnable(true);
            } else {
                if (enemySpawnRecords[currentSublevelId][enemyIndex][LevelRecord.ENEMY_CONNECTION_INDEX] - 1.0f != currentConnectionIndex) {
                    enemyModelGroups[enemyIndex].setRenderingEnable(false);
                    enemyVisibleAtCurrentViewpoint[enemyIndex] = false;
                } else {
                    enemyModelGroups[enemyIndex].setRenderingEnable(true);
                    enemyVisibleAtCurrentViewpoint[enemyIndex] = true;
                    if (!enemyDefeatedBySublevel[currentSublevelId][enemyIndex]) {
                        visibleUndefeatedEnemyCount = (byte) (visibleUndefeatedEnemyCount + 1);
                    }
                }
                if (sublevelClearedByLocation[currentLocationId][currentSublevelId] || enemyDefeatedBySublevel[currentSublevelId][enemyIndex]) {
                    enemyModelGroups[enemyIndex].setRenderingEnable(true);
                }
            }
        }
        updateEnemyRuntime();
    }

    private static void animateSublevelConnection(Node node) {
        int elapsedMillis = ((int) simulationTimeMillis) - sublevelTransitionStartedAtMillis;
        if (elapsedMillis <= 500) {
            // The original stores `aimYawDegrees + delta` into a float local
            // (`fstore_2` in `ah.a(Node)V`) and only then adds the int base
            // yaw, so the float additions associate as
            // `base + (aimYaw + delta)`. Inlining the sum left-to-right --
            // `(base + aimYaw) + delta` -- differs in the last bit; see
            // `just java-numeric-shape-check` and
            // CanonicalBehaviorTest.testSublevelTransitionYawGrouping.
            float blendedAimYawDegrees = aimYawDegrees + (((transitionStartYawDegrees - aimYawDegrees) * elapsedMillis) / 500.0f);
            activeCamera.setOrientation(baseCameraYawDegrees + blendedAimYawDegrees, 0.0f, 1.0f, 0.0f);
            return;
        }
        int index3 = ((int) simulationTimeMillis) - (sublevelTransitionStartedAtMillis + 500);
        int index4 = index3;
        if (index3 >= transitionFirstLegDurationMillis + transitionSecondLegDurationMillis) {
            if (thirdPersonTransitionActive) {
                thirdPersonPlayerGroup.setRenderingEnable(false);
            }
            finishSublevelConnection();
            return;
        }
        if (index4 <= transitionFirstLegDurationMillis) {
            node.setTranslation(savedCameraPosition[0] + (((transitionControlX - savedCameraPosition[0]) * index4) / transitionFirstLegDurationMillis), !thirdPersonTransitionActive ? cameraPosition[1] : 0.0f, savedCameraPosition[2] + (((transitionControlZ - savedCameraPosition[2]) * index4) / transitionFirstLegDurationMillis));
            float progress = transitionStartYawDegrees + (((transitionEndYawDegrees - transitionStartYawDegrees) * index4) / transitionFirstLegDurationMillis);
            if (thirdPersonTransitionActive) {
                node.setOrientation(baseCameraYawDegrees + 180 + transitionStartYawDegrees, 0.0f, 1.0f, 0.0f);
            } else {
                node.setOrientation(baseCameraYawDegrees + progress, 0.0f, 1.0f, 0.0f);
            }
        } else {
            index4 = ((int) simulationTimeMillis) - ((sublevelTransitionStartedAtMillis + 500) + transitionFirstLegDurationMillis);
            node.setTranslation(transitionControlX + (((viewpointRecords[currentSublevelId][transitionPathEndpointCode - 1][LevelRecord.VIEWPOINT_X] - transitionControlX) * index4) / transitionSecondLegDurationMillis), !thirdPersonTransitionActive ? cameraPosition[1] : 0.0f, transitionControlZ + (((viewpointRecords[currentSublevelId][transitionPathEndpointCode - 1][LevelRecord.VIEWPOINT_Z] - transitionControlZ) * index4) / transitionSecondLegDurationMillis));
            if (thirdPersonTransitionActive) {
                node.setOrientation(baseCameraYawDegrees + 180 + transitionEndYawDegrees, 0.0f, 1.0f, 0.0f);
            } else {
                node.setOrientation(baseCameraYawDegrees + transitionEndYawDegrees, 0.0f, 1.0f, 0.0f);
            }
        }
        if (thirdPersonTransitionActive) {
            node.animate(2400 + ((390 * ((int) (simulationTimeMillis & 1000))) / 1000));
        } else {
            applyCameraBob();
        }
        if (index4 % 800 < 100) {
            AudioManager.play(SoundId.FOOTSTEP);
        }
    }

    private static void updateCameraAndEndingCutscene() {
        try {
            switch (worldMode) {
                case SUBLEVEL_CONNECTION:
                    if (!thirdPersonTransitionActive) {
                        animateSublevelConnection((Node) activeCamera);
                    } else {
                        animateSublevelConnection((Node) thirdPersonPlayerGroup);
                    }
                    break;
                default:
                    if (GameState.endingCutsceneActive && !endingCutsceneSecondPhase) {
                        int elapsedMillis = ((int) simulationTimeMillis) - endingCutsceneStartedAtMillis;
                        setCameraPosition(61.5f, 3.0f, 134.0f);
                        thirdPersonPlayerGroup.setTranslation(75.2f, 0.0f, 130.0f);
                        thirdPersonPlayerGroup.setOrientation(baseCameraYawDegrees + 180, 0.0f, 1.0f, 0.0f);
                        if (elapsedMillis > 6000) {
                            endingSecondPhaseStartedAtMillis = (int) simulationTimeMillis;
                            endingCutsceneSecondPhase = true;
                        } else if (elapsedMillis < 5000) {
                            activeCamera.setOrientation(baseCameraYawDegrees + 65, 0.0f, 1.0f, 0.0f);
                            activeCamera.postRotate(-10.0f, 1.0f, 0.0f, 0.0f);
                            thirdPersonPlayerGroup.animate(200);
                        } else {
                            thirdPersonPlayerGroup.animate(1700 + ((300 * (1000 - (6000 - elapsedMillis))) / 1000));
                            activeCamera.setOrientation(baseCameraYawDegrees + 65 + ((23 * (1000 - (6000 - elapsedMillis))) / 1000), 0.0f, 1.0f, 0.0f);
                            activeCamera.postRotate(-10.0f, 1.0f, 0.0f, 0.0f);
                        }
                    } else if (!endingCutsceneSecondPhase) {
                        applyCameraOrientation();
                        setCameraPosition(cameraPosition[0], cameraPosition[1], cameraPosition[2]);
                        updateWeaponRecoilCamera();
                    } else {
                        int index3 = ((int) simulationTimeMillis) - endingSecondPhaseStartedAtMillis;
                        // The original hoists the endpoints into float locals
                        // before the deadline test, so the deltas are computed
                        // at runtime (`fsub`) and the divisor is widened
                        // (`i2f`) rather than constant-folded. Writing them as
                        // literal expressions yields the same numbers but a
                        // different shape; see just java-numeric-shape-check.
                        float endingStartX = 61.5f;
                        float endingEndX = 75.2f;
                        float endingStartY = 3.0f;
                        float endingStartZ = 134.0f;
                        float endingEndZ = 130.0f;
                        if (index3 > 3750) {
                            GameState.endingCutsceneActive = false;
                            GameState.beginDialogue((short) 20, (byte) 0);
                            endingCutsceneSecondPhase = false;
                        } else {
                            float endingX = endingStartX + (((endingEndX - endingStartX) * index3) / 5000);
                            float endingY = endingStartY + ((0.0f * index3) / 5000);
                            float endingZ = endingStartZ + (((endingEndZ - endingStartZ) * index3) / 5000);
                            setCameraPosition(endingX, endingY, endingZ);
                        }
                    }
                    break;
            }
        } catch (Exception e2) {
            e2.printStackTrace();
        }
    }

    /* JADX INFO: renamed from: d, reason: collision with other method in class */
    public static void unloadWorld() {
        animatedLightIndex = (byte) -1;
        for (int sceneryIndex = 0; sceneryIndex < LevelLimits.MAX_INSTANCES_PER_SECTION; sceneryIndex++) {
            sceneWorld.removeChild(sceneryMeshModels[sceneryIndex]);
            sceneryMeshModels[sceneryIndex] = null;
            sceneWorld.removeChild(scenerySpriteModels[sceneryIndex]);
            scenerySpriteModels[sceneryIndex] = null;
        }
        System.gc();
        for (int interactiveIndex = 0; interactiveIndex < RenderQuality.MIN_FPS_FOR_WEAPON_RECOIL; interactiveIndex++) {
            sceneWorld.removeChild(enemyModelGroups[interactiveIndex]);
            enemyModelGroups[interactiveIndex] = null;
        }
        System.gc();
        for (int propIndex = 0; propIndex < LevelLimits.MAX_INSTANCES_PER_SECTION; propIndex++) {
            sceneWorld.removeChild(orientedPropModels[propIndex]);
            orientedPropModels[propIndex] = null;
        }
        System.gc();
        for (int lightIndex = 0; lightIndex < LevelLimits.MAX_INTERACTIVES_PER_SECTION; lightIndex++) {
            sceneWorld.removeChild(interactiveMeshModels[lightIndex]);
            interactiveMeshModels[lightIndex] = null;
        }
        System.gc();
        for (int enemyIndex = 0; enemyIndex < LevelLimits.MAX_INSTANCES_PER_SECTION; enemyIndex++) {
            sceneWorld.removeChild(lightNodes[enemyIndex]);
            lightNodes[enemyIndex] = null;
        }
        System.gc();
        for (int spriteIndex = 0; spriteIndex < LevelLimits.MAX_INTERACTIVES_PER_SECTION; spriteIndex++) {
            sceneWorld.removeChild(interactiveModelGroups[spriteIndex]);
            interactiveModelGroups[spriteIndex] = null;
        }
        System.gc();
        sceneWorld.removeChild(thirdPersonPlayerGroup);
        thirdPersonPlayerGroup = null;
        System.gc();
        sceneWorld.removeChild(ambientLight);
        ambientLight = null;
        System.gc();
        worldUnloaded = true;
    }

    private static void finishSublevelConnection() {
        releaseCurrentSublevelRuntime();
        thirdPersonTransitionActive = false;
        currentSublevelId = nextSublevelId;
        resetActiveSublevelState();
        setWorldMode((short) 13);
    }

    public static void drawWorld(Graphics graphics) {
        try {
            PlatformUtil.recordFrame();
            if (worldMode == WorldMode.LOAD_REQUESTED
                    || worldMode == WorldMode.LOAD_LOCATION
                    || worldMode == WorldMode.FINALIZE_SUBLEVEL_CONNECTION
                    || worldMode == WorldMode.OPENING_NARRATIVE) {
                return;
            }
            fillWorldBackground(graphics);
            graphics3D.bindTarget(graphics);
            graphics3D.render(sceneWorld);
            graphics3D.releaseTarget();
        } catch (Exception e2) {
            e2.printStackTrace();
        }
    }

    private static float clampAimPitch(float pitchDegrees) {
        if (pitchDegrees >= 50.0f) {
            return 50.0f;
        }
        if (pitchDegrees <= -50.0f) {
            return -50.0f;
        }
        return pitchDegrees;
    }

    private static float clampAimYaw(float yawDegrees) {
        float minYaw = viewpointRecords[currentSublevelId][currentConnectionIndex][LevelRecord.VIEWPOINT_YAW_BOUND_FIRST];
        float maxYaw = viewpointRecords[currentSublevelId][currentConnectionIndex][LevelRecord.VIEWPOINT_YAW_BOUND_SECOND];
        if (yawDegrees <= (-maxYaw)) {
            return -maxYaw;
        }
        return yawDegrees >= minYaw ? minYaw : yawDegrees;
    }

    /* JADX INFO: renamed from: e, reason: collision with other method in class */
    public static void rotateAimLeft() {
        if (aimSnapActive) {
            return;
        }
        aimYawDegrees += InputState.leftHeldPastAccelerationThreshold ? 8.0f : 2.0f;
        aimYawDegrees = clampAimYaw(aimYawDegrees);
    }

    public static void rotateAimRight() {
        if (aimSnapActive) {
            return;
        }
        aimYawDegrees -= InputState.rightHeldPastAccelerationThreshold ? 8.0f : 2.0f;
        aimYawDegrees = clampAimYaw(aimYawDegrees);
    }

    public static void rotateAimUp() {
        if (aimSnapActive) {
            return;
        }
        aimPitchDegrees += InputState.upHeldPastAccelerationThreshold ? 8.0f : 2.0f;
        aimPitchDegrees = clampAimPitch(aimPitchDegrees);
    }

    public static void rotateAimDown() {
        if (aimSnapActive) {
            return;
        }
        aimPitchDegrees -= InputState.downHeldPastAccelerationThreshold ? 10.0f : 2.0f;
        aimPitchDegrees = clampAimPitch(aimPitchDegrees);
    }

    static {
        new Transform();
        cameraPosition = new float[LevelLimits.VECTOR3_LENGTH];
        savedCameraPosition = new float[LevelLimits.VECTOR3_LENGTH];
        enemyMotionStartPositions = new float[RenderQuality.MIN_FPS_FOR_WEAPON_RECOIL][LevelLimits.VECTOR3_LENGTH];
        enemyCurrentPositions = new float[RenderQuality.MIN_FPS_FOR_WEAPON_RECOIL][LevelLimits.VECTOR3_LENGTH];
        worldMode = WorldMode.LOAD_REQUESTED;
        sceneryInstanceRecords = new float[LevelLimits.MAX_SECTIONS][LevelLimits.MAX_INSTANCES_PER_SECTION][LevelLimits.SCENERY_RECORD_FIELDS];
        lightInstanceRecords = new float[LevelLimits.MAX_SECTIONS][LevelLimits.MAX_INSTANCES_PER_SECTION][LevelLimits.LIGHT_RECORD_FIELDS];
        orientedPropRecords = new float[LevelLimits.MAX_SECTIONS][LevelLimits.MAX_INSTANCES_PER_SECTION][LevelLimits.ORIENTED_PROP_RECORD_FIELDS];
        enemySpawnRecords = new float[LevelLimits.MAX_SECTIONS][RenderQuality.MIN_FPS_FOR_WEAPON_RECOIL][LevelLimits.ENEMY_SPAWN_RECORD_FIELDS];
        sectionHeaders = new float[LevelLimits.MAX_SECTIONS][LevelLimits.SECTION_HEADER_FIELDS];
        viewpointRecords = new float[LevelLimits.MAX_SECTIONS][LevelLimits.MAX_VIEWPOINTS_PER_SECTION][LevelLimits.VIEWPOINT_RECORD_FIELDS];
        transitionPathRecords = new float[LevelLimits.MAX_SECTIONS][LevelLimits.MAX_TRANSITION_PATHS_PER_SECTION][LevelLimits.TRANSITION_PATH_RECORD_FIELDS];
        interactiveRecords = new float[LevelLimits.MAX_SECTIONS][LevelLimits.MAX_INTERACTIVES_PER_SECTION][LevelLimits.INTERACTIVE_RECORD_FIELDS];
        sublevelClearRewardItemIds = new short[LevelLimits.MAX_SECTIONS][LevelLimits.MAX_CLEAR_REWARDS_PER_SECTION];
        sectionLinkTargetOrRadiationClass = new byte[LevelLimits.MAX_SECTIONS];
        sectionLinkKind = new byte[LevelLimits.MAX_SECTIONS];
        viewpointRequiredItemIds = new short[LevelLimits.MAX_SECTIONS][LevelLimits.MAX_VIEWPOINTS_PER_SECTION];
        sublevelClearedByLocation = new boolean[LevelLimits.MAX_LOCATIONS][LevelLimits.MAX_SECTIONS];
        objectTypes = new byte[LevelLimits.OBJECT_REGISTRY_CAPACITY];
        objectSubtypes = new byte[LevelLimits.OBJECT_REGISTRY_CAPACITY];
        objectModelPaths = new String[LevelLimits.OBJECT_REGISTRY_CAPACITY];
        objectTexturePaths = new String[LevelLimits.OBJECT_REGISTRY_CAPACITY];
        objectRenderModes = new byte[LevelLimits.OBJECT_REGISTRY_CAPACITY];
        objectFlags = new byte[LevelLimits.OBJECT_REGISTRY_CAPACITY];
        objectScales = new float[LevelLimits.OBJECT_REGISTRY_CAPACITY];
        characterAttachmentNodeIds = new byte[LevelLimits.CHARACTER_SLOT_CAPACITY];
        characterInitialAnimationTimeUnits = new byte[LevelLimits.CHARACTER_SLOT_CAPACITY];
        viewpointDestinations = new byte[LevelLimits.MAX_SECTIONS][LevelLimits.MAX_VIEWPOINTS_PER_SECTION][LevelLimits.VIEWPOINT_DESTINATION_FIELDS];
        scratchScaleVector = new float[]{1.0f, 1.0f, 1.0f};
        rendererColdStart = true;
        sceneryMeshModels = new Mesh[LevelLimits.MAX_INSTANCES_PER_SECTION];
        orientedPropModels = new Mesh[LevelLimits.MAX_INSTANCES_PER_SECTION];
        interactiveMeshModels = new Mesh[LevelLimits.MAX_INTERACTIVES_PER_SECTION];
        lightNodes = new Light[LevelLimits.MAX_INSTANCES_PER_SECTION];
        scenerySpriteModels = new Sprite3D[LevelLimits.MAX_INSTANCES_PER_SECTION];
        transientLoadedWorld = null;
        interactiveModelGroups = new Group[LevelLimits.MAX_INTERACTIVES_PER_SECTION];
        enemyModelGroups = new Group[RenderQuality.MIN_FPS_FOR_WEAPON_RECOIL];
        viewpointCountBySublevel = new byte[LevelLimits.MAX_SECTIONS];
        transitionPathCountBySublevel = new byte[LevelLimits.MAX_SECTIONS];
        sceneryCountBySublevel = new byte[LevelLimits.MAX_SECTIONS];
        lightCountBySublevel = new byte[LevelLimits.MAX_SECTIONS];
        orientedPropCountBySublevel = new byte[LevelLimits.MAX_SECTIONS];
        enemyCountBySublevel = new byte[LevelLimits.MAX_SECTIONS];
        interactiveCountBySublevel = new byte[LevelLimits.MAX_SECTIONS];
        clearRewardCountBySublevel = new byte[LevelLimits.MAX_SECTIONS];
        animatedScenerySpriteFlags = new boolean[LevelLimits.MAX_INSTANCES_PER_SECTION];
        loadedSceneryObjectIds = new byte[LevelLimits.MAX_INSTANCES_PER_SECTION];
        loadedOrientedPropObjectIds = new byte[LevelLimits.MAX_INSTANCES_PER_SECTION];
        loadedInteractiveObjectIds = new byte[LevelLimits.MAX_INTERACTIVES_PER_SECTION];
        animatedLightIndex = (byte) -1;
        connectionNeedsNoItem = new boolean[LevelLimits.MAX_VIEWPOINTS_PER_SECTION];
        connectionYawDegrees = new float[LevelLimits.MAX_VIEWPOINTS_PER_SECTION];
        connectionMaxPitchDegrees = new float[LevelLimits.MAX_VIEWPOINTS_PER_SECTION];
        connectionMinPitchDegrees = new float[LevelLimits.MAX_VIEWPOINTS_PER_SECTION];
        enemyYawDegrees = new float[RenderQuality.MIN_FPS_FOR_WEAPON_RECOIL];
        enemyMaxPitchDegrees = new float[RenderQuality.MIN_FPS_FOR_WEAPON_RECOIL];
        enemyMinPitchDegrees = new float[RenderQuality.MIN_FPS_FOR_WEAPON_RECOIL];
        interactiveYawDegrees = new float[LevelLimits.MAX_INTERACTIVES_PER_SECTION];
        interactiveMaxPitchDegrees = new float[LevelLimits.MAX_INTERACTIVES_PER_SECTION];
        interactiveMinPitchDegrees = new float[LevelLimits.MAX_INTERACTIVES_PER_SECTION];
        connectionInsideAimBounds = new boolean[LevelLimits.MAX_VIEWPOINTS_PER_SECTION];
        enemyInsideAimBounds = new boolean[RenderQuality.MIN_FPS_FOR_WEAPON_RECOIL];
        interactiveInsideAimBounds = new boolean[LevelLimits.MAX_INTERACTIVES_PER_SECTION];
        aimSnapStartedAtMillis = -1;
        thirdPersonTransitionByLocation = new byte[]{0, 0, 1, 1, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0};
        viewportWidth = MainMenuScreen.logicalWidth;
        viewportHeight = MainMenuScreen.logicalHeight;
        scratchTransform = new Transform();
        scratchTransformMatrix = new float[LevelLimits.TRANSFORM_MATRIX_LENGTH];
        targetLockIconVisible = true;
        dyingEnemyIndex = (byte) -1;
        enemyMovementCycleEndsAtMillis = new int[RenderQuality.MIN_FPS_FOR_WEAPON_RECOIL];
        enemyDeathAnimationEndsAtMillis = new int[RenderQuality.MIN_FPS_FOR_WEAPON_RECOIL];
        enemyMovementCycleMillis = 2000;
        enemyMovementDirection = new byte[10];
        activeEnemyIndex = (byte) -1;
        animatedSpriteFrameWidth = new int[32];
        animatedSpriteFrameHeight = new int[32];
        enemyDefeatedBySublevel = new boolean[15][RenderQuality.MIN_FPS_FOR_WEAPON_RECOIL];
        enemyVisibleAtCurrentViewpoint = new boolean[RenderQuality.MIN_FPS_FOR_WEAPON_RECOIL];
        worldUnloaded = true;
    }
}
