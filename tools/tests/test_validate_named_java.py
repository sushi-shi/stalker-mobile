from pathlib import Path
import re
import shutil
import sys
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/java"))

from validate_named_java import validate  # noqa: E402


class NamedJavaReconstructionTest(unittest.TestCase):
    def test_canonical_n70_tree_is_complete_and_traceable(self) -> None:
        canonical = ROOT / "java/reconstruction/mappings/m3g-n70"
        self.assertEqual(
            validate(
                canonical / "classes.toml",
                canonical / "mappings.tiny",
                ROOT / "_reference/java-symbols.sqlite3",
                ROOT / "java/reconstruction/symbols.toml",
                ROOT / "java/src/main/java/defpackage",
            ),
            (35, 1069, 0),
        )

    def test_invalid_jadx_type_placeholder_is_rejected(self) -> None:
        canonical = ROOT / "java/reconstruction/mappings/m3g-n70"
        with tempfile.TemporaryDirectory() as temporary:
            source_root = Path(temporary) / "src"
            shutil.copytree(ROOT / "java/src/main/java/defpackage", source_root)
            item_type = source_root / "ItemType.java"
            item_type.write_text(item_type.read_text() + "\n// ?? invalid inferred type\n")
            with self.assertRaisesRegex(ValueError, "fatal decompiler marker"):
                validate(
                    canonical / "classes.toml",
                    canonical / "mappings.tiny",
                    ROOT / "_reference/java-symbols.sqlite3",
                    ROOT / "java/reconstruction/symbols.toml",
                    source_root,
                )

    def test_main_menu_bytecode_control_flow_repairs_are_locked(self) -> None:
        source = (
            ROOT
            / "java/src/main/java/defpackage/MainMenuScreen.java"
        ).read_text()
        self.assertIn(
            "long deadlineMillis = System.currentTimeMillis() + j;", source
        )
        self.assertIn(
            "while (System.currentTimeMillis() < deadlineMillis)", source
        )
        self.assertNotIn(
            "System.currentTimeMillis() < System.currentTimeMillis() + j", source
        )

        exit_case = source[source.index("case MainMenuContext.EXIT_APPLICATION:")
            : source.index("case MainMenuContext.OPEN_SITE_THEN_EXIT:")]
        self.assertNotIn("break;", exit_case)
        self.assertIn("Application.instance.notifyDestroyed();", exit_case)
        self.assertIn("return false;", exit_case)

        site_case = source[
            source.index("case MainMenuContext.OPEN_SITE_THEN_EXIT:")
            : source.index("case MainMenuContext.RESUME_GAMEPLAY:")
        ]
        self.assertNotIn("break;", site_case)
        resume_case = source[
            source.index("case MainMenuContext.RESUME_GAMEPLAY:")
            : source.index("}", source.index("case MainMenuContext.RESUME_GAMEPLAY:"))
        ]
        self.assertIn("Application.instance.resumeGameplay();", resume_case)
        self.assertIn("return false;", resume_case)

    def test_hud_speaker_table_and_reviewed_state_names_are_locked(self) -> None:
        source = (
            ROOT / "java/src/main/java/defpackage/Hud.java"
        ).read_text()
        expected = {
            4: 340,
            5: 339,
            6: 337,
            7: 338,
            8: 343,
            9: 345,
            10: 344,
            11: 348,
            12: 350,
            13: 349,
            14: 351,
            15: 342,
            16: 341,
            17: 347,
            18: 346,
            19: 352,
            20: 353,
            21: 387,
        }
        speaker_source = (
            ROOT / "java/src/main/java/defpackage/DialogueSpeaker.java"
        ).read_text()
        speaker_ids = {
            name: int(value)
            for name, value in re.findall(
                r"public static final short (\w+) = (\d+);", speaker_source
            )
        }
        methods = re.findall(
            r"private static short (?:currentDialogueSpeakerTextId|dialogueSpeakerTextId)"
            r"\([^)]*\) \{(.*?)\n    \}",
            source,
            re.DOTALL,
        )
        self.assertEqual(len(methods), 2)
        for body in methods:
            actual = {
                speaker_ids[name]: int(text_id)
                for name, text_id in re.findall(
                    r"case DialogueSpeaker\.(\w+):\s+return TextId\.\w+_(\d+);", body
                )
            }
            self.assertEqual(actual, expected)
            self.assertIn("default:\n                return (short) -1;", body)

        for reviewed_name in (
            "muzzleFlashImage",
            "drawWeaponAndMuzzleFlash",
            "drawAimReticleAndTargetName",
            "drawHealthAndDamageOverlay",
            "mapTravelCompletePending",
        ):
            self.assertIn(reviewed_name, source)

    def test_game_state_hose_dialogue_bytecode_repair_is_locked(self) -> None:
        source = (
            ROOT / "java/src/main/java/defpackage/GameState.java"
        ).read_text()
        advance = source[source.index("private static void advanceDialogue()") :]
        hose = advance[
            advance.index("case DialogueSpeaker.HOSE:") : advance.index(
                "case DialogueSpeaker.BELOMOR:"
            )
        ]
        self.assertIn("if (hoseDialoguePhase == 0)", hose)
        self.assertIn("if (hoseDialoguePhase == 1)", hose)
        self.assertIn("else if (hoseDialoguePhase == 2)", hose)
        self.assertIn("unlockMapLocation(mapLocationOrder[11]);", hose)
        self.assertIn(
            "moneyBalance = (short) (moneyBalance + QuestReward.HOSE_CD_DELIVERY_MONEY);",
            hose,
        )
        self.assertIn(
            "World.setDialogueTriggerCode(dialogueWorldEntityIndex, "
            "DialogueTriggerCode.NONE);",
            hose,
        )
        self.assertIn("hoseDialoguePhase = (byte) -1;", hose)

        self.assertIn("Compact dialogue layout", source)
        self.assertIn("Ammunition for weapon slots", source)
        for reviewed_name in (
            "inventoryItemIds",
            "questItemIds",
            "equippedItemIdsBySlot",
            "rustyDialogueChoiceLayoutsByPhase",
            "hostileTargetInCrosshair",
            "togglePistolAndLongGun",
            "tryApplyItemWeightDelta",
            "activateInventoryItem",
            "recordEnemyDefeat",
            "handleGameplayInput",
            "commitMapTravelSelection",
            "dispatchWorldEntityInteraction",
        ):
            self.assertIn(reviewed_name, source)
        self.assertNotRegex(source, r"\b(?:f273m|f274n|f281j|f301E)\b")

    def test_world_modes_and_connection_scan_repair_are_semantic(self) -> None:
        source = (
            ROOT / "java/src/main/java/defpackage/World.java"
        ).read_text()
        expected_modes = {
            "LOAD_REQUESTED": -2,
            "LOAD_LOCATION": 0,
            "SUBLEVEL_CONNECTION": 1,
            "PLAYING": 2,
            "LEGACY_LOAD_ALIAS": 3,
            "DEATH": 4,
            "WORLD_MAP": 5,
            "DIALOGUE": 9,
            "ENDING": 11,
            "FINALIZE_SUBLEVEL_CONNECTION": 13,
            "OPENING_NARRATIVE": 14,
        }
        enum_body = source[
            source.index("public enum WorldMode") : source.index(
                "private final short serializedCode"
            )
        ]
        actual_modes = {
            name: int(value)
            for name, value in re.findall(r"([A-Z_]+)\((-?\d+)\)", enum_body)
        }
        self.assertEqual(actual_modes, expected_modes)
        self.assertIn("findNearbyUsableSublevelConnection", source)
        self.assertIn("currentConnectionIndex", source)
        self.assertIn("nearbySublevelConnectionIndex", source)

        transition = source[
            source.index("public static void setWorldMode(WorldMode mode)") :
            source.index("public static void setTimedWorldMode(short serializedMode")
        ]
        self.assertIn("case SUBLEVEL_CONNECTION:", transition)
        self.assertIn(
            "if (transitionPathEndpointCode == sourceViewpointIndex + 1)",
            transition,
        )
        self.assertIn("break;", transition)
        for name in (
            "loadLocation",
            "parseLevel",
            "instantiateSublevelRuntime",
            "releaseCurrentSublevelRuntime",
            "updateClocks",
            "updateRadiationDamage",
            "advanceWorldMode",
            "drawWorld",
            "unloadWorld",
            "deriveViewpointDestinations",
            "configureCameraAndAimBounds",
            "initializeEnemyRuntime",
            "positionSceneryRuntime",
            "updateEnemyRuntime",
            "animateSublevelConnection",
        ):
            self.assertIn(name, source)
        self.assertIn("isActiveEnemyOnRight", source)
        self.assertNotIn("isActiveEnemyOnLeft", source)

    def test_world_level_schema_and_registry_roles_are_semantic(self) -> None:
        source = (
            ROOT / "java/src/main/java/defpackage/World.java"
        ).read_text()
        for name in (
            "sectionHeaders",
            "viewpointRecords",
            "transitionPathRecords",
            "sceneryInstanceRecords",
            "lightInstanceRecords",
            "orientedPropRecords",
            "interactiveRecords",
            "enemySpawnRecords",
            "viewpointDestinations",
            "viewpointRequiredItemIds",
            "sectionLinkKind",
            "sectionLinkTargetOrRadiationClass",
            "cameraPosition",
            "savedCameraPosition",
            "objectTypes",
            "objectModelPaths",
            "objectTexturePaths",
            "characterAttachmentNodeIds",
            "characterInitialAnimationTimeUnits",
            "loadedSceneryObjectIds",
            "loadedOrientedPropObjectIds",
            "loadedInteractiveObjectIds",
        ):
            self.assertIn(name, source)

        character_factory = (
            ROOT
            / "java/src/main/java/defpackage/CharacterModelFactory.java"
        ).read_text()
        self.assertIn("World.characterAttachmentNodeIds[objectId]", character_factory)
        self.assertIn(
            "World.characterInitialAnimationTimeUnits[objectId] * 100",
            character_factory,
        )
        self.assertNotIn("objectAlternateRenderModes", source)
        self.assertNotIn("objectAlternateFlags", source)

        expected_registry_types = {
            "UNUSED": -1,
            "Z1_MESH": 0,
            "SCALED_SPRITE": 1,
            "M3G_LIGHT": 2,
            "M3G_MESH": 3,
            "CHARACTER": 4,
            "UNKNOWN": -128,
        }
        registry_type = (
            ROOT
            / "java/src/main/java/defpackage/ObjectRegistryType.java"
        ).read_text()
        self.assertEqual(
            {
                name: int(value)
                for name, value in re.findall(
                    r"^    ([A-Z0-9_]+)\((-?\d+)\)[,;]$",
                    registry_type,
                    re.MULTILINE,
                )
            },
            expected_registry_types,
        )

        expected_runtime_roles = {
            "NONE": 0,
            "SCENERY": 1,
            "ORIENTED_PROP": 2,
            "LIGHT": 3,
            "ENEMY_TEMPLATE": 4,
            "INTERACTIVE": 100,
            "UNKNOWN": -128,
        }
        runtime_role = (
            ROOT
            / "java/src/main/java/defpackage/RuntimeObjectRole.java"
        ).read_text()
        self.assertEqual(
            {
                name: int(value)
                for name, value in re.findall(
                    r"^    ([A-Z0-9_]+)\((-?\d+)\)[,;]$",
                    runtime_role,
                    re.MULTILINE,
                )
            },
            expected_runtime_roles,
        )
        object_loader = source[
            source.index(
                "private static void createRuntimeObject(byte objectId, byte slotIndex, RuntimeObjectRole role)"
            ) : source.index("private static String readLengthPrefixedString")
        ]
        self.assertIn("switch (objectType)", object_loader)
        self.assertIn("switch (role)", object_loader)
        self.assertNotRegex(object_loader, r"case -?\d+:")

    def test_item_carousel_complete_member_shape_is_semantic(self) -> None:
        source = (
            ROOT / "java/src/main/java/defpackage/ItemCarousel.java"
        ).read_text()
        for name in (
            "linkedCarousel",
            "playerSelectedIndex",
            "counterpartySelectedIndex",
            "initializeEquipmentSlots",
            "drawEquippedItems",
            "drawEquippedItemOutline",
            "drawItems",
            "drawSelectionOutline",
            "itemSpriteId",
        ):
            self.assertIn(name, source)
        all_sources = "\n".join(
            path.read_text()
            for path in (
                ROOT / "java/src/main/java/defpackage"
            ).glob("*.java")
        )
        self.assertNotRegex(all_sources, r"ItemCarousel\.(?:c|d|f)\b")
        sprite_lookup = source[source.index("private static int itemSpriteId") :]
        self.assertIn("switch (itemType)", sprite_lookup)
        self.assertNotIn("case 101:", sprite_lookup)

    def test_character_factory_and_z1_loader_are_semantically_complete(self) -> None:
        character_factory = (
            ROOT
            / "java/src/main/java/defpackage/CharacterModelFactory.java"
        ).read_text()
        for name in (
            "enemyWeaponTypeBySlot",
            "enemyVariantIdBySlot",
            "loadEnemyCharacterModel",
            "attachEnemyWeaponModel",
            "applyEnemyBodyTexture",
            "getEnemyVariantId",
            "applyInteractiveCharacterTexture",
            "loadInteractiveCharacterModel",
        ):
            self.assertIn(name, character_factory)
        self.assertIn("0=unarmed, 1=AK74, 2=Groza, 3=L85", character_factory)

        z1_loader = (
            ROOT / "java/src/main/java/defpackage/Z1MeshLoader.java"
        ).read_text()
        for name in (
            "positionVertexArray",
            "normalVertexArray",
            "sourcePositions",
            "sourceNormals",
            "sourceTexCoords",
            "submeshIndexBuffers",
            "textureCacheEntryReused",
            "finishTextureCachePass",
            "initializeTextureCache",
            "findTextureCacheEntry",
            "loadZ1Mesh",
            "loadTexture2D",
            "createSprite",
            "getLastSpriteWidth",
            "getLastSpriteHeight",
        ):
            self.assertIn(name, z1_loader)

        all_sources = "\n".join(
            path.read_text()
            for path in (
                ROOT / "java/src/main/java/defpackage"
            ).glob("*.java")
        )
        self.assertNotRegex(all_sources, r"Z1MeshLoader\.m[3-6][ab]?\b")
        self.assertNotIn("CharacterModelFactory.a[", all_sources)

    def test_information_and_scrollable_text_screens_are_semantically_complete(self) -> None:
        information = (
            ROOT / "java/src/main/java/defpackage/InformationScreen.java"
        ).read_text()
        for name in (
            "contentTextId",
            "creditsLineTextIds",
            "textTopY",
            "wrappedLineCount",
            "wrappedLines",
            "renderCredits",
            "renderScrollbar",
        ):
            self.assertIn(name, information)

        scrollable = (
            ROOT
            / "java/src/main/java/defpackage/ScrollableTextScreen.java"
        ).read_text()
        for name in (
            "headerLeftX",
            "contentBottomY",
            "attributeValues",
            "attributeLabels",
            "attributeSuffixes",
            "scrollOffsetPixels",
            "resetAutoScroll",
            "setHeaderBounds",
            "setContentBounds",
            "renderAttributeRows",
            "renderWrappedBytes",
            "renderLocalizedText",
            "renderHeaderText",
        ):
            self.assertIn(name, scrollable)

        all_sources = "\n".join(
            path.read_text()
            for path in (
                ROOT / "java/src/main/java/defpackage"
            ).glob("*.java")
        )
        self.assertNotRegex(all_sources, r"ScrollableTextScreen\.(?:a|b)\(")
        self.assertNotRegex(
            all_sources,
            r"itemDescriptionScreen\.(?:f173a|f174b|n)\b",
        )

    def test_debug_screen_and_ui_layout_are_semantically_complete(self) -> None:
        debug = (
            ROOT / "java/src/main/java/defpackage/DebugScreen.java"
        ).read_text()
        for name in (
            "debugFont",
            "fontHeight",
            "rowHeight",
            "debuggerCount",
            "selectedDebuggerIndex",
            "debuggers",
            "title",
            "lines",
            "choosingDebugger",
            "setLine",
            "getOrCreate",
        ):
            self.assertIn(name, debug)

        layout = (
            ROOT / "java/src/main/java/defpackage/UiLayout.java"
        ).read_text()
        for name in (
            "currentMainMenuTextIds",
            "mainMenuTextIdsWithoutLoad",
            "mainMenuTextIdsWithLoad",
            "siteUrl",
            "menuTransitionClipTopY",
            "chromePrimaryCenterX",
            "chromeSecondaryCenterY",
            "listTextX",
            "listRowHeight",
            "confirmationDialogScreen",
            "inventoryController",
            "mainMenuScreenAlias",
        ):
            self.assertIn(name, layout)

        all_sources = "\n".join(
            path.read_text()
            for path in (
                ROOT / "java/src/main/java/defpackage"
            ).glob("*.java")
        )
        self.assertNotRegex(all_sources, r"UiLayout\.f3(?:2[4-9]|3[0-6])[a-z]?\b")
        self.assertNotRegex(all_sources, r"DebugScreen\.a\(")

    def test_bitmap_font_complete_api_and_legacy_hazards_are_semantic(self) -> None:
        source = (
            ROOT / "java/src/main/java/defpackage/BitmapFont.java"
        ).read_text()
        for name in (
            "textOffsets",
            "textGlyphs",
            "glyphSourceX",
            "fallbackGlyphWidths",
            "fontAtlases",
            "anchorShiftCounts",
            "decodePackedFontAtlas",
            "loadTextTable",
            "loadFont",
            "drawGlyphRangeWithDecimalPoint",
            "fitEndIndex",
            "wrapText",
            "drawWrappedText",
            "measureTextSliceWithCellSpacing",
            "initializeNumberSpriteIds",
        ):
            self.assertIn(name, source)
        for legacy_note in (
            "already-loaded slot consumes no bytes",
            "strict ports should use readFully",
            "Index zero is intentionally excluded",
            "Graphics argument is genuinely ignored",
        ):
            self.assertIn(legacy_note, source)

        all_sources = "\n".join(
            path.read_text()
            for path in (
                ROOT / "java/src/main/java/defpackage"
            ).glob("*.java")
        )
        self.assertNotRegex(all_sources, r"BitmapFont\.(?:a|b|c|m3[2-8][ab]?)\(")


if __name__ == "__main__":
    unittest.main()
