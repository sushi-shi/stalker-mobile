//! Candidate-side scenario runner, the mirror of `ParseOracle.java`.
//!
//! Runs the same scenario against the Rust transliteration and emits the same
//! dump format. The two outputs are compared by
//! `tools/transliteration/compare_parse_oracle.py`; see docs/PORT_PROGRESS.md.
//!
//! Usage: `stalker-parse-oracle <scenario> <archive.jar>`

// Scenario fixtures intentionally apply state writes in the same sequence as
// the retail harness. Collapsing them into Rust initializers would make the
// oracle harder to compare without changing what it measures.
#![allow(
    clippy::field_reassign_with_default,
    clippy::needless_update,
    clippy::unnecessary_cast
)]

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use stalker_game_xlat::{bitmap_font, dump::Dump, resource_manager, ui_layout, Game};
use stalker_jvm::DataInputStream;
use stalker_platform::{JarResourceSource, ResourceSource};

/// LoadingScreen's real `/d` bootstrap through the sprite-table stage.
/// World.loadLocation reaches Hud.initializeMapLocationPositions, so every
/// world-load oracle must carry this canonical ResourceManager owner rather
/// than letting a loader-local HUD approximation skip the call.
fn bootstrap_game(source: &JarResourceSource) -> Result<Game, String> {
    use stalker_game_xlat::application;

    let mut game = Game::new();
    application::construct(&mut game, source);
    let mut pack = game
        .resource_manager
        .bootstrap_input
        .take()
        .ok_or_else(|| "the archive has no /d data pack".to_string())?;
    pack.read_with(|input| bitmap_font::load_font(&mut game.bitmap_font, input, 0))
        .map_err(|error| format!("loadFont(0): {error}"))?;
    pack.read_with(|input| bitmap_font::load_font(&mut game.bitmap_font, input, 1))
        .map_err(|error| format!("loadFont(1): {error}"))?;
    pack.read_with(|input| bitmap_font::load_text_table(&mut game.bitmap_font, input))
        .map_err(|error| format!("loadTextTable: {error}"))?;
    pack.read_with(|input| {
        resource_manager::read_sprite_tables(&mut game.resource_manager, &mut game.ui_layout, input)
    });
    game.resource_manager.bootstrap_input = Some(pack);
    Ok(game)
}

fn take_audio_calls(state: &mut stalker_game_xlat::audio_manager::AudioManagerState) -> String {
    use stalker_game_xlat::audio_manager::AudioCommand;
    let mut calls = String::new();
    for command in std::mem::take(&mut state.commands) {
        let call = match command {
            AudioCommand::BeginCaughtRegion | AudioCommand::EndCaughtRegion => continue,
            AudioCommand::CreatePlayer {
                index, mime_type, ..
            } => format!("create {index} {mime_type}"),
            AudioCommand::Realize(index) => format!("realize {index}"),
            AudioCommand::Prefetch(index) => format!("prefetch {index}"),
            AudioCommand::SetVolume { index, level } => format!("volume {index} {level}"),
            AudioCommand::Start(index) => format!("start {index}"),
            AudioCommand::Stop(index) => format!("stop {index}"),
            AudioCommand::Rewind(index) => format!("mediaTime {index} 0"),
            AudioCommand::Vibrate(millis) => format!("vibrate {millis}"),
        };
        calls.push_str(&call);
        calls.push(';');
    }
    calls
}

fn scenario_audio_manager(archive: &Path) -> Result<String, String> {
    use stalker_game_xlat::audio_manager::{self, sound_id, AudioManagerState};

    let source = JarResourceSource::open(archive)
        .map_err(|error| format!("{}: {error}", archive.display()))?;
    let mut state = AudioManagerState::default();
    audio_manager::initialize_players(&mut state, &source)
        .map_err(|error| format!("initializePlayers: {error}"))?;

    let mut dump = Dump::new();
    dump.raw("audio.init", format!("{:?}", take_audio_calls(&mut state)));
    dump.int("audio.afterInit.active", state.active_player_index);

    audio_manager::play(&mut state, sound_id::PISTOL_FIRE, false, false);
    dump.raw(
        "audio.pistol",
        format!("{:?}", take_audio_calls(&mut state)),
    );
    dump.int("audio.afterPistol.active", state.active_player_index);

    audio_manager::play(&mut state, sound_id::FOOTSTEP, true, false);
    dump.raw(
        "audio.duckedFootstep",
        format!("{:?}", take_audio_calls(&mut state)),
    );
    dump.int("audio.afterFootstep.active", state.active_player_index);

    audio_manager::play(&mut state, sound_id::MENU_MUSIC, false, true);
    dump.raw(
        "audio.damageDuckedMenu",
        format!("{:?}", take_audio_calls(&mut state)),
    );

    audio_manager::play(&mut state, 99, false, false);
    dump.raw(
        "audio.invalid",
        format!("{:?}", take_audio_calls(&mut state)),
    );
    dump.int("audio.afterInvalid.active", state.active_player_index);

    state.sound_enabled = false;
    audio_manager::play(&mut state, sound_id::RIFLE_FIRE, false, false);
    dump.raw(
        "audio.disabled",
        format!("{:?}", take_audio_calls(&mut state)),
    );
    dump.int("audio.afterDisabled.active", state.active_player_index);

    Ok(dump.render("# scenario=audio-manager"))
}

fn scenario_data_pack(archive: &Path) -> Result<String, String> {
    use stalker_game_xlat::application;

    let source = JarResourceSource::open(archive)
        .map_err(|error| format!("{}: {error}", archive.display()))?;

    let mut game = Game::new();
    // `bootstrapApplication()`: the constructor runs ResourceManager's class
    // initialiser, which opens `/d`, and publishes three screens into UiLayout.
    application::construct(&mut game, &source);

    // `DataInputStream pack = ResourceManager.bootstrapInput;` -- the retail
    // scenario aliases the field into a local and reads through it. Rust cannot
    // hold that alias while the same struct's tables are written, so the stream
    // is moved out and put back; nothing reads the field in between.
    let mut pack = game
        .resource_manager
        .bootstrap_input
        .take()
        .ok_or_else(|| "the archive has no /d data pack".to_string())?;

    // The exact order LoadingScreen.bootstrapResourcesAndScreens uses. The pack
    // is one sequential stream, so the order is part of the format.
    pack.read_with(|input| bitmap_font::load_font(&mut game.bitmap_font, input, 0))
        .map_err(|error| format!("loadFont(0): {error}"))?;
    pack.read_with(|input| bitmap_font::load_font(&mut game.bitmap_font, input, 1))
        .map_err(|error| format!("loadFont(1): {error}"))?;
    pack.read_with(|input| bitmap_font::load_text_table(&mut game.bitmap_font, input))
        .map_err(|error| format!("loadTextTable: {error}"))?;
    pack.read_with(|input| {
        resource_manager::read_sprite_tables(&mut game.resource_manager, &mut game.ui_layout, input)
    });
    bitmap_font::initialize_number_sprite_ids(&mut game.bitmap_font);
    game.resource_manager.bootstrap_input = Some(pack);

    let mut dump = Dump::new();
    let font = &game.bitmap_font;

    // `byte[2][]` in Java: two slots, each independently null or allocated.
    // The dump nests each slot in brackets exactly as OracleDump does.
    dump.raw(
        "BitmapFont.glyphSourceX",
        nested_bytes(&font.glyph_source_x),
    );
    dump.raw(
        "BitmapFont.glyphSourceY",
        nested_bytes(&font.glyph_source_y),
    );
    dump.raw("BitmapFont.glyphWidths", nested_bytes(&font.glyph_widths));
    dump.bytes("BitmapFont.fontHeights", Some(&font.font_heights));
    dump.bytes(
        "BitmapFont.fallbackGlyphWidths",
        Some(&font.fallback_glyph_widths),
    );
    dump.bytes("BitmapFont.glyphSpacing", Some(&font.glyph_spacing));
    dump.shorts("BitmapFont.textOffsets", font.text_offsets.as_deref());
    dump.bytes("BitmapFont.textGlyphs", font.text_glyphs.as_deref());
    dump.shorts(
        "BitmapFont.positiveDigitSpriteIds",
        font.positive_digit_sprite_ids.as_deref(),
    );
    dump.shorts(
        "BitmapFont.negativeDigitSpriteIds",
        font.negative_digit_sprite_ids.as_deref(),
    );
    dump.raw(
        "BitmapFont.anchorShiftCounts",
        encode_ints(&font.anchor_shift_counts),
    );
    // The atlases are `Image` references on the Java side, and their identity
    // **is** comparable: an image built from bytes is labelled by its byte
    // length and a CRC-32 of those bytes, which is the same label
    // `BitmapFont.drawGlyphRange` records when it names the atlas it samples.
    // Comparing only whether a slot was filled would let a reconstruction that
    // decoded the wrong bytes -- or the wrong number of them -- pass.
    let atlas_label = |index: i32| -> String {
        let label = bitmap_font::font_atlas_label(font, index)
            .expect("the two fixed atlas slots are in range");
        if label == "null" {
            "[null]".to_string()
        } else {
            format!("[\"{label}\"]")
        }
    };
    dump.raw(
        "BitmapFont.fontAtlases",
        format!("2:{},{}", atlas_label(0), atlas_label(1)),
    );

    let resources = &game.resource_manager;
    // The stream object itself: identity is not comparable across
    // implementations, so retail reports only that the field is filled. Java
    // wraps whatever `getResourceAsStream` returned without a null check, so
    // the field is non-null from class initialisation onwards.
    dump.raw(
        "ResourceManager.bootstrapInput",
        match &resources.bootstrap_input {
            Some(_) => "<ref>".to_string(),
            None => "null".to_string(),
        },
    );
    // `Image[13]`: **which image** is resident in each slot, not merely that
    // one is. Comparing null-ness alone let a defect that loaded the wrong PNG
    // into every slot pass every scenario; retail's `Image` carries the
    // resource path it was created from, so the path is what is compared.
    dump.raw(
        "ResourceManager.images",
        format!(
            "{}:{}",
            resources.images.len(),
            resources
                .images
                .iter()
                .map(|slot| match slot {
                    Some(name) => format!("[\"{name}\"]"),
                    None => "[null]".to_string(),
                })
                .collect::<Vec<_>>()
                .join(",")
        ),
    );
    dump.bytes(
        "ResourceManager.spriteImageIndices",
        resources.sprite_image_indices.as_deref(),
    );
    dump.shorts(
        "ResourceManager.spriteSourceX",
        resources.sprite_source_x.as_deref(),
    );
    dump.shorts(
        "ResourceManager.spriteSourceY",
        resources.sprite_source_y.as_deref(),
    );
    dump.shorts(
        "ResourceManager.spriteWidths",
        resources.sprite_widths.as_deref(),
    );
    dump.shorts(
        "ResourceManager.spriteHeights",
        resources.sprite_heights.as_deref(),
    );
    dump.bytes(
        "ResourceManager.spriteTransforms",
        resources.sprite_transforms.as_deref(),
    );
    dump.shorts(
        "ResourceManager.compositePartStarts",
        resources.composite_part_starts.as_deref(),
    );
    dump.shorts(
        "ResourceManager.compositePartReferences",
        resources.composite_part_references.as_deref(),
    );
    dump.shorts(
        "ResourceManager.compositePartXOffsets",
        resources.composite_part_x_offsets.as_deref(),
    );
    dump.shorts(
        "ResourceManager.compositePartYOffsets",
        resources.composite_part_y_offsets.as_deref(),
    );
    dump.int(
        "ResourceManager.transientImageIndex",
        resources.transient_image_index,
    );
    dump.int(
        "ResourceManager.resourceOperationCode",
        resources.resource_operation_code,
    );

    let layout = &game.ui_layout;
    dump.int(
        "UiLayout.chromePrimaryCenterX",
        layout.chrome_primary_center_x,
    );
    dump.int(
        "UiLayout.chromePrimaryCenterY",
        layout.chrome_primary_center_y,
    );
    dump.int(
        "UiLayout.chromeSecondaryCenterX",
        layout.chrome_secondary_center_x,
    );
    dump.int(
        "UiLayout.chromeSecondaryCenterY",
        layout.chrome_secondary_center_y,
    );
    dump.int(
        "UiLayout.chromeTertiaryCenterX",
        layout.chrome_tertiary_center_x,
    );
    dump.int(
        "UiLayout.chromeTertiaryCenterY",
        layout.chrome_tertiary_center_y,
    );
    dump.raw(
        "UiLayout.currentMainMenuTextIds",
        match layout.current_main_menu_text_ids() {
            Some(ids) => encode_shorts(ids),
            None => "null".to_string(),
        },
    );
    dump.raw(
        "UiLayout.mainMenuTextIdsWithLoad",
        match &layout.main_menu_text_ids_with_load {
            Some(ids) => encode_shorts(ids),
            None => "null".to_string(),
        },
    );
    dump.raw(
        "UiLayout.mainMenuTextIdsWithoutLoad",
        match &layout.main_menu_text_ids_without_load {
            Some(ids) => encode_shorts(ids),
            None => "null".to_string(),
        },
    );
    dump.raw(
        "UiLayout.siteUrl",
        match &layout.site_url {
            Some(url) => format!("\"{url}\""),
            None => "null".to_string(),
        },
    );
    dump.int("UiLayout.uiLineHeight", ui_layout::UI_LINE_HEIGHT);
    dump.int("UiLayout.font1Height", layout.font1_height);
    dump.int("UiLayout.font1Glyph10Width", layout.font1_glyph10_width);
    dump.int(
        "UiLayout.menuTextBandHeight",
        ui_layout::MENU_TEXT_BAND_HEIGHT,
    );
    dump.int(
        "UiLayout.menuTransitionClipHeight",
        ui_layout::MENU_TRANSITION_CLIP_HEIGHT,
    );
    dump.int(
        "UiLayout.menuTransitionClipTopY",
        ui_layout::MENU_TRANSITION_CLIP_TOP_Y,
    );
    dump.int("UiLayout.menuCenterX", ui_layout::MENU_CENTER_X);
    dump.int("UiLayout.menuBaselineY", ui_layout::MENU_BASELINE_Y);
    dump.int("UiLayout.listTextX", layout.list_text_x);
    dump.int("UiLayout.listRowHeight", ui_layout::LIST_ROW_HEIGHT);
    // The nine shared screen slots. Only whether a slot is filled is
    // comparable, so an unfilled one reads `null` and a filled one `<ref>`.
    for (key, slot) in [
        (
            "UiLayout.confirmationDialogScreen",
            layout.confirmation_dialog_screen,
        ),
        ("UiLayout.informationScreen", layout.information_screen),
        ("UiLayout.listMenuScreen", layout.list_menu_screen),
        ("UiLayout.settingsScreen", layout.settings_screen),
        ("UiLayout.saveSlotScreen", layout.save_slot_screen),
        ("UiLayout.inventoryController", layout.inventory_controller),
        ("UiLayout.loadingScreen", layout.loading_screen),
        ("UiLayout.mainMenuScreen", layout.main_menu_screen),
        (
            "UiLayout.mainMenuScreenAlias",
            layout.main_menu_screen_alias(),
        ),
    ] {
        dump.raw(
            key,
            match slot {
                Some(_) => "<ref>".to_string(),
                None => "null".to_string(),
            },
        );
    }

    dump.int(
        "pack.available",
        game.resource_manager
            .bootstrap_input
            .as_ref()
            .map(|pack| pack.available())
            .unwrap_or(0) as i32,
    );

    Ok(dump.render("# scenario=data-pack"))
}

/// `World.parseLevel` over all 17 locations, matching `scenarioGameLevelParse`.
fn scenario_game_level_parse(archive: &Path) -> Result<String, String> {
    use stalker_game_xlat::{
        level_limits::level_record, world, world_runtime::RuntimeObjectRole, world_state::World,
    };

    let source = JarResourceSource::open(archive)
        .map_err(|error| format!("{}: {error}", archive.display()))?;
    let mut dump = Dump::new();
    let mut level = World::default();

    for location in 0..17i32 {
        let path = format!("/l{location}");
        let blob = source
            .open(&path)
            .ok_or_else(|| format!("the archive has no {path}"))?;
        world::parse_level(&mut level, blob);

        let prefix = format!("level{location}");
        dump.int(
            &format!("{prefix}.sublevelCount"),
            level.sublevel_count as i32,
        );
        dump.int(
            &format!("{prefix}.currentSublevelId"),
            level.current_sublevel_id as i32,
        );

        let mut digest = String::new();
        let bits = |value: f32| value.to_bits() as i32;
        for sublevel in 0..level.sublevel_count as usize {
            for value in &level.section_headers[sublevel] {
                digest.push_str(&format!("{} ", bits(*value)));
            }
            let viewpoints = level.viewpoint_count_by_sublevel[sublevel];
            digest.push_str(&format!("|{viewpoints}:"));
            for index in 0..viewpoints as usize {
                for value in &level.viewpoint_records[sublevel][index] {
                    digest.push_str(&format!("{} ", bits(*value)));
                }
            }
            let scenery = level.scenery_count_by_sublevel[sublevel];
            digest.push_str(&format!("|{scenery}:"));
            for index in 0..scenery as usize {
                for value in &level.scenery_instance_records[sublevel][index] {
                    digest.push_str(&format!("{} ", bits(*value)));
                }
            }
            let enemies = level.enemy_count_by_sublevel[sublevel];
            digest.push_str(&format!("|{enemies}:"));
            for index in 0..enemies as usize {
                for value in &level.enemy_spawn_records[sublevel][index] {
                    digest.push_str(&format!("{} ", bits(*value)));
                }
            }
            digest.push_str(&format!(
                "|{};",
                level.section_link_target_or_radiation_class[sublevel]
            ));
        }
        dump.raw(&format!("{prefix}.records"), format!("\"{digest}\""));
    }

    // loadObjectRegistry over the real /objects blob.
    let objects = source
        .open("/objects")
        .ok_or_else(|| "the archive has no /objects registry".to_string())?;
    level.objects_loaded = false;
    world::load_object_registry(&mut level, objects);
    let registry_entries = level
        .object_model_paths
        .iter()
        .position(Option::is_none)
        .unwrap_or(level.object_model_paths.len());
    dump.int("objects.entryCount", registry_entries as i32);

    let mut registry_digest = String::new();
    for entry in 0..registry_entries {
        registry_digest.push_str(&format!(
            "{}/{}/{}/{}/{}/{}/{}/{}/{},",
            level.object_types[entry],
            level.object_subtypes[entry],
            level.object_model_paths[entry].as_deref().unwrap_or("null"),
            level.object_texture_paths[entry]
                .as_deref()
                .unwrap_or("null"),
            level.character_attachment_node_ids[entry],
            level.character_initial_animation_time_units[entry],
            level.object_render_modes[entry],
            level.object_flags[entry],
            level.object_scales[entry].to_bits() as i32,
        ));
    }
    dump.raw("objects.entries", format!("\"{registry_digest}\""));

    // instantiateSublevelRuntime's ordered createRuntimeObject calls, for every
    // section of every level.
    let mut runtime_calls = String::new();
    for location in 0..17i32 {
        let path = format!("/l{location}");
        let blob = source
            .open(&path)
            .ok_or_else(|| format!("the archive has no {path}"))?;
        world::parse_level(&mut level, blob);
        for sublevel in 0..level.sublevel_count as usize {
            runtime_calls.push_str(&format!("L{location}s{sublevel}:"));
            for index in 0..level.scenery_count_by_sublevel[sublevel] as usize {
                runtime_calls.push_str(&format!(
                    "{}r{} ",
                    level.scenery_instance_records[sublevel][index][level_record::SCENERY_OBJECT_ID]
                        as i8,
                    RuntimeObjectRole::Scenery.serialized_code(),
                ));
            }
            for index in 0..level.interactive_count_by_sublevel[sublevel] as usize {
                runtime_calls.push_str(&format!(
                    "{}r{} ",
                    level.interactive_records[sublevel][index][level_record::INTERACTIVE_OBJECT_ID]
                        as i8,
                    RuntimeObjectRole::Interactive.serialized_code(),
                ));
            }
            for index in 0..level.enemy_count_by_sublevel[sublevel] as usize {
                runtime_calls.push_str(&format!(
                    "{}r{} ",
                    level.enemy_spawn_records[sublevel][index][level_record::ENEMY_OBJECT_ID] as i8,
                    RuntimeObjectRole::EnemyTemplate.serialized_code(),
                ));
            }
            for index in 0..level.oriented_prop_count_by_sublevel[sublevel] as usize {
                runtime_calls.push_str(&format!(
                    "{}r{} ",
                    level.oriented_prop_records[sublevel][index][level_record::PROP_OBJECT_ID]
                        as i8,
                    RuntimeObjectRole::OrientedProp.serialized_code(),
                ));
            }
            for index in 0..level.light_count_by_sublevel[sublevel] as usize {
                runtime_calls.push_str(&format!(
                    "{}r{} ",
                    level.light_instance_records[sublevel][index][level_record::LIGHT_OBJECT_ID]
                        as i8,
                    RuntimeObjectRole::Light.serialized_code(),
                ));
            }
            runtime_calls.push(';');
        }
    }
    dump.raw("runtime.createCalls", format!("\"{runtime_calls}\""));
    Ok(dump.render("# scenario=game-level-parse"))
}

/// `World`'s per-frame gameplay updates, matching `scenarioWorldUpdates`.
fn scenario_world_updates() -> Result<String, String> {
    use stalker_game_xlat::level_limits::level_record;
    use stalker_game_xlat::world_updates::*;

    let mut dump = Dump::new();
    let data = stalker_game_xlat::world_state::World {
        section_link_target_or_radiation_class: vec![-1i8, 0, 1, 5],
        enemy_count_by_sublevel: vec![0i8, 2, 3, 1],
        enemy_defeated_by_sublevel: vec![
            vec![],
            vec![false, false],
            vec![true, true, true],
            vec![false],
        ],
        viewpoint_count_by_sublevel: vec![0i8, 2, 2, 1],
        connection_yaw_degrees: vec![0.0, 45.0, -30.0],
        connection_min_pitch_degrees: vec![-20.0, -20.0, -20.0],
        connection_max_pitch_degrees: vec![20.0, 20.0, 20.0],
        connection_needs_no_item: vec![true, false, true],
        // `viewpointRequiredItemIds[1][1] = 130`: sublevel 1's second
        // connection is the locked one.
        viewpoint_required_item_ids: {
            let mut table = vec![vec![0i16; 4]; 4];
            table[1][1] = 130;
            table
        },
        interactive_count_by_sublevel: vec![0i8, 1, 2, 0],
        interactive_yaw_degrees: vec![0.0, 60.0],
        interactive_min_pitch_degrees: vec![-15.0, -15.0],
        interactive_max_pitch_degrees: vec![15.0, 15.0],
        ..Default::default()
    };
    let fresh = || stalker_game_xlat::world_state::World {
        sublevel_cleared_by_location: vec![vec![false; 8]; 17],
        connection_inside_aim_bounds: vec![false; 4],
        interactive_inside_aim_bounds: vec![false; 4],
        section_link_target_or_radiation_class: data.section_link_target_or_radiation_class.clone(),
        enemy_count_by_sublevel: data.enemy_count_by_sublevel.clone(),
        enemy_defeated_by_sublevel: data.enemy_defeated_by_sublevel.clone(),
        viewpoint_count_by_sublevel: data.viewpoint_count_by_sublevel.clone(),
        connection_yaw_degrees: data.connection_yaw_degrees.clone(),
        connection_min_pitch_degrees: data.connection_min_pitch_degrees.clone(),
        connection_max_pitch_degrees: data.connection_max_pitch_degrees.clone(),
        connection_needs_no_item: data.connection_needs_no_item.clone(),
        viewpoint_required_item_ids: data.viewpoint_required_item_ids.clone(),
        interactive_count_by_sublevel: data.interactive_count_by_sublevel.clone(),
        interactive_yaw_degrees: data.interactive_yaw_degrees.clone(),
        interactive_min_pitch_degrees: data.interactive_min_pitch_degrees.clone(),
        interactive_max_pitch_degrees: data.interactive_max_pitch_degrees.clone(),
        ..Default::default()
    };

    let mut radiation_world = stalker_game_xlat::world_state::World::default();
    let mut ticks = String::new();
    for now in [0i64, 999, 1000, 1001, 1999, 2000, 5000] {
        radiation_world.simulation_time_millis = now;
        let due = radiation_tick_due(&mut radiation_world);
        ticks.push_str(&format!(
            "{now}={}/{},",
            i32::from(due),
            radiation_world.last_radiation_tick_millis
        ));
    }
    dump.raw("world.radiationTickDue", format!("\"{ticks}\""));

    let mut damage = String::new();
    for sublevel in 1..=3usize {
        for anomaly in [0i8, 50, 51, 100] {
            for radiation in [0i8, 50, 100] {
                let mut world = stalker_game_xlat::world_state::World::default();
                world.current_sublevel_id = sublevel as i8;
                world.section_link_target_or_radiation_class =
                    data.section_link_target_or_radiation_class.clone();
                let mut player = stalker_game_xlat::game_state::GameState::default();
                player.fields.anomaly_defense_percent = anomaly;
                player.fields.radiation_defense_percent = radiation;
                let health = player.current_health;
                apply_radiation_damage_tick(
                    &mut world,
                    &mut player,
                    &mut stalker_game_xlat::hud::HudState::default(),
                    &mut Vec::new(),
                )
                .unwrap();
                let dealt = health as i32 - player.current_health as i32;
                damage.push_str(&format!("{sublevel}a{anomaly}r{radiation}={dealt},"));
            }
        }
    }
    dump.raw("world.radiationDamage", format!("\"{damage}\""));

    let mut drain = String::new();
    for remaining in [1i32, 100, 300, 20_000] {
        let mut world = stalker_game_xlat::world_state::World::default();
        world.current_sublevel_id = 0;
        world.frame_delta_millis = 100;
        world.section_link_target_or_radiation_class =
            data.section_link_target_or_radiation_class.clone();
        let mut player = stalker_game_xlat::game_state::GameState::default();
        player.fields.anti_radiation_protection_active = true;
        player.fields.anti_radiation_protection_remaining = remaining;
        update_radiation_damage(
            &mut world,
            &mut player,
            &mut stalker_game_xlat::hud::HudState::default(),
            &mut Vec::new(),
        )
        .unwrap();
        drain.push_str(&format!(
            "{remaining}={}/{},",
            i32::from(player.fields.anti_radiation_protection_active),
            player.fields.anti_radiation_protection_remaining
        ));
    }
    dump.raw("world.protectionDrain", format!("\"{drain}\""));

    let mut world = fresh();
    let mut clear_state = String::new();
    for sublevel in 0..=3usize {
        world.current_sublevel_id = sublevel as i8;
        update_sublevel_cleared(&mut world);
        clear_state.push_str(&format!(
            "{sublevel}={},",
            i32::from(world.sublevel_cleared_by_location[0][sublevel])
        ));
    }
    dump.raw("world.sublevelCleared", format!("\"{clear_state}\""));

    let mut world = fresh();
    world.current_sublevel_id = 1;
    world.sublevel_cleared_by_location[0][1] = true;
    world.visible_undefeated_enemy_count = 0;
    let mut proximity_hud = stalker_game_xlat::hud::HudState::default();
    let mut aim_scan = String::new();
    let mut yaw_tenths = -600i32;
    while yaw_tenths <= 600 {
        for pitch_tenths in [-201i32, -200, 0, 200, 201] {
            world.aim_yaw_degrees = yaw_tenths as f32 / 10.0;
            world.aim_pitch_degrees = pitch_tenths as f32 / 10.0;
            proximity_hud.interaction_lock_visible = false;
            update_nearby_connections(&mut world, &mut proximity_hud);
            aim_scan.push_str(&format!(
                "{}{}{},",
                i32::from(world.connection_inside_aim_bounds[0]),
                i32::from(world.connection_inside_aim_bounds[1]),
                i32::from(proximity_hud.interaction_lock_visible)
            ));
        }
        yaw_tenths += 25;
    }
    dump.raw("world.connectionAimScan", format!("\"{aim_scan}\""));

    let mut interactive_scan = String::new();
    let mut yaw_tenths = -100i32;
    while yaw_tenths <= 100 {
        world.aim_yaw_degrees = yaw_tenths as f32 / 10.0;
        world.aim_pitch_degrees = 0.0;
        update_nearby_interactives(&mut world);
        interactive_scan.push_str(&format!(
            "{},",
            i32::from(world.interactive_inside_aim_bounds[0])
        ));
        yaw_tenths += 5;
    }
    dump.raw(
        "world.interactiveAimScan",
        format!("\"{interactive_scan}\""),
    );

    // The two aim-bound solvers that fill the tables the scans above read.
    // Raw float bits, so a -0.0 pitch is visible, and so the two solvers'
    // opposite pitch-negation tests are compared rather than assumed alike.
    let mut aim_headers = vec![vec![0.0f32; 8]];
    aim_headers[0][level_record::SECTION_ANCHOR_X] = 10.0;
    aim_headers[0][level_record::SECTION_ANCHOR_Z] = 20.0;
    // Three destinations: viewpoint 0 goes nowhere -- its section decrements
    // below zero -- so its yaw becomes the -500 sentinel.
    let destinations: Vec<Vec<Vec<i8>>> = vec![vec![vec![0, 0], vec![2, 0], vec![3, 0]]];

    let mut connection_world = stalker_game_xlat::world_state::World {
        section_headers: aim_headers.clone(),
        viewpoint_destinations: destinations,
        viewpoint_records: vec![vec![vec![0.0f32; 12]; 3]],
        camera_position: vec![0.0, 1.6, 0.0],
        connection_yaw_degrees: vec![0.0; 3],
        connection_min_pitch_degrees: vec![0.0; 3],
        connection_max_pitch_degrees: vec![0.0; 3],
        ..Default::default()
    };
    let mut connection_geometry = String::new();
    for index in 0..3usize {
        for target_y in [-3.0f32, 0.0, 1.2, 1.6, 2.0, 8.0] {
            connection_world.viewpoint_records[0][index][level_record::VIEWPOINT_X] =
                3.0 + index as f32;
            connection_world.viewpoint_records[0][index][level_record::VIEWPOINT_Y] = target_y;
            connection_world.viewpoint_records[0][index][level_record::VIEWPOINT_Z] =
                4.0 - index as f32;
            compute_connection_aim_bounds(&mut connection_world, index as i8, 0)
                .expect("connection aim bounds");
            connection_geometry.push_str(&format!(
                "{index}y{}={}/{}/{},",
                target_y.to_bits() as i32,
                connection_world.connection_yaw_degrees[index].to_bits() as i32,
                connection_world.connection_min_pitch_degrees[index].to_bits() as i32,
                connection_world.connection_max_pitch_degrees[index].to_bits() as i32,
            ));
        }
    }
    dump.raw(
        "world.connectionAimGeometry",
        format!("\"{connection_geometry}\""),
    );

    let mut interactive_world = stalker_game_xlat::world_state::World {
        section_headers: aim_headers,
        interactive_records: vec![vec![vec![0.0f32; 8]; 2]],
        camera_position: vec![0.0, 1.6, 0.0],
        interactive_yaw_degrees: vec![0.0; 2],
        interactive_min_pitch_degrees: vec![0.0; 2],
        interactive_max_pitch_degrees: vec![0.0; 2],
        ..Default::default()
    };
    let mut interactive_geometry = String::new();
    for index in 0..2usize {
        for target_y in [-3.0f32, 0.0, 0.1, 1.6, 2.0, 8.0] {
            interactive_world.interactive_records[0][index][level_record::INTERACTIVE_X] =
                3.0 - index as f32;
            interactive_world.interactive_records[0][index][level_record::INTERACTIVE_Y] = target_y;
            interactive_world.interactive_records[0][index][level_record::INTERACTIVE_Z] =
                4.0 + index as f32;
            compute_interactive_aim_bounds(&mut interactive_world, index as i8, 0)
                .expect("interactive aim bounds");
            interactive_geometry.push_str(&format!(
                "{index}y{}={}/{}/{},",
                target_y.to_bits() as i32,
                interactive_world.interactive_yaw_degrees[index].to_bits() as i32,
                interactive_world.interactive_min_pitch_degrees[index].to_bits() as i32,
                interactive_world.interactive_max_pitch_degrees[index].to_bits() as i32,
            ));
        }
    }
    dump.raw(
        "world.interactiveAimGeometry",
        format!("\"{interactive_geometry}\""),
    );

    // findNearbyUsableSublevelConnection over the aim mask, the viewpoint the
    // player stands on, and whether the locked connection's quest item is
    // carried. The recorded index is dumped too, because a scan that accepts
    // nothing leaves it at its previous value rather than clearing it.
    let mut connection_scan = String::new();
    for standing in 0..2i8 {
        for mask in 0..4u8 {
            for carried in 0..2 {
                let mut world = fresh();
                world.current_sublevel_id = 1;
                world.current_connection_index = standing;
                world.connection_inside_aim_bounds =
                    vec![mask & 1 != 0, mask & 2 != 0, false, false];
                world.nearby_sublevel_connection_index = -100;
                let mut game_state = stalker_game_xlat::game_state::GameState::default();
                game_state.fields.quest_item_ids = if carried == 1 {
                    vec![-1, 130, -1, -1, -1]
                } else {
                    vec![-1; 5]
                };
                let found = find_nearby_usable_sublevel_connection(&mut world, &game_state);
                connection_scan.push_str(&format!(
                    "{standing}m{mask}q{carried}={}/{},",
                    i32::from(found),
                    world.nearby_sublevel_connection_index
                ));
            }
        }
    }
    dump.raw(
        "world.findNearbyConnection",
        format!("\"{connection_scan}\""),
    );

    // findNearbyDialogueTrigger. Interactive 1 always carries speaker code 12;
    // interactive 0's column is swept, including 65536.0, which the `(short)`
    // narrowing reads as zero -- inert -- rather than saturating.
    let mut trigger_records = vec![vec![], vec![], vec![vec![0.0f32; 8]; 2], vec![]];
    trigger_records[2][1][level_record::INTERACTIVE_TRIGGER_CODE] = 12.0;
    let mut trigger_scan = String::new();
    for mask in 0..4u8 {
        for code in [0.0f32, 12.9, -12.9, 65536.0] {
            trigger_records[2][0][level_record::INTERACTIVE_TRIGGER_CODE] = code;
            let mut world = fresh();
            world.current_sublevel_id = 2;
            world.interactive_inside_aim_bounds = vec![mask & 1 != 0, mask & 2 != 0, false, false];
            world.nearby_dialogue_trigger_index = -100;
            world.interactive_records = trigger_records.clone();
            let found =
                find_nearby_dialogue_trigger(&mut world).expect("World.findNearbyDialogueTrigger");
            trigger_scan.push_str(&format!(
                "{mask}c{}={}/{}/{},",
                code.to_bits() as i32,
                i32::from(found),
                world.nearby_dialogue_trigger_index,
                get_dialogue_trigger_code(&world, 0).expect("World.getDialogueTriggerCode"),
            ));
        }
    }
    dump.raw(
        "world.findNearbyDialogueTrigger",
        format!("\"{trigger_scan}\""),
    );

    // `updateEnemyVisibility` is not compared here: it tail-calls
    // `updateEnemyRuntime`, which is unported and mutates the same rendering
    // flags. Its own logic is unit-tested; see docs/PORT_PROGRESS.md.
    //
    // `updateActiveEnemyAimBounds` has no such tail call.
    let record = |connection: f32| {
        let mut columns = vec![0.0f32; 16];
        columns[level_record::ENEMY_CONNECTION_INDEX] = connection;
        columns
    };
    let enemy_spawn_records = vec![
        vec![],
        vec![record(1.0), record(2.0), record(2.0)],
        vec![],
        vec![],
    ];
    let enemy_yaw_degrees = vec![0.0, 45.0, -30.0];
    let enemy_min_pitch_degrees = vec![-10.0, -10.0, -10.0];
    let enemy_max_pitch_degrees = vec![10.0, 10.0, 10.0];
    let enemy_movement_direction = vec![0, -1, 1];
    let mut enemy_aim = String::new();
    for active in -1..3i8 {
        let mut yaw_tenths = -500i32;
        while yaw_tenths <= 500 {
            for pitch_tenths in [-151i32, -150, 0, 150, 151] {
                let mut world = stalker_game_xlat::world_state::World {
                    enemy_yaw_degrees: enemy_yaw_degrees.clone(),
                    enemy_min_pitch_degrees: enemy_min_pitch_degrees.clone(),
                    enemy_max_pitch_degrees: enemy_max_pitch_degrees.clone(),
                    enemy_movement_direction: enemy_movement_direction.clone(),
                    enemy_inside_aim_bounds: vec![false; 4],
                    active_enemy_index: active,
                    ..Default::default()
                };
                world.aim_yaw_degrees = yaw_tenths as f32 / 10.0;
                world.aim_pitch_degrees = pitch_tenths as f32 / 10.0;
                update_active_enemy_aim_bounds(&mut world);
                enemy_aim.push_str(&format!(
                    "{}{}{},",
                    i32::from(world.enemy_inside_aim_bounds[0]),
                    i32::from(world.enemy_inside_aim_bounds[1]),
                    i32::from(world.enemy_inside_aim_bounds[2])
                ));
            }
            yaw_tenths += 50;
        }
    }
    dump.raw("world.enemyAimBounds", format!("\"{enemy_aim}\""));

    // `updateEnemyVisibility` tail-calls `updateEnemyRuntime`, whose final loop
    // overwrites every rendering flag with an active-or-defeated rule. Two of
    // its paths need a loaded world; both are derived, not tabulated.
    let mut visibility = String::new();
    for connection in 0..3i8 {
        for active in -1..3i8 {
            for defeated_mask in 0..8u8 {
                let defeated_flags = [
                    defeated_mask & 1 != 0,
                    defeated_mask & 2 != 0,
                    defeated_mask & 4 != 0,
                ];
                let mut world = stalker_game_xlat::world_state::World {
                    current_sublevel_id: 1,
                    current_connection_index: connection,
                    enemy_count_by_sublevel: vec![0i8, 3, 0, 0],
                    enemy_defeated_by_sublevel: vec![
                        vec![],
                        defeated_flags.to_vec(),
                        vec![],
                        vec![],
                    ],
                    enemy_spawn_records: enemy_spawn_records.clone(),
                    enemy_visible_at_current_viewpoint: vec![false; 4],
                    sublevel_cleared_by_location: vec![vec![false; 8]; 17],
                    active_enemy_index: active,
                    ..Default::default()
                };
                world.enemy_model_groups = (0..3)
                    .map(|_| Some(world.scene.create(stalker_me::m3g::NodeKind::Group)))
                    .collect();
                if enemy_runtime_needs_world(&world) {
                    visibility.push_str(&format!(
                        "{connection}a{active}d{defeated_mask}=NullPointerException,"
                    ));
                    continue;
                }
                update_enemy_visibility(&mut world, false);
                apply_enemy_rendering_override(&mut world, false);
                let rendering = world
                    .enemy_model_groups
                    .iter()
                    .map(|node| world.scene.get(node.unwrap()).rendering_enabled)
                    .collect::<Vec<_>>();
                visibility.push_str(&format!(
                    "{connection}a{active}d{defeated_mask}={}{}{}/{},",
                    i32::from(rendering[0]),
                    i32::from(rendering[1]),
                    i32::from(rendering[2]),
                    world.visible_undefeated_enemy_count
                ));
            }
        }
    }
    dump.raw("world.enemyVisibility", format!("\"{visibility}\""));

    // A zero stance column short-circuits before `canEnemyAttack`. Keep its
    // visibility array deliberately empty: eager predicate evaluation panics,
    // while Java completes the frame and leaves no active enemy.
    let mut short_circuit_world = stalker_game_xlat::world_state::World {
        current_sublevel_id: 0,
        current_location_id: 0,
        enemy_count_by_sublevel: vec![1],
        enemy_defeated_by_sublevel: vec![vec![false]],
        enemy_spawn_records: vec![vec![vec![0.0; 16]]],
        enemy_visible_at_current_viewpoint: Vec::new(),
        active_enemy_index: -1,
        dying_enemy_index: -1,
        ..Default::default()
    };
    let group = short_circuit_world
        .scene
        .create(stalker_me::m3g::NodeKind::Group);
    short_circuit_world.enemy_model_groups[0] = Some(group);
    let mut short_circuit_platform = stalker_game_xlat::platform_util::PlatformUtilState::new(
        &stalker_platform::VirtualClock::new(0),
    );
    let mut short_circuit_state = stalker_game_xlat::game_state::GameState::new();
    stalker_game_xlat::enemy_runtime::update_enemy_runtime(
        &mut short_circuit_world,
        &mut short_circuit_platform,
        &mut short_circuit_state,
    )
    .expect("enemy attack short circuit");
    dump.raw(
        "world.enemyAttackShortCircuit",
        format!("\"ok/{}\"", short_circuit_world.active_enemy_index),
    );

    // The enemy geometry helpers and the two readiness defects.
    let axis = [-2.0f32, -1.0, 0.0, 1.0, 2.5];
    let mut angles = String::new();
    for first_x in axis {
        for first_y in axis {
            for second_x in axis {
                let value = angle_between_2d_rays(0.0, 0.0, first_x, first_y, second_x, 1.0);
                angles.push_str(&format!("{},", value.to_bits() as i32));
            }
        }
    }
    dump.raw("world.angle2d", format!("\"{angles}\""));

    let mut angles3 = String::new();
    for first_x in axis {
        for second_y in axis {
            let value =
                angle_between_3d_rays(0.0, 0.0, 0.0, first_x, 1.0, 0.5, 1.0, second_y, -0.5);
            angles3.push_str(&format!("{},", value.to_bits() as i32));
        }
    }
    dump.raw("world.angle3d", format!("\"{angles3}\""));

    let mut signs = String::new();
    for ax in axis {
        for ay in axis {
            for bx in axis {
                let first = difference_2d(0.0, 0.0, ax, ay);
                let second = difference_2d(0.0, 0.0, bx, 1.0);
                signs.push_str(&format!("{},", orientation_sign(first, second)));
            }
        }
    }
    dump.raw("world.orientationSigns", format!("\"{signs}\""));

    let ready_enemy_count = vec![0i8, 3, 0, 0];
    let ready_enemy_defeated = vec![vec![], vec![false; 3], vec![], vec![]];
    let deadlines = [1000i32, 1000, 1000, 1000];
    let mut ready = String::new();
    for defeated in 0..=3i32 {
        for now in [999i64, 1000, 2999, 3000] {
            for index in -1..2i8 {
                let world = stalker_game_xlat::world_state::World {
                    current_sublevel_id: 1,
                    simulation_time_millis: now,
                    enemy_count_by_sublevel: ready_enemy_count.clone(),
                    enemy_defeated_by_sublevel: ready_enemy_defeated.clone(),
                    defeated_enemy_count: defeated as i8,
                    enemy_movement_cycle_ends_at_millis: deadlines.to_vec(),
                    ..Default::default()
                };
                let is_ready = is_enemy_movement_ready(&world, index);
                ready.push_str(&format!(
                    "{defeated}t{now}i{index}={},",
                    i32::from(is_ready)
                ));
            }
        }
    }
    dump.raw("world.movementReady", format!("\"{ready}\""));

    let attack_enemy_count = vec![0i8, 3, 0, 0];
    let attack_enemy_defeated = vec![vec![], vec![false, false, true], vec![], vec![]];
    let attack_deadlines = [0i32, 100_000, 0, 0];
    let mut attack = String::new();
    for active in -1..3i8 {
        for asked in 0..3i8 {
            let world = stalker_game_xlat::world_state::World {
                current_sublevel_id: 1,
                simulation_time_millis: 1000,
                enemy_count_by_sublevel: attack_enemy_count.clone(),
                enemy_defeated_by_sublevel: attack_enemy_defeated.clone(),
                enemy_visible_at_current_viewpoint: vec![true, true, true, false],
                active_enemy_index: active,
                defeated_enemy_count: 1,
                enemy_movement_cycle_ends_at_millis: attack_deadlines.to_vec(),
                ..Default::default()
            };
            let can = can_enemy_attack(&world, asked);
            attack.push_str(&format!("{active}q{asked}={},", i32::from(can)));
        }
    }
    dump.raw("world.canEnemyAttack", format!("\"{attack}\""));

    // computeEnemyAimBounds over every viewpoint slot and a camera-height
    // sweep, dumped as raw float bits -- which is what catches the -0.0 yaw a
    // decimal rendering would hide.
    let mut aim_record = vec![0.0f32; 16];
    aim_record[level_record::ENEMY_X] = 3.0;
    aim_record[level_record::ENEMY_Z] = 4.0;
    aim_record[level_record::ENEMY_GROUND_Y] = 0.0;
    aim_record[2] = 1.0;
    aim_record[3] = 2.0;
    aim_record[4] = -1.0;
    aim_record[5] = 5.0;
    let mut bounds = String::new();
    for slot in 0..5i8 {
        for height in [-5.0f32, 0.0, 1.0, 1.8, 2.0, 10.0] {
            let mut world = stalker_game_xlat::world_state::World {
                enemy_spawn_records: vec![vec![aim_record.clone()]],
                section_headers: vec![vec![10.0f32, 0.0, 20.0]],
                camera_position: vec![0.0, height, 0.0],
                enemy_yaw_degrees: vec![0.0; 4],
                enemy_min_pitch_degrees: vec![0.0; 4],
                enemy_max_pitch_degrees: vec![0.0; 4],
                ..Default::default()
            };
            compute_enemy_aim_bounds(&mut world, 0, 0, slot).expect("enemy aim bounds");
            bounds.push_str(&format!(
                "{slot}h{}={}/{}/{}/{},",
                height.to_bits() as i32,
                world.enemy_yaw_degrees[0].to_bits() as i32,
                world.enemy_min_pitch_degrees[0].to_bits() as i32,
                world.enemy_max_pitch_degrees[0].to_bits() as i32,
                i32::from(world.enemy_aim_uses_low_target)
            ));
        }
    }
    dump.raw("world.enemyAimGeometry", format!("\"{bounds}\""));

    // animateEnemyMovement across both cycle lengths, every stance, and a
    // sweep over the cycle. The lit half of the strobe needs a character model,
    // which is derived rather than tabulated.
    let mut movement_record = vec![0.0f32; 16];
    movement_record[level_record::ENEMY_GROUND_Y] = 1.5;
    let movement_spawn_records = vec![vec![movement_record]];
    let mut movement = String::new();
    for cycle in [2000i32, 500] {
        for stance in 0..5i8 {
            let mut now = 0i64;
            while now <= (cycle + 200) as i64 {
                let deadlines = [cycle, 0, 0, 0];
                let mut world = stalker_game_xlat::world_state::World {
                    current_sublevel_id: 0,
                    simulation_time_millis: now,
                    enemy_spawn_records: movement_spawn_records.clone(),
                    enemy_current_positions: vec![vec![4.0, 0.0, 8.0]],
                    enemy_motion_start_positions: vec![vec![0.0, 0.0, 0.0]],
                    enemy_movement_cycle_ends_at_millis: deadlines.to_vec(),
                    enemy_movement_direction: vec![3, 0, 0, 0],
                    enemy_movement_cycle_millis: cycle,
                    ..Default::default()
                };
                if movement_needs_character_model(&world, 0) {
                    movement.push_str(&format!("{cycle}s{stance}t{now}=NullPointerException,"));
                    now += 100;
                    continue;
                }
                let group = world.scene.create(stalker_me::m3g::NodeKind::Group);
                world.enemy_model_groups[0] = Some(group);
                let muzzle = world.scene.create(stalker_me::m3g::NodeKind::Group);
                world.muzzle_flash_sprite = Some(muzzle);
                world.active_enemy_index = 0;
                stalker_game_xlat::enemy_runtime::animate_enemy_movement(&mut world, 0, stance)
                    .map_err(|error| error.to_string())?;
                movement.push_str(&format!(
                    "{cycle}s{stance}t{now}={}/{}/{},",
                    world.enemy_movement_direction[0],
                    i32::from(world.enemy_damage_window_active),
                    i32::from(world.scene.get(muzzle).rendering_enabled)
                ));
                now += 100;
            }
        }
    }
    dump.raw("world.enemyMovement", format!("\"{movement}\""));

    let mut death_world = stalker_game_xlat::world_state::World::default();
    let death_group = death_world.scene.create(stalker_me::m3g::NodeKind::Group);
    death_world.enemy_model_groups[0] = Some(death_group);
    death_world.enemy_death_animation_ends_at_millis[0] = i32::MIN.wrapping_add(500);
    death_world.simulation_time_millis = 0;
    stalker_game_xlat::enemy_runtime::animate_enemy_death(&mut death_world, 0, 0)
        .map_err(|error| error.to_string())?;
    dump.int(
        "world.enemyDeathIntWrap",
        death_world.scene.get(death_group).animate_time,
    );

    let mut position_world = stalker_game_xlat::world_state::World {
        enemy_current_positions: vec![vec![0.0; 3]; 2],
        ..Default::default()
    };
    let position_group = position_world
        .scene
        .create(stalker_me::m3g::NodeKind::Group);
    position_world.enemy_model_groups[1] = Some(position_group);
    stalker_game_xlat::enemy_runtime::set_enemy_position(&mut position_world, 1, 1.0, 2.0, 3.0)
        .map_err(|error| error.to_string())?;
    dump.raw(
        "world.setEnemyPosition",
        format!(
            "\"{}/{}/{}\"",
            position_world.enemy_current_positions[1][0].to_bits() as i32,
            position_world.enemy_current_positions[1][1].to_bits() as i32,
            position_world.enemy_current_positions[1][2].to_bits() as i32
        ),
    );

    // drawWorld over every mode. Only the three LCDUI steps land on the
    // recording Graphics; bindTarget/render/releaseTarget go to Graphics3D.
    let mut world_draw = String::new();
    for code in [-2i16, 0, 1, 2, 3, 4, 5, 9, 11, 13, 14] {
        let mode = stalker_game_xlat::world_mode::WorldMode::from_serialized_code(code)?;
        let mut world = fresh();
        world.world_mode = mode;
        world.background_color = 0x336699;
        let mut steps = Vec::new();
        draw_world(&world, &mut steps);
        let lcdui = steps
            .iter()
            .filter(|step| {
                matches!(
                    step,
                    DrawWorldStep::SetClip { .. }
                        | DrawWorldStep::SetColor(_)
                        | DrawWorldStep::FillRect { .. }
                )
            })
            .count();
        let ticked = steps.contains(&DrawWorldStep::RecordFrame);
        world_draw.push_str(&format!("{code}={lcdui}/{},", i32::from(ticked)));
    }
    dump.raw("world.drawWorld", format!("\"{world_draw}\""));

    Ok(dump.render("# scenario=world-updates"))
}

/// `PlatformUtil.readPackedPngImage` over `/g2d`, matching `scenarioPackedPng`.
fn scenario_packed_png(archive: &Path) -> Result<String, String> {
    let source = JarResourceSource::open(archive)
        .map_err(|error| format!("{}: {error}", archive.display()))?;
    let packed = source
        .open("/g2d")
        .ok_or_else(|| "the archive has no /g2d pack".to_string())?;

    let mut input = DataInputStream::new(packed);
    let mut dump = Dump::new();
    let mut image_index = 0;
    while let Ok(png) = stalker_game_xlat::platform_util::read_packed_png_image(&mut input) {
        // A stream that has run dry still emits the 20 framing bytes.
        if png.len() <= 20 {
            break;
        }
        let mut digest = String::new();
        for value in &png {
            digest.push_str(&format!("{} ", *value as i8));
        }
        dump.int(&format!("png{image_index}.length"), png.len() as i32);
        dump.raw(&format!("png{image_index}.bytes"), format!("\"{digest}\""));
        image_index += 1;
        if image_index > 64 {
            break;
        }
    }
    dump.int("png.count", image_index);

    Ok(dump.render("# scenario=packed-png"))
}

/// The three self-contained screen state machines, matching
/// `scenarioScreenState`.
fn scenario_screen_state(archive: &Path) -> Result<String, String> {
    use stalker_game_xlat::application::{self, Runtime};
    use stalker_game_xlat::screen_state::{
        key_code, screen_action, ListMenuScreen, PlayerNameScreen, LIST_ROW_HEIGHT,
    };
    use stalker_game_xlat::screens::ListMenuExtra;

    let source = JarResourceSource::open(archive)
        .map_err(|error| format!("{}: {error}", archive.display()))?;
    let pack = source
        .open("/d")
        .ok_or_else(|| "the archive has no /d data pack".to_string())?;

    let mut game = Game::new();
    game.resource_manager = resource_manager::ResourceManagerState::new();
    let mut input = DataInputStream::new(pack);
    bitmap_font::load_font(&mut game.bitmap_font, &mut input, 0)
        .map_err(|error| format!("loadFont(0): {error}"))?;
    bitmap_font::load_font(&mut game.bitmap_font, &mut input, 1)
        .map_err(|error| format!("loadFont(1): {error}"))?;
    bitmap_font::load_text_table(&mut game.bitmap_font, &mut input)
        .map_err(|error| format!("loadTextTable: {error}"))?;
    resource_manager::read_sprite_tables(
        &mut game.resource_manager,
        &mut game.ui_layout,
        &mut input,
    );

    let mut dump = Dump::new();
    // TextId.ABCDEFGHIJKLMNOPQRSTUVWXYZ_60 -- the on-screen alphabet.
    let glyphs = bitmap_font::require_text_glyphs(&game.bitmap_font, 60)
        .map_err(|error| format!("textGlyphs(60): {error}"))?;
    dump.int("screen.glyphCount", glyphs.len() as i32);

    let mut cursor = String::new();
    for key in [
        key_code::NAV_UP,
        key_code::NAV_DOWN,
        key_code::NAV_LEFT,
        key_code::NAV_RIGHT,
    ] {
        for start in 0..glyphs.len() as i8 {
            let mut screen = PlayerNameScreen {
                selected_glyph_index: start,
                ..Default::default()
            };
            screen
                .key_pressed(key, &game.bitmap_font)
                .map_err(|error| format!("PlayerNameScreen.keyPressed: {error}"))?;
            cursor.push_str(&format!("{key}@{start}={},", screen.selected_glyph_index));
        }
    }
    dump.raw("screen.glyphCursor", format!("\"{cursor}\""));

    let mut screen = PlayerNameScreen {
        selected_glyph_index: 3,
        ..Default::default()
    };
    let mut typing = String::new();
    for _ in 0..12 {
        screen
            .key_pressed(key_code::NAV_FIRE, &game.bitmap_font)
            .map_err(|error| format!("PlayerNameScreen.keyPressed: {error}"))?;
        typing.push_str(&format!("{},", screen.name_length));
    }
    let mut buffer = String::new();
    for glyph in screen.name_buffer {
        buffer.push_str(&format!("{glyph},"));
    }
    dump.raw("screen.nameLengths", format!("\"{typing}\""));
    dump.raw("screen.nameBuffer", format!("\"{buffer}\""));

    let mut backspace = String::new();
    for _ in 0..10 {
        screen
            .key_pressed(key_code::SOFT_LEFT, &game.bitmap_font)
            .map_err(|error| format!("PlayerNameScreen.keyPressed: {error}"))?;
        backspace.push_str(&format!("{},", screen.name_length));
    }
    dump.raw("screen.nameBackspace", format!("\"{backspace}\""));

    // Drive the live Application-owned SettingsScreen and SaveSlotScreen
    // representations. The former standalone screen_state models were
    // oracle-only second implementations and could agree with Java while the
    // production router was wrong.
    let mut runtime = Runtime::new(game.clone());
    let screen_clock = stalker_platform::VirtualClock::new(1_000);
    let mut screen_world = stalker_game_xlat::world_state::World::default();
    let mut toggles = String::new();
    for sound in 0..2i8 {
        for vibration in 0..2i8 {
            for item in 0..2i32 {
                if let ListMenuExtra::Settings(values) = &mut runtime.settings.extra {
                    *values = vec![sound, vibration];
                }
                runtime.settings.list.selected_item_index = item;
                application::settings_key_pressed(
                    &mut runtime,
                    screen_action::FIRE,
                    &source,
                    &mut screen_world,
                    &screen_clock,
                )
                .map_err(|error| format!("SettingsScreen.keyPressed: {error}"))?;
                let ListMenuExtra::Settings(values) = &runtime.settings.extra else {
                    return Err("SettingsScreen lost its settingValues owner".to_string());
                };
                toggles.push_str(&format!(
                    "{sound}{vibration}{item}:{}/{}/{}/{},",
                    values[0],
                    values[1],
                    i32::from(runtime.audio.sound_enabled),
                    i32::from(runtime.audio.vibration_enabled),
                ));
            }
        }
    }
    dump.raw("screen.settingToggles", format!("\"{toggles}\""));

    // `FramedScreen.contentHeight` / `UiLayout.listRowHeight` drive the visible
    // span. `itemCount` is the binding constraint here, but use the real
    // derived row height regardless.
    const CONTENT_HEIGHT: i32 = 109;
    runtime.framed.content_height = CONTENT_HEIGHT;
    runtime.app.player_count = 0;
    let mut appended = String::new();
    for index in 0..3i8 {
        application::append_profile_name(&mut runtime, vec![index + 1])
            .map_err(|error| format!("appendProfileName: {error}"))?;
        appended.push_str(&format!(
            "{}/{}/{},",
            runtime.app.player_count,
            runtime.save_slot.list.item_count,
            runtime.save_slot.list.visible_row_span
        ));
    }
    dump.raw("screen.profileAppend", format!("\"{appended}\""));

    application::remove_profile_at(&mut runtime, 0)
        .map_err(|error| format!("removeProfileAt: {error}"))?;
    let mut remaining = String::new();
    let ListMenuExtra::SaveSlot(profile_names) = &runtime.save_slot.extra else {
        return Err("SaveSlotScreen lost its profileNames owner".to_string());
    };
    for name in profile_names {
        remaining.push_str(&match name {
            Some(bytes) => format!("{},", bytes[0]),
            None => "null,".to_string(),
        });
    }
    dump.raw("screen.profileAfterRemove", format!("\"{remaining}\""));
    dump.int(
        "screen.profileCountAfterRemove",
        runtime.app.player_count as i32,
    );
    dump.int(
        "screen.selectedAfterRemove",
        runtime.app.selected_player_profile_index as i32,
    );

    // ListMenuScreen navigation over every context, direction and start row.
    let font_height = bitmap_font::font_height(&game.bitmap_font, 0)
        .map_err(|error| format!("fontHeight(0): {error}"))?;
    let mut navigation = String::new();
    for context in 0..5i8 {
        for locations in [0i32, 3] {
            for key in [
                screen_action::UP,
                screen_action::DOWN,
                key_code::DIGIT_2,
                key_code::DIGIT_8,
            ] {
                for start in 0..8i32 {
                    let mut list = ListMenuScreen {
                        selected_item_index: start,
                        visible_row_span: 3,
                        item_count: 8,
                        item_text_ids: vec![1; 16],
                        extra_height_by_item: vec![0; 16],
                        ..Default::default()
                    };
                    let mut world = stalker_game_xlat::game_state::GameState::default();
                    world.fields.available_map_location_count = locations as i8;
                    list.key_pressed(key, context, &world, LIST_ROW_HEIGHT, font_height)
                        .map_err(|error| format!("ListMenuScreen.keyPressed: {error}"))?;
                    navigation.push_str(&format!(
                        "{context}l{locations}k{key}@{start}={}/{}/{}/{},",
                        list.selected_item_index,
                        list.first_visible_item_index,
                        list.scroll_offset_y,
                        list.redraw_mode
                    ));
                }
            }
        }
    }
    dump.raw("screen.listNavigation", format!("\"{navigation}\""));

    // `fitEndIndex` and the `ScrollableTextScreen` wrap loop built on it. The
    // retail bytecode exits its exception handler with `glyphs.length - 1`;
    // this sweep guards both the fitting result and the caller's progress.
    let probe: Vec<i8> = (0..8i8).collect();
    let mut fitting = String::new();
    for width in [1i32, 2, 4, 8, 16, 32, 64, 1000] {
        for first in 0..4i32 {
            let outcome =
                bitmap_font::fit_end_index(&game.bitmap_font, 1, &probe, first, width).to_string();
            fitting.push_str(&format!("{width}@{first}={outcome},"));
        }
    }
    dump.raw("screen.fitEndIndex", format!("\"{fitting}\""));

    let mut wrap_loop = String::new();
    for width in [1i32, 4, 16, 64, 1000] {
        let mut line_start = 0i32;
        let mut lines = 0i32;
        let outcome = loop {
            let end = bitmap_font::fit_end_index(&game.bitmap_font, 1, &probe, line_start, width);
            lines += 1;
            if line_start == end || lines > 1000 {
                break "SPINS".to_string();
            }
            line_start = end;
            if end >= probe.len() as i32 - 1 {
                break format!("lines={lines}");
            }
        };
        wrap_loop.push_str(&format!("{width}={outcome},"));
    }
    dump.raw("screen.wrapLoopTerminates", format!("\"{wrap_loop}\""));

    // ItemCarousel over every context, direction, cursor and item count.
    use stalker_game_xlat::item_carousel::{
        carousel_context, item_sprite_id, CarouselStatics, ItemCarousel,
    };
    let mut inventories = stalker_game_xlat::game_state::GameState::default();
    inventories.fields.inventory_item_ids = vec![10, 11, 12, 13, 0, 0, 0, 0];
    inventories.fields.inventory_item_count = 4;
    inventories.fields.pickup_item_ids = Some(vec![20, 21, 0, 0]);
    inventories.fields.merchant_item_ids = Some(vec![30, 31, 32, 0]);
    inventories.fields.equipped_item_ids_by_slot = vec![-1; 7];
    let carousel_width = |item: i16| -> i32 {
        resource_manager::composite_width(&game.resource_manager, item_sprite_id(item))
    };
    let inventory_clock = stalker_platform::VirtualClock::new(1_000);
    let mut strip = String::new();
    for context in [
        carousel_context::EQUIPMENT,
        carousel_context::TRANSFER_PLAYER,
        carousel_context::TRANSFER_PICKUP,
        carousel_context::TRADE_PLAYER,
        carousel_context::TRADE_MERCHANT,
        2,
    ] {
        for items in 1..=4i32 {
            for key in [screen_action::LEFT, screen_action::RIGHT] {
                for at in 0..4i32 {
                    let mut carousel = ItemCarousel {
                        player_item_count: items,
                        content_width: 80,
                        ..ItemCarousel::new(0, 0, 60, 40)
                    };
                    let mut statics = CarouselStatics {
                        context,
                        player_selected_index: at,
                        counterparty_selected_index: at,
                        counterparty_item_count: items,
                    };
                    carousel
                        .key_pressed(
                            key,
                            &mut statics,
                            &inventories,
                            &carousel_width,
                            &mut stalker_game_xlat::scrollable_text::ScrollableTextGlobals::default(
                            ),
                            &inventory_clock,
                            &mut |_| Ok(()),
                            &mut stalker_game_xlat::game_canvas::GameCanvasState::default(),
                        )
                        .unwrap();
                    strip.push_str(&format!(
                        "{context}n{items}k{key}@{at}={}/{}/{}/{},",
                        statics.player_selected_index,
                        statics.counterparty_selected_index,
                        carousel.selected_item_offset_x,
                        carousel.scroll_offset_x
                    ));
                }
            }
        }
    }
    dump.raw("screen.carousel", format!("\"{strip}\""));

    // MainMenuScreen's label carousel and its animation guards.
    use stalker_game_xlat::main_menu::{menu_animation_state, MainMenuScreen};
    let mut carousel_trace = String::new();
    for state in [
        menu_animation_state::SCROLL_FORWARD,
        menu_animation_state::SCROLL_BACKWARD,
        menu_animation_state::STABLE,
        menu_animation_state::DEFERRED_CONSTRUCTION,
    ] {
        for first in 0..2i32 {
            for at in 0..6i32 {
                for forward in 0..2 {
                    let mut screen = MainMenuScreen {
                        menu_item_count: 6,
                        first_selectable_index: first,
                        selected_index: at,
                        previous_selected_index: -1,
                        animation_state: state,
                        outgoing_label_x: 30,
                        incoming_label_x: 0,
                        ..Default::default()
                    };
                    if forward == 1 {
                        screen.move_next();
                    } else {
                        screen.move_previous();
                    }
                    carousel_trace.push_str(&format!(
                        "{state}f{first}@{at}d{forward}={}/{}/{}/{}/{},",
                        screen.selected_index,
                        screen.previous_selected_index,
                        screen.animation_state,
                        screen.outgoing_label_x,
                        screen.incoming_label_x
                    ));
                }
            }
        }
    }
    dump.raw("screen.mainMenuCarousel", format!("\"{carousel_trace}\""));

    let mut variant = MainMenuScreen::default();
    variant.initialize();
    variant
        .select_menu_variant(false, &mut game.ui_layout)
        .expect("menu initialized");
    dump.int("screen.menuCountWithoutProfiles", variant.menu_item_count);
    variant
        .select_menu_variant(true, &mut game.ui_layout)
        .expect("menu initialized");
    dump.int("screen.menuCountWithProfiles", variant.menu_item_count);

    // InventoryController routing, the attribute cursor, and the equip toggle.
    use stalker_game_xlat::inventory_screens::{
        CharacterScreen, EquipmentScreen, InventoryController, CHILD_BY_CONTEXT,
    };
    let child_name = |child: stalker_game_xlat::inventory_screens::InventoryChild| match child {
        stalker_game_xlat::inventory_screens::InventoryChild::EmptyScene => "EmptySceneScreen",
        stalker_game_xlat::inventory_screens::InventoryChild::Equipment => "EquipmentScreen",
        stalker_game_xlat::inventory_screens::InventoryChild::Character => "CharacterScreen",
        stalker_game_xlat::inventory_screens::InventoryChild::ItemTransfer => "ItemTransferScreen",
        stalker_game_xlat::inventory_screens::InventoryChild::Trade => "TradeScreen",
    };
    let mut routing = String::new();
    for context in -1..=8i8 {
        let mut controller = InventoryController::default();
        let rendered = match controller.activate(context) {
            Ok(_) => child_name(CHILD_BY_CONTEXT[context as usize]).to_string(),
            Err(_) => "ArrayIndexOutOfBoundsException".to_string(),
        };
        routing.push_str(&format!("{context}={rendered},"));
    }
    dump.raw("screen.inventoryRouting", format!("\"{routing}\""));

    let mut attributes = String::new();
    for key in [screen_action::UP, screen_action::DOWN] {
        for start in -1..=3i8 {
            let mut character = CharacterScreen {
                selected_attribute_index: start,
                ..Default::default()
            };
            character.key_pressed(key);
            attributes.push_str(&format!(
                "{key}@{start}={},",
                character.selected_attribute_index
            ));
        }
    }
    dump.raw("screen.attributeCursor", format!("\"{attributes}\""));

    // Drive CharacterScreen's key handler, then consume the request through
    // the translated InventoryController adapter. This distinguishes its
    // SOFT_LEFT-only activation rule from Equipment's SOFT_LEFT/FIRE pair.
    let mut character_upgrades = String::new();
    for key in [screen_action::SOFT_LEFT, screen_action::FIRE] {
        for attribute in 0..stalker_game_xlat::character_attribute::COUNT as i8 {
            let mut state = stalker_game_xlat::game_state::GameState::new();
            let mut timing = stalker_game_xlat::hud::HudTimingState::default();
            let mut world = stalker_game_xlat::world_state::World::default();
            stalker_game_xlat::inventory::reset_for_new_game(&mut state, &mut timing, &mut world)
                .unwrap();
            state.fields.player_level = 1;
            let mut character = CharacterScreen {
                selected_attribute_index: attribute,
                ..Default::default()
            };
            let (_, requested) = character.key_pressed(key);
            if let Some(requested) = requested {
                stalker_game_xlat::inventory::upgrade_attribute(&mut state, requested).unwrap();
            }
            character_upgrades.push_str(&format!(
                "{key}@{attribute}={}/{}/{}/{}/{}/{},",
                state.fields.attribute_upgrade_counts[0],
                state.fields.attribute_upgrade_counts[1],
                state.fields.attribute_upgrade_counts[2],
                state.fields.weapon_accuracy_percent,
                state.fields.maximum_health,
                state.fields.maximum_carry_weight_tenths,
            ));
        }
    }
    dump.raw(
        "screen.characterUpgrade",
        format!("\"{character_upgrades}\""),
    );

    let mut equip_state = stalker_game_xlat::game_state::GameState::new();
    let mut equip_world = stalker_game_xlat::world_state::World::default();
    stalker_game_xlat::inventory::reset_for_new_game(
        &mut equip_state,
        &mut stalker_game_xlat::hud::HudTimingState::default(),
        &mut equip_world,
    )
    .unwrap();
    equip_state.fields.inventory_item_ids = vec![101, 102, 110, 0, 0, 0, 0, 0];
    equip_state.fields.pickup_item_ids = Some(vec![0; 4]);
    equip_state.fields.merchant_item_ids = Some(vec![0; 4]);
    equip_state.fields.equipped_item_ids_by_slot = vec![-1; 7];
    let mut equipping = String::new();
    let mut equip_effects = Vec::new();
    for key in [screen_action::SOFT_LEFT, screen_action::FIRE] {
        for at in 0..3i32 {
            let item = equip_state.fields.inventory_item_ids[at as usize];
            let before = stalker_game_xlat::inventory::is_item_equipped(&equip_state, item);
            let mut screen = EquipmentScreen::default();
            let mut carousel = ItemCarousel {
                player_item_count: 3,
                ..ItemCarousel::new(0, 0, 60, 40)
            };
            let mut statics = CarouselStatics {
                context: carousel_context::EQUIPMENT,
                player_selected_index: at,
                ..Default::default()
            };
            screen
                .key_pressed(
                    key,
                    &mut equip_state,
                    &mut equip_world,
                    &mut stalker_game_xlat::hud::HudTimingState::default(),
                    &mut equip_effects,
                    &mut carousel,
                    &mut statics,
                    &carousel_width,
                    &mut stalker_game_xlat::scrollable_text::ScrollableTextGlobals::default(),
                    &inventory_clock,
                    &mut stalker_game_xlat::game_canvas::GameCanvasState::default(),
                )
                .unwrap();
            let after = stalker_game_xlat::inventory::is_item_equipped(&equip_state, item);
            equipping.push_str(&format!(
                "{key}@{at}={}->{},",
                i32::from(before),
                i32::from(after)
            ));
        }
    }
    dump.raw("screen.equipToggle", format!("\"{equipping}\""));

    // The transfer screen's confirm case, driven through the real inventory
    // functions. The inner `else if (activePanel == player)` the original has
    // inside the take branch is unreachable, so it is simply absent here.
    use stalker_game_xlat::inventory_screens::{transfer_confirm, ActivePanel, ExchangeScreen};
    let mut exchange_trace = String::new();
    for panel_index in 0..2 {
        for key in [screen_action::SOFT_LEFT, screen_action::FIRE] {
            let mut state = stalker_game_xlat::game_state::GameState::new();
            state.fields.inventory_item_ids = vec![-1; 100];
            let mut world = stalker_game_xlat::world_state::World::default();
            stalker_game_xlat::inventory::reset_for_new_game(
                &mut state,
                &mut stalker_game_xlat::hud::HudTimingState::default(),
                &mut world,
            )
            .unwrap();
            state.fields.inventory_item_ids = vec![-1; 100];
            state.fields.inventory_item_ids[0] = 101;
            state.fields.inventory_item_ids[1] = 110;
            state.fields.inventory_item_ids[2] = 117;
            state.fields.inventory_item_count = 3;
            state.fields.pickup_item_ids = Some(vec![102i16, 120]);
            let panel = if panel_index == 0 {
                ActivePanel::PlayerCarousel
            } else {
                ActivePanel::CounterpartyCarousel
            };
            transfer_confirm(
                &mut state,
                &mut stalker_game_xlat::hud::HudTimingState::default(),
                &mut world,
                panel,
                2,
                0,
            )
            .unwrap();
            exchange_trace.push_str(&format!("{panel_index}k{key}=inv["));
            for slot in 0..6usize {
                exchange_trace.push_str(&format!("{} ", state.fields.inventory_item_ids[slot]));
            }
            exchange_trace.push_str("]pick[");
            for item in state.fields.pickup_item_ids.as_ref().unwrap() {
                exchange_trace.push_str(&format!("{item} "));
            }
            exchange_trace.push_str("],");
        }
    }
    dump.raw("screen.transferConfirm", format!("\"{exchange_trace}\""));

    // Trigger 25's authored two-item sequence through the production
    // InventoryScreens dispatcher. The host applies the final route at the
    // same statement boundary where Java calls clear/release/show directly.
    use stalker_game_xlat::inventory_screens::{
        InventoryKeyInput, InventoryRoute, InventoryScreens,
    };
    let mut sequence_state = stalker_game_xlat::game_state::GameState::new();
    let mut sequence_world = stalker_game_xlat::world_state::World::default();
    let mut sequence_hud = stalker_game_xlat::hud::HudTimingState::default();
    stalker_game_xlat::inventory::reset_for_new_game(
        &mut sequence_state,
        &mut sequence_hud,
        &mut sequence_world,
    )
    .unwrap();
    sequence_state.fields.pickup_item_ids = Some(vec![
        stalker_game_xlat::inventory::item_id::HOLLOW,
        stalker_game_xlat::inventory::item_id::AKS_74U_MAGAZINE,
    ]);
    sequence_state.fields.interaction_world_entity_index = 0;
    sequence_world.interactive_records[0][0]
        [stalker_game_xlat::level_limits::level_record::INTERACTIVE_TRIGGER_CODE] =
        stalker_game_xlat::dialogue::trigger_code::PICKUP_HOLLOW_AND_MAGAZINE as f32;
    let mut sequence_screens = InventoryScreens::new(&game.bitmap_font, &game.resource_manager)
        .map_err(|error| format!("InventoryScreens.new: {error}"))?;
    let mut sequence_canvas = stalker_game_xlat::game_canvas::GameCanvasState::default();
    sequence_screens
        .activate(
            stalker_game_xlat::inventory_screens::inventory_context::ITEM_TRANSFER,
            &game.resource_manager,
            &sequence_state,
            &inventory_clock,
            &mut sequence_canvas,
        )
        .map_err(|error| format!("ItemTransferScreen.activate: {error}"))?;
    let mut sequence_effects = Vec::new();
    sequence_screens
        .key_pressed(
            screen_action::UP,
            &mut sequence_state,
            &mut sequence_world,
            &mut sequence_hud,
            &mut sequence_effects,
            InventoryKeyInput {
                resources: &game.resource_manager,
                clock: &inventory_clock,
            },
            &mut sequence_canvas,
        )
        .map_err(|error| format!("ItemTransferScreen.keyPressed(UP): {error}"))?;
    let mut active_screen = "InventoryController";
    let mut transfer_sequence = String::new();
    for step in 0..2 {
        let route = sequence_screens
            .key_pressed(
                screen_action::FIRE,
                &mut sequence_state,
                &mut sequence_world,
                &mut sequence_hud,
                &mut sequence_effects,
                InventoryKeyInput {
                    resources: &game.resource_manager,
                    clock: &inventory_clock,
                },
                &mut sequence_canvas,
            )
            .map_err(|error| format!("ItemTransferScreen.keyPressed(FIRE): {error}"))?;
        if route == InventoryRoute::ClearDialogueThenResumeGameplay {
            let entity = sequence_state.fields.interaction_world_entity_index;
            stalker_game_xlat::world_updates::set_dialogue_trigger_code(
                &mut sequence_world,
                entity,
                stalker_game_xlat::dialogue::trigger_code::NONE,
            )
            .map_err(|error| error.to_string())?;
            active_screen = "GameplayScreen";
        }
        transfer_sequence.push_str(&format!(
            "{step}={active_screen}/{}/inv[",
            sequence_state.fields.inventory_item_count
        ));
        for slot in 0..4 {
            transfer_sequence.push_str(&format!(
                "{} ",
                sequence_state.fields.inventory_item_ids[slot]
            ));
        }
        transfer_sequence.push_str("]pick[");
        for item in sequence_state.fields.pickup_item_ids.as_ref().unwrap() {
            transfer_sequence.push_str(&format!("{item} "));
        }
        transfer_sequence.push_str(&format!(
            "]trigger{},",
            stalker_game_xlat::world_updates::get_dialogue_trigger_code(&sequence_world, 0)
                .map_err(|error| error.to_string())?
        ));
    }
    dump.raw(
        "screen.transferSequence",
        format!("\"{transfer_sequence}\""),
    );

    // The transfer consumes an overweight corpse pickup even though both the
    // recursively-added Groza magazine and the Groza itself are rejected.
    let mut overweight_state = stalker_game_xlat::game_state::GameState::new();
    let mut overweight_world = stalker_game_xlat::world_state::World::default();
    let mut overweight_hud = stalker_game_xlat::hud::HudTimingState::default();
    stalker_game_xlat::inventory::reset_for_new_game(
        &mut overweight_state,
        &mut overweight_hud,
        &mut overweight_world,
    )
    .unwrap();
    overweight_state.fields.current_carry_weight_tenths = 349;
    overweight_state.fields.pickup_item_ids =
        Some(vec![stalker_game_xlat::inventory::item_id::GROZA_OC_14]);
    overweight_state.fields.interaction_world_entity_index = 0;
    overweight_world.interactive_records[0][0]
        [stalker_game_xlat::level_limits::level_record::INTERACTIVE_TRIGGER_CODE] =
        stalker_game_xlat::dialogue::trigger_code::PICKUP_GROZA_OC_14 as f32;
    let mut overweight_screens =
        InventoryScreens::new(&game.bitmap_font, &game.resource_manager)
            .map_err(|error| format!("InventoryScreens.new(overweight): {error}"))?;
    let mut overweight_canvas = stalker_game_xlat::game_canvas::GameCanvasState::default();
    overweight_screens
        .activate(
            stalker_game_xlat::inventory_screens::inventory_context::ITEM_TRANSFER,
            &game.resource_manager,
            &overweight_state,
            &inventory_clock,
            &mut overweight_canvas,
        )
        .map_err(|error| format!("ItemTransferScreen.activate(overweight): {error}"))?;
    let mut overweight_effects = Vec::new();
    overweight_screens
        .key_pressed(
            screen_action::UP,
            &mut overweight_state,
            &mut overweight_world,
            &mut overweight_hud,
            &mut overweight_effects,
            InventoryKeyInput {
                resources: &game.resource_manager,
                clock: &inventory_clock,
            },
            &mut overweight_canvas,
        )
        .map_err(|error| format!("ItemTransferScreen.keyPressed(overweight UP): {error}"))?;
    let route = overweight_screens
        .key_pressed(
            screen_action::FIRE,
            &mut overweight_state,
            &mut overweight_world,
            &mut overweight_hud,
            &mut overweight_effects,
            InventoryKeyInput {
                resources: &game.resource_manager,
                clock: &inventory_clock,
            },
            &mut overweight_canvas,
        )
        .map_err(|error| format!("ItemTransferScreen.keyPressed(overweight FIRE): {error}"))?;
    let overweight_active_screen = if route == InventoryRoute::ClearDialogueThenResumeGameplay {
        stalker_game_xlat::world_updates::set_dialogue_trigger_code(
            &mut overweight_world,
            overweight_state.fields.interaction_world_entity_index,
            stalker_game_xlat::dialogue::trigger_code::NONE,
        )
        .map_err(|error| error.to_string())?;
        "GameplayScreen"
    } else {
        "InventoryController"
    };
    dump.raw(
        "screen.transferOverweight",
        format!(
            "\"{overweight_active_screen}/{}/{}/{}/{}/{}/{}\"",
            overweight_state.fields.inventory_item_count,
            overweight_state.fields.current_carry_weight_tenths,
            stalker_game_xlat::inventory::has_inventory_item_short(
                &overweight_state,
                stalker_game_xlat::inventory::item_id::GROZA_OC_14,
            ),
            stalker_game_xlat::inventory::has_inventory_item_short(
                &overweight_state,
                stalker_game_xlat::inventory::item_id::GROZA_OC_14_MAGAZINE,
            ),
            overweight_state
                .fields
                .pickup_item_ids
                .as_ref()
                .map_or(0, Vec::len),
            stalker_game_xlat::world_updates::get_dialogue_trigger_code(&overweight_world, 0,)
                .map_err(|error| error.to_string())?,
        ),
    );

    // TradeScreen's confirm route. `inventory` already proves the price table
    // itself; this verifies that the focused screen panel and selected index
    // dispatch to buy/sell for both confirm keys.
    use stalker_game_xlat::inventory_screens::trade_confirm;
    let mut trade_trace = String::new();
    for panel_index in 0..2 {
        for key in [screen_action::SOFT_LEFT, screen_action::FIRE] {
            for balance in [0i16, 500] {
                let mut state = stalker_game_xlat::game_state::GameState::new();
                let mut timing = stalker_game_xlat::hud::HudTimingState::default();
                let mut world = stalker_game_xlat::world_state::World::default();
                stalker_game_xlat::inventory::reset_for_new_game(
                    &mut state,
                    &mut timing,
                    &mut world,
                )
                .unwrap();
                stalker_game_xlat::inventory::add_inventory_item(
                    &mut state,
                    &mut timing,
                    &mut world,
                    117,
                )
                .unwrap();
                state.fields.money_balance = balance;
                state.fields.merchant_item_ids = Some(vec![101i16, 120]);
                let panel = if panel_index == 0 {
                    ActivePanel::PlayerCarousel
                } else {
                    ActivePanel::CounterpartyCarousel
                };
                trade_confirm(&mut state, &mut timing, &mut world, panel, 2, 0).unwrap();
                trade_trace.push_str(&format!(
                    "{panel_index}k{key}@{balance}={}/{}/{}/inv[",
                    state.fields.money_balance,
                    state.fields.inventory_item_count,
                    state.fields.current_carry_weight_tenths,
                ));
                for slot in 0..5usize {
                    trade_trace.push_str(&format!("{} ", state.fields.inventory_item_ids[slot]));
                }
                trade_trace.push_str("],");
            }
        }
    }
    dump.raw("screen.tradeConfirm", format!("\"{trade_trace}\""));

    // The panel switch, four steps from the player's strip.
    let mut panels = String::new();
    let mut exchange = ExchangeScreen {
        active_panel: ActivePanel::PlayerCarousel,
        ..Default::default()
    };
    for _ in 0..4 {
        exchange
            .switch_active_carousel(
                Some(stalker_game_xlat::item_carousel::CarouselSlot::Counterparty),
                Some(stalker_game_xlat::item_carousel::CarouselSlot::Player),
                &mut stalker_game_xlat::scrollable_text::ScrollableTextGlobals::default(),
                &inventory_clock,
            )
            .unwrap();
        panels.push(
            if exchange.active_panel == ActivePanel::CounterpartyCarousel {
                'c'
            } else {
                'p'
            },
        );
        panels.push(',');
    }
    dump.raw("screen.panelSwitch", format!("\"{panels}\""));

    // LoadingScreen's four parallel tables and what each context resolves to.
    use stalker_game_xlat::loading_screen::{
        LoadingScreen, RESOURCE_ACTION_BY_CONTEXT, RETURN_CONTEXT_BY_CONTEXT,
        SCREEN_MODE_BY_CONTEXT,
    };
    let mut loading_table = String::new();
    for context in -1..=11i8 {
        let mut screen = LoadingScreen::default();
        screen.initialize(&runtime.layout);
        screen.return_context = 99;
        match screen.activate(context) {
            Ok(_) => loading_table.push_str(&format!(
                "{context}={}/{}/{},",
                screen.screen_mode, screen.resource_action, screen.return_context
            )),
            Err(_) => loading_table.push_str(&format!("{context}=ArrayIndexOutOfBoundsException,")),
        }
    }
    dump.raw("screen.loadingActivate", format!("\"{loading_table}\""));

    let mut loading_tables = String::new();
    for value in SCREEN_MODE_BY_CONTEXT {
        loading_tables.push_str(&format!("{value} "));
    }
    loading_tables.push('|');
    for value in RESOURCE_ACTION_BY_CONTEXT {
        loading_tables.push_str(&format!("{value} "));
    }
    loading_tables.push('|');
    for value in RETURN_CONTEXT_BY_CONTEXT {
        loading_tables.push_str(&format!("{value} "));
    }
    dump.raw("screen.loadingTables", format!("\"{loading_tables}\""));

    // GameplayScreen's frame under its own catch, with no loaded world and no
    // initialised dialogue. Three modes fault and paint nothing; the rest reach
    // the HUD. A pending resume abandons every frame.
    use stalker_game_xlat::gameplay_screen::{
        frame_faults_without_world, update_and_render_frame, GameplayScreen,
    };
    let mut frames = String::new();
    for code in [-2i16, 0, 1, 2, 3, 4, 5, 9, 11, 13, 14] {
        for pending in 0..2 {
            let mode = stalker_game_xlat::world_mode::WorldMode::from_serialized_code(code)?;
            let mut steps = Vec::new();
            update_and_render_frame(
                mode,
                pending == 1,
                frame_faults_without_world(mode),
                &mut steps,
            );
            // "Painted" means a drawing step ran -- `GameStateUpdate` alone
            // records nothing on the surface.
            let painted = steps.contains(&stalker_game_xlat::gameplay_screen::FrameStep::DrawWorld)
                || steps.contains(&stalker_game_xlat::gameplay_screen::FrameStep::HudRender);
            frames.push_str(&format!("{code}p{pending}={},", i32::from(painted)));
        }
    }
    dump.raw("screen.framePainted", format!("\"{frames}\""));
    let mut gameplay_debug = stalker_game_xlat::debug_screen::DebugRegistry::default();
    dump.int(
        "screen.gameplayByteArtifact",
        GameplayScreen::new(&mut gameplay_debug)
            .map_err(|error| error.to_string())?
            .constructor_byte8_artifact as i32,
    );

    // DebugScreen's registry growth. The check compares against the constant
    // `REGISTRY_BLOCK`, not the current capacity, so it fires exactly once and
    // the array overflows at 20 entries. Two are already registered by
    // bootstrap on the retail side, so start from the same count.
    use stalker_game_xlat::debug_screen::DebugRegistry;
    let mut registry_state = DebugRegistry::default();
    registry_state.register("timers").expect("bootstrap slot");
    registry_state
        .register("bootstrap")
        .expect("bootstrap slot");
    dump.int("screen.debugRegistryStart", registry_state.debugger_count);
    let mut registry_trace = String::new();
    for index in 0..24 {
        match registry_state.get_or_create(&format!("probe{index}")) {
            Ok(_) => registry_trace.push_str(&format!("{index}=ok,")),
            Err(_) => {
                registry_trace.push_str(&format!("{index}=ArrayIndexOutOfBoundsException,"));
                break;
            }
        }
    }
    dump.raw("screen.debugRegistry", format!("\"{registry_trace}\""));

    Ok(dump.render("# scenario=screen-state"))
}

/// The dialogue title/option draw state machine, matching
/// `scenarioDialogueRender`.
fn scenario_dialogue_render(archive: &Path) -> Result<String, String> {
    use stalker_game_xlat::{dialogue, game_state, hud};

    let source = JarResourceSource::open(archive)
        .map_err(|error| format!("{}: {error}", archive.display()))?;
    let pack = source
        .open("/d")
        .ok_or_else(|| "the archive has no /d data pack".to_string())?;

    let mut game = Game::new();
    game.resource_manager = resource_manager::ResourceManagerState::new();
    let mut input = DataInputStream::new(pack);
    bitmap_font::load_font(&mut game.bitmap_font, &mut input, 0)
        .map_err(|error| format!("loadFont(0): {error}"))?;
    bitmap_font::load_font(&mut game.bitmap_font, &mut input, 1)
        .map_err(|error| format!("loadFont(1): {error}"))?;
    bitmap_font::load_text_table(&mut game.bitmap_font, &mut input)
        .map_err(|error| format!("loadTextTable: {error}"))?;

    let font = &game.bitmap_font;
    let mut dump = Dump::new();

    let bounds = hud::DialogueHudState::new();
    dump.int("dialogue.optionsTopY", bounds.options_top_y);
    dump.int("dialogue.optionsBottomY", bounds.options_bottom_y);

    let mut state = game_state::GameState::new();
    let mut dialogue_world = stalker_game_xlat::world_state::World::default();
    stalker_game_xlat::inventory::reset_for_new_game(
        &mut state,
        &mut stalker_game_xlat::hud::HudTimingState::default(),
        &mut dialogue_world,
    )
    .unwrap();

    // RUSTY, FENCE, RADIO.
    for speaker_id in [6i16, 5, 21] {
        dialogue::begin_dialogue(
            &mut state,
            &mut stalker_game_xlat::world_state::World::default(),
            &mut Vec::new(),
            speaker_id,
            0,
        );
        let text_ids = state
            .fields
            .dialogue_text_ids
            .clone()
            .ok_or("beginDialogue left no text ids")?;
        let layout = state
            .fields
            .dialogue_choice_layout
            .clone()
            .ok_or("beginDialogue left no choice layout")?;
        let prefix = format!("dialogue.s{speaker_id}");
        dump.int(&format!("{prefix}.textIdCount"), text_ids.len() as i32);
        dump.int(&format!("{prefix}.layoutLength"), layout.len() as i32);

        let mut hud_dialogue = hud::DialogueHudState::new();
        hud::initialize_dialogue_text_cache(font, &mut hud_dialogue, &text_ids)
            .map_err(|error| error.to_string())?;
        let mut cached = String::new();
        for (slot, lines) in hud_dialogue.text_lines.iter().enumerate() {
            cached.push_str(&match lines {
                Some(lines) => format!("{slot}={},", lines.len()),
                None => format!("{slot}=null,"),
            });
        }
        dump.raw(&format!("{prefix}.lineCache"), format!("\"{cached}\""));

        let mut scroll = String::new();
        for elapsed in [
            0i32, 3999, 4000, 4200, 4400, 4600, 5000, 8000, 20_000, 60_000,
        ] {
            hud_dialogue.title_scroll_started_at = -elapsed;
            hud_dialogue.title_scroll_offset = 0;
            hud_dialogue.title_last_step_at = 0;
            let mut calls = Vec::new();
            hud::draw_dialogue_title(
                font,
                &mut calls,
                &mut hud_dialogue,
                &text_ids,
                state.fields.dialogue_text_pair_index,
                &stalker_platform::VirtualClock::new(0),
            )
            .map_err(|error| error.to_string())?;
            scroll.push_str(&format!(
                "{elapsed}:{}/{}/{},",
                hud_dialogue.title_scroll_offset,
                hud_dialogue.title_draw_y,
                calls.len()
            ));
        }
        dump.raw(&format!("{prefix}.titleScroll"), format!("\"{scroll}\""));

        let mut option_trace = String::new();
        for selected in 0..4i8 {
            for pass in 0..2 {
                state.fields.selected_dialogue_choice = selected;
                let mut calls = Vec::new();
                hud::draw_dialogue_options(
                    font,
                    &mut calls,
                    &mut hud_dialogue,
                    &text_ids,
                    &layout,
                    state.fields.dialogue_node_index,
                    state.fields.dialogue_text_pair_index as i32,
                    selected,
                    speaker_id,
                    state.fields.dialogue_terminal_state,
                )
                .map_err(|error| error.to_string())?;
                option_trace.push_str(&format!(
                    "{selected}p{pass}:{}/{}/{}/{},",
                    calls.len(),
                    hud_dialogue.options_scroll_offset,
                    i32::from(hud_dialogue.overflow_latched),
                    hud_dialogue.previous_option
                ));
            }
        }
        dump.raw(&format!("{prefix}.options"), format!("\"{option_trace}\""));
        dump.int(
            &format!("{prefix}.autoScrollTicks"),
            hud_dialogue.options_auto_scroll_ticks,
        );
    }

    Ok(dump.render("# scenario=dialogue-render"))
}

/// `BitmapFont.wrapText` over every record, matching `scenarioTextWrap`.
fn scenario_text_wrap(archive: &Path) -> Result<String, String> {
    let source = JarResourceSource::open(archive)
        .map_err(|error| format!("{}: {error}", archive.display()))?;
    let pack = source
        .open("/d")
        .ok_or_else(|| "the archive has no /d data pack".to_string())?;

    let mut game = Game::new();
    game.resource_manager = resource_manager::ResourceManagerState::new();
    let mut input = DataInputStream::new(pack);
    bitmap_font::load_font(&mut game.bitmap_font, &mut input, 0)
        .map_err(|error| format!("loadFont(0): {error}"))?;
    bitmap_font::load_font(&mut game.bitmap_font, &mut input, 1)
        .map_err(|error| format!("loadFont(1): {error}"))?;
    bitmap_font::load_text_table(&mut game.bitmap_font, &mut input)
        .map_err(|error| format!("loadTextTable: {error}"))?;

    let font = &game.bitmap_font;
    let mut dump = Dump::new();
    let record_count = bitmap_font::text_record_count(font);
    dump.int("wrap.recordCount", record_count);

    for font_index in 0..2i32 {
        for max_width in [115i32, 150] {
            for text_id in 0..record_count {
                let mut wrapped = String::new();
                let lines = bitmap_font::try_wrap_text(font, text_id, max_width, font_index)
                    .map_err(|error| format!("wrapText({text_id}): {error}"))?
                    .ok_or_else(|| {
                        format!("text {text_id} reaches the non-terminating wrap case")
                    })?;
                for line in &lines {
                    wrapped.push_str(&format!("{}:{},", line[0], line[1]));
                }
                dump.raw(
                    &format!("wrap.f{font_index}.w{max_width}.t{text_id}"),
                    format!("\"{wrapped}\""),
                );
            }
        }
    }

    Ok(dump.render("# scenario=text-wrap"))
}

/// The level-load path, matching `scenarioLevelLoad`.
///
/// Runs `World.loadLocation` over four real locations from the player's
/// archive and dumps the JSR-184 scene it builds, plus all 145 `World`
/// statics and every static of `Z1MeshLoader` and `CharacterModelFactory`.
///
/// The retail side drives `loadLocation`'s body statement by statement so its
/// RNG can be pinned. All seven `loadSublevelRuntime` stages execute on both
/// sides, including `initializeEnemyRuntime` and
/// `configureCameraAndAimBounds`, before the complete state is compared.
const LEVEL_LOAD_RNG_SEED: i64 = 20070101;

fn scenario_level_load(archive: &Path) -> Result<String, String> {
    use stalker_game_xlat::world_runtime::{
        dump_character_model_factory, dump_z1_mesh_loader, load_location, scene_digest, Runtime,
    };
    use stalker_game_xlat::world_state::{attach_graphics3d, dump_world, World};

    let source = JarResourceSource::open(archive)
        .map_err(|error| format!("{}: {error}", archive.display()))?;
    let game = bootstrap_game(&source)?;
    let resources = game.resource_manager;
    let mut dump = Dump::new();
    let mut runtime = Runtime::new(&source);
    let mut world = World::default();
    // `parseDataPack()` -> `bootstrapApplication()` -> `new Application()` ->
    // `new GameCanvas()`, whose constructor binds the JSR-184 singleton.
    attach_graphics3d(&mut world);
    // `initializeEnemyRuntime` rolls the RNG and reads the simulation clock,
    // so both sides pin them: the retail harness reseeds `PlatformUtil.random`
    // through reflection and zeroes `simulationTimeMillis` before the loop.
    let mut platform = stalker_game_xlat::platform_util::PlatformUtilState::new(
        &stalker_platform::VirtualClock::new(0),
    );
    platform.random = stalker_jvm::Random::new(LEVEL_LOAD_RNG_SEED);
    world.simulation_time_millis = 0;
    let mut state = stalker_game_xlat::game_state::GameState::new();
    let mut hud = stalker_game_xlat::hud::HudRuntime::default();
    let mut previous_texture_cache = std::collections::BTreeMap::new();

    for location in [1i32, 2, 3, 5] {
        hud.state.loading_step_count = 0;
        state.fields.map_available = true;
        state.fields.quest_item_ids = vec![127, 128, 129, 130, 131];
        load_location(
            &mut runtime,
            &mut world,
            &mut platform,
            &mut state,
            &resources,
            &mut hud,
            location,
        )
        .map_err(|error| format!("location {location}: {error:?}"))?;

        // Consume any other synchronous load effects before observing the
        // completed load. `initializeEnemyRuntime` now calls the empty-section
        // reward directly at Java's exact position rather than mirroring it as
        // a delayed World effect.
        if let Some(effect) = std::mem::take(&mut world.effects).into_iter().next() {
            return Err(format!("unexpected load effect: {effect:?}"));
        }

        let prefix = format!("level{location}");
        dump.raw(
            &format!("{prefix}.scene"),
            format!("\"{}\"", scene_digest(&world)),
        );
        dump.raw(
            &format!("{prefix}.geometry"),
            format!("\"{}\"", level_load_geometry_digest(&world)),
        );
        dump.raw(
            &format!("{prefix}.runtimeDispatch"),
            format!("\"{}\"", runtime_dispatch_witness(&world)),
        );
        dump.raw(
            &format!("{prefix}.characterRuntime"),
            format!("\"{}\"", character_runtime_witness(&world)),
        );
        dump.raw(
            &format!("{prefix}.textureCacheRuntime"),
            format!(
                "\"{}\"",
                texture_cache_runtime_witness(&world, &runtime.z1, &mut previous_texture_cache,)
            ),
        );
        dump.int(
            &format!("{prefix}.loadingStepCount"),
            hud.state.loading_step_count,
        );
        let scene_world = world.scene_world.expect("the class initialiser built one");
        dump.int(
            &format!("{prefix}.sceneNodeCount"),
            world.scene.get(scene_world).children.len() as i32,
        );
        dump.raw(
            &format!("{prefix}.backgroundSet"),
            world
                .scene
                .get(scene_world)
                .background
                .is_some()
                .to_string(),
        );
        dump.raw(
            &format!("{prefix}.mapAvailable"),
            state.fields.map_available.to_string(),
        );
        dump.raw(
            &format!("{prefix}.questItemIds"),
            encode_shorts(&state.fields.quest_item_ids),
        );
    }

    dump_world(&mut dump, &world);
    dump_z1_mesh_loader(&mut dump, &runtime.z1);
    dump_character_model_factory(&mut dump, &runtime.characters);
    Ok(dump.render("# scenario=level-load"))
}

/// Concrete slots populated by the current section's real
/// `createRuntimeObject` calls. This observes the completed live dispatch; it
/// does not reproduce the type/role switch in the oracle.
fn runtime_dispatch_witness(world: &stalker_game_xlat::world_state::World) -> String {
    let sublevel = world.current_sublevel_id as usize;
    let mut witness = String::new();
    for index in 0..world.scenery_count_by_sublevel[sublevel] as usize {
        let object_id = world.scenery_instance_records[sublevel][index][4] as i8 as usize;
        witness.push_str(&format!(
            "s{}/{}{},",
            world.object_types[object_id],
            i32::from(world.scenery_mesh_models[index].is_some()),
            i32::from(world.scenery_sprite_models[index].is_some()),
        ));
    }
    for index in 0..world.interactive_count_by_sublevel[sublevel] as usize {
        let object_id = world.interactive_records[sublevel][index][6] as i8 as usize;
        witness.push_str(&format!(
            "i{}/{}{},",
            world.object_types[object_id],
            i32::from(world.interactive_mesh_models[index].is_some()),
            i32::from(world.interactive_model_groups[index].is_some()),
        ));
    }
    for index in 0..world.enemy_count_by_sublevel[sublevel] as usize {
        witness.push_str(&format!(
            "e{},",
            i32::from(world.enemy_model_groups[index].is_some())
        ));
    }
    for index in 0..world.oriented_prop_count_by_sublevel[sublevel] as usize {
        let object_id = world.oriented_prop_records[sublevel][index][6] as i8 as usize;
        witness.push_str(&format!(
            "p{}/{},",
            world.object_types[object_id],
            i32::from(world.oriented_prop_models[index].is_some()),
        ));
    }
    for index in 0..world.light_count_by_sublevel[sublevel] as usize {
        let object_id = world.light_instance_records[sublevel][index][4] as i8 as usize;
        witness.push_str(&format!(
            "l{}/{},",
            world.object_types[object_id],
            i32::from(world.light_nodes[index].is_some()),
        ));
    }
    witness
}

/// The cache's lifecycle and reference semantics after one live location
/// load. `same` compares object identity with the preceding location and
/// `bind` counts exact references from reachable Mesh/Sprite3D appearances.
fn texture_cache_runtime_witness(
    world: &stalker_game_xlat::world_state::World,
    state: &stalker_game_xlat::z1_mesh_loader::Z1MeshLoaderState,
    previous: &mut std::collections::BTreeMap<String, stalker_me::m3g::resources::Texture2dId>,
) -> String {
    let mut witness = format!("cursor={};", state.texture_cache_insertion_index);
    let mut null_names = 0;
    let mut empty_names = 0;
    let mut current = std::collections::BTreeMap::new();
    let names = state
        .texture_cache_names
        .as_ref()
        .expect("live location initialized the texture cache");
    let cache = state
        .texture_cache
        .as_ref()
        .expect("live location initialized the texture cache");
    let reused = state
        .texture_cache_entry_reused
        .as_ref()
        .expect("live location initialized the texture cache");
    for slot in 0..names.len() {
        let Some(name) = names[slot].as_deref() else {
            null_names += 1;
            continue;
        };
        if name.is_empty() {
            empty_names += 1;
            continue;
        }
        let texture = cache[slot];
        let same = match (previous.get(name), texture) {
            (None, _) => 'n',
            (Some(old), Some(texture)) if *old == texture => '1',
            _ => '0',
        };
        let bindings = texture
            .map(|texture| count_texture_bindings(world, texture))
            .map_or(-1, |count| count as i32);
        witness.push_str(&format!(
            "{slot}={name}/reuse{}/texture{}/bind{bindings}/same{same};",
            i32::from(reused[slot]),
            i32::from(texture.is_some()),
        ));
        if let Some(texture) = texture {
            current.insert(name.to_string(), texture);
        }
    }
    witness.push_str(&format!("null={null_names};empty={empty_names};"));
    *previous = current;
    witness
}

fn count_texture_bindings(
    world: &stalker_game_xlat::world_state::World,
    texture: stalker_me::m3g::resources::Texture2dId,
) -> usize {
    fn visit(
        world: &stalker_game_xlat::world_state::World,
        node_id: stalker_me::m3g::NodeId,
        texture: stalker_me::m3g::resources::Texture2dId,
    ) -> usize {
        use stalker_me::m3g::NodeKind;
        let node = world.scene.get(node_id);
        let mut bindings = match node.kind {
            NodeKind::Mesh => node
                .submeshes
                .iter()
                .filter_map(|submesh| submesh.appearance)
                .filter(|appearance| {
                    world.scene.appearance(*appearance).textures[0] == Some(texture)
                })
                .count(),
            NodeKind::Sprite3D => node
                .sprite_appearance
                .filter(|appearance| {
                    world.scene.appearance(*appearance).textures[0] == Some(texture)
                })
                .map_or(0, |_| 1),
            _ => 0,
        };
        for child in &node.children {
            bindings += visit(world, *child, texture);
        }
        bindings
    }

    world
        .scene_world
        .map_or(0, |root| visit(world, root, texture))
}

/// Concrete products of the live character constructors. The scene digest
/// already compares all value state; `share` additionally proves that the
/// twelve body meshes reference one Appearance, as the Java factory creates.
fn character_runtime_witness(world: &stalker_game_xlat::world_state::World) -> String {
    let sublevel = world.current_sublevel_id as usize;
    let mut witness = String::new();
    if let Some(group) = world.enemy_model_groups[0] {
        witness.push_str(&format!("d={};", character_group_witness(world, group)));
    }
    for index in 0..world.enemy_count_by_sublevel[sublevel] as usize {
        if let Some(group) = world.enemy_model_groups[index] {
            witness.push_str(&format!(
                "e{index}={};",
                character_group_witness(world, group)
            ));
        }
    }
    for index in 0..world.interactive_count_by_sublevel[sublevel] as usize {
        if let Some(group) = world.interactive_model_groups[index] {
            witness.push_str(&format!(
                "i{index}={};",
                character_group_witness(world, group)
            ));
        }
    }
    witness
}

fn character_group_witness(
    world: &stalker_game_xlat::world_state::World,
    group: stalker_me::m3g::NodeId,
) -> String {
    use stalker_game_xlat::character_model_factory::character_node_id;

    let node = world.scene.get(group);
    let ids = node
        .children
        .iter()
        .map(|child| world.scene.get(*child).user_id.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let mut shared = None;
    let mut all_shared = true;
    for user_id in character_node_id::BODY_PART_FIRST..=character_node_id::BODY_PART_LAST {
        let appearance = world
            .scene
            .find(group, user_id as u32)
            .and_then(|mesh| world.scene.mesh_appearance(mesh, 0));
        match (shared, appearance) {
            (None, Some(appearance)) => shared = Some(appearance),
            (Some(expected), Some(appearance)) if expected == appearance => {}
            _ => all_shared = false,
        }
    }
    format!(
        "r{}/a{}/c{}[{ids}]/share{}",
        i32::from(node.rendering_enabled),
        node.animate_time,
        node.children.len(),
        i32::from(all_shared && shared.is_some()),
    )
}

fn apply_ending_dialogue_effects(
    font: &stalker_game_xlat::bitmap_font::BitmapFontState,
    world: &mut stalker_game_xlat::world_state::World,
    state: &stalker_game_xlat::game_state::GameState,
    hud: &mut stalker_game_xlat::hud::HudRuntime,
    clock: &dyn stalker_platform::Clock,
    effects: &mut Vec<stalker_game_xlat::gameplay_input::GameplayInputEffect>,
) -> Result<(), String> {
    use stalker_game_xlat::gameplay_input::GameplayInputEffect;
    for effect in std::mem::take(effects) {
        match effect {
            GameplayInputEffect::BeginDialogueHud | GameplayInputEffect::InitializeDialogueHud => {
                let ids = state.fields.dialogue_text_ids.clone().unwrap_or_default();
                stalker_game_xlat::hud::initialize_dialogue_text_cache(
                    font,
                    &mut hud.dialogue,
                    &ids,
                )
                .map_err(|error| format!("initializeDialogueTextCache: {error}"))?;
                stalker_game_xlat::hud::reset_dialogue_title_scroll(&mut hud.dialogue, clock);
                if matches!(effect, GameplayInputEffect::BeginDialogueHud) {
                    stalker_game_xlat::world_mode::set_world_mode(
                        world,
                        stalker_game_xlat::world_mode::WorldMode::Dialogue,
                    );
                }
            }
            other => return Err(format!("unexpected ending effect: {other:?}")),
        }
    }
    Ok(())
}

/// The live `beginEndingCutscene` chain, matching `scenarioEndingCutscene`.
///
/// Unlike the pure world-mode scenario, this loads the final location and
/// executes the cross-owner method itself, so the player-model duplication,
/// weapon attachment, dialogue state, and ending clocks are all compared.
fn scenario_ending_cutscene(archive: &Path) -> Result<String, String> {
    use stalker_game_xlat::game_state::GameState;
    use stalker_game_xlat::world_runtime::{
        begin_ending_cutscene, dump_character_model_factory, dump_z1_mesh_loader, load_location,
        scene_digest, Runtime,
    };
    use stalker_game_xlat::world_state::{attach_graphics3d, dump_world, World};

    let source = JarResourceSource::open(archive)
        .map_err(|error| format!("{}: {error}", archive.display()))?;
    let game = bootstrap_game(&source)?;
    let resources = game.resource_manager;
    let mut dump = Dump::new();
    let mut runtime = Runtime::new(&source);
    let mut world = World::default();
    attach_graphics3d(&mut world);
    let mut state = GameState::new();
    let mut hud = stalker_game_xlat::hud::HudRuntime::default();
    stalker_game_xlat::world_mode::reset_for_new_game(&mut world, &mut state, &mut hud.timing)
        .unwrap();

    let clock = stalker_platform::VirtualClock::new(0);
    let mut platform = stalker_game_xlat::platform_util::PlatformUtilState::new(&clock);
    platform.random = stalker_jvm::Random::new(LEVEL_LOAD_RNG_SEED);
    world.simulation_time_millis = 0;
    load_location(
        &mut runtime,
        &mut world,
        &mut platform,
        &mut state,
        &resources,
        &mut hud,
        stalker_game_xlat::level_limits::MAX_LOCATIONS as i32 - 1,
    )
    .map_err(|error| format!("final location: {error:?}"))?;
    state.fields.current_weapon_slot = 3;
    world.simulation_time_millis = 4_321;
    let mut gameplay_effects = Vec::new();
    begin_ending_cutscene(&mut runtime, &mut world, &mut state, &mut gameplay_effects)
        .map_err(|error| format!("beginEndingCutscene: {error:?}"))?;
    apply_ending_dialogue_effects(
        &game.bitmap_font,
        &mut world,
        &state,
        &mut hud,
        &clock,
        &mut gameplay_effects,
    )?;

    world.world_mode = stalker_game_xlat::world_mode::WorldMode::Playing;
    state.fields.ending_cutscene_active = true;
    for elapsed in [4_999i32, 5_000, 6_000, 6_001] {
        world.simulation_time_millis = 4_321 + elapsed as i64;
        stalker_game_xlat::world_mode::update_camera_and_ending_cutscene(
            &mut world,
            &mut state,
            &mut gameplay_effects,
            &mut hud.state.interaction_lock_visible,
            20,
        );
        apply_ending_dialogue_effects(
            &game.bitmap_font,
            &mut world,
            &state,
            &mut hud,
            &clock,
            &mut gameplay_effects,
        )?;
        dump.raw(
            &format!("ending.camera.{elapsed}.scene"),
            format!("\"{}\"", scene_digest(&world)),
        );
        dump.raw(
            &format!("ending.camera.{elapsed}.secondPhase"),
            world.ending_cutscene_second_phase.to_string(),
        );
    }
    let second_phase_start = world.ending_second_phase_started_at_millis;
    for elapsed in [3_750i32, 3_751] {
        world.simulation_time_millis = second_phase_start as i64 + elapsed as i64;
        stalker_game_xlat::world_mode::update_camera_and_ending_cutscene(
            &mut world,
            &mut state,
            &mut gameplay_effects,
            &mut hud.state.interaction_lock_visible,
            20,
        );
        apply_ending_dialogue_effects(
            &game.bitmap_font,
            &mut world,
            &state,
            &mut hud,
            &clock,
            &mut gameplay_effects,
        )?;
        dump.raw(
            &format!("ending.camera.second.{elapsed}.scene"),
            format!("\"{}\"", scene_digest(&world)),
        );
        dump.raw(
            &format!("ending.camera.second.{elapsed}.active"),
            state.fields.ending_cutscene_active.to_string(),
        );
        dump.int(
            &format!("ending.camera.second.{elapsed}.speaker"),
            state.fields.dialogue_speaker_id as i32,
        );
        dump.raw(
            &format!("ending.camera.second.{elapsed}.mode"),
            format!("\"{}\"", world.world_mode.name()),
        );
    }

    dump.raw("ending.scene", format!("\"{}\"", scene_digest(&world)));
    dump.raw(
        "ending.geometry",
        format!("\"{}\"", level_load_geometry_digest(&world)),
    );
    dump_world(&mut dump, &world);
    dump_game_state(&mut dump, &state);
    dump_z1_mesh_loader(&mut dump, &runtime.z1);
    dump_character_model_factory(&mut dump, &runtime.characters);
    Ok(dump.render("# scenario=ending-cutscene"))
}

/// The *geometry* every mesh in the loaded scene carries, matching
/// `javax.microedition.m3g.Node.geometryDigest`.
///
/// `scene_digest` describes nodes -- where they are, what they are, what state
/// they draw under -- and says nothing about vertices or indices. That is why
/// it could not see a loader that built correctly placed, correctly parented,
/// correctly textured meshes with no geometry in them at all: both sides had
/// the same hole, so they agreed. This walks the same tree and reports what a
/// rasteriser would actually be handed.
///
/// Component data is folded into an FNV-1a 32-bit hash rather than printed:
/// the corpus carries thousands of shorts per level, and a hash mismatch plus
/// the exact counts beside it locates a divergence well enough, while
/// `stalker-me`'s `m3g_differential` test compares the values one by one.
fn level_load_geometry_digest(world: &stalker_game_xlat::world_state::World) -> String {
    let mut out = String::new();
    if let Some(root) = world.scene_world {
        write_geometry(world, root, 0, &mut out);
    }
    out
}

/// FNV-1a over each value's four little-endian bytes, in Java `int` arithmetic.
fn fnv1a(values: impl Iterator<Item = i32>) -> i32 {
    let mut hash: u32 = 0x811c_9dc5;
    for value in values {
        for shift in [0u32, 8, 16, 24] {
            hash = (hash ^ (((value >> shift) & 0xff) as u32)).wrapping_mul(16_777_619);
        }
    }
    hash as i32
}

fn geometry_bits(value: f32) -> String {
    (value.to_bits() as i32).to_string()
}

fn array_digest(
    scene: &stalker_me::m3g::Scene,
    array: Option<stalker_me::m3g::VertexArrayId>,
) -> String {
    match array {
        None => "-".to_string(),
        Some(id) => {
            let array = scene.vertex_array(id);
            format!(
                "{}/{}/{}/{}",
                array.vertex_count,
                array.component_count,
                array.component_size,
                fnv1a(array.components.iter().map(|value| i32::from(*value))),
            )
        }
    }
}

fn write_geometry(
    world: &stalker_game_xlat::world_state::World,
    id: stalker_me::m3g::NodeId,
    depth: usize,
    out: &mut String,
) {
    let node = world.scene.get(id);
    if node.kind == stalker_me::m3g::NodeKind::Mesh {
        out.push_str(&format!("{depth}|u{}", node.user_id));
        match node.vertex_buffer {
            None => out.push_str("|nobuffer"),
            Some(buffer) => {
                let buffer = world.scene.vertex_buffer(buffer);
                let (positions, scale, bias) = match &buffer.positions {
                    Some(attribute) => (Some(attribute.array), attribute.scale, attribute.bias),
                    None => (None, 1.0, [0.0; 3]),
                };
                out.push_str(&format!(
                    "|p{}|ps{}|pb{},{},{}|n{}|c{}|dc{}",
                    array_digest(&world.scene, positions),
                    geometry_bits(scale),
                    geometry_bits(bias[0]),
                    geometry_bits(bias[1]),
                    geometry_bits(bias[2]),
                    array_digest(&world.scene, buffer.normals),
                    array_digest(&world.scene, buffer.colors),
                    buffer.default_color,
                ));
                for (unit, attribute) in buffer.tex_coords.iter().enumerate() {
                    out.push_str(&format!(
                        "|t{unit}{}",
                        array_digest(&world.scene, attribute.as_ref().map(|entry| entry.array)),
                    ));
                    if let Some(attribute) = attribute {
                        out.push_str(&format!(
                            "@{},{},{},{}",
                            geometry_bits(attribute.scale),
                            geometry_bits(attribute.bias[0]),
                            geometry_bits(attribute.bias[1]),
                            geometry_bits(attribute.bias[2]),
                        ));
                    }
                }
            }
        }
        out.push_str(&format!("|sub{}", node.submeshes.len()));
        for submesh in &node.submeshes {
            match submesh.index_buffer {
                None => out.push_str("|i-"),
                Some(buffer) => {
                    let strip = world.scene.index_buffer(buffer);
                    out.push_str(&format!(
                        "|i{}/{}/{}/{}",
                        strip.indices.len(),
                        strip.strip_lengths.len(),
                        fnv1a(strip.indices.iter().copied()),
                        fnv1a(strip.strip_lengths.iter().copied()),
                    ));
                }
            }
        }
        out.push(';');
    }
    for child in &node.children {
        write_geometry(world, *child, depth + 1, out);
    }
}

/// Mirrors `ParseOracle.scenarioEnemyCombatFrames`.
///
/// Sixty 100 ms frames of the enemy half of the `PLAYING` arm plus the
/// `GameState.update` tail, over location 2, with the RNG and clock pinned.
/// Both sides drive the recovered methods directly so this scenario proves the
/// state transitions themselves. It does **not** prove production reachability:
/// `playing-frame.toml` and the real-session combat progression test separately
/// require `stalker-linux` to enter them through `advanceWorldMode`.
fn scenario_enemy_combat_frames(archive: &Path) -> Result<String, String> {
    use stalker_game_xlat::world_runtime::{load_location, Runtime};
    use stalker_game_xlat::world_state::{attach_graphics3d, World};
    use stalker_game_xlat::{combat, enemy_runtime, game_state, inventory, world_updates};

    let source = JarResourceSource::open(archive)
        .map_err(|error| format!("{}: {error}", archive.display()))?;
    let game = bootstrap_game(&source)?;
    let resources = game.resource_manager;
    let mut dump = Dump::new();
    let mut runtime = Runtime::new(&source);
    let mut world = World::default();
    attach_graphics3d(&mut world);

    // `GameState.resetForNewGame()`, before the seed is pinned.
    let mut state = game_state::GameState::new();
    let mut hud = stalker_game_xlat::hud::HudRuntime::default();
    inventory::reset_for_new_game(&mut state, &mut hud.timing, &mut world).unwrap();

    let mut platform = stalker_game_xlat::platform_util::PlatformUtilState::new(
        &stalker_platform::VirtualClock::new(0),
    );
    platform.random = stalker_jvm::Random::new(LEVEL_LOAD_RNG_SEED);
    world.simulation_time_millis = 0;
    load_location(
        &mut runtime,
        &mut world,
        &mut platform,
        &mut state,
        &resources,
        &mut hud,
        2,
    )
    .map_err(|error| format!("location 2: {error:?}"))?;
    let sublevel = world.current_sublevel_id.max(0) as usize;
    let enemy_count = world.enemy_count_by_sublevel[sublevel] as usize;
    dump.int("combat.enemyCount", enemy_count as i32);

    for frame in 0..60i64 {
        world.simulation_time_millis = frame * 100;
        // `GameState.update`'s PLAYING tail first, consuming the previous
        // frame's damage window -- `GameplayScreen.updateAndRenderFrame`'s
        // order.
        state.fields.hostile_target_in_crosshair =
            enemy_runtime::acquire_enemy_aim(&mut world, false);
        combat::resolve_hostile_attack(
            &mut state,
            &world,
            &mut hud.state,
            &runtime.characters,
            &mut platform,
            &mut Vec::new(),
        )
        .map_err(|error| format!("resolveHostileAttack: {error}"))?;

        world_updates::update_sublevel_cleared(&mut world);

        enemy_runtime::update_enemy_visibility(&mut world, &mut platform, &mut state)
            .map_err(|error| format!("updateEnemyVisibility: {error}"))?;
        world_updates::update_active_enemy_aim_bounds(&mut world);
        if frame == 30 && world.aimed_enemy_index >= 0 {
            // `recordEnemyDefeat()`: the variant comes from
            // `CharacterModelFactory.getEnemyVariantId`, and a cleared section
            // awards its completion items inside the same call.
            enemy_runtime::record_enemy_defeat(
                &mut world,
                &mut state,
                &mut hud.timing,
                &runtime.characters,
            )
            .map_err(|error| format!("recordEnemyDefeat: {error}"))?;
        }

        let prefix = format!("combatFrame{frame}");
        dump.int(
            &format!("{prefix}.activeEnemyIndex"),
            world.active_enemy_index as i32,
        );
        dump.int(
            &format!("{prefix}.aimedEnemyIndex"),
            world.aimed_enemy_index as i32,
        );
        dump.int(
            &format!("{prefix}.dyingEnemyIndex"),
            world.dying_enemy_index as i32,
        );
        dump.int(
            &format!("{prefix}.defeatedEnemyCount"),
            world.defeated_enemy_count as i32,
        );
        dump.raw(
            &format!("{prefix}.damageWindow"),
            world.enemy_damage_window_active.to_string(),
        );
        dump.raw(
            &format!("{prefix}.aimSnapActive"),
            world.aim_snap_active.to_string(),
        );
        dump.raw(
            &format!("{prefix}.hostileTargetInCrosshair"),
            state.fields.hostile_target_in_crosshair.to_string(),
        );
        dump.int(&format!("{prefix}.health"), state.current_health as i32);
        dump.raw(
            &format!("{prefix}.damageApplied"),
            state
                .fields
                .damage_applied_for_current_enemy_action
                .to_string(),
        );
        dump.raw(
            &format!("{prefix}.damageOverlayActive"),
            hud.state.damage_overlay_active.to_string(),
        );
        dump.int(
            &format!("{prefix}.aimYawBits"),
            world.aim_yaw_degrees.to_bits() as i32,
        );
        dump.int(
            &format!("{prefix}.aimPitchBits"),
            world.aim_pitch_degrees.to_bits() as i32,
        );
        for enemy in 0..enemy_count {
            let enemy_prefix = format!("{prefix}.enemy{enemy}");
            dump.int(
                &format!("{enemy_prefix}.direction"),
                world.enemy_movement_direction[enemy] as i32,
            );
            dump.int(
                &format!("{enemy_prefix}.cycleEndsAt"),
                world.enemy_movement_cycle_ends_at_millis[enemy],
            );
            let row = &world.enemy_current_positions[enemy];
            let bits = row
                .iter()
                .map(|value| (value.to_bits() as i32).to_string())
                .collect::<Vec<_>>()
                .join(",");
            dump.raw(
                &format!("{enemy_prefix}.position"),
                format!("{}:{bits}", row.len()),
            );
        }
    }
    Ok(dump.render("# scenario=enemy-combat-frames"))
}

/// The world-mode state machine, matching `scenarioWorldMode`.
///
/// One `World` for the whole scenario, exactly as the Java side runs against
/// one set of statics: every loop below leaves state behind for the next, and
/// the final `dump_world` compares all 145 of them.
fn scenario_world_mode() -> Result<String, String> {
    use stalker_game_xlat::world_mode::{
        advance_world_mode_recording, expire_timed_world_mode, set_timed_world_mode_code,
        set_world_mode, set_world_mode_code, World, WorldMode,
    };
    use stalker_game_xlat::world_state::{attach_graphics3d, dump_world};

    let mut dump = Dump::new();
    let codes: [i16; 11] = [-2, 0, 1, 2, 3, 4, 5, 9, 11, 13, 14];

    let mut world = World::default();
    // `parseDataPack()` -> `bootstrapApplication()` -> `new Application()` ->
    // `new GameCanvas()`, whose constructor binds the JSR-184 singleton. It is
    // the only thing the data-pack bootstrap does to `World`.
    attach_graphics3d(&mut world);
    let mut loading_step_count: i32;

    fn apply_loading_step_reset(world: &World, first_effect: usize, count: &mut i32) {
        if world.effects[first_effect..]
            .contains(&stalker_game_xlat::world_mode::Effect::ResetLoadingStepCount)
        {
            *count = 0;
        }
    }

    fn previous(world: &World) -> &'static str {
        world.previous_world_mode.name()
    }

    let mut resolved = String::new();
    for code in -4i16..=16 {
        let rendered = match WorldMode::from_serialized_code(code) {
            Ok(mode) => mode.name(),
            Err(_) => "REJECTED",
        };
        resolved.push_str(&format!("{code}={rendered},"));
    }
    dump.raw("worldMode.fromSerializedCode", format!("\"{resolved}\""));

    let mut entered = String::new();
    for code in codes {
        set_world_mode(&mut world, WorldMode::Playing);
        loading_step_count = 99;
        world.source_viewpoint_index = 0;
        world.transition_start_viewpoint_index = 0;
        world.opening_narrative_pending = false;
        let first_effect = world.effects.len();
        set_world_mode_code(&mut world, code, 0)?;
        apply_loading_step_reset(&world, first_effect, &mut loading_step_count);
        entered.push_str(&format!(
            "{code}:{}/{}/{},",
            world.world_mode.name(),
            previous(&world),
            loading_step_count
        ));
    }
    dump.raw("worldMode.setWorldMode", format!("\"{entered}\""));

    let mut timed = String::new();
    for code in codes {
        for duration in [0i32, 3000, 5000, i32::MAX] {
            set_world_mode(&mut world, WorldMode::Playing);
            loading_step_count = 99;
            world.simulation_time_millis = 10_000;
            let first_effect = world.effects.len();
            set_timed_world_mode_code(&mut world, code, duration)?;
            apply_loading_step_reset(&world, first_effect, &mut loading_step_count);
            timed.push_str(&format!(
                "{code}+{duration}:{}/{}/{},",
                world.world_mode.name(),
                world.timed_world_mode_deadline_millis,
                loading_step_count
            ));
        }
    }
    dump.raw("worldMode.setTimedWorldMode", format!("\"{timed}\""));

    // `unloadWorld` sets `animatedLightIndex` to -1 as its very first
    // statement, so forcing the field to 0 first makes it the same probe the
    // Java scenario uses for whether the transition was attempted.
    let mut expiry = String::new();
    for code in codes {
        for now in [0i64, 999, 1000, 1001, 50_000] {
            set_world_mode(&mut world, WorldMode::Playing);
            set_timed_world_mode_code(&mut world, code, 0)?;
            world.timed_world_mode_deadline_millis = 1000;
            world.simulation_time_millis = now;
            world.animated_light_index = 0;
            expire_timed_world_mode(&mut world).map_err(|error| error.to_string())?;
            let fired = world.animated_light_index == -1;
            expiry.push_str(&format!("{code}@{now}:{fired},"));
        }
    }
    dump.raw("worldMode.expireTimedWorldMode", format!("\"{expiry}\""));

    let mut advanced = String::new();
    for code in [-2i16, 1, 3, 4, 5, 9, 11, 14] {
        for narrative in 0..2 {
            set_world_mode(&mut world, WorldMode::Playing);
            world.opening_narrative_pending = narrative == 1;
            world.source_viewpoint_index = 0;
            world.transition_start_viewpoint_index = 0;
            loading_step_count = 99;
            let first_effect = world.effects.len();
            set_timed_world_mode_code(&mut world, code, 0)?;
            advance_world_mode_recording(&mut world, 100, 0, &mut false)
                .map_err(|error| error.to_string())?;
            apply_loading_step_reset(&world, first_effect, &mut loading_step_count);
            advanced.push_str(&format!(
                "{code}n{narrative}:{}/{}/{},",
                world.world_mode.name(),
                previous(&world),
                loading_step_count
            ));
        }
    }
    dump.raw("worldMode.advanceWorldMode", format!("\"{advanced}\""));

    dump_world(&mut dump, &world);
    Ok(dump.render("# scenario=world-mode"))
}

/// Experience-to-level progression, matching `scenarioProgression`.
fn scenario_progression() -> Result<String, String> {
    use stalker_game_xlat::{game_state, inventory, map_travel, world_state::World};
    let mut dump = Dump::new();
    #[rustfmt::skip]
    let experiences: [i32; 29] = [
        0, 1, 149, 150, 151, 209, 210, 289, 290, 389, 390, 529, 530, 669, 670, 809, 810, 1009,
        1010, 1229, 1230, 1231, 2000, 5000, 30000, -1, -500, i16::MAX as i32, i16::MIN as i32,
    ];

    let mut state = game_state::GameState::new();
    for start_level in [1i16, 5, 9, 10, 12] {
        let mut trace = String::new();
        for experience in experiences {
            state.fields.player_level = start_level;
            state.fields.experience_points = experience as i16;
            game_state::update_player_level_from_experience(&mut state);
            trace.push_str(&format!(
                "{}={},",
                state.fields.experience_points, state.fields.player_level
            ));
        }
        dump.raw(
            &format!("progression.from{start_level}"),
            format!("\"{trace}\""),
        );
    }

    // Cumulative climb through the same code, so the sweep is backed by a
    // monotonic run rather than only isolated probes.
    let mut state = game_state::GameState::new();
    let mut climb_world = World::default();
    inventory::reset_for_new_game(
        &mut state,
        &mut stalker_game_xlat::hud::HudTimingState::default(),
        &mut climb_world,
    )
    .unwrap();
    let mut climb = String::new();
    for _ in 0..40 {
        state.fields.experience_points = state.fields.experience_points.wrapping_add(50);
        game_state::update_player_level_from_experience(&mut state);
        climb.push_str(&format!("{},", state.fields.player_level));
    }
    dump.raw("progression.climb", format!("\"{climb}\""));
    dump.int(
        "progression.climb.finalLevel",
        state.fields.player_level as i32,
    );
    dump.int(
        "progression.climb.finalExperience",
        state.fields.experience_points as i32,
    );

    // The same private-method probe as retail. The current location remains
    // available even though it is closed; 9 is unlocked but has no mission
    // label; output order follows the numeric scan rather than mapLocationOrder.
    let mut world = World {
        current_location_id: 12,
        ..Default::default()
    };
    world.location_unlocked[2] = true;
    world.location_unlocked[3] = true;
    world.location_unlocked[4] = true;
    world.location_unlocked[5] = true;
    world.location_unlocked[9] = true;
    world.location_closed[4] = true;
    world.location_closed[12] = true;
    world.location_repeatable[6] = true;
    map_travel::rebuild_available_map_locations(&mut state, &world).unwrap();
    let location_ids = state
        .fields
        .available_map_location_ids
        .as_deref()
        .expect("rebuild allocates the location-id table");
    let text_ids = state
        .fields
        .available_map_location_text_ids
        .as_deref()
        .expect("rebuild allocates the text-id table");
    let mut map_trace = String::new();
    for index in 0..state.fields.available_map_location_count as usize {
        map_trace.push_str(&format!("{}/{},", location_ids[index], text_ids[index]));
    }
    map_trace.push_str(&format!("len={}/{}", location_ids.len(), text_ids.len()));
    dump.raw("progression.mapRebuild", format!("\"{map_trace}\""));
    dump_game_state(&mut dump, &state);

    Ok(dump.render("# scenario=progression"))
}

/// Mirrors `ParseOracle.scenarioFrameTrace`.
///
/// The frame loop, driven deterministically: the world mode is held outside
/// `PLAYING` so the half of `update` that needs a loaded world is skipped, and
/// simulation time is advanced by hand rather than read from a wall clock.
fn scenario_frame_trace() -> Result<String, String> {
    use stalker_game_xlat::{combat, game_state, inventory};

    let mut dump = Dump::new();
    let mut state = game_state::GameState::new();
    let mut frame_world = stalker_game_xlat::world_state::World::default();
    inventory::reset_for_new_game(
        &mut state,
        &mut stalker_game_xlat::hud::HudTimingState::default(),
        &mut frame_world,
    )
    .unwrap();

    frame_world.world_mode = stalker_game_xlat::world_mode::WorldMode::Death;
    let mut hud = stalker_game_xlat::hud::HudTimingState::default();
    let mut effects = Vec::new();

    state.fields.weapon_reload_animation_active = true;
    state.fields.weapon_reload_started_at_world_millis = 0;
    state.fields.weapon_switch_animation_active = true;
    state.fields.weapon_switch_started_at_world_millis = 300;
    state.fields.weapon_transition_sound_played = false;

    let mut latch = String::new();
    for frame in 0..120i64 {
        frame_world.simulation_time_millis = frame * 16;
        combat::update_frame(&mut state, &mut frame_world, &mut hud, &mut effects);
        latch.push(if state.fields.weapon_transition_sound_played {
            '1'
        } else {
            '0'
        });
    }
    dump.raw("frameTrace.transitionLatch", format!("\"{latch}\""));

    state.fields.weapon_reload_animation_active = false;
    state.fields.weapon_switch_animation_active = true;
    state.fields.weapon_switch_started_at_world_millis = 0;
    state.fields.weapon_transition_sound_played = false;
    let mut switch_latch = String::new();
    for frame in 0..120i64 {
        frame_world.simulation_time_millis = frame * 16;
        combat::update_frame(&mut state, &mut frame_world, &mut hud, &mut effects);
        switch_latch.push(if state.fields.weapon_transition_sound_played {
            '1'
        } else {
            '0'
        });
    }
    dump.raw("frameTrace.switchOnlyLatch", format!("\"{switch_latch}\""));

    dump_game_state(&mut dump, &state);

    Ok(dump.render("# scenario=frame-trace"))
}

/// Mirrors `ParseOracle.scenarioGameplayInput`.
///
/// This is exact state equivalence for the private dispatcher. The native
/// progression suite owns the other half of the claim: its transient effects
/// actually reach the camera, RMS, MMAPI and screen host.
fn scenario_gameplay_input() -> Result<String, String> {
    use stalker_game_xlat::bitmap_font::BitmapFontState;
    use stalker_game_xlat::game_state::GameState;
    use stalker_game_xlat::gameplay_input::{self, GameplayInputEffect};
    use stalker_game_xlat::hud::HudTimingState;
    use stalker_game_xlat::input_state::InputState;
    use stalker_game_xlat::inventory::{self, item_id};
    use stalker_game_xlat::platform_util::PlatformUtilState;
    use stalker_game_xlat::world_mode::{self, WorldMode};
    use stalker_game_xlat::world_state::World;
    use stalker_platform::VirtualClock;

    fn reset_fixture(
        state: &mut GameState,
        world: &mut World,
        input: &mut InputState,
        hud: &mut HudTimingState,
    ) {
        *state = GameState::new();
        *world = World::default();
        *input = InputState::new();
        *hud = HudTimingState::default();
        world.simulation_time_millis = 1_000;
        world_mode::reset_for_new_game(world, state, hud).unwrap();
        world.world_mode = WorldMode::Playing;
        world.previous_world_mode = WorldMode::Playing;
        world.simulation_paused = false;
        world.opening_narrative_pending = false;
        world.current_location_id = 0;
        world.current_sublevel_id = 0;
        world.current_connection_index = 0;
        world.aim_yaw_degrees = 0.0;
        world.aim_pitch_degrees = 0.0;
        world.viewpoint_count_by_sublevel[0] = 0;
        world.interactive_count_by_sublevel[0] = 0;
        world.viewpoint_records[0][0][5] = 100.0;
        world.viewpoint_records[0][0][6] = 100.0;
        world.aim_snap_active = false;
        world.dying_enemy_index = -1;
        world.visible_undefeated_enemy_count = 0;
        world.effects.clear();
        state.fields.ending_cutscene_active = false;
        state.fields.weapon_switch_animation_active = false;
        state.fields.weapon_reload_animation_active = false;
        state.fields.weapon_zoom_active = false;
        state.fields.hostile_target_in_crosshair = false;
    }

    #[allow(clippy::too_many_arguments)]
    fn handle(
        state: &mut GameState,
        world: &mut World,
        input: &mut InputState,
        hud: &mut HudTimingState,
        platform: &mut PlatformUtilState,
        font: &BitmapFontState,
        label_lines: &mut Vec<stalker_game_xlat::bitmap_font::WrappedLine>,
        effects: &mut Vec<GameplayInputEffect>,
    ) {
        effects.clear();
        gameplay_input::handle_gameplay_input(
            state,
            world,
            input,
            hud,
            &stalker_game_xlat::character_model_factory::CharacterModelFactoryState::default(),
            platform,
            font,
            label_lines,
            &VirtualClock::new(1_000),
            effects,
        )
        .expect("scenario gameplay input remains inside valid Java fixtures");
    }

    let clock = VirtualClock::new(1_000);
    let mut platform = PlatformUtilState::new(&clock);
    let font = BitmapFontState::default();
    let mut label_lines = Vec::new();
    let mut state = GameState::new();
    let mut world = World::default();
    let mut input = InputState::new();
    let mut hud = HudTimingState::default();
    let mut effects = Vec::new();
    let mut dump = Dump::new();

    let mut guards = String::new();
    for mode in [
        WorldMode::SublevelConnection,
        WorldMode::Death,
        WorldMode::Ending,
        WorldMode::FinalizeSublevelConnection,
        WorldMode::LoadLocation,
        WorldMode::LoadRequested,
    ] {
        reset_fixture(&mut state, &mut world, &mut input, &mut hud);
        world.world_mode = mode;
        input.fire_key_pressed = true;
        handle(
            &mut state,
            &mut world,
            &mut input,
            &mut hud,
            &mut platform,
            &font,
            &mut label_lines,
            &mut effects,
        );
        guards.push_str(&format!("{}={},", mode.name(), input.fire_key_pressed));
    }
    reset_fixture(&mut state, &mut world, &mut input, &mut hud);
    state.fields.ending_cutscene_active = true;
    input.fire_key_pressed = true;
    handle(
        &mut state,
        &mut world,
        &mut input,
        &mut hud,
        &mut platform,
        &font,
        &mut label_lines,
        &mut effects,
    );
    guards.push_str(&format!("ENDING_CUTSCENE={}", input.fire_key_pressed));
    dump.raw("gameplayInput.guards", format!("\"{guards}\""));

    reset_fixture(&mut state, &mut world, &mut input, &mut hud);
    world.simulation_paused = true;
    input.fire_key_pressed = true;
    handle(
        &mut state,
        &mut world,
        &mut input,
        &mut hud,
        &mut platform,
        &font,
        &mut label_lines,
        &mut effects,
    );
    dump.raw(
        "gameplayInput.pausedFireRetained",
        input.fire_key_pressed.to_string(),
    );

    reset_fixture(&mut state, &mut world, &mut input, &mut hud);
    input.left_key_pressed = true;
    input.right_key_pressed = true;
    input.up_key_pressed = true;
    input.down_key_pressed = true;
    input.left_pressed_at_millis = 0;
    input.right_pressed_at_millis = 0;
    input.up_pressed_at_millis = 0;
    input.down_pressed_at_millis = 0;
    handle(
        &mut state,
        &mut world,
        &mut input,
        &mut hud,
        &mut platform,
        &font,
        &mut label_lines,
        &mut effects,
    );
    dump.raw(
        "gameplayInput.movement",
        format!(
            "\"{}/{}/{}/{}/{}/{}\"",
            i32::from(input.left_held_past_acceleration_threshold),
            i32::from(input.right_held_past_acceleration_threshold),
            i32::from(input.up_held_past_acceleration_threshold),
            i32::from(input.down_held_past_acceleration_threshold),
            world.aim_yaw_degrees.to_bits() as i32,
            world.aim_pitch_degrees.to_bits() as i32,
        ),
    );

    reset_fixture(&mut state, &mut world, &mut input, &mut hud);
    input.fire_key_pressed = true;
    handle(
        &mut state,
        &mut world,
        &mut input,
        &mut hud,
        &mut platform,
        &font,
        &mut label_lines,
        &mut effects,
    );
    let fired_sound = effects
        .iter()
        .find_map(|effect| match effect {
            GameplayInputEffect::PlaySound(sound) => Some(*sound),
            _ => None,
        })
        .unwrap_or(-1);
    dump.raw(
        "gameplayInput.fire",
        format!(
            "\"{}/{}/{}/{}/{}\"",
            input.fire_key_pressed,
            state.fields.weapon_ammo_by_slot[0],
            world.weapon_recoil_active,
            world.weapon_recoil_started_at_millis,
            fired_sound,
        ),
    );

    reset_fixture(&mut state, &mut world, &mut input, &mut hud);
    inventory::add_inventory_item(&mut state, &mut hud, &mut world, item_id::ENFIELD_L85S).unwrap();
    inventory::activate_inventory_item(
        &mut state,
        &mut hud,
        &mut world,
        &mut effects,
        item_id::ENFIELD_L85S,
    )
    .unwrap();
    state.fields.weapon_switch_animation_active = false;
    state.fields.weapon_ammo_by_slot[stalker_game_xlat::weapon_slot::ENFIELD_L85S as usize] = 0;
    inventory::add_inventory_item(
        &mut state,
        &mut hud,
        &mut world,
        item_id::ENFIELD_L85S_MAGAZINE,
    )
    .unwrap();
    input.digit1_pressed = true;
    handle(
        &mut state,
        &mut world,
        &mut input,
        &mut hud,
        &mut platform,
        &font,
        &mut label_lines,
        &mut effects,
    );
    dump.raw(
        "gameplayInput.reload",
        format!(
            "\"{}/{}/{}/{}/{}\"",
            input.digit1_pressed,
            state.fields.weapon_ammo_by_slot[stalker_game_xlat::weapon_slot::ENFIELD_L85S as usize],
            state.fields.weapon_reload_animation_active,
            state.fields.weapon_reload_started_at_world_millis,
            inventory::has_inventory_item(&state, item_id::ENFIELD_L85S_MAGAZINE as i32),
        ),
    );

    reset_fixture(&mut state, &mut world, &mut input, &mut hud);
    state.fields.current_weapon_slot = stalker_game_xlat::weapon_slot::ENFIELD_L85S;
    world.active_camera = Some(world.scene.create(stalker_me::m3g::NodeKind::Camera));
    input.pound_key_pressed = true;
    handle(
        &mut state,
        &mut world,
        &mut input,
        &mut hud,
        &mut platform,
        &font,
        &mut label_lines,
        &mut effects,
    );
    dump.raw(
        "gameplayInput.scope",
        format!(
            "\"{}/{}\"",
            input.pound_key_pressed, state.fields.weapon_zoom_active
        ),
    );

    reset_fixture(&mut state, &mut world, &mut input, &mut hud);
    state.current_health = 50;
    inventory::add_inventory_item(
        &mut state,
        &mut hud,
        &mut world,
        item_id::FIELD_FIRST_AID_KIT,
    )
    .unwrap();
    inventory::add_inventory_item(
        &mut state,
        &mut hud,
        &mut world,
        item_id::MILITARY_FIRST_AID_KIT,
    )
    .unwrap();
    input.digit3_pressed = true;
    handle(
        &mut state,
        &mut world,
        &mut input,
        &mut hud,
        &mut platform,
        &font,
        &mut label_lines,
        &mut effects,
    );
    dump.raw(
        "gameplayInput.firstAid",
        format!(
            "\"{}/{}/{}/{}\"",
            input.digit3_pressed,
            state.current_health,
            inventory::has_inventory_item(&state, item_id::FIELD_FIRST_AID_KIT as i32),
            inventory::has_inventory_item(&state, item_id::MILITARY_FIRST_AID_KIT as i32),
        ),
    );

    reset_fixture(&mut state, &mut world, &mut input, &mut hud);
    inventory::add_inventory_item(&mut state, &mut hud, &mut world, item_id::AK_47).unwrap();
    inventory::activate_inventory_item(
        &mut state,
        &mut hud,
        &mut world,
        &mut effects,
        item_id::AK_47,
    )
    .unwrap();
    state.fields.weapon_switch_animation_active = false;
    inventory::activate_inventory_item(
        &mut state,
        &mut hud,
        &mut world,
        &mut effects,
        item_id::FORT_12_PISTOL,
    )
    .unwrap();
    state.fields.weapon_switch_animation_active = false;
    input.right_soft_key_pressed = true;
    handle(
        &mut state,
        &mut world,
        &mut input,
        &mut hud,
        &mut platform,
        &font,
        &mut label_lines,
        &mut effects,
    );
    dump.raw(
        "gameplayInput.weaponToggle",
        format!(
            "\"{}/{}\"",
            input.right_soft_key_pressed, state.fields.current_weapon_slot
        ),
    );

    reset_fixture(&mut state, &mut world, &mut input, &mut hud);
    world.world_mode = WorldMode::OpeningNarrative;
    world.opening_narrative_pending = true;
    hud.opening_narrative_finished = true;
    input.right_soft_key_pressed = true;
    handle(
        &mut state,
        &mut world,
        &mut input,
        &mut hud,
        &mut platform,
        &font,
        &mut label_lines,
        &mut effects,
    );
    dump.raw(
        "gameplayInput.narrativeSkip",
        format!(
            "\"{}/{}/{}/{}\"",
            input.right_soft_key_pressed,
            world.world_mode.name(),
            world.opening_narrative_pending,
            hud.opening_narrative_finished,
        ),
    );

    // Location 5 section 2's authored trigger 51 through FIRE's production
    // nearby-interactive scan and dispatcher, not a direct helper call.
    reset_fixture(&mut state, &mut world, &mut input, &mut hud);
    world.interactive_count_by_sublevel[0] = 1;
    world.interactive_inside_aim_bounds[0] = true;
    world.interactive_records[0][0]
        [stalker_game_xlat::level_limits::level_record::INTERACTIVE_TRIGGER_CODE] =
        stalker_game_xlat::dialogue::trigger_code::AWARD_QUEST_ITEMS_140_128 as f32;
    input.fire_key_pressed = true;
    handle(
        &mut state,
        &mut world,
        &mut input,
        &mut hud,
        &mut platform,
        &font,
        &mut label_lines,
        &mut effects,
    );
    dump.raw(
        "gameplayInput.authoredTrigger51",
        format!(
            "\"{}/{}/{}/{}/{}/{}\"",
            input.fire_key_pressed,
            state.fields.interaction_world_entity_index,
            state.fields.money_balance,
            state.fields.quest_item_ids[0],
            stalker_game_xlat::world_updates::get_dialogue_trigger_code(&world, 0)
                .map_err(|error| error.to_string())?,
            state.fields.map_available,
        ),
    );

    reset_fixture(&mut state, &mut world, &mut input, &mut hud);
    input.star_key_pressed = true;
    handle(
        &mut state,
        &mut world,
        &mut input,
        &mut hud,
        &mut platform,
        &font,
        &mut label_lines,
        &mut effects,
    );
    dump.raw(
        "gameplayInput.starCleared",
        input.star_key_pressed.to_string(),
    );

    Ok(dump.render("# scenario=gameplay-input"))
}

/// Mirrors `ParseOracle.scenarioScreenRouting`.
fn scenario_screen_routing() -> Result<String, String> {
    use stalker_game_xlat::screens;

    let mut dump = Dump::new();

    let mut confirmation = screens::confirmation_dialog();
    confirmation.initialize_confirmation_routes();
    let mut information = screens::information_screen();
    information.initialize_information_routes();

    for (name, mut screen) in [
        ("confirmationDialog", confirmation),
        ("informationScreen", information),
    ] {
        dump.raw(
            &format!("{name}.promptTable"),
            encode_short_rows(&screen.prompt_text_ids_by_role_and_context),
        );
        dump.bytes(
            &format!("{name}.primaryContexts"),
            screen.primary_destination_contexts_by_context.as_deref(),
        );
        dump.bytes(
            &format!("{name}.secondaryContexts"),
            screen.secondary_destination_contexts_by_context.as_deref(),
        );

        let contexts = screen.context_count();
        dump.int(&format!("{name}.contextCount"), contexts as i32);
        for context in 0..contexts as i8 {
            let key = format!("{name}.context{context}");
            let activated = screen
                .activate(context)
                .map_err(|error| format!("{name}.activate({context}): {error}"))?;
            dump.raw(&format!("{key}.activate"), activated.to_string());
            dump.int(&format!("{key}.title"), screen.title_text_id as i32);
            dump.int(
                &format!("{key}.secondaryPrompt"),
                screen.secondary_prompt_text_id as i32,
            );
            dump.int(
                &format!("{key}.primaryPrompt"),
                screen.primary_prompt_text_id as i32,
            );
            dump.int(
                &format!("{key}.selectedContext"),
                screen.selected_context as i32,
            );
            dump.raw(
                &format!("{key}.primaryScreen"),
                format!(
                    "\"{}\"",
                    routed_name(
                        screen.primary_destination_screens_by_context.as_deref(),
                        context,
                    )
                ),
            );
            dump.raw(
                &format!("{key}.secondaryScreen"),
                format!(
                    "\"{}\"",
                    routed_name(
                        screen.secondary_destination_screens_by_context.as_deref(),
                        context,
                    )
                ),
            );
        }
    }

    Ok(dump.render("# scenario=screen-routing"))
}

/// Mirrors `ParseOracle.scenarioScreenRouter`.
///
/// The router is the one path every menu transition takes. Its interesting
/// property is that the pending pair is recorded whether or not the destination
/// accepts, and that two of the four refusing contexts have already changed the
/// canvas by the time they refuse.
fn scenario_screen_router(archive: &Path) -> Result<String, String> {
    use stalker_game_xlat::application::{self, Runtime};
    use stalker_game_xlat::game_canvas;
    use stalker_game_xlat::screens::{ListMenuExtra, ScreenRef};

    let source = JarResourceSource::open(archive)
        .map_err(|error| format!("{}: {error}", archive.display()))?;

    let mut game = Game::new();
    application::construct(&mut game, &source);
    let pack = source
        .open("/d")
        .ok_or_else(|| "the archive has no /d data pack".to_string())?;
    let mut input = DataInputStream::new(pack);
    bitmap_font::load_font(&mut game.bitmap_font, &mut input, 0)
        .map_err(|error| format!("loadFont(0): {error}"))?;
    bitmap_font::load_font(&mut game.bitmap_font, &mut input, 1)
        .map_err(|error| format!("loadFont(1): {error}"))?;
    bitmap_font::load_text_table(&mut game.bitmap_font, &mut input)
        .map_err(|error| format!("loadTextTable: {error}"))?;
    resource_manager::read_sprite_tables(
        &mut game.resource_manager,
        &mut game.ui_layout,
        &mut input,
    );
    bitmap_font::initialize_number_sprite_ids(&mut game.bitmap_font);
    game.ui_layout.font1_height = bitmap_font::font_height(&game.bitmap_font, 1)
        .map_err(|error| format!("fontHeight(1): {error}"))?;
    game.ui_layout.font1_glyph10_width = bitmap_font::glyph_advance(&game.bitmap_font, 1, 10)
        .map_err(|error| format!("glyphAdvance(1,10): {error}"))?;

    let mut runtime = Runtime::new(game);
    application::initialize_screens_runtime(&mut runtime).map_err(|error| error.to_string())?;
    let router_clock = stalker_platform::VirtualClock::new(1_000);
    // The journal context takes its rows from the map-travel state instead of
    // the static tables and wraps every one of them; `enterMapTravelScreen`
    // fills these with `orderIndex + 354`.
    runtime.game_state.fields.available_map_location_count = 3;
    runtime.game_state.fields.available_map_location_text_ids = Some(vec![354, 355, 356]);

    // The compile harness's `Canvas.getGameAction`, which answers 0 for every
    // code. A device answers otherwise; that mapping is device policy and not
    // part of the recovered game.
    let device_game_action = |_code: i32| 0;
    let mut router_world = stalker_game_xlat::world_state::World::default();
    let mut router_effects = Vec::new();

    let mut dump = Dump::new();
    dump.raw("initialize.loading.routes", "true".to_string());
    dump.raw(
        "initialize.confirmation.primaryRoutes",
        runtime
            .confirmation_dialog
            .primary_destination_screens_by_context
            .is_some()
            .to_string(),
    );
    dump.raw(
        "initialize.confirmation.secondaryRoutes",
        runtime
            .confirmation_dialog
            .secondary_destination_screens_by_context
            .is_some()
            .to_string(),
    );
    dump.raw(
        "initialize.playerName.primaryRoutes",
        runtime
            .player_name
            .framed
            .primary_destination_screens_by_context
            .is_some()
            .to_string(),
    );
    dump.raw(
        "initialize.playerName.secondaryRoutes",
        runtime
            .player_name
            .framed
            .secondary_destination_screens_by_context
            .is_some()
            .to_string(),
    );
    dump.raw(
        "initialize.information.secondaryRoutes",
        runtime
            .information
            .framed
            .secondary_destination_screens_by_context
            .is_some()
            .to_string(),
    );
    dump.raw(
        "initialize.listMenu.secondaryRoutes",
        runtime
            .list_menu
            .framed
            .secondary_destination_screens_by_context
            .is_some()
            .to_string(),
    );
    dump.raw(
        "initialize.settings.secondaryRoutes",
        runtime
            .settings
            .framed
            .secondary_destination_screens_by_context
            .is_some()
            .to_string(),
    );
    dump.raw(
        "initialize.saveSlot.secondaryRoutes",
        runtime
            .save_slot
            .framed
            .secondary_destination_screens_by_context
            .is_some()
            .to_string(),
    );
    dump.raw(
        "initialize.mainMenu.withProfilesRoutes",
        runtime
            .main_menu
            .destinations_with_profiles
            .is_some()
            .to_string(),
    );
    dump.raw(
        "initialize.mainMenu.withoutProfilesRoutes",
        runtime
            .main_menu
            .destinations_without_profiles
            .is_some()
            .to_string(),
    );
    dump.int("framed.contentX", runtime.framed.content_x);
    dump.int("framed.contentY", runtime.framed.content_y);
    dump.int("framed.contentWidth", runtime.framed.content_width);
    dump.int("framed.contentHeight", runtime.framed.content_height);
    dump.int("layout.listRowHeight", ui_layout::LIST_ROW_HEIGHT);
    dump.int("layout.uiLineHeight", ui_layout::UI_LINE_HEIGHT);
    dump.raw(
        "layout.siteUrl",
        format!(
            "\"{}\"",
            runtime
                .layout
                .site_url
                .clone()
                .unwrap_or("null".to_string())
        ),
    );

    let mut normalized = String::new();
    let mut actions = String::new();
    for code in -10..=60i32 {
        normalized.push_str(&format!(
            "{code}={},",
            game_canvas::normalize_key_code(code, &device_game_action)
        ));
        actions.push_str(&format!(
            "{code}={},",
            game_canvas::get_game_action(code, &device_game_action)
        ));
    }
    dump.raw("canvas.normalizeKeyCode", format!("\"{normalized}\""));
    dump.raw("canvas.getGameAction", format!("\"{actions}\""));

    let sweep = [
        (ScreenRef::Loading, "loading"),
        (ScreenRef::MainMenu, "mainMenu"),
        (ScreenRef::ConfirmationDialog, "confirmation"),
        (ScreenRef::Information, "information"),
        (ScreenRef::ListMenu, "listMenu"),
        (ScreenRef::Settings, "settings"),
        (ScreenRef::SaveSlot, "saveSlot"),
        (ScreenRef::PlayerName, "playerName"),
    ];

    for (screen, name) in sweep {
        for context in 0..=16i8 {
            let key = format!("show.{name}.{context}");
            if let Err(error) =
                application::show_screen(&mut runtime, screen, context, &router_clock)
            {
                dump.raw(
                    &format!("{key}.throws"),
                    format!("\"{}\"", java_exception_name(&error)),
                );
            }
            dump.raw(
                &format!("{key}.pendingScreen"),
                format!("\"{}\"", screen_ref_name(runtime.app.pending_screen)),
            );
            dump.int(
                &format!("{key}.pendingContext"),
                runtime.app.pending_context as i32,
            );
            dump.raw(
                &format!("{key}.activeScreen"),
                format!("\"{}\"", screen_ref_name(runtime.canvas.active_screen)),
            );
            dump.int(&format!("{key}.listTextX"), runtime.layout.list_text_x);
            dump_routed_screen(&mut dump, &key, &runtime, screen);
        }
    }

    dump.int("audio.soundSetting", runtime.audio.sound_setting as i32);
    dump.int(
        "audio.vibrationSetting",
        runtime.audio.vibration_setting as i32,
    );
    dump.raw(
        "audio.soundEnabled",
        runtime.audio.sound_enabled.to_string(),
    );
    dump.raw(
        "audio.vibrationEnabled",
        runtime.audio.vibration_enabled.to_string(),
    );
    dump.int("audio.activePlayerIndex", runtime.audio.active_player_index);
    dump.int("app.playerCount", runtime.app.player_count as i32);
    dump.int(
        "app.selectedPlayerProfileIndex",
        runtime.app.selected_player_profile_index as i32,
    );
    let setting_values = match &runtime.settings.extra {
        ListMenuExtra::Settings(values) => values.clone(),
        _ => Vec::new(),
    };
    dump.raw(
        "settings.settingValues",
        format!("\"{}\"", encode_trailing_bytes(&setting_values)),
    );
    dump.raw(
        "settings.qpset",
        format!(
            "\"{}\"",
            match &runtime.app.settings_record {
                None => "null".to_string(),
                Some(record) => encode_trailing_bytes(record),
            }
        ),
    );

    match application::refresh_current_screen(&mut runtime, &router_clock) {
        Ok(()) => dump.raw("refreshStale.throws", "\"none\"".to_string()),
        Err(error) => dump.raw(
            "refreshStale.throws",
            format!("\"{}\"", java_exception_name(&error)),
        ),
    }
    dump.raw(
        "refreshStale.pendingScreen",
        format!("\"{}\"", screen_ref_name(runtime.app.pending_screen)),
    );
    dump.int(
        "refreshStale.pendingContext",
        runtime.app.pending_context as i32,
    );

    application::show_screen(&mut runtime, ScreenRef::Information, 1, &router_clock)
        .map_err(|error| format!("showScreen(information, 1): {error}"))?;
    application::refresh_current_screen(&mut runtime, &router_clock)
        .map_err(|error| format!("refreshCurrentScreen: {error}"))?;
    dump.raw(
        "refresh.pendingScreen",
        format!("\"{}\"", screen_ref_name(runtime.app.pending_screen)),
    );
    dump.int("refresh.pendingContext", runtime.app.pending_context as i32);
    dump.raw(
        "refresh.activeScreen",
        format!("\"{}\"", screen_ref_name(runtime.canvas.active_screen)),
    );

    application::resume_gameplay(&mut runtime);
    dump.raw(
        "resume.activeScreen",
        format!("\"{}\"", screen_ref_name(runtime.canvas.active_screen)),
    );
    dump.raw(
        "resume.pendingScreen",
        format!("\"{}\"", screen_ref_name(runtime.app.pending_screen)),
    );

    application::force_show_screen(
        &mut runtime,
        ScreenRef::MainMenu,
        stalker_game_xlat::main_menu::main_menu_context::EXIT_APPLICATION,
        &router_clock,
    )
    .map_err(|error| format!("forceShowScreen: {error}"))?;
    dump.raw(
        "force.activeScreen",
        format!("\"{}\"", screen_ref_name(runtime.canvas.active_screen)),
    );

    application::show_screen(
        &mut runtime,
        ScreenRef::MainMenu,
        stalker_game_xlat::main_menu::main_menu_context::SHOW_WITH_MUSIC,
        &router_clock,
    )
    .map_err(|error| format!("showScreen(mainMenu, 1): {error}"))?;
    let mut delivery = String::new();
    for pressed in [-4i32, 5, 54, -3, 2] {
        runtime.main_menu.animation_state =
            stalker_game_xlat::main_menu::menu_animation_state::STABLE;
        let before = runtime.main_menu.selected_index;
        application::canvas_key_pressed(
            &mut runtime,
            pressed,
            &device_game_action,
            &source,
            &mut router_world,
            &mut router_effects,
            &router_clock,
        )
        .map_err(|error| format!("keyPressed({pressed}): {error}"))?;
        delivery.push_str(&format!(
            "{pressed}:{before}->{},",
            runtime.main_menu.selected_index
        ));
    }
    dump.raw("delivery.mainMenu", format!("\"{delivery}\""));

    // Fire on every row. This is the whole point of the router: the menu reads
    // its own destination tables and hands the pair to `showScreen`, and with
    // no profile the table is seven long, so row 7 -- which the eight-row table
    // would have -- overruns instead of routing.
    runtime.app.notify_destroyed_count = 0;
    runtime.app.platform_request_count = 0;
    let mut fired = String::new();
    for index in 0..8i32 {
        application::show_screen(
            &mut runtime,
            ScreenRef::MainMenu,
            stalker_game_xlat::main_menu::main_menu_context::SHOW_WITH_MUSIC,
            &router_clock,
        )
        .map_err(|error| format!("showScreen(mainMenu, 1): {error}"))?;
        runtime.main_menu.selected_index = index;
        runtime.main_menu.animation_state =
            stalker_game_xlat::main_menu::menu_animation_state::STABLE;
        fired.push_str(&format!("{index}="));
        let platform_requests_before = runtime.app.platform_request_count;
        let result = application::canvas_key_pressed(
            &mut runtime,
            -5,
            &device_game_action,
            &source,
            &mut router_world,
            &mut router_effects,
            &router_clock,
        );
        // ParseOracle's MIDlet platform stub returns successfully. Resume the
        // host-owned call continuation before observing the Java method's
        // post-call state, just as the synchronous retail invocation does.
        if runtime.app.platform_request_count != platform_requests_before {
            application::complete_platform_request(&mut runtime, true);
        }
        match result {
            Ok(()) => fired.push_str(&format!(
                "{}/{}/{}",
                screen_ref_name(runtime.app.pending_screen),
                runtime.app.pending_context,
                screen_ref_name(runtime.canvas.active_screen),
            )),
            Err(error) => fired.push_str(&format!("!{}", java_exception_name(&error))),
        }
        fired.push(',');
    }
    dump.raw("delivery.mainMenuFire", format!("\"{fired}\""));
    dump.int(
        "delivery.mainMenuNotifyDestroyed",
        runtime.app.notify_destroyed_count,
    );
    dump.int(
        "delivery.mainMenuPlatformRequests",
        runtime.app.platform_request_count,
    );

    application::show_screen(
        &mut runtime,
        ScreenRef::ConfirmationDialog,
        2,
        &router_clock,
    )
    .map_err(|error| format!("showScreen(dialog, 2): {error}"))?;
    application::canvas_key_pressed(
        &mut runtime,
        3,
        &device_game_action,
        &source,
        &mut router_world,
        &mut router_effects,
        &router_clock,
    )
    .map_err(|error| format!("keyPressed(3): {error}"))?;
    dump.raw(
        "delivery.dialogRawThree",
        format!("\"{}\"", screen_ref_name(runtime.canvas.active_screen)),
    );

    application::show_screen(
        &mut runtime,
        ScreenRef::ConfirmationDialog,
        2,
        &router_clock,
    )
    .map_err(|error| format!("showScreen(dialog, 2): {error}"))?;
    application::canvas_key_pressed(
        &mut runtime,
        -7,
        &device_game_action,
        &source,
        &mut router_world,
        &mut router_effects,
        &router_clock,
    )
    .map_err(|error| format!("keyPressed(-7): {error}"))?;
    dump.raw(
        "delivery.dialogSoftKey",
        format!("\"{}\"", screen_ref_name(runtime.canvas.active_screen)),
    );
    dump.int(
        "delivery.dialogSoftKeyContext",
        runtime.app.pending_context as i32,
    );

    // PlayerNameScreen's SOFT_LEFT arm does not read the alphabet tables in
    // Java. Catch a candidate panic here so the oracle can report an ordinary
    // field mismatch instead of losing the whole scenario when that dependency
    // has been widened accidentally.
    let saved_active_screen = runtime.canvas.active_screen;
    let saved_pending_screen = runtime.app.pending_screen;
    let saved_pending_context = runtime.app.pending_context;
    application::force_show_screen(&mut runtime, ScreenRef::PlayerName, 1, &router_clock)
        .map_err(|error| format!("forceShowScreen(playerName unloaded): {error}"))?;
    runtime.player_name.editor.name_length = 1;
    runtime.player_name.editor.name_buffer[0] = 42;
    let saved_text_offsets = runtime.font.text_offsets.take();
    let saved_text_glyphs = runtime.font.text_glyphs.take();
    let unloaded_backspace = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        application::canvas_key_pressed(
            &mut runtime,
            -6,
            &device_game_action,
            &source,
            &mut router_world,
            &mut router_effects,
            &router_clock,
        )
    }));
    let unloaded_backspace_failure = match unloaded_backspace {
        Ok(Ok(())) => "none",
        Ok(Err(_)) => "java-error",
        Err(_) => "panic",
    };
    dump.raw(
        "delivery.playerNameUnloadedBackspace.throws",
        format!("\"{unloaded_backspace_failure}\""),
    );
    dump.int(
        "delivery.playerNameUnloadedBackspace.nameLength",
        runtime.player_name.editor.name_length,
    );
    dump.raw(
        "delivery.playerNameUnloadedBackspace.activeScreen",
        format!("\"{}\"", screen_ref_name(runtime.canvas.active_screen)),
    );
    runtime.font.text_offsets = saved_text_offsets;
    runtime.font.text_glyphs = saved_text_glyphs;
    runtime.canvas.active_screen = saved_active_screen;
    runtime.app.pending_screen = saved_pending_screen;
    runtime.app.pending_context = saved_pending_context;

    // The original screen graph constructs these profile screens but has no
    // destination-table edge into them. Force PlayerName exactly as the retail
    // oracle does, then drive the raw GameCanvas path and the LoadingScreen
    // resource action through to the emitted qppla bytes.
    runtime.app.player_count = 0;
    runtime.app.selected_player_profile_index = -1;
    if let ListMenuExtra::SaveSlot(names) = &mut runtime.save_slot.extra {
        *names = [None, None, None];
    }
    application::force_show_screen(&mut runtime, ScreenRef::PlayerName, 1, &router_clock)
        .map_err(|error| format!("forceShowScreen(playerName): {error}"))?;
    runtime.player_name.editor.selected_glyph_index = 3;
    application::canvas_key_pressed(
        &mut runtime,
        -5,
        &device_game_action,
        &source,
        &mut router_world,
        &mut router_effects,
        &router_clock,
    )
    .map_err(|error| format!("playerName FIRE: {error}"))?;
    application::canvas_key_pressed(
        &mut runtime,
        -7,
        &device_game_action,
        &source,
        &mut router_world,
        &mut router_effects,
        &router_clock,
    )
    .map_err(|error| format!("playerName SOFT_RIGHT: {error}"))?;
    dump.raw(
        "delivery.playerName.pendingScreen",
        format!("\"{}\"", screen_ref_name(runtime.app.pending_screen)),
    );
    dump.int(
        "delivery.playerName.pendingContext",
        runtime.app.pending_context as i32,
    );
    dump.raw(
        "delivery.playerName.activeScreen",
        format!("\"{}\"", screen_ref_name(runtime.canvas.active_screen)),
    );
    dump.int(
        "delivery.playerName.playerCount",
        runtime.app.player_count as i32,
    );
    dump.int(
        "delivery.playerName.selectedProfile",
        runtime.app.selected_player_profile_index as i32,
    );
    let loading_clock = stalker_platform::VirtualClock::new(0);
    let mut loading_calls = Vec::new();
    let action = runtime
        .loading
        .render(&runtime.font, &mut loading_calls, &loading_clock)
        .map_err(|error| format!("playerName loading render: {error}"))?;
    let host_action =
        application::apply_loading_action(&mut runtime, action, &source, None, &loading_clock)
            .map_err(|error| format!("playerName loading transition: {error}"))?;
    if host_action.is_some() {
        // The Java oracle's in-memory RMS stub completes this synchronous call.
        application::complete_loading_host_action(&mut runtime, &loading_clock)
            .map_err(|error| format!("playerName loading continuation: {error}"))?;
    }
    dump.raw(
        "delivery.playerName.returnedScreen",
        format!("\"{}\"", screen_ref_name(runtime.canvas.active_screen)),
    );
    dump.raw(
        "delivery.playerName.qppla",
        format!(
            "\"{}\"",
            runtime
                .app
                .player_profiles_record
                .as_deref()
                .map(encode_trailing_bytes)
                .unwrap_or_else(|| "null".to_string())
        ),
    );

    application::force_show_screen(
        &mut runtime,
        ScreenRef::SaveSlot,
        stalker_game_xlat::screen_state::list_menu_context::SAVE_SLOTS,
        &router_clock,
    )
    .map_err(|error| format!("forceShowScreen(saveSlot): {error}"))?;
    runtime.save_slot.list.selected_item_index = 0;
    application::canvas_key_pressed(
        &mut runtime,
        -5,
        &device_game_action,
        &source,
        &mut router_world,
        &mut router_effects,
        &router_clock,
    )
    .map_err(|error| format!("saveSlot FIRE: {error}"))?;
    dump.int(
        "delivery.saveSlot.selectedProfile",
        runtime.app.selected_player_profile_index as i32,
    );
    dump.int(
        "delivery.saveSlot.pendingContext",
        runtime.app.pending_context as i32,
    );
    dump.raw(
        "delivery.saveSlot.returnedScreen",
        format!("\"{}\"", screen_ref_name(runtime.canvas.active_screen)),
    );

    let mut input_state = stalker_game_xlat::input_state::InputState::new();
    dump.raw("lifecycle.hiddenBefore", runtime.canvas.hidden.to_string());
    application::start_app(&mut runtime, &mut router_world.simulation_paused);
    dump.raw(
        "lifecycle.startWithoutPause",
        runtime.canvas.resume_repaint_pending.to_string(),
    );
    application::pause_app(
        &mut runtime,
        &mut input_state,
        &mut router_world.simulation_paused,
    );
    dump.raw("lifecycle.pausedHidden", runtime.canvas.hidden.to_string());
    dump.raw(
        "lifecycle.pausedPending",
        runtime.canvas.resume_repaint_pending.to_string(),
    );
    dump.raw(
        "lifecycle.pausedSimulation",
        router_world.simulation_paused.to_string(),
    );
    application::pause_app(
        &mut runtime,
        &mut input_state,
        &mut router_world.simulation_paused,
    );
    dump.raw(
        "lifecycle.secondPauseHidden",
        runtime.canvas.hidden.to_string(),
    );
    application::start_app(&mut runtime, &mut router_world.simulation_paused);
    dump.raw("lifecycle.resumedHidden", runtime.canvas.hidden.to_string());
    dump.raw(
        "lifecycle.resumedPending",
        runtime.canvas.resume_repaint_pending.to_string(),
    );
    dump.raw(
        "lifecycle.resumedSimulation",
        router_world.simulation_paused.to_string(),
    );

    Ok(dump.render("# scenario=screen-router"))
}

/// Mirrors `ParseOracle.scenarioDebugScreen`.
fn scenario_debug_screen() -> Result<String, String> {
    use stalker_game_xlat::application::{self, Runtime};
    use stalker_game_xlat::debug_screen;
    use stalker_game_xlat::screen_state::key_code;
    use stalker_game_xlat::screens::ScreenRef;
    use stalker_platform::{MemoryRecordStorage, MemoryResourceSource, RecordStorage};

    // `Application()` registers `players`, then its `GameplayScreen`
    // constructor registers `timers`. The screen has no retail route, so the
    // oracle explicitly forces the already-constructed first instance.
    let mut runtime = Runtime::new(Game::new());
    let debug_clock = stalker_platform::VirtualClock::new(1_000);
    let device_game_action = |_code: i32| 0;
    let source = MemoryResourceSource::new();
    let mut debug_world = stalker_game_xlat::world_state::World::default();
    let mut debug_effects = Vec::new();
    let mut dump = Dump::new();

    dump.int("debug.count", runtime.debug.debugger_count);
    dump.raw("debug.title0", format!("\"{}\"", runtime.debug.titles[0]));
    dump.raw("debug.title1", format!("\"{}\"", runtime.debug.titles[1]));

    runtime.debug.active_index = 0;
    application::force_show_screen(&mut runtime, ScreenRef::Debug, 0, &debug_clock)
        .map_err(|error| format!("forceShowScreen(debugger 0): {error}"))?;
    runtime.debug.selected_index = 1;
    let mut chooser_calls = Vec::new();
    debug_screen::render(&runtime.debug, 123_456, &mut chooser_calls)
        .map_err(|error| format!("render chooser: {error}"))?;
    normalize_debug_calls(&mut chooser_calls);
    dump.raw("debug.chooserCalls", encode_call_list(&chooser_calls));

    application::canvas_key_pressed(
        &mut runtime,
        key_code::NAV_FIRE,
        &device_game_action,
        &source,
        &mut debug_world,
        &mut debug_effects,
        &debug_clock,
    )
    .map_err(|error| format!("debug FIRE: {error}"))?;
    dump.raw(
        "debug.activeAfterFire",
        format!("\"{}\"", runtime.debug.titles[runtime.debug.active_index]),
    );
    dump.raw(
        "debug.choosingAfterFire",
        runtime.debug.choosing_debugger.to_string(),
    );
    let mut page_calls = Vec::new();
    debug_screen::render(&runtime.debug, 987_654, &mut page_calls)
        .map_err(|error| format!("render page: {error}"))?;
    normalize_debug_calls(&mut page_calls);
    dump.raw("debug.pageCalls", encode_call_list(&page_calls));

    application::canvas_key_pressed(
        &mut runtime,
        key_code::STAR,
        &device_game_action,
        &source,
        &mut debug_world,
        &mut debug_effects,
        &debug_clock,
    )
    .map_err(|error| format!("debug STAR: {error}"))?;
    dump.raw(
        "debug.lineAfterStar",
        format!(
            "\"{}\"",
            runtime.debug.lines[runtime.debug.active_index][0]
                .as_deref()
                .unwrap_or("null")
        ),
    );

    application::canvas_key_pressed(
        &mut runtime,
        key_code::SOFT_LEFT,
        &device_game_action,
        &source,
        &mut debug_world,
        &mut debug_effects,
        &debug_clock,
    )
    .map_err(|error| format!("debug SOFT_LEFT: {error}"))?;
    dump.raw(
        "debug.choosingAfterSoftLeft",
        runtime.debug.choosing_debugger.to_string(),
    );
    application::canvas_key_pressed(
        &mut runtime,
        key_code::NAV_UP,
        &device_game_action,
        &source,
        &mut debug_world,
        &mut debug_effects,
        &debug_clock,
    )
    .map_err(|error| format!("debug stub UP: {error}"))?;
    dump.int("debug.selectedAfterStubUp", runtime.debug.selected_index);

    let mut empty_storage = MemoryRecordStorage::new();
    runtime.app.player_count = 2;
    runtime.app.selected_player_profile_index = 1;
    application::canvas_key_pressed(
        &mut runtime,
        key_code::DIGIT_0,
        &device_game_action,
        &source,
        &mut debug_world,
        &mut debug_effects,
        &debug_clock,
    )
    .map_err(|error| format!("debug empty DIGIT_0 dispatch: {error}"))?;
    let empty_wipe_threw = if std::mem::take(&mut runtime.record_store_wipe_requested) {
        debug_screen::delete_all_record_stores(&mut empty_storage)
            == Err(stalker_jvm::JavaError::NullPointer)
    } else {
        false
    };
    dump.raw("debug.emptyWipeThrew", empty_wipe_threw.to_string());
    dump.int(
        "debug.emptyWipePlayerCount",
        runtime.app.player_count as i32,
    );
    dump.int(
        "debug.emptyWipeSelectedProfile",
        runtime.app.selected_player_profile_index as i32,
    );

    let mut storage = MemoryRecordStorage::new();
    for (index, name) in ["qpset", "qppla", "qpmrsp"].iter().enumerate() {
        storage
            .open(name, true)
            .map_err(|error| format!("open {name}: {error}"))?;
        storage
            .add_record(name, &[index as u8 + 1])
            .map_err(|error| format!("seed {name}: {error}"))?;
        storage
            .close(name)
            .map_err(|error| format!("close seeded {name}: {error}"))?;
    }
    runtime.app.player_count = 2;
    runtime.app.selected_player_profile_index = 1;
    application::canvas_key_pressed(
        &mut runtime,
        key_code::DIGIT_0,
        &device_game_action,
        &source,
        &mut debug_world,
        &mut debug_effects,
        &debug_clock,
    )
    .map_err(|error| format!("debug DIGIT_0: {error}"))?;
    if std::mem::take(&mut runtime.record_store_wipe_requested) {
        debug_screen::delete_all_record_stores(&mut storage)
            .map_err(|error| format!("delete debug record stores: {error}"))?;
        application::complete_debug_record_store_wipe(&mut runtime);
    }
    dump.raw(
        "debug.qpsetDeleted",
        (!storage.contains("qpset")).to_string(),
    );
    dump.raw(
        "debug.qpplaDeleted",
        (!storage.contains("qppla")).to_string(),
    );
    dump.raw(
        "debug.qpmrspDeleted",
        (!storage.contains("qpmrsp")).to_string(),
    );
    dump.int("debug.playerCount", runtime.app.player_count as i32);
    dump.int(
        "debug.selectedProfile",
        runtime.app.selected_player_profile_index as i32,
    );

    Ok(dump.render("# scenario=debug-screen"))
}

fn normalize_debug_calls(calls: &mut [String]) {
    for call in calls {
        if call.starts_with("drawString free:") {
            *call = "drawString free:* 80 30 0".to_string();
        }
    }
}

/// Mirrors `ParseOracle.scenarioFramedRender`.
///
/// Every render body the main menu can reach, as an ordered draw-call trace
/// plus the shared state each body left behind. Comparing only the calls would
/// let a body that draws correctly and then corrupts the next frame's clip pass.
fn scenario_framed_render(archive: &Path) -> Result<String, String> {
    use stalker_game_xlat::application::{self, Runtime};
    use stalker_game_xlat::screens::ListMenuExtra;
    use stalker_game_xlat::{loading_screen, screen_state, scrollable_text};

    let source = JarResourceSource::open(archive)
        .map_err(|error| format!("{}: {error}", archive.display()))?;

    let mut game = Game::new();
    application::construct(&mut game, &source);
    let pack = source
        .open("/d")
        .ok_or_else(|| "the archive has no /d data pack".to_string())?;
    let mut input = DataInputStream::new(pack);
    bitmap_font::load_font(&mut game.bitmap_font, &mut input, 0)
        .map_err(|error| format!("loadFont(0): {error}"))?;
    bitmap_font::load_font(&mut game.bitmap_font, &mut input, 1)
        .map_err(|error| format!("loadFont(1): {error}"))?;
    bitmap_font::load_text_table(&mut game.bitmap_font, &mut input)
        .map_err(|error| format!("loadTextTable: {error}"))?;
    resource_manager::read_sprite_tables(
        &mut game.resource_manager,
        &mut game.ui_layout,
        &mut input,
    );
    resource_manager::load_initial_ui_images(&mut game.resource_manager, &source);
    bitmap_font::initialize_number_sprite_ids(&mut game.bitmap_font);
    game.ui_layout.font1_height = bitmap_font::font_height(&game.bitmap_font, 1)
        .map_err(|error| format!("fontHeight(1): {error}"))?;
    game.ui_layout.font1_glyph10_width = bitmap_font::glyph_advance(&game.bitmap_font, 1, 10)
        .map_err(|error| format!("glyphAdvance(1,10): {error}"))?;

    let atlas_labels = game.resource_manager.images.clone();
    let mut runtime = Runtime::new(game);
    application::initialize_screens_runtime(&mut runtime).map_err(|error| error.to_string())?;
    let clock = stalker_platform::VirtualClock::new(0);
    let label = move |index: i8| {
        atlas_labels
            .get(index as usize)
            .and_then(Clone::clone)
            .unwrap_or_else(|| "null".to_string())
    };

    let mut dump = Dump::new();
    dump.int(
        "layout.chromePrimaryCenterX",
        runtime.layout.chrome_primary_center_x,
    );
    dump.int(
        "layout.chromePrimaryCenterY",
        runtime.layout.chrome_primary_center_y,
    );
    dump.int(
        "layout.chromeSecondaryCenterX",
        runtime.layout.chrome_secondary_center_x,
    );
    dump.int(
        "layout.chromeSecondaryCenterY",
        runtime.layout.chrome_secondary_center_y,
    );
    dump.int(
        "layout.chromeTertiaryCenterX",
        runtime.layout.chrome_tertiary_center_x,
    );
    dump.int(
        "layout.chromeTertiaryCenterY",
        runtime.layout.chrome_tertiary_center_y,
    );
    dump.int(
        "font.height0",
        bitmap_font::font_height(&runtime.font, 0)
            .map_err(|error| format!("fontHeight(0): {error}"))?,
    );
    dump.int(
        "font.height1",
        bitmap_font::font_height(&runtime.font, 1)
            .map_err(|error| format!("fontHeight(1): {error}"))?,
    );

    for context in 0..6i8 {
        runtime
            .confirmation_dialog
            .activate_confirmation_dialog(context)
            .map_err(|error| format!("dialog.activate({context}): {error}"))?;
        let mut calls = Vec::new();
        runtime
            .confirmation_dialog
            .render_confirmation_dialog(
                &runtime.font,
                &runtime.layout,
                &runtime.resources,
                &mut runtime.framed,
                &label,
                &mut calls,
            )
            .map_err(|error| format!("dialog.render({context}): {error}"))?;
        dump.raw(&format!("dialog.{context}"), encode_call_list(&calls));
        dump.raw(
            &format!("dialog.{context}.clip"),
            format!("\"{}\"", clip_state(&runtime.framed)),
        );
    }

    application::activate(&mut runtime, ScreenRefAlias::PlayerName, 1, &clock)
        .map_err(|error| format!("playerName.activate: {error}"))?;
    for name_length in 0..=3usize {
        for glyph in (0..26i8).step_by(7) {
            runtime.player_name.editor.name_length = name_length as i32;
            for slot in 0..name_length {
                runtime.player_name.editor.name_buffer[slot] = (slot + 1) as i8;
            }
            runtime.player_name.editor.selected_glyph_index = glyph;
            let mut calls = Vec::new();
            screen_state::render_player_name(
                &runtime.player_name.editor,
                &runtime.player_name.framed,
                &runtime.font,
                &runtime.layout,
                &runtime.resources,
                &mut runtime.framed,
                &label,
                &mut calls,
            )
            .map_err(|error| format!("playerName.render: {error}"))?;
            dump.raw(
                &format!("playerName.{name_length}.{glyph}"),
                encode_call_list(&calls),
            );
        }
    }
    dump.int(
        "playerName.glyphRowStride",
        screen_state::glyph_row_stride(),
    );

    for context in 0..4i8 {
        let statics = runtime.framed;
        runtime
            .information
            .activate(context, &statics)
            .map_err(|error| format!("information.activate({context}): {error}"))?;
        for scroll in 0..3i32 {
            runtime.information.text_top_y = runtime.framed.content_y - scroll * 20;
            let key = format!("information.{context}.{scroll}");
            let mut calls = Vec::new();
            match runtime.information.render(
                &runtime.font,
                &runtime.layout,
                &runtime.resources,
                &mut runtime.framed,
                &label,
                &mut calls,
            ) {
                Ok(()) => dump.raw(&key, encode_call_list(&calls)),
                Err(error) => dump.raw(
                    &format!("{key}.throws"),
                    format!("\"{}\"", java_exception_name(&error)),
                ),
            }
            dump.int(
                &format!("{key}.wrappedLineCount"),
                runtime.information.wrapped_line_count,
            );
            dump.int(
                &format!("{key}.contentTextId"),
                runtime.information.content_text_id as i32,
            );
            dump.raw(
                &format!("{key}.clip"),
                format!("\"{}\"", clip_state(&runtime.framed)),
            );
        }
    }

    runtime.game_state.fields.available_map_location_count = 3;
    runtime.game_state.fields.available_map_location_text_ids = Some(vec![354, 355, 356]);
    runtime.game_state.fields.map_available = false;
    for context in 1..=3i8 {
        for mode in 4..=5i8 {
            for frame in 0..=6i32 {
                application::activate(&mut runtime, ScreenRefAlias::ListMenu, context, &clock)
                    .map_err(|error| format!("list.activate({context}): {error}"))?;
                advance_list_cursor_to_frame(
                    &mut runtime,
                    ListSlot::ListMenu,
                    &label,
                    &clock,
                    frame,
                );
                runtime.list_menu.list.redraw_mode = mode;
                let mut calls = Vec::new();
                render_list(&mut runtime, ListSlot::ListMenu, &label, &mut calls, &clock);
                let key = format!("list.{context}.{mode}.{frame}");
                dump.raw(&key, encode_call_list(&calls));
                dump.int(
                    &format!("{key}.mode"),
                    runtime.list_menu.list.redraw_mode as i32,
                );
                dump.raw(
                    &format!("{key}.clip"),
                    format!("\"{}\"", clip_state(&runtime.framed)),
                );
            }
        }
    }

    // The three Java objects each own an IntervalTimer. Advancing ListMenu's
    // cursor and then activating Settings must not reset ListMenu. Reaching
    // frame six must reset ListMenu synchronously inside its own render.
    application::activate(&mut runtime, ScreenRefAlias::ListMenu, 1, &clock)
        .map_err(|error| format!("list.activate(timer ownership): {error}"))?;
    advance_list_cursor_to_frame(&mut runtime, ListSlot::ListMenu, &label, &clock, 2);
    runtime.list_menu.list.redraw_mode = screen_state::list_redraw_mode::FULL;
    application::activate(&mut runtime, ScreenRefAlias::Settings, 1, &clock)
        .map_err(|error| format!("settings.activate(timer ownership): {error}"))?;
    let mut calls = Vec::new();
    render_list(&mut runtime, ListSlot::ListMenu, &label, &mut calls, &clock);
    dump.raw(
        "list.timerOwnership.listAfterSettingsActivate",
        encode_call_list(&calls),
    );
    let mut calls = Vec::new();
    render_list(&mut runtime, ListSlot::Settings, &label, &mut calls, &clock);
    dump.raw(
        "list.timerOwnership.settingsAfterActivate",
        encode_call_list(&calls),
    );

    application::activate(&mut runtime, ScreenRefAlias::ListMenu, 1, &clock)
        .map_err(|error| format!("list.activate(timer reset): {error}"))?;
    advance_list_cursor_to_frame(&mut runtime, ListSlot::ListMenu, &label, &clock, 6);
    runtime.list_menu.list.redraw_mode = screen_state::list_redraw_mode::FULL;
    let mut calls = Vec::new();
    render_list(&mut runtime, ListSlot::ListMenu, &label, &mut calls, &clock);
    dump.raw("list.timerReset.last", encode_call_list(&calls));
    let mut calls = Vec::new();
    render_list(&mut runtime, ListSlot::ListMenu, &label, &mut calls, &clock);
    dump.raw("list.timerReset.next", encode_call_list(&calls));

    for sound in -1..=1i8 {
        for vibration in -1..=1i8 {
            application::activate(&mut runtime, ScreenRefAlias::Settings, 1, &clock)
                .map_err(|error| format!("settings.activate: {error}"))?;
            if let ListMenuExtra::Settings(values) = &mut runtime.settings.extra {
                values[0] = sound;
                values[1] = vibration;
            }
            let mut calls = Vec::new();
            render_list(&mut runtime, ListSlot::Settings, &label, &mut calls, &clock);
            dump.raw(
                &format!("settings.{sound}.{vibration}"),
                encode_call_list(&calls),
            );
        }
    }

    application::append_player_name_record(&mut runtime, Some(&[1, 2, 3, 4]), 4)
        .map_err(|error| format!("appendPlayerNameRecord: {error}"))?;
    application::append_player_name_record(&mut runtime, Some(&[5, 6]), 2)
        .map_err(|error| format!("appendPlayerNameRecord: {error}"))?;
    for selected in 0..2i32 {
        application::activate(&mut runtime, ScreenRefAlias::SaveSlot, 4, &clock)
            .map_err(|error| format!("saveSlot.activate: {error}"))?;
        runtime.save_slot.list.selected_item_index = selected;
        let mut calls = Vec::new();
        render_list(&mut runtime, ListSlot::SaveSlot, &label, &mut calls, &clock);
        dump.raw(&format!("saveSlot.{selected}"), encode_call_list(&calls));
        dump.int(
            &format!("saveSlot.{selected}.itemCount"),
            runtime.save_slot.list.item_count,
        );
    }

    let mut text = scrollable_text::ScrollableTextScreen {
        header_text_id: -1,
        body_text_id: -1,
        attribute_values: None,
        ..Default::default()
    };
    text.set_header_bounds(4, 100, 10);
    text.set_content_bounds(4, 20, 90, 60);
    let mut scroll_globals = scrollable_text::ScrollableTextGlobals::default();
    for body_text_id in [-1i32, 30, 35, 100, 200] {
        text.body_text_id = body_text_id;
        scroll_globals.reset_auto_scroll(&clock);
        let mut calls = Vec::new();
        text.render(
            &mut scroll_globals,
            &runtime.font,
            &mut calls,
            &clock,
            &mut runtime.canvas,
        )
        .map_err(|error| format!("scrollText({body_text_id}): {error}"))?;
        let key = format!("scrollText.{body_text_id}");
        dump.raw(&key, encode_call_list(&calls));
        dump.int(&format!("{key}.bodyTextHeight"), text.body_text_height);
        dump.int(&format!("{key}.contentTopY"), text.content_top_y);
        dump.int(&format!("{key}.contentHeight"), text.content_height);
        dump.int(&format!("{key}.lineHeight"), text.line_height);
        dump.int(
            &format!("{key}.scrollOffset"),
            scroll_globals.scroll_offset_pixels,
        );
    }

    for body_text_id in [-1i32, 30, 35, 100, 200] {
        text.body_text_id = body_text_id;
        scroll_globals.reset_auto_scroll(&clock);
        scroll_globals.scroll_cycle_started_at_millis =
            (stalker_platform::Clock::current_time_millis(&clock) - 5000) as i32;
        scroll_globals.last_auto_scroll_elapsed_millis = 0;
        let mut calls = Vec::new();
        text.render(
            &mut scroll_globals,
            &runtime.font,
            &mut calls,
            &clock,
            &mut runtime.canvas,
        )
        .map_err(|error| format!("scrollTextAged({body_text_id}): {error}"))?;
        let key = format!("scrollTextAged.{body_text_id}");
        dump.int(
            &format!("{key}.scrollOffset"),
            scroll_globals.scroll_offset_pixels,
        );
        dump.int(&format!("{key}.bodyTextHeight"), text.body_text_height);
    }

    // InventoryController and its four live children. Mirrors the matching
    // block in `ParseOracle.scenarioFramedRender`, including the order the
    // three groups run in: `ItemCarousel`'s cursors and counts are statics, so
    // an equipment render sees whatever the transfer block left behind.
    {
        use stalker_game_xlat::inventory_screens::{
            attribute_allocation_summary, character_stat_values, item_description_text_id,
            ActivePanel,
        };
        let mut inventory_world = stalker_game_xlat::world_state::World::default();
        let mut inventory_effects = Vec::new();

        // `Hud.graphics` plus a loaded `hudFrameImage`, which is all
        // `drawHealthAndDamageOverlay` needs to get past its null guard.
        runtime.hud.state.hud_frame_image = Some(stalker_game_xlat::hud::HudImage::blank(1, 1));
        dump.raw(
            "inventory.playerCarousel",
            format!(
                "\"{}\"",
                carousel_geometry(&runtime.inventory.player_items_carousel)
            ),
        );
        dump.raw(
            "inventory.counterpartyCarousel",
            format!(
                "\"{}\"",
                carousel_geometry(&runtime.inventory.counterparty_items_carousel)
            ),
        );
        dump.raw(
            "inventory.attributeLabels",
            encode_byte_rows(&runtime.inventory.item_description_screen.attribute_labels),
        );
        dump.raw(
            "inventory.attributeSuffixes",
            encode_byte_rows(&runtime.inventory.item_description_screen.attribute_suffixes),
        );
        for raw in [100i16, 101, 116, 126, 127] {
            dump.int(
                &format!("inventory.descriptionTextId[{raw}]"),
                item_description_text_id(raw) as i32,
            );
        }

        // The Java calls mutate ScrollableTextScreen's sole class statics
        // before their caller returns. Seed unmistakable values and inspect
        // that same owner immediately after each live path.
        runtime
            .inventory
            .scrollable_text_globals
            .scroll_offset_pixels = 777;
        runtime
            .inventory
            .scrollable_text_globals
            .scroll_cycle_started_at_millis = 0;
        runtime
            .inventory
            .scrollable_text_globals
            .last_auto_scroll_elapsed_millis = 888;
        application::activate(
            &mut runtime,
            ScreenRefAlias::InventoryController,
            stalker_game_xlat::inventory_screens::inventory_context::EQUIPMENT,
            &clock,
        )
        .map_err(|error| format!("inventory.activate(reset witness): {error}"))?;
        let panel = &runtime.inventory.scrollable_text_globals;
        dump.raw(
            "inventory.autoScrollReset.activate",
            format!(
                "\"{}/{}/{}\"",
                panel.scroll_offset_pixels,
                panel.last_auto_scroll_elapsed_millis,
                panel.scroll_cycle_started_at_millis != 0
            ),
        );

        runtime
            .inventory
            .scrollable_text_globals
            .scroll_offset_pixels = 777;
        runtime
            .inventory
            .scrollable_text_globals
            .scroll_cycle_started_at_millis = 0;
        runtime
            .inventory
            .scrollable_text_globals
            .last_auto_scroll_elapsed_millis = 888;
        application::inventory_key_pressed(
            &mut runtime,
            &mut inventory_world,
            &mut inventory_effects,
            stalker_game_xlat::screen_state::screen_action::RIGHT,
            &clock,
        )
        .map_err(|error| format!("inventory.keyPressed(reset witness): {error}"))?;
        let panel = &runtime.inventory.scrollable_text_globals;
        dump.raw(
            "inventory.autoScrollReset.key",
            format!(
                "\"{}/{}/{}\"",
                panel.scroll_offset_pixels,
                panel.last_auto_scroll_elapsed_millis,
                panel.scroll_cycle_started_at_millis != 0
            ),
        );

        application::activate(
            &mut runtime,
            ScreenRefAlias::InventoryController,
            stalker_game_xlat::inventory_screens::inventory_context::ITEM_TRANSFER,
            &clock,
        )
        .map_err(|error| format!("inventory.activate(transfer reset witness): {error}"))?;
        runtime
            .inventory
            .scrollable_text_globals
            .scroll_offset_pixels = 777;
        runtime
            .inventory
            .scrollable_text_globals
            .scroll_cycle_started_at_millis = 0;
        runtime
            .inventory
            .scrollable_text_globals
            .last_auto_scroll_elapsed_millis = 888;
        application::inventory_key_pressed(
            &mut runtime,
            &mut inventory_world,
            &mut inventory_effects,
            stalker_game_xlat::screen_state::screen_action::UP,
            &clock,
        )
        .map_err(|error| format!("inventory.switchPanel(reset witness): {error}"))?;
        let panel = &runtime.inventory.scrollable_text_globals;
        dump.raw(
            "inventory.autoScrollReset.switchPanel",
            format!(
                "\"{}/{}/{}\"",
                panel.scroll_offset_pixels,
                panel.last_auto_scroll_elapsed_millis,
                panel.scroll_cycle_started_at_millis != 0
            ),
        );

        // Force the four normally-unrouted EmptySceneScreen slots through the
        // real InventoryController render path. The retail instances have a
        // concrete render body even though no menu destination selects them.
        for context in [0i8, 1, 2, 4] {
            application::activate(
                &mut runtime,
                ScreenRefAlias::InventoryController,
                context,
                &clock,
            )
            .map_err(|error| format!("inventory.activate(empty {context}): {error}"))?;
            let calls = render_inventory(&mut runtime, &label, &clock)
                .map_err(|error| format!("inventory.render(empty {context}): {error}"))?;
            dump.raw(
                &format!("inventory.empty.{context}"),
                encode_call_list(&calls),
            );
        }

        let fields = &mut runtime.game_state.fields;
        fields.inventory_item_ids = vec![116, 101, 110, 117, 120, -1, -1, -1];
        fields.inventory_item_count = 5;
        fields.equipped_item_ids_by_slot = vec![117, 116, 110, 120, -1, -1, -1];
        fields.current_carry_weight_tenths = 123;
        fields.maximum_carry_weight_tenths = 350;
        fields.maximum_health = 100;
        fields.player_level = 4;
        fields.attribute_upgrade_counts = vec![1, 0, 2];
        fields.weapon_accuracy_percent = 55;
        fields.bullet_defense_percent = 12;
        fields.radiation_defense_percent = -7;
        fields.anomaly_defense_percent = 0;
        fields.pickup_item_ids = Some(vec![102, 121]);
        fields.merchant_item_ids = Some(vec![103, 118, 125]);
        runtime.game_state.current_health = 73;

        for money in [0i16, 1234, -5] {
            runtime.game_state.fields.money_balance = money;
            for selected in 0..5i32 {
                application::activate(
                    &mut runtime,
                    ScreenRefAlias::InventoryController,
                    stalker_game_xlat::inventory_screens::inventory_context::EQUIPMENT,
                    &clock,
                )
                .map_err(|error| format!("inventory.activate(equipment): {error}"))?;
                runtime.inventory.carousel.player_selected_index = selected;
                let key = format!("inventory.equipment.{money}.{selected}");
                match render_inventory(&mut runtime, &label, &clock) {
                    Ok(calls) => dump.raw(&key, encode_call_list(&calls)),
                    Err(error) => dump.raw(
                        &format!("{key}.throws"),
                        format!("\"{}\"", java_exception_name(&error)),
                    ),
                }
                dump.raw(
                    &format!("{key}.carousel"),
                    format!(
                        "\"{}\"",
                        carousel_state(
                            &runtime.inventory.carousel,
                            &runtime.inventory.player_items_carousel
                        )
                    ),
                );
            }
        }
        runtime.game_state.fields.money_balance = 1234;

        for level in [1i16, 4, 10] {
            runtime.game_state.fields.player_level = level;
            for row in 0..3i8 {
                application::activate(
                    &mut runtime,
                    ScreenRefAlias::InventoryController,
                    stalker_game_xlat::inventory_screens::inventory_context::CHARACTER,
                    &clock,
                )
                .map_err(|error| format!("inventory.activate(character): {error}"))?;
                runtime.inventory.character.selected_attribute_index = row;
                let key = format!("inventory.character.{level}.{row}");
                match render_inventory(&mut runtime, &label, &clock) {
                    Ok(calls) => dump.raw(&key, encode_call_list(&calls)),
                    Err(error) => dump.raw(
                        &format!("{key}.throws"),
                        format!("\"{}\"", java_exception_name(&error)),
                    ),
                }
            }
        }
        runtime.game_state.fields.player_level = 4;
        dump.raw(
            "inventory.allocationSummary",
            encode_bytes_inner(&attribute_allocation_summary(&runtime.game_state)),
        );
        dump.raw(
            "inventory.statValues",
            encode_shorts(&character_stat_values(&runtime.game_state)),
        );

        for panel in 0..2i32 {
            for cursor in 0..2i32 {
                let focus = if panel == 0 {
                    ActivePanel::PlayerCarousel
                } else {
                    ActivePanel::CounterpartyCarousel
                };
                for (context, name) in [
                    (
                        stalker_game_xlat::inventory_screens::inventory_context::ITEM_TRANSFER,
                        "transfer",
                    ),
                    (
                        stalker_game_xlat::inventory_screens::inventory_context::TRADE,
                        "trade",
                    ),
                ] {
                    application::activate(
                        &mut runtime,
                        ScreenRefAlias::InventoryController,
                        context,
                        &clock,
                    )
                    .map_err(|error| format!("inventory.activate({name}): {error}"))?;
                    if context
                        == stalker_game_xlat::inventory_screens::inventory_context::ITEM_TRANSFER
                    {
                        runtime.inventory.item_transfer.active_panel = focus;
                    } else {
                        runtime.inventory.trade.active_panel = focus;
                    }
                    runtime.inventory.carousel.player_selected_index = cursor;
                    runtime.inventory.carousel.counterparty_selected_index = cursor;
                    let key = format!("inventory.{name}.{panel}.{cursor}");
                    match render_inventory(&mut runtime, &label, &clock) {
                        Ok(calls) => dump.raw(&key, encode_call_list(&calls)),
                        Err(error) => dump.raw(
                            &format!("{key}.throws"),
                            format!("\"{}\"", java_exception_name(&error)),
                        ),
                    }
                    dump.raw(
                        &format!("{key}.counterparty"),
                        format!(
                            "\"{}\"",
                            carousel_state(
                                &runtime.inventory.carousel,
                                &runtime.inventory.counterparty_items_carousel
                            )
                        ),
                    );
                }
            }
        }

        for context in [
            stalker_game_xlat::inventory_screens::inventory_context::EQUIPMENT,
            stalker_game_xlat::inventory_screens::inventory_context::ITEM_TRANSFER,
            stalker_game_xlat::inventory_screens::inventory_context::TRADE,
        ] {
            application::activate(
                &mut runtime,
                ScreenRefAlias::InventoryController,
                context,
                &clock,
            )
            .map_err(|error| format!("inventory.activate({context}): {error}"))?;
            let panel = &runtime.inventory.item_description_screen;
            dump.raw(
                &format!("inventory.descriptionBounds.{context}"),
                format!(
                    "\"{}/{}/{}/{}/{}/{}/{}/{}\"",
                    panel.header_left_x,
                    panel.header_right_x,
                    panel.header_top_y,
                    panel.content_left_x,
                    panel.content_top_y,
                    panel.content_width,
                    panel.content_height,
                    panel.content_bottom_y
                ),
            );
        }
    }

    let mut loading = loading_screen::LoadingScreen::new("blank:4x4".to_string());
    loading
        .activate(loading_screen::loading_context::STARTUP_SPLASH)
        .map_err(|error| format!("loading.activate: {error}"))?;
    let mut calls = Vec::new();
    let loading_clock = stalker_platform::VirtualClock::new(0);
    let _ = loading.render(&runtime.font, &mut calls, &loading_clock);
    dump.raw("loading.splash", encode_call_list(&calls));
    dump.int(
        "loading.splash.paintCount",
        loading.startup_paint_count as i32,
    );
    dump.int(
        "loading.splash.minimumMillis",
        loading_screen::MINIMUM_SPLASH_MILLIS as i32,
    );
    for context in [1i8, 2, 7, 8] {
        let mut interstitial = loading_screen::LoadingScreen::new("blank:4x4".to_string());
        interstitial.initialize(&runtime.layout);
        interstitial
            .activate(context)
            .map_err(|error| format!("loading.activate({context}): {error}"))?;
        let mut calls = Vec::new();
        let _ = interstitial.render(&runtime.font, &mut calls, &loading_clock);
        dump.raw(&format!("loading.text.{context}"), encode_call_list(&calls));
    }

    Ok(dump.render("# scenario=framed-render"))
}

/// `ParseOracle.carouselGeometry` -- the four bounds
/// `initializeSharedWidgets` derived from the inventory panel's parts.
fn carousel_geometry(carousel: &stalker_game_xlat::item_carousel::ItemCarousel) -> String {
    format!(
        "{}/{}/{}/{}",
        carousel.bounds_x, carousel.bounds_y, carousel.visible_width, carousel.visible_height
    )
}

/// `ParseOracle.carouselState` -- the scroll and selection state, including the
/// two cursors and the counterparty count that are `ItemCarousel` statics.
fn carousel_state(
    statics: &stalker_game_xlat::item_carousel::CarouselStatics,
    carousel: &stalker_game_xlat::item_carousel::ItemCarousel,
) -> String {
    format!(
        "{}/{}/{}/{}/{}/{}/{}",
        statics.player_selected_index,
        statics.counterparty_selected_index,
        carousel.player_item_count,
        statics.counterparty_item_count,
        carousel.content_width,
        carousel.selected_item_offset_x,
        carousel.scroll_offset_x
    )
}

/// `InventoryController.render(Graphics)`, with the borrows the port needs.
fn render_inventory(
    runtime: &mut stalker_game_xlat::application::Runtime,
    label: &dyn Fn(i8) -> String,
    clock: &dyn stalker_platform::Clock,
) -> Result<Vec<String>, stalker_jvm::JavaError> {
    let world = stalker_game_xlat::world_state::World::default();
    let input = stalker_game_xlat::inventory_screens::InventoryRenderInput {
        font: &runtime.font,
        resources: &runtime.resources,
        image_label: label,
        state: &runtime.game_state,
        world: &world,
        clock,
    };
    let mut calls = Vec::new();
    runtime
        .inventory
        .render(&input, &mut runtime.hud, &mut runtime.canvas, &mut calls)?;
    Ok(calls)
}

/// `ParseOracle.clipState` -- the four `FramedScreen` clip statics.
fn clip_state(statics: &stalker_game_xlat::screens::FramedScreenStatics) -> String {
    format!(
        "{}/{}/{}/{}",
        statics.frame_redraw_clip_x,
        statics.frame_redraw_clip_y,
        statics.frame_redraw_clip_width,
        statics.frame_redraw_clip_height
    )
}

use stalker_game_xlat::screens::ScreenRef as ScreenRefAlias;

/// Which of the three list instances a render means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ListSlot {
    ListMenu,
    Settings,
    SaveSlot,
}

/// Runs one list screen's render against the shared runtime.
fn render_list(
    runtime: &mut stalker_game_xlat::application::Runtime,
    slot: ListSlot,
    label: &dyn Fn(i8) -> String,
    calls: &mut Vec<String>,
    clock: &dyn stalker_platform::Clock,
) {
    let font = runtime.font.clone();
    let layout = runtime.layout.clone();
    let resources = runtime.resources.clone();
    let world = stalker_game_xlat::world_state::World::default();
    let mut statics = runtime.framed;
    let list = match slot {
        ListSlot::ListMenu => &mut runtime.list_menu,
        ListSlot::Settings => &mut runtime.settings,
        ListSlot::SaveSlot => &mut runtime.save_slot,
    };
    list.render(
        &font,
        &layout,
        &resources,
        &mut statics,
        label,
        calls,
        &world,
        &runtime.game_state,
        clock,
    )
    .expect("retail screen-state scenario list render succeeds");
    runtime.framed = statics;
}

/// Advances a real per-screen timer to the frame the retail oracle installs by
/// reflection. Each expiration requires a poll: `IntervalTimer` deliberately
/// increments only once even when several intervals elapsed between paints.
fn advance_list_cursor_to_frame(
    runtime: &mut stalker_game_xlat::application::Runtime,
    slot: ListSlot,
    label: &dyn Fn(i8) -> String,
    clock: &stalker_platform::VirtualClock,
    cursor_frame: i32,
) {
    for expiration in 1..=cursor_frame {
        clock.advance(101);
        if expiration < cursor_frame {
            let list = match slot {
                ListSlot::ListMenu => &mut runtime.list_menu,
                ListSlot::Settings => &mut runtime.settings,
                ListSlot::SaveSlot => &mut runtime.save_slot,
            };
            list.list.redraw_mode = stalker_game_xlat::screen_state::list_redraw_mode::ROWS_ONLY;
            let mut discarded = Vec::new();
            render_list(runtime, slot, label, &mut discarded, clock);
        }
    }
}

/// The `java.lang` name the retail oracle records for a thrown exception.
fn java_exception_name(error: &stalker_jvm::JavaError) -> &'static str {
    use stalker_jvm::JavaError;
    match error {
        JavaError::NullPointer => "java.lang.NullPointerException",
        JavaError::ArrayIndexOutOfBounds { .. } => "java.lang.ArrayIndexOutOfBoundsException",
        JavaError::NegativeArraySize(_) => "java.lang.NegativeArraySizeException",
        JavaError::Arithmetic => "java.lang.ArithmeticException",
        JavaError::ClassCast => "java.lang.ClassCastException",
        JavaError::IllegalArgument(_) => "java.lang.IllegalArgumentException",
        JavaError::Io(_) => "java.io.IOException",
        JavaError::RecordStore(_) => "javax.microedition.rms.RecordStoreException",
        JavaError::Media(_) => "javax.microedition.media.MediaException",
    }
}

fn screen_ref_name(screen: Option<stalker_game_xlat::screens::ScreenRef>) -> &'static str {
    match screen {
        None => "none",
        Some(screen) => screen.dump_name(),
    }
}

/// `encodeBytes` / `encodeInts` -- a trailing comma after every element.
fn encode_trailing_bytes(values: &[i8]) -> String {
    let mut text = String::new();
    for value in values {
        text.push_str(&format!("{value},"));
    }
    text
}

fn encode_trailing_ints(values: &[i32]) -> String {
    let mut text = String::new();
    for value in values {
        text.push_str(&format!("{value},"));
    }
    text
}

fn encode_trailing_shorts(values: &[i16]) -> String {
    let mut text = String::new();
    for value in values {
        text.push_str(&format!("{value},"));
    }
    text
}

/// Mirrors `ParseOracle.dumpRoutedScreen`.
fn dump_routed_screen(
    dump: &mut Dump,
    key: &str,
    runtime: &stalker_game_xlat::application::Runtime,
    screen: stalker_game_xlat::screens::ScreenRef,
) {
    use stalker_game_xlat::screens::ScreenRef;

    match screen {
        ScreenRef::Loading => {
            dump.int(
                &format!("{key}.screenMode"),
                runtime.loading.screen_mode as i32,
            );
            dump.int(
                &format!("{key}.resourceAction"),
                runtime.loading.resource_action as i32,
            );
            dump.int(
                &format!("{key}.returnContext"),
                runtime.loading.return_context as i32,
            );
            dump.raw(
                &format!("{key}.returnScreen"),
                format!("\"{}\"", screen_ref_name(runtime.loading.return_screen)),
            );
            return;
        }
        ScreenRef::MainMenu => {
            let menu = &runtime.main_menu;
            dump.int(&format!("{key}.menuItemCount"), menu.menu_item_count);
            dump.int(&format!("{key}.selectedIndex"), menu.selected_index);
            dump.int(
                &format!("{key}.firstSelectableIndex"),
                menu.first_selectable_index,
            );
            let mut routes = String::new();
            let contexts = menu.active_destination_contexts();
            let screens = menu.active_destination_screens();
            for (row, context) in contexts.iter().enumerate() {
                let destination = screens.and_then(|entries| entries.get(row)).copied();
                routes.push_str(&format!("{}/{context},", screen_ref_name(destination)));
            }
            dump.raw(&format!("{key}.routes"), format!("\"{routes}\""));
            dump.raw(
                &format!("{key}.textIds"),
                format!(
                    "\"{}\"",
                    match runtime.layout.current_main_menu_text_ids() {
                        None => "null".to_string(),
                        Some(ids) => encode_trailing_shorts(ids),
                    }
                ),
            );
            return;
        }
        _ => {}
    }

    let list = match screen {
        ScreenRef::ListMenu => Some(&runtime.list_menu),
        ScreenRef::Settings => Some(&runtime.settings),
        ScreenRef::SaveSlot => Some(&runtime.save_slot),
        _ => None,
    };
    if let Some(state) = list {
        dump.int(&format!("{key}.itemCount"), state.list.item_count);
        dump.int(
            &format!("{key}.selectedItemIndex"),
            state.list.selected_item_index,
        );
        dump.int(
            &format!("{key}.firstVisibleItemIndex"),
            state.list.first_visible_item_index as i32,
        );
        dump.int(
            &format!("{key}.visibleRowSpan"),
            state.list.visible_row_span as i32,
        );
        dump.int(&format!("{key}.scrollOffsetY"), state.list.scroll_offset_y);
        dump.int(&format!("{key}.redrawMode"), state.list.redraw_mode as i32);
        dump.raw(
            &format!("{key}.itemTextIds"),
            format!(
                "\"{}\"",
                if state.list.item_text_ids_null {
                    "null".to_string()
                } else {
                    encode_trailing_ints(&state.list.item_text_ids)
                }
            ),
        );
        dump.raw(
            &format!("{key}.itemContexts"),
            format!(
                "\"{}\"",
                match state.item_destination_contexts.as_ref() {
                    None => "null".to_string(),
                    Some(contexts) => encode_trailing_bytes(contexts),
                }
            ),
        );
        dump.raw(
            &format!("{key}.cumulativeExtraHeight"),
            format!(
                "\"{}\"",
                if state.wrapped_layout_prepared {
                    encode_trailing_ints(&state.cumulative_extra_height_through_item)
                } else {
                    "null".to_string()
                }
            ),
        );
        dump.raw(
            &format!("{key}.extraHeightByItem"),
            format!(
                "\"{}\"",
                if state.wrapped_layout_prepared {
                    encode_trailing_ints(&state.list.extra_height_by_item)
                } else {
                    "null".to_string()
                }
            ),
        );
        dump.int(
            &format!("{key}.sumOfCumulativeExtraHeights"),
            state.sum_of_cumulative_extra_heights,
        );
        dump.int(
            &format!("{key}.totalWrappedLineCount"),
            state.total_wrapped_line_count,
        );
    }

    if screen == ScreenRef::Information {
        dump.int(
            &format!("{key}.contentTextId"),
            runtime.information.content_text_id as i32,
        );
        dump.int(&format!("{key}.textTopY"), runtime.information.text_top_y);
        dump.int(
            &format!("{key}.wrappedLineCount"),
            runtime.information.wrapped_line_count,
        );
    }
    if screen == ScreenRef::PlayerName {
        dump.int(
            &format!("{key}.nameLength"),
            runtime.player_name.editor.name_length,
        );
    }

    let framed = match screen {
        ScreenRef::ConfirmationDialog => Some(&runtime.confirmation_dialog),
        ScreenRef::Information => Some(&runtime.information.framed),
        ScreenRef::PlayerName => Some(&runtime.player_name.framed),
        ScreenRef::ListMenu => Some(&runtime.list_menu.framed),
        ScreenRef::Settings => Some(&runtime.settings.framed),
        ScreenRef::SaveSlot => Some(&runtime.save_slot.framed),
        _ => None,
    };
    if let Some(framed) = framed {
        dump.int(&format!("{key}.titleTextId"), framed.title_text_id as i32);
        dump.int(
            &format!("{key}.secondaryPromptTextId"),
            framed.secondary_prompt_text_id as i32,
        );
        dump.int(
            &format!("{key}.primaryPromptTextId"),
            framed.primary_prompt_text_id as i32,
        );
        dump.int(
            &format!("{key}.selectedContext"),
            framed.selected_context as i32,
        );
        dump.int(
            &format!("{key}.frameCompositeId"),
            framed.frame_composite_id as i32,
        );
    }
}

/// Names a routed screen, or `none` where the table is absent or short --
/// matching the retail dump, which reports the same for a null slot.
fn routed_name(table: Option<&[stalker_game_xlat::screens::ScreenRef]>, index: i8) -> &'static str {
    match table.and_then(|entries| entries.get(index as usize)) {
        None => "none",
        Some(entry) => entry.dump_name(),
    }
}

/// Mirrors `ParseOracle.scenarioHudRender`.
///
/// Expands every composite in the real `/d` pack and sweeps `drawSoftKeys`
/// across its branch matrix. `ResourceManager.images` is not loaded on either
/// side, so every sprite resolves to a null image -- the *geometry* is what is
/// being compared here, not which atlas.
const VIEWPORT_WIDTH_HALF: i32 = 88;

/// Mirrors `ParseOracle.scenarioMainMenuRender`.
///
/// The three render bodies differ in ways that are easy to get subtly wrong
/// and hard to see: only the stable one clears the background, the two
/// transition bodies are identical apart from a sign and a comparison, and
/// both mutate the label positions as a side effect of drawing. So the sweep
/// compares the recorded calls *and* the state each render left behind.
fn scenario_main_menu_render(archive: &Path) -> Result<String, String> {
    use stalker_game_xlat::main_menu::{MainMenuScreen, LOGICAL_WIDTH};
    use stalker_game_xlat::{application, bitmap_font, resource_manager};

    let source = JarResourceSource::open(archive)
        .map_err(|error| format!("{}: {error}", archive.display()))?;

    let mut game = Game::new();
    application::construct(&mut game, &source);
    let pack = source
        .open("/d")
        .ok_or_else(|| "the archive has no /d data pack".to_string())?;
    let mut input = DataInputStream::new(pack);
    bitmap_font::load_font(&mut game.bitmap_font, &mut input, 0)
        .map_err(|error| format!("loadFont(0): {error}"))?;
    bitmap_font::load_font(&mut game.bitmap_font, &mut input, 1)
        .map_err(|error| format!("loadFont(1): {error}"))?;
    bitmap_font::load_text_table(&mut game.bitmap_font, &mut input)
        .map_err(|error| format!("loadTextTable: {error}"))?;
    resource_manager::read_sprite_tables(
        &mut game.resource_manager,
        &mut game.ui_layout,
        &mut input,
    );
    // The live startup transition loads MENU_ONLY before MainMenuScreen can be
    // installed. Mirror that production precondition; Java's recording
    // Graphics stub otherwise tolerates a null image that a real MIDP
    // implementation rejects.
    resource_manager::load_initial_ui_images(&mut game.resource_manager, &source);

    let mut dump = Dump::new();
    dump.int("layout.menuCenterX", ui_layout::MENU_CENTER_X);
    dump.int("layout.menuBaselineY", ui_layout::MENU_BASELINE_Y);
    dump.int(
        "layout.menuTransitionClipTopY",
        ui_layout::MENU_TRANSITION_CLIP_TOP_Y,
    );
    dump.int(
        "layout.menuTransitionClipHeight",
        ui_layout::MENU_TRANSITION_CLIP_HEIGHT,
    );

    let mut menu = MainMenuScreen {
        first_selectable_index: 1,
        selected_index: 1,
        outgoing_label_x: ui_layout::MENU_CENTER_X,
        ..Default::default()
    };
    menu.initialize();

    for profiles in 0..2i32 {
        let has_profiles = profiles == 1;
        menu.select_menu_variant(has_profiles, &mut game.ui_layout)
            .map_err(|error| format!("selectMenuVariant({has_profiles}): {error}"))?;
        let count = menu.menu_item_count;
        dump.int(&format!("variant{profiles}.menuItemCount"), count);

        let mut text_ids = String::new();
        for id in game
            .ui_layout
            .current_main_menu_text_ids()
            .expect("just assigned")
        {
            text_ids.push_str(&format!("{id},"));
        }
        dump.raw(
            &format!("variant{profiles}.textIds"),
            format!("\"{text_ids}\""),
        );

        for state in [2i8, 3, 4, 5, -1, 0] {
            for selected in 0..count {
                for offset in [-LOGICAL_WIDTH, -20, 0, 20, LOGICAL_WIDTH] {
                    let key =
                        format!("variant{profiles}.state{state}.selected{selected}.offset{offset}");

                    menu.animation_state = state as i32;
                    menu.selected_index = selected;
                    menu.previous_selected_index = if selected == 0 {
                        count - 1
                    } else {
                        selected - 1
                    };
                    menu.incoming_label_x = ui_layout::MENU_CENTER_X + offset;
                    menu.outgoing_label_x = ui_layout::MENU_CENTER_X;

                    let mut calls = Vec::new();
                    menu.render(
                        &game.bitmap_font,
                        &game.ui_layout,
                        &game.resource_manager,
                        &mut calls,
                    )
                    .map_err(|error| format!("mainMenu.render({key}): {error}"))?;
                    dump.raw(&key, encode_call_list(&calls));
                    dump.int(&format!("{key}.animationState"), menu.animation_state);
                    dump.int(&format!("{key}.incomingLabelX"), menu.incoming_label_x);
                    dump.int(&format!("{key}.outgoingLabelX"), menu.outgoing_label_x);
                }
            }
        }
    }

    Ok(dump.render("# scenario=main-menu-render"))
}

fn scenario_hud_render(archive: &Path) -> Result<String, String> {
    use stalker_game_xlat::{bitmap_font, hud, resource_manager};

    let source = JarResourceSource::open(archive)
        .map_err(|error| format!("{}: {error}", archive.display()))?;
    let pack = source
        .open("/d")
        .ok_or_else(|| "the archive has no /d data pack".to_string())?;

    let mut game = Game::new();
    game.resource_manager = resource_manager::ResourceManagerState::new();
    let mut input = DataInputStream::new(pack);
    bitmap_font::load_font(&mut game.bitmap_font, &mut input, 0)
        .map_err(|error| format!("loadFont(0): {error}"))?;
    bitmap_font::load_font(&mut game.bitmap_font, &mut input, 1)
        .map_err(|error| format!("loadFont(1): {error}"))?;
    bitmap_font::load_text_table(&mut game.bitmap_font, &mut input)
        .map_err(|error| format!("loadTextTable: {error}"))?;
    resource_manager::read_sprite_tables(
        &mut game.resource_manager,
        &mut game.ui_layout,
        &mut input,
    );
    resource_manager::load_initial_ui_images(&mut game.resource_manager, &source);

    let atlas_labels = game.resource_manager.images.clone();
    let label = move |index: i8| {
        atlas_labels
            .get(index as usize)
            .and_then(Clone::clone)
            .unwrap_or_else(|| "null".to_string())
    };
    let mut dump = Dump::new();

    // `Hud.loadResources()`, against the real archive.
    //
    // Only the *names* are compared: the recording `Image` stub reports every
    // image as 1x1, so the extents this decodes cannot be checked here (the
    // weapon sweep below injects placeholder sizes on both sides instead). The
    // names still carry the whole packed reconstruction, because an image built
    // from a byte array is named by that array's length.
    let mut hud_runtime = hud::HudRuntime::default();
    let mut hud_images = stalker_me::lcdui::ImageStore::new();
    let mut hud_log = Vec::new();
    hud::load_resources(
        &source,
        &mut hud_images,
        &game.resource_manager,
        &mut hud_runtime,
        &mut hud_log,
    )
    .map_err(|error| error.to_string())?;
    dump.raw(
        "hud.loadResources.resourcesLoaded",
        format!("{}", hud_runtime.state.resources_loaded),
    );
    let weapon_labels: Vec<String> = hud_runtime
        .sprites
        .weapon
        .iter()
        .map(|image| {
            image
                .as_ref()
                .map_or("null", |image| image.label.as_str())
                .to_string()
        })
        .collect();
    let reticle_labels: Vec<String> = hud_runtime
        .sprites
        .reticle
        .iter()
        .map(|image| {
            image
                .as_ref()
                .map_or("null", |image| image.label.as_str())
                .to_string()
        })
        .collect();
    dump.raw(
        "hud.loadResources.weaponSprites",
        encode_call_list(&weapon_labels),
    );
    dump.raw(
        "hud.loadResources.aimReticleSprites",
        encode_call_list(&reticle_labels),
    );
    let image_label = |image: &Option<hud::HudImage>| {
        image
            .as_ref()
            .map_or("null", |image| image.label.as_str())
            .to_string()
    };
    for (key, value) in [
        (
            "hudFrameImage",
            image_label(&hud_runtime.state.hud_frame_image),
        ),
        (
            "muzzleFlashImage",
            image_label(&hud_runtime.sprites.muzzle_flash),
        ),
        (
            "radiationIconImage",
            image_label(&hud_runtime.state.radiation_icon_image),
        ),
        (
            "interactionLockImage",
            image_label(&hud_runtime.state.interaction_lock_image),
        ),
        (
            "damageOverlayImage",
            image_label(&hud_runtime.state.damage_overlay_image),
        ),
    ] {
        dump.raw(&format!("hud.loadResources.{key}"), format!("\"{value}\""));
    }
    // The `resourcesLoaded` guard: a second call reads nothing at all, so the
    // sprite the first call built is still there.
    let before = hud_runtime.sprites.weapon[0].clone();
    let reloaded = hud::load_resources(
        &source,
        &mut hud_images,
        &game.resource_manager,
        &mut hud_runtime,
        &mut hud_log,
    )
    .map_err(|error| error.to_string())?;
    dump.raw(
        "hud.loadResources.secondCallIsNoOp",
        format!(
            "{}",
            reloaded.is_empty() && hud_runtime.sprites.weapon[0] == before
        ),
    );

    let composite_count = game
        .resource_manager
        .composite_part_starts
        .as_ref()
        .map(|starts| starts.len() as i32 - 1)
        .unwrap_or(0);
    dump.int("compositeCount", composite_count);

    for composite in 0..composite_count {
        let mut calls = Vec::new();
        resource_manager::draw_composite_sprite(
            &game.resource_manager,
            &mut calls,
            &label,
            composite,
            3,
            5,
        )
        .map_err(|error| format!("composite {composite}: {error}"))?;
        dump.raw(&format!("composite{composite}"), encode_call_list(&calls));
        dump.int(
            &format!("composite{composite}.width"),
            resource_manager::composite_width(&game.resource_manager, composite),
        );
    }

    let mut hud_world = stalker_game_xlat::world_state::World::default();
    let mut hud_game_state = stalker_game_xlat::game_state::GameState::new();

    for left in [0i32, 1] {
        for right in [0i32, 1] {
            for center in [-1i32, 20, 389] {
                for draw_center in 0..2 {
                    let mut calls = Vec::new();
                    hud::draw_soft_keys(
                        &game.bitmap_font,
                        &game.resource_manager,
                        &mut calls,
                        &label,
                        &hud_world,
                        &hud_game_state,
                        left,
                        right,
                        center,
                        draw_center == 1,
                    )
                    .map_err(|error| error.to_string())?;
                    dump.raw(
                        &format!("softKeys.{left}.{right}.{center}.{draw_center}"),
                        encode_call_list(&calls),
                    );
                }
            }
        }
    }

    // The map marker table: 17 locations over composite parts 4..19, with 15
    // and 16 reading the same part.
    let mut hud_state = hud::HudState {
        hud_frame_image: Some(hud::HudImage::blank(4, 4)),
        radiation_icon_image: Some(hud::HudImage::blank(6, 6)),
        ..Default::default()
    };
    hud::initialize_map_location_positions(&game.resource_manager, &mut hud_state)
        .map_err(|error| error.to_string())?;
    let mut markers = String::new();
    for (location, position) in hud_state
        .map_location_positions
        .as_ref()
        .ok_or_else(|| "Hud.mapLocationPositions is null".to_string())?
        .iter()
        .enumerate()
    {
        markers.push_str(&format!("{location}={}:{},", position[0], position[1]));
    }
    dump.raw("hud.mapLocationPositions", format!("\"{markers}\""));

    // The health meter across its full range, plus the equipment-screen anchor
    // the flash argument switches to.
    let mut framed = hud::HudState {
        ..hud_state.clone()
    };
    for flash in 0..2 {
        for health in [0i16, 1, 25, 50, 99, 100, 200] {
            hud_game_state.current_health = health;
            hud_game_state.fields.maximum_health = 100;
            let mut calls = Vec::new();
            hud::draw_health_and_damage_overlay(
                &game.resource_manager,
                &mut calls,
                &mut framed,
                &hud_world,
                &hud_game_state,
                flash == 1,
            )
            .map_err(|error| error.to_string())?;
            dump.raw(
                &format!("hud.health.{flash}.{health}"),
                encode_call_list(&calls),
            );
        }
    }

    for remaining in [0i32, 1, 10_000, 19_999, 20_000, 40_000] {
        hud_game_state.fields.anti_radiation_protection_remaining = remaining;
        let mut calls = Vec::new();
        hud::draw_radiation_bar(&game.resource_manager, &mut calls, &framed, &hud_game_state)
            .map_err(|error| error.to_string())?;
        dump.raw(
            &format!("hud.radiation.{remaining}"),
            encode_call_list(&calls),
        );
    }

    for radio in 0..2 {
        for map in 0..2 {
            for slot in 0..4usize {
                for ammo in [0i16, 9, 10, 99] {
                    let mut weapon_ammo = [0i16; 4];
                    weapon_ammo[slot] = ammo;
                    hud_game_state.fields.radio_available = radio == 1;
                    hud_game_state.fields.map_available = map == 1;
                    hud_game_state.fields.current_weapon_slot = slot as i8;
                    hud_game_state.fields.weapon_ammo_by_slot = weapon_ammo.to_vec();
                    let mut calls = Vec::new();
                    hud::draw_bottom_hud(
                        &game.bitmap_font,
                        &game.resource_manager,
                        &mut calls,
                        &label,
                        &framed,
                        &hud_world,
                        &hud_game_state,
                    )
                    .map_err(|error| error.to_string())?;
                    dump.raw(
                        &format!("hud.bottom.{radio}{map}{slot}.{ammo}"),
                        encode_call_list(&calls),
                    );
                }
            }
        }
    }

    let mut decimals = String::new();
    for value in [0i32, 5, 9, 10, 99, 100, 4071, 999_999, i32::MAX, -1, -42] {
        let mut digits = [0i8; bitmap_font::glyph_format::MAX_DECIMAL_DIGITS];
        let count = bitmap_font::encode_unsigned_decimal_digits(&mut digits, value);
        decimals.push_str(&format!("{value}={count}["));
        for digit in digits.iter().take(count as usize) {
            decimals.push_str(&format!("{digit} "));
        }
        decimals.push_str("],");
    }
    dump.raw("hud.decimalDigits", format!("\"{decimals}\""));

    let mut spacing = String::new();
    for text_id in [1i32, 2, 20, 377, 388, 389] {
        for font in 0..2i32 {
            spacing.push_str(&format!(
                "{font}:{text_id}={},",
                bitmap_font::measure_text_with_cell_spacing(&game.bitmap_font, font, text_id)
                    .map_err(|error| format!(
                        "measureTextWithCellSpacing({font},{text_id}): {error}"
                    ))?
            ));
        }
    }
    dump.raw("hud.cellSpacing", format!("\"{spacing}\""));

    // The three full-screen states.
    let mut calls = Vec::new();
    hud::draw_loading_screen(&game.bitmap_font, &mut calls)
        .map_err(|error| format!("drawLoadingScreen: {error}"))?;
    dump.raw("hud.screen.loading", encode_call_list(&calls));
    let mut calls = Vec::new();
    hud::draw_death_screen(&game.bitmap_font, &mut calls)
        .map_err(|error| format!("drawDeathScreen: {error}"))?;
    dump.raw("hud.screen.death", encode_call_list(&calls));
    let mut calls = Vec::new();
    hud::draw_to_be_continued_screen(&game.bitmap_font, &mut calls)
        .map_err(|error| format!("drawToBeContinuedScreen: {error}"))?;
    dump.raw("hud.screen.toBeContinued", encode_call_list(&calls));

    // The money notification and its frame budget.
    for amount in [0i32, 1, 99, 100, 999, 1000, 99_999] {
        let mut timing = hud::HudTimingState::default();
        hud::start_money_notification(&mut timing);
        let mut calls = Vec::new();
        hud::draw_money_notification(&game.bitmap_font, &mut calls, &mut timing, amount, 30)
            .map_err(|error| format!("drawMoneyNotification({amount}): {error}"))?;
        dump.raw(&format!("hud.money.{amount}"), encode_call_list(&calls));
    }
    let mut timing = hud::HudTimingState::default();
    hud::start_money_notification(&mut timing);
    let mut budget = String::new();
    for _ in 0..34 {
        let mut calls = Vec::new();
        hud::draw_money_notification(&game.bitmap_font, &mut calls, &mut timing, 5, 30)
            .map_err(|error| format!("drawMoneyNotification(5): {error}"))?;
        budget.push(if timing.money_notification_active {
            '1'
        } else {
            '0'
        });
    }
    dump.raw("hud.money.budget", format!("\"{budget}\""));

    // The same draw with the notification *state* round-tripped, so
    // `startMoneyNotification`'s two `Hud` statics and the amount on
    // `GameState` are compared together rather than one at a time.
    let mut notification_draws = String::new();
    for amount in [25i32, 100, 999, 1000, 5000] {
        let mut timing = hud::HudTimingState::default();
        hud::start_money_notification(&mut timing);
        let mut calls = Vec::new();
        hud::draw_money_notification(&game.bitmap_font, &mut calls, &mut timing, amount, 30)
            .map_err(|error| format!("drawMoneyNotification({amount}): {error}"))?;
        notification_draws.push_str(&format!(
            "{amount}={}/{};",
            timing.money_notification_frame,
            i32::from(timing.money_notification_active)
        ));
        for call in &calls {
            notification_draws.push_str(&format!("{call}|"));
        }
        notification_draws.push(',');
    }
    dump.raw(
        "hud.money.notificationDraw",
        format!("\"{notification_draws}\""),
    );

    // The opening narrative: line count, scroll duration, backdated start, and
    // The exact 6000 ms boundary is covered by the injected-clock unit test.
    // The Java oracle reads the wall clock internally, so it cannot hold that
    // instant stable across setup and invocation; bracket it here instead.
    let narrative_lines = bitmap_font::wrap_text(
        &game.bitmap_font,
        i32::from(hud::TEXT_PERIMETER_IS_LEFT_BEHIND_378),
        115,
        0,
    )
    .map_err(|error| format!("wrapText(378): {error}"))?
    .len() as i32;

    let mut timing = hud::HudTimingState::default();
    hud::initialize_opening_narrative(&mut timing, narrative_lines, 0);
    dump.int("hud.narrative.lineCount", narrative_lines);
    dump.int(
        "hud.narrative.scrollDuration",
        timing.opening_narrative_scroll_duration,
    );
    dump.raw(
        "hud.narrative.backdateIsExactly3000",
        format!("{}", -timing.opening_narrative_started_at == 3000),
    );

    timing.opening_narrative_scroll_duration = 0;
    for offset in [0i32, 5999, 6001] {
        timing.opening_narrative_started_at = -offset;
        timing.opening_narrative_finished = false;
        let mut calls = Vec::new();
        match hud::draw_opening_narrative(
            &game.bitmap_font,
            &game.resource_manager,
            &mut calls,
            &label,
            &mut timing,
            &[],
            &stalker_platform::VirtualClock::new(0),
        ) {
            Ok(()) => dump.raw(
                &format!("hud.narrative.at{offset}.finished"),
                format!("{}", timing.opening_narrative_finished),
            ),
            Err(_) => dump.raw(
                &format!("hud.narrative.at{offset}.throws"),
                "\"java.lang.ArithmeticException\"".to_string(),
            ),
        }
    }

    // render(): the dispatcher over the modes whose branch draws are ported.
    let mut branches = String::new();
    for code in [-2i16, 0, 13, 11, 4] {
        for cutscene in 0..2 {
            let mode = stalker_game_xlat::world_mode::WorldMode::from_serialized_code(code)?;
            hud_world.world_mode = mode;
            hud_game_state.fields.ending_cutscene_active = cutscene == 1;
            let mut runtime = hud::HudRuntime::default();
            let mut calls = Vec::new();
            let branch = hud::render_calls(
                &game.bitmap_font,
                &game.resource_manager,
                &label,
                &mut runtime,
                &mut hud_game_state,
                &mut hud_world,
                30,
                &stalker_platform::VirtualClock::new(0),
                &mut calls,
            )
            .map_err(|error| error.to_string())?;
            if !matches!(
                branch,
                hud::RenderBranch::Loading
                    | hud::RenderBranch::ToBeContinued
                    | hud::RenderBranch::Death
                    | hud::RenderBranch::EndingCutsceneSuppressed
            ) {
                return Err(format!("unexpected render branch: {branch:?}"));
            }
            branches.push_str(&format!("{code}c{cutscene}:0/{},", calls.len()));
        }
    }
    dump.raw("hud.renderBranches", format!("\"{branches}\""));

    // The speaker label table.
    let mut speakers = String::new();
    for speaker in -5i16..40 {
        speakers.push_str(&format!(
            "{speaker}={},",
            hud::dialogue_speaker_text_id(speaker)
        ));
    }
    dump.raw("hud.speakerLabels", format!("\"{speakers}\""));

    let mut calls = Vec::new();
    let mut dialogue = hud::DialogueHudState::new();
    hud::draw_dialogue_screen(
        &game.bitmap_font,
        &game.resource_manager,
        &mut calls,
        &label,
        &hud_world,
        &hud_game_state,
        &mut dialogue,
        &stalker_platform::VirtualClock::new(0),
    )
    .map_err(|error| error.to_string())?;
    dump.raw("hud.dialogue.unloaded", encode_call_list(&calls));

    // The map label branch per location, and the index that selects it.
    let state = stalker_game_xlat::game_state::GameState::new();
    let mut labels = String::new();
    let mut text_indices = String::new();
    let mut label_lines = Vec::new();
    let mut camp_lines = Vec::new();
    for location in 0..17i32 {
        hud_world.selected_map_location_id = location;
        let text_index =
            stalker_game_xlat::game_state::map_location_text_index(&state, location as i8) as i32;
        text_indices.push_str(&format!("{location}={text_index},"));
        let mut calls = Vec::new();
        hud::draw_map_location_label(
            &game.bitmap_font,
            &game.resource_manager,
            &mut calls,
            &hud_world,
            &state,
            &mut label_lines,
            &mut camp_lines,
            VIEWPORT_WIDTH_HALF,
        )
        .map_err(|error| error.to_string())?;
        labels.push_str(&format!("{location}:{},", calls.len()));
    }
    dump.raw("hud.mapLocationLabels", format!("\"{labels}\""));
    dump.raw("hud.mapLocationTextIndex", format!("\"{text_indices}\""));

    // The weapon layer, with injected sprite dimensions. The recording `Image`
    // stub reports every image as 1x1, so the retail side substitutes
    // `Image.createImage(w, h)` placeholders and the candidate matches them --
    // both the extents *and* the `blank:WxH` name they are recorded under.
    let sprites = hud::WeaponSprites::from_sizes(
        [(40, 30), (60, 45), (55, 40), (50, 35)],
        [(11, 11), (13, 13), (15, 15)],
        (20, 16),
    );
    let trace = |calls: &[String]| -> String {
        let mut rendered = String::new();
        for call in calls {
            rendered.push_str(call);
            rendered.push('|');
        }
        rendered
    };

    let mut flash = String::new();
    for slot in 0..4usize {
        for recoil in 0..2 {
            for pending in 0..2 {
                let mut state = stalker_game_xlat::game_state::GameState::new();
                state.fields.muzzle_flash_pending = pending == 1;
                hud_world.weapon_recoil_active = recoil == 1;
                let mut calls = Vec::new();
                hud::draw_weapon_and_muzzle_flash(
                    &game.resource_manager,
                    &mut calls,
                    &sprites,
                    &mut state,
                    &hud_world,
                    slot as i8,
                )
                .map_err(|error| error.to_string())?;
                flash.push_str(&format!(
                    "{slot}{recoil}{pending}:{}/{};{},",
                    calls.len(),
                    i32::from(state.fields.muzzle_flash_pending),
                    trace(&calls)
                ));
            }
        }
    }
    dump.raw("hud.weapon.flash", format!("\"{flash}\""));

    // The retail probe clears the static before entering the reload matrix.
    // The former per-call frame snapshot did that accidentally; now that the
    // oracle drives the canonical owner, reset it explicitly at the same
    // scenario boundary.
    hud_world.weapon_recoil_active = false;
    let mut reload = String::new();
    for elapsed in [0i64, 100, 199, 200, 201, 399, 400, 401, 1000] {
        let mut state = stalker_game_xlat::game_state::GameState::new();
        state.fields.weapon_reload_animation_active = true;
        state.fields.weapon_reload_duration_millis = 400;
        hud_world.simulation_time_millis = elapsed;
        let mut calls = Vec::new();
        hud::draw_weapon_and_muzzle_flash(
            &game.resource_manager,
            &mut calls,
            &sprites,
            &mut state,
            &hud_world,
            1,
        )
        .map_err(|error| error.to_string())?;
        reload.push_str(&format!(
            "{elapsed}:{};{},",
            i32::from(state.fields.weapon_reload_animation_active),
            trace(&calls)
        ));
    }
    dump.raw("hud.weapon.reload", format!("\"{reload}\""));

    hud_world.weapon_recoil_active = false;
    let mut weapon_switch = String::new();
    for elapsed in [0i64, 100, 199, 200, 201, 399, 400, 401, 1000] {
        let mut state = stalker_game_xlat::game_state::GameState::new();
        state.fields.weapon_switch_animation_active = true;
        state.fields.weapon_switch_duration_millis = 400;
        state.fields.previous_weapon_slot = 2;
        hud_world.simulation_time_millis = elapsed;
        let mut calls = Vec::new();
        hud::draw_weapon_and_muzzle_flash(
            &game.resource_manager,
            &mut calls,
            &sprites,
            &mut state,
            &hud_world,
            1,
        )
        .map_err(|error| error.to_string())?;
        weapon_switch.push_str(&format!(
            "{elapsed}:{};{},",
            i32::from(state.fields.weapon_switch_animation_active),
            trace(&calls)
        ));
    }
    dump.raw("hud.weapon.switch", format!("\"{weapon_switch}\""));

    // The `GameState` fields a new game leaves for the HUD to read. Only the
    // five `resetForNewGame` writes;
    // the other three the HUD reads are pinned by the render matrix below.
    let mut new_game = stalker_game_xlat::game_state::GameState::new();
    let mut new_game_world = stalker_game_xlat::world_state::World::default();
    stalker_game_xlat::inventory::reset_for_new_game(
        &mut new_game,
        &mut stalker_game_xlat::hud::HudTimingState::default(),
        &mut new_game_world,
    )
    .unwrap();
    dump.int("hud.newGame.currentHealth", new_game.current_health as i32);
    dump.int(
        "hud.newGame.maximumHealth",
        new_game.fields.maximum_health as i32,
    );
    dump.int(
        "hud.newGame.currentWeaponSlot",
        new_game.fields.current_weapon_slot as i32,
    );
    dump.shorts(
        "hud.newGame.weaponAmmoBySlot",
        Some(&new_game.fields.weapon_ammo_by_slot),
    );
    dump.raw(
        "hud.newGame.radioAvailable",
        format!("{}", new_game.fields.radio_available),
    );

    // render(): the gameplay branch, driven end to end.
    //
    // `World.findNearbyDialogueTrigger()` and
    // `findNearbyUsableSublevelConnection()` both scan class-initialised arrays
    // that are empty without a loaded level, so both answer false on both
    // sides. The Rust HUD calls the canonical scans rather than modelling
    // their answers in a frame-local view.
    new_game.fields.map_available = false;
    new_game.fields.anti_radiation_protection_remaining = 20_000;
    new_game.fields.money_notification_amount = 250;
    for zoom in 0..2 {
        for locked in 0..2 {
            for third_person in 0..2 {
                for radiation_bar in 0..2 {
                    for notification in 0..2 {
                        let mut runtime = hud::HudRuntime {
                            state: hud::HudState {
                                hud_frame_image: Some(hud::HudImage::blank(4, 4)),
                                radiation_icon_image: Some(hud::HudImage::blank(6, 6)),
                                // The same injected-extent caveat as the weapon
                                // sprites; the recorded name follows the size.
                                interaction_lock_image: Some(hud::HudImage::blank(18, 12)),
                                damage_overlay_image: Some(hud::HudImage::blank(30, 40)),
                                interaction_lock_visible: locked == 1,
                                resources_loaded: true,
                                ..Default::default()
                            },
                            sprites: sprites.clone(),
                            ..Default::default()
                        };
                        if notification == 1 {
                            hud::start_money_notification(&mut runtime.timing);
                        }
                        let mut render_game_state = new_game.clone();
                        render_game_state.fields.anti_radiation_protection_active =
                            radiation_bar == 1;
                        render_game_state.fields.weapon_zoom_active = zoom == 1;
                        let mut render_world = stalker_game_xlat::world_state::World::default();
                        render_world.world_mode = stalker_game_xlat::world_mode::WorldMode::Playing;
                        render_world.third_person_transition_active = third_person == 1;
                        render_world.target_lock_icon_visible = true;
                        let mut calls = Vec::new();
                        hud::render_calls(
                            &game.bitmap_font,
                            &game.resource_manager,
                            &label,
                            &mut runtime,
                            &mut render_game_state,
                            &mut render_world,
                            30,
                            &stalker_platform::VirtualClock::new(0),
                            &mut calls,
                        )
                        .map_err(|error| error.to_string())?;
                        dump.raw(
                            &format!(
                                "hud.render.playing.\
                                 {zoom}{locked}{third_person}{radiation_bar}{notification}"
                            ),
                            encode_call_list(&calls),
                        );
                    }
                }
            }
        }
    }

    Ok(dump.render("# scenario=hud-render"))
}

/// Mirrors `ParseOracle.scenarioWorldCamera`.
fn scenario_world_camera() -> Result<String, String> {
    use stalker_game_xlat::input_state::InputState;
    use stalker_game_xlat::level_limits::level_record;
    use stalker_game_xlat::world_camera as camera;

    let mut dump = Dump::new();
    let world_with_bounds = |first: f32, second: f32| {
        let mut world = stalker_game_xlat::world_state::World::default();
        world.viewpoint_records[0][0][level_record::VIEWPOINT_YAW_BOUND_FIRST] = first;
        world.viewpoint_records[0][0][level_record::VIEWPOINT_YAW_BOUND_SECOND] = second;
        world
    };

    let mut probe = -120i32;
    while probe <= 120 {
        dump.raw(
            &format!("clampAimPitch[{probe}]"),
            (camera::clamp_aim_pitch(probe as f32).to_bits() as i32).to_string(),
        );
        probe += 5;
    }

    for bounds in [[45.0f32, 45.0], [30.0, 60.0], [0.0, 0.0], [90.0, 10.0]] {
        let state = world_with_bounds(bounds[0], bounds[1]);
        let mut probe = -150i32;
        while probe <= 150 {
            let key = format!(
                "clampAimYaw[{},{}][{probe}]",
                format_java_float(bounds[0]),
                format_java_float(bounds[1])
            );
            dump.raw(
                &key,
                (camera::clamp_aim_yaw(&state, probe as f32)
                    .map_err(|error| error.to_string())?
                    .to_bits() as i32)
                    .to_string(),
            );
            probe += 10;
        }
    }

    for accelerated in 0..2 {
        let fast = accelerated == 1;
        let mut state = world_with_bounds(45.0, 45.0);
        let mut input = InputState::new();
        input.left_held_past_acceleration_threshold = fast;
        input.right_held_past_acceleration_threshold = fast;
        input.up_held_past_acceleration_threshold = fast;
        input.down_held_past_acceleration_threshold = fast;

        let mut trace = String::new();
        for step in 0..40 {
            match step % 4 {
                0 => camera::rotate_aim_left(&mut state, &input),
                1 => camera::rotate_aim_up(&mut state, &input),
                2 => camera::rotate_aim_right(&mut state, &input),
                _ => camera::rotate_aim_down(&mut state, &input),
            }
            .map_err(|error| error.to_string())?;
            trace.push_str(&format!(
                "{}:{},",
                state.aim_yaw_degrees.to_bits() as i32,
                state.aim_pitch_degrees.to_bits() as i32
            ));
        }
        dump.raw(
            &format!("aimTrace.accelerated{accelerated}"),
            format!("\"{trace}\""),
        );
    }

    let mut snapped = stalker_game_xlat::world_state::World {
        aim_snap_active: true,
        aim_yaw_degrees: 7.0,
        aim_pitch_degrees: -3.0,
        ..Default::default()
    };
    let input = InputState::new();
    camera::rotate_aim_left(&mut snapped, &input).map_err(|error| error.to_string())?;
    camera::rotate_aim_up(&mut snapped, &input).map_err(|error| error.to_string())?;
    camera::rotate_aim_right(&mut snapped, &input).map_err(|error| error.to_string())?;
    camera::rotate_aim_down(&mut snapped, &input).map_err(|error| error.to_string())?;
    dump.int("aimSnap.yaw", snapped.aim_yaw_degrees.to_bits() as i32);
    dump.int("aimSnap.pitch", snapped.aim_pitch_degrees.to_bits() as i32);

    Ok(dump.render("# scenario=world-camera"))
}

/// Mirrors `ParseOracle.scenarioDialogueAdvance`.
///
/// Sweeps every speaker (4..=21) across phases 0..8 and compares the selected
/// text-ID and choice-layout tables plus the reset cursor state. A phase past a
/// speaker's last leaves the text table null, and past its layout table throws
/// in the original -- both are compared.
///
/// The retail side additionally builds `Hud`'s wrapped dialogue cache; that is
/// not dumped here, so it stays retail-only until `Hud` is transliterated.
fn scenario_dialogue_advance() -> Result<String, String> {
    use stalker_game_xlat::{dialogue, game_state};

    let mut dump = Dump::new();

    for speaker_id in dialogue::speaker::FIRST..=dialogue::speaker::LAST {
        for phase in 0..8i8 {
            let mut state = game_state::GameState::new();
            set_speaker_phase(&mut state, speaker_id, phase);

            let key = format!("speaker{speaker_id}.phase{phase}");
            let layouts_len = dialogue::choice_layout_count(&state, speaker_id);
            if phase as usize >= layouts_len {
                // The original indexes its layouts-by-phase table directly.
                dump.raw(
                    &format!("{key}.throws"),
                    "\"java.lang.ArrayIndexOutOfBoundsException\"".to_string(),
                );
                continue;
            }

            dialogue::begin_dialogue(
                &mut state,
                &mut stalker_game_xlat::world_state::World::default(),
                &mut Vec::new(),
                speaker_id,
                0,
            );
            dump.shorts(
                &format!("{key}.textIds"),
                state.fields.dialogue_text_ids.as_deref(),
            );
            dump.bytes(
                &format!("{key}.choiceLayout"),
                state.fields.dialogue_choice_layout.as_deref(),
            );
            dump.int(
                &format!("{key}.nodeIndex"),
                state.fields.dialogue_node_index as i32,
            );
            dump.raw(
                &format!("{key}.terminal"),
                state.fields.dialogue_terminal_state.to_string(),
            );
            dump.int(
                &format!("{key}.speakerId"),
                state.fields.dialogue_speaker_id as i32,
            );
        }
    }

    Ok(dump.render("# scenario=dialogue-advance"))
}

fn set_speaker_phase(
    state: &mut stalker_game_xlat::game_state::GameState,
    speaker_id: i16,
    phase: i8,
) {
    use stalker_game_xlat::dialogue::speaker;
    let fields = &mut state.fields;
    match speaker_id {
        speaker::WONK => fields.wonk_dialogue_phase = phase,
        speaker::FENCE => fields.fence_dialogue_phase = phase,
        speaker::RUSTY => fields.rusty_dialogue_phase = phase,
        speaker::GALOSH => fields.galosh_dialogue_phase = phase,
        speaker::MOLE => fields.mole_dialogue_phase = phase,
        speaker::PARENT => fields.parent_dialogue_phase = phase,
        speaker::MUZZLE => fields.muzzle_dialogue_phase = phase,
        speaker::GUTALIN => fields.gutalin_dialogue_phase = phase,
        speaker::HOSE => fields.hose_dialogue_phase = phase,
        speaker::BELOMOR => fields.belomor_dialogue_phase = phase,
        speaker::KAINAZOVSKIY => fields.kainazovskiy_dialogue_phase = phase,
        speaker::COWARD => fields.coward_dialogue_phase = phase,
        speaker::WHISTLER => fields.whistler_dialogue_phase = phase,
        speaker::MANIKOVSKIY => fields.manikovskiy_dialogue_phase = phase,
        speaker::CAP => fields.cap_dialogue_phase = phase,
        speaker::KOBOLD => fields.kobold_dialogue_phase = phase,
        speaker::GHOST => fields.ghost_dialogue_phase = phase,
        speaker::RADIO => fields.radio_dialogue_phase = phase,
        _ => {}
    }
}

/// Mirrors `ParseOracle.scenarioCombatRolls`.
///
/// `PlatformUtil.randomInt` is `(nextInt() & MAX_VALUE) % bound`, not
/// `nextInt(bound)`, so the roll stream only reproduces if the RNG matches bit
/// for bit. The health trace after every resolution pins both the roll sequence
/// and the damage arithmetic.
fn scenario_combat_rolls() -> Result<String, String> {
    use stalker_game_xlat::{combat, game_state, inventory, platform_util};
    use stalker_platform::VirtualClock;

    let clock = VirtualClock::new(0);
    let mut dump = Dump::new();

    for weapon in 0..4i8 {
        for defence in [0i8, 25, 50, 99, 100] {
            let mut platform = platform_util::PlatformUtilState::new(&clock);
            platform.random.set_seed(1234567);

            let mut state = game_state::GameState::new();
            let mut world = stalker_game_xlat::world_state::World::default();
            inventory::reset_for_new_game(
                &mut state,
                &mut stalker_game_xlat::hud::HudTimingState::default(),
                &mut world,
            )
            .unwrap();
            state.fields.bullet_defense_percent = defence;

            world.enemy_damage_window_active = true;
            world.active_enemy_index = 0;
            world.ending_cutscene_second_phase = false;
            world.radiation_damage_active = false;
            let mut hud = stalker_game_xlat::hud::HudState::default();
            let mut characters =
                stalker_game_xlat::character_model_factory::CharacterModelFactoryState::default();
            characters.enemy_weapon_type_by_slot[0] = weapon;

            let mut trace = String::new();
            for _ in 0..64 {
                state.fields.damage_applied_for_current_enemy_action = false;
                combat::resolve_hostile_attack(
                    &mut state,
                    &world,
                    &mut hud,
                    &characters,
                    &mut platform,
                    &mut Vec::new(),
                )
                .unwrap();
                trace.push_str(&state.current_health.to_string());
                trace.push(',');
            }
            let key = format!("combat.weapon{weapon}.defence{defence}");
            dump.raw(&key, format!("\"{trace}\""));
            dump.int(&format!("{key}.finalHealth"), state.current_health as i32);
        }
    }

    Ok(dump.render("# scenario=combat-rolls"))
}

/// Mirrors `ParseOracle.scenarioNewGame`.
///
/// The whole start-of-game path: inventory and equipment clear, the eighteen
/// dialogue phases reset, stats return to their starting values, and the pistol
/// is added and activated.
fn scenario_new_game() -> Result<String, String> {
    use stalker_game_xlat::{game_state, inventory};

    let mut state = game_state::GameState::new();
    let mut world = stalker_game_xlat::world_state::World::default();
    inventory::reset_for_new_game(
        &mut state,
        &mut stalker_game_xlat::hud::HudTimingState::default(),
        &mut world,
    )
    .unwrap();

    let mut dump = Dump::new();
    dump_game_state(&mut dump, &state);
    Ok(dump.render("# scenario=new-game"))
}

/// Mirrors `ParseOracle.scenarioTextRender`.
///
/// Compares the ordered sequence of draw calls `BitmapFont` issues for every
/// real text record. Comparing rendered pixels would need the rasteriser
/// written twice; what belongs to the game is what it draws and where.
fn scenario_text_render(archive: &Path) -> Result<String, String> {
    let source = JarResourceSource::open(archive)
        .map_err(|error| format!("{}: {error}", archive.display()))?;
    let pack = source
        .open("/d")
        .ok_or_else(|| "the archive has no /d data pack".to_string())?;

    let mut game = Game::new();
    game.resource_manager = resource_manager::ResourceManagerState::new();
    let mut input = DataInputStream::new(pack);
    bitmap_font::load_font(&mut game.bitmap_font, &mut input, 0)
        .map_err(|error| format!("loadFont(0): {error}"))?;
    bitmap_font::load_font(&mut game.bitmap_font, &mut input, 1)
        .map_err(|error| format!("loadFont(1): {error}"))?;
    bitmap_font::load_text_table(&mut game.bitmap_font, &mut input)
        .map_err(|error| format!("loadTextTable: {error}"))?;

    let font = &game.bitmap_font;
    let mut dump = Dump::new();
    let record_count = bitmap_font::text_record_count(font);

    for font_index in 0..2i32 {
        for text_id in 0..record_count {
            let mut calls = Vec::new();
            bitmap_font::draw_text(font, &mut calls, font_index, text_id, 10, 20, 0)
                .map_err(|error| format!("drawText({font_index},{text_id}): {error}"))?;
            let key = format!("draw.font{font_index}.text{text_id}");
            dump.int(&format!("{key}.count"), calls.len() as i32);
            dump.raw(&key, encode_call_list(&calls));
        }
    }

    // Only 0..11 with horizontal bits != 3 are representable; see the
    // retail scenario for why.
    for anchor in [0i32, 1, 2, 4, 5, 6, 8, 9, 10] {
        let mut calls = Vec::new();
        bitmap_font::draw_text(font, &mut calls, 0, 20, 40, 60, anchor)
            .map_err(|error| format!("drawText(anchor={anchor}): {error}"))?;
        dump.raw(&format!("anchor[{anchor}]"), encode_call_list(&calls));
    }

    Ok(dump.render("# scenario=text-render"))
}

/// Java renders a `String[]` element as `["text"]`.
fn encode_call_list(calls: &[String]) -> String {
    let mut out = format!("{}:", calls.len());
    for (index, call) in calls.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str(&format!("[\"{call}\"]"));
    }
    out
}

/// Mirrors `ParseOracle.scenarioSaveRoundTrip`.
///
/// The `qpmrsp` record is an unversioned, fixed-order stream with no header,
/// field count or terminator, so the layout *is* the format. The record is
/// compared as **raw bytes**, so a field written in the wrong order or at the
/// wrong width fails even when every individual value is right.
#[allow(clippy::field_reassign_with_default)]
fn scenario_save_round_trip() -> Result<String, String> {
    use stalker_game_xlat::save;

    let mut record = save::SaveRecord::default();
    record.current_location_id = 5;
    record.location_closed[3] = true;
    record.location_unlocked[0] = true;
    record.location_unlocked[9] = true;
    record.location_repeatable[16] = true;
    record.inventory_item_count = 4;
    record.inventory_item_ids[0] = 101;
    record.inventory_item_ids[1] = 117;
    record.inventory_item_ids[2] = 126;
    record.inventory_item_ids[3] = -1;
    record.equipped_item_ids_by_slot = vec![117, 116, 113, -1, 120, -1, -1];
    record.current_weapon_slot = 2;
    record.current_health = 73;
    record.current_carry_weight_tenths = 212;
    record.money_balance = 1234;
    record.maximum_health = 120;
    record.maximum_carry_weight_tenths = 400;
    record.weapon_accuracy_percent = 65;
    record.bullet_defense_percent = 45;
    record.radiation_defense_percent = 20;
    record.anomaly_defense_percent = 30;
    record.player_level = 7;
    record.experience_points = 890;
    record.attribute_upgrade_counts = vec![2, 1, 4];
    record.weapon_ammo_by_slot = vec![30, 12, 0, 7];
    record.dialogue_phases = (0..18).map(|phase| phase as i8).collect();
    record.gave_first_aid_to_whistler = true;
    record.chose_to_kill_manikovskiy = false;
    record.map_travel_start_location = 6;

    let bytes = save::write_save_record(&record);

    let mut dump = Dump::new();
    dump.int("qpmrsp.length", bytes.len() as i32);
    dump.bytes(
        "qpmrsp.bytes",
        Some(&bytes.iter().map(|byte| *byte as i8).collect::<Vec<i8>>()),
    );

    // Settings default to sound on, vibration on, one player.
    let settings = save::write_settings_record(1, 1, 1);
    dump.bytes(
        "qpset.bytes",
        Some(&settings.iter().map(|byte| *byte as i8).collect::<Vec<i8>>()),
    );

    // The other half: the same values on the live `World`/`GameState`/`Hud`,
    // saved, scrambled, and loaded back.
    let mut world = stalker_game_xlat::world_state::World::default();
    let mut state = stalker_game_xlat::game_state::GameState::new();
    let mut hud = stalker_game_xlat::hud::HudTimingState::default();

    world.current_location_id = 5;
    world.location_closed[3] = true;
    world.location_unlocked[0] = true;
    world.location_unlocked[9] = true;
    world.location_repeatable[16] = true;

    state.fields.inventory_item_count = 4;
    state.fields.inventory_item_ids[0] = 101;
    state.fields.inventory_item_ids[1] = 117;
    state.fields.inventory_item_ids[2] = 126;
    state.fields.inventory_item_ids[3] = -1;
    state.fields.equipped_item_ids_by_slot = vec![117, 116, 113, -1, 120, -1, -1];
    state.fields.current_weapon_slot = 2;
    state.current_health = 73;
    state.fields.current_carry_weight_tenths = 212;
    state.fields.money_balance = 1234;
    state.fields.maximum_health = 120;
    state.fields.maximum_carry_weight_tenths = 400;
    state.fields.weapon_accuracy_percent = 65;
    state.fields.bullet_defense_percent = 45;
    state.fields.radiation_defense_percent = 20;
    state.fields.anomaly_defense_percent = 30;
    state.fields.player_level = 7;
    state.fields.experience_points = 890;
    state.fields.attribute_upgrade_counts = vec![2, 1, 4];
    state.fields.weapon_ammo_by_slot = vec![30, 12, 0, 7];

    state.fields.parent_dialogue_phase = 0;
    state.fields.rusty_dialogue_phase = 1;
    state.fields.coward_dialogue_phase = 2;
    state.fields.whistler_dialogue_phase = 3;
    state.fields.wonk_dialogue_phase = 4;
    state.fields.fence_dialogue_phase = 5;
    state.fields.galosh_dialogue_phase = 6;
    state.fields.hose_dialogue_phase = 7;
    state.fields.radio_dialogue_phase = 8;
    state.fields.ghost_dialogue_phase = 9;
    state.fields.kainazovskiy_dialogue_phase = 10;
    state.fields.mole_dialogue_phase = 11;
    state.fields.muzzle_dialogue_phase = 12;
    state.fields.cap_dialogue_phase = 13;
    state.fields.manikovskiy_dialogue_phase = 14;
    state.fields.gutalin_dialogue_phase = 15;
    state.fields.belomor_dialogue_phase = 16;
    state.fields.kobold_dialogue_phase = 17;

    state.fields.gave_first_aid_to_whistler = true;
    state.fields.chose_to_kill_manikovskiy = false;
    hud.map_travel_start_location = 6;

    let written = save::save_game(&world, &state, &hud);

    // Every field the record carries, scrambled to a sentinel.
    world.current_location_id = -99;
    for index in 0..world.location_closed.len() {
        world.location_closed[index] = true;
        world.location_unlocked[index] = true;
        world.location_repeatable[index] = true;
    }
    state.fields.inventory_item_count = 0;
    state.fields.inventory_item_ids = vec![0; 100];
    state.fields.equipped_item_ids_by_slot = vec![-9; 7];
    state.fields.current_weapon_slot = 3;
    state.fields.weapon_switch_animation_active = false;
    state.fields.weapon_reload_animation_active = false;
    state.fields.weapon_transition_sound_played = true;
    state.fields.previous_weapon_slot = 0;
    state.current_health = -1;
    state.fields.current_carry_weight_tenths = -1;
    state.fields.money_balance = -1;
    state.fields.maximum_health = -1;
    state.fields.maximum_carry_weight_tenths = -1;
    state.fields.weapon_accuracy_percent = -1;
    state.fields.bullet_defense_percent = -1;
    state.fields.radiation_defense_percent = -1;
    state.fields.anomaly_defense_percent = -1;
    state.fields.player_level = -1;
    state.fields.experience_points = -1;
    state.fields.attribute_upgrade_counts = vec![-1; 3];
    state.fields.weapon_ammo_by_slot = vec![-1; 4];
    state.fields.parent_dialogue_phase = -1;
    state.fields.rusty_dialogue_phase = -1;
    state.fields.coward_dialogue_phase = -1;
    state.fields.whistler_dialogue_phase = -1;
    state.fields.wonk_dialogue_phase = -1;
    state.fields.fence_dialogue_phase = -1;
    state.fields.galosh_dialogue_phase = -1;
    state.fields.hose_dialogue_phase = -1;
    state.fields.radio_dialogue_phase = -1;
    state.fields.ghost_dialogue_phase = -1;
    state.fields.kainazovskiy_dialogue_phase = -1;
    state.fields.mole_dialogue_phase = -1;
    state.fields.muzzle_dialogue_phase = -1;
    state.fields.cap_dialogue_phase = -1;
    state.fields.manikovskiy_dialogue_phase = -1;
    state.fields.gutalin_dialogue_phase = -1;
    state.fields.belomor_dialogue_phase = -1;
    state.fields.kobold_dialogue_phase = -1;
    state.fields.gave_first_aid_to_whistler = false;
    state.fields.chose_to_kill_manikovskiy = true;
    hud.map_travel_start_location = -1;

    save::load_game(&written, &mut world, &mut state, &mut hud)
        .map_err(|error| format!("loadGame: {error:?}"))?;

    // The four `selectWeaponSlot` writes that are not in the record.
    dump.int(
        "loaded.previousWeaponSlot",
        state.fields.previous_weapon_slot as i32,
    );
    dump.raw(
        "loaded.weaponSwitchAnimationActive",
        state.fields.weapon_switch_animation_active.to_string(),
    );
    dump.int(
        "loaded.weaponSwitchStartedAtWorldMillis",
        state.fields.weapon_switch_started_at_world_millis,
    );
    dump.raw(
        "loaded.weaponTransitionSoundPlayed",
        state.fields.weapon_transition_sound_played.to_string(),
    );
    dump.int(
        "loaded.mapTravelStartLocation",
        hud.map_travel_start_location as i32,
    );

    let reloaded = save::save_game(&world, &state, &hud);
    dump.bytes(
        "reloaded.qpmrsp.bytes",
        Some(&reloaded.iter().map(|byte| *byte as i8).collect::<Vec<i8>>()),
    );

    dump_game_state(&mut dump, &state);
    dump.int("loaded.currentLocationId", world.current_location_id);
    dump.raw(
        "loaded.locationClosed",
        encode_booleans(&world.location_closed),
    );
    dump.raw(
        "loaded.locationUnlocked",
        encode_booleans(&world.location_unlocked),
    );
    dump.raw(
        "loaded.locationRepeatable",
        encode_booleans(&world.location_repeatable),
    );

    // The record's length is carried by `inventoryItemCount` and nothing else.
    // Three more sizes, each saved and loaded back, pin the count as *data*
    // rather than as a constant the decoder happens to agree with.
    //
    // Runs last: it overwrites the inventory the dump above compared.
    let mut counts = String::new();
    for count in [0usize, 1, 9] {
        state.fields.inventory_item_count = count as i16;
        state.fields.inventory_item_ids = vec![0; 100];
        for index in 0..count {
            state.fields.inventory_item_ids[index] = (101 + index) as i16;
        }
        let sized = save::save_game(&world, &state, &hud);
        state.fields.inventory_item_count = 99;
        state.fields.inventory_item_ids = vec![0; 100];
        save::load_game(&sized, &mut world, &mut state, &mut hud)
            .map_err(|error| format!("loadGame({count}): {error:?}"))?;
        counts.push_str(&format!(
            "{count}={}/{}[",
            sized.len(),
            state.fields.inventory_item_count
        ));
        for index in 0..10usize {
            counts.push_str(&state.fields.inventory_item_ids[index].to_string());
            counts.push(if index == 9 { ']' } else { ',' });
        }
        counts.push_str(&format!("h{},", state.current_health));
    }
    dump.raw("loaded.inventoryCounts", format!("\"{counts}\""));

    Ok(dump.render("# scenario=save-round-trip"))
}

/// `boolean[]` in `OracleDump`'s array form.
fn encode_booleans(values: &[bool]) -> String {
    format!(
        "{}:{}",
        values.len(),
        values
            .iter()
            .map(|value| value.to_string())
            .collect::<Vec<String>>()
            .join(",")
    )
}

/// Mirrors `ParseOracle.scenarioLevelParse`.
///
/// Parses the `objects` registry and every level `l0`..`l16` with the
/// transliterated `World` parsers, dumping every array they fill including the
/// derived viewpoint destinations and the Z negation from
/// `normalizeLevelCoordinates`.
fn scenario_level_parse(archive: &Path) -> Result<String, String> {
    use stalker_game_xlat::{world, world_state::World};

    let source = JarResourceSource::open(archive)
        .map_err(|error| format!("{}: {error}", archive.display()))?;

    let mut dump = Dump::new();

    // Java has one World static owner for both the object registry and every
    // level parse. Keep that identity in the oracle driver too.
    let mut level = World::default();
    let objects = source
        .open("/objects")
        .ok_or_else(|| "the archive has no /objects registry".to_string())?;
    world::load_object_registry(&mut level, objects);

    dump.raw("objectsLoaded", level.objects_loaded.to_string());
    dump.bytes("registry.objectTypes", Some(&level.object_types));
    dump.bytes("registry.objectSubtypes", Some(&level.object_subtypes));
    dump.raw(
        "registry.objectModelPaths",
        encode_string_slots(&level.object_model_paths),
    );
    dump.raw(
        "registry.objectTexturePaths",
        encode_string_slots(&level.object_texture_paths),
    );
    dump.bytes(
        "registry.objectRenderModes",
        Some(&level.object_render_modes),
    );
    dump.bytes("registry.objectFlags", Some(&level.object_flags));
    dump.bytes(
        "registry.characterAttachmentNodeIds",
        Some(&level.character_attachment_node_ids),
    );
    dump.bytes(
        "registry.characterInitialAnimationTimeUnits",
        Some(&level.character_initial_animation_time_units),
    );
    dump.raw("registry.objectScales", encode_floats(&level.object_scales));

    // The original keeps ONE set of `World` statics and re-parses into them.
    // `parseLevel` writes only the slots it reads, so anything past a section's
    // parsed counts -- and every `viewpointRequiredItemIds` slot whose flag is
    // zero -- keeps whatever the previous level left behind. Level data bleeds
    // across loads, and reusing one instance is what reproduces that.
    for location_id in 0..=16 {
        let path = format!("/l{location_id}");
        let data = source
            .open(&path)
            .ok_or_else(|| format!("the archive has no {path}"))?;
        world::parse_level(&mut level, data);

        let prefix = format!("l{location_id}");
        dump.int(
            &format!("{prefix}.currentSublevelId"),
            level.current_sublevel_id as i32,
        );
        dump.int(
            &format!("{prefix}.currentConnectionIndex"),
            level.current_connection_index as i32,
        );
        dump.int(
            &format!("{prefix}.sublevelCount"),
            level.sublevel_count as i32,
        );

        dump.raw(
            &format!("{prefix}.sectionHeaders"),
            encode_float_rows(&level.section_headers),
        );
        dump.bytes(
            &format!("{prefix}.viewpointCountBySublevel"),
            Some(&level.viewpoint_count_by_sublevel),
        );
        dump.raw(
            &format!("{prefix}.viewpointRecords"),
            encode_float_tables(&level.viewpoint_records),
        );
        dump.raw(
            &format!("{prefix}.viewpointRequiredItemIds"),
            encode_short_rows(&level.viewpoint_required_item_ids),
        );
        dump.raw(
            &format!("{prefix}.viewpointDestinations"),
            encode_byte_tables(&level.viewpoint_destinations),
        );
        dump.bytes(
            &format!("{prefix}.transitionPathCountBySublevel"),
            Some(&level.transition_path_count_by_sublevel),
        );
        dump.raw(
            &format!("{prefix}.transitionPathRecords"),
            encode_float_tables(&level.transition_path_records),
        );
        dump.bytes(
            &format!("{prefix}.sceneryCountBySublevel"),
            Some(&level.scenery_count_by_sublevel),
        );
        dump.raw(
            &format!("{prefix}.sceneryInstanceRecords"),
            encode_float_tables(&level.scenery_instance_records),
        );
        dump.bytes(
            &format!("{prefix}.lightCountBySublevel"),
            Some(&level.light_count_by_sublevel),
        );
        dump.raw(
            &format!("{prefix}.lightInstanceRecords"),
            encode_float_tables(&level.light_instance_records),
        );
        dump.bytes(
            &format!("{prefix}.orientedPropCountBySublevel"),
            Some(&level.oriented_prop_count_by_sublevel),
        );
        dump.raw(
            &format!("{prefix}.orientedPropRecords"),
            encode_float_tables(&level.oriented_prop_records),
        );
        dump.bytes(
            &format!("{prefix}.interactiveCountBySublevel"),
            Some(&level.interactive_count_by_sublevel),
        );
        dump.raw(
            &format!("{prefix}.interactiveRecords"),
            encode_float_tables(&level.interactive_records),
        );
        dump.bytes(
            &format!("{prefix}.enemyCountBySublevel"),
            Some(&level.enemy_count_by_sublevel),
        );
        dump.raw(
            &format!("{prefix}.enemySpawnRecords"),
            encode_float_tables(&level.enemy_spawn_records),
        );
        dump.bytes(
            &format!("{prefix}.clearRewardCountBySublevel"),
            Some(&level.clear_reward_count_by_sublevel),
        );
        dump.raw(
            &format!("{prefix}.sublevelClearRewardItemIds"),
            encode_short_rows(&level.sublevel_clear_reward_item_ids),
        );
        dump.bytes(
            &format!("{prefix}.sectionLinkTargetOrRadiationClass"),
            Some(&level.section_link_target_or_radiation_class),
        );
        dump.bytes(
            &format!("{prefix}.sectionLinkKind"),
            Some(&level.section_link_kind),
        );
    }

    Ok(dump.render("# scenario=level-parse"))
}

/// Java renders a `String[]` element as `["text"]` and a null slot as `[null]`.
fn encode_string_slots(slots: &[Option<String>]) -> String {
    let mut out = format!("{}:", slots.len());
    for (index, slot) in slots.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        match slot {
            None => out.push_str("[null]"),
            Some(text) => out.push_str(&format!("[\"{text}\"]")),
        }
    }
    out
}

/// Floats are emitted as raw IEEE bits, matching `OracleDump`.
fn encode_floats(values: &[f32]) -> String {
    let mut out = format!("{}:", values.len());
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str(&(value.to_bits() as i32).to_string());
    }
    out
}

fn encode_float_rows(rows: &[Vec<f32>]) -> String {
    let mut out = format!("{}:", rows.len());
    for (index, row) in rows.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push('[');
        out.push_str(&encode_floats(row));
        out.push(']');
    }
    out
}

/// A three-dimensional table: Java prints the outer element as `[len:...]`
/// where the inner text is itself a nested render.
fn encode_float_tables(tables: &[Vec<Vec<f32>>]) -> String {
    let mut out = format!("{}:", tables.len());
    for (index, table) in tables.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push('[');
        out.push_str(&encode_float_rows(table));
        out.push(']');
    }
    out
}

fn encode_ints(values: &[i32]) -> String {
    let mut out = format!("{}:", values.len());
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str(&value.to_string());
    }
    out
}

fn encode_shorts(values: &[i16]) -> String {
    let mut out = format!("{}:", values.len());
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str(&value.to_string());
    }
    out
}

fn encode_short_rows(rows: &[Vec<i16>]) -> String {
    let mut out = format!("{}:", rows.len());
    for (index, row) in rows.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push('[');
        out.push_str(&encode_shorts(row));
        out.push(']');
    }
    out
}

fn encode_bytes_inner(values: &[i8]) -> String {
    let mut out = format!("{}:", values.len());
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str(&value.to_string());
    }
    out
}

fn encode_byte_rows(rows: &[Vec<i8>]) -> String {
    let mut out = format!("{}:", rows.len());
    for (index, row) in rows.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push('[');
        out.push_str(&encode_bytes_inner(row));
        out.push(']');
    }
    out
}

fn encode_byte_tables(tables: &[Vec<Vec<i8>>]) -> String {
    let mut out = format!("{}:", tables.len());
    for (index, table) in tables.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push('[');
        out.push_str(&encode_byte_rows(table));
        out.push(']');
    }
    out
}

/// Mirrors `ParseOracle.scenarioTextLayout`.
///
/// Measures every record of the real string table with both fonts, over the
/// actual `/d` data rather than a synthetic fixture. Exercises the
/// control-glyph masking path, where any index at or below
/// `WRAPPED_GLYPH_THRESHOLD` collapses onto glyph 0.
///
/// `fitEndIndex` is exercised by `screen-state`: retail's exception handler
/// returns the final array index when the scan walks off the glyph array.
fn scenario_text_layout(archive: &Path) -> Result<String, String> {
    let source = JarResourceSource::open(archive)
        .map_err(|error| format!("{}: {error}", archive.display()))?;
    let pack = source
        .open("/d")
        .ok_or_else(|| "the archive has no /d data pack".to_string())?;

    let mut game = Game::new();
    game.resource_manager = resource_manager::ResourceManagerState::new();
    let mut input = DataInputStream::new(pack);
    bitmap_font::load_font(&mut game.bitmap_font, &mut input, 0)
        .map_err(|error| format!("loadFont(0): {error}"))?;
    bitmap_font::load_font(&mut game.bitmap_font, &mut input, 1)
        .map_err(|error| format!("loadFont(1): {error}"))?;
    bitmap_font::load_text_table(&mut game.bitmap_font, &mut input)
        .map_err(|error| format!("loadTextTable: {error}"))?;

    let font = &game.bitmap_font;
    let mut dump = Dump::new();
    let record_count = bitmap_font::text_record_count(font);
    dump.int("textRecordCount", record_count);

    for font_index in 0..2i32 {
        for text_id in 0..record_count {
            let glyphs = bitmap_font::require_text_glyphs(font, text_id)
                .map_err(|error| format!("textGlyphs({text_id}): {error}"))?;
            let key = format!("font{font_index}.text{text_id}");
            dump.int(
                &format!("{key}.length"),
                bitmap_font::text_length(font, text_id)
                    .map_err(|error| format!("textLength({text_id}): {error}"))?,
            );
            dump.int(
                &format!("{key}.width"),
                bitmap_font::measure_glyph_range(font, font_index, &glyphs, 0, glyphs.len() as i32)
                    .map_err(|error| {
                        format!("measureGlyphRange({font_index},{text_id}): {error}")
                    })?,
            );
        }
        dump.int(
            &format!("font{font_index}.height"),
            bitmap_font::font_height(font, font_index)
                .map_err(|error| format!("fontHeight({font_index}): {error}"))?,
        );
    }

    for font_index in 0..2i32 {
        // Stops at -12: see `glyph_format::GLYPH_INDEX_MASK`.
        for glyph in -12i32..118 {
            dump.int(
                &format!("advance.font{font_index}[{glyph}]"),
                bitmap_font::glyph_advance(font, font_index, glyph)
                    .map_err(|error| format!("glyphAdvance({font_index},{glyph}): {error}"))?,
            );
        }
    }

    Ok(dump.render("# scenario=text-layout"))
}

/// Every static field of `GameState`, in the format `OracleDump.dumpClass`
/// produces for that class.
///
/// The generated block covers the 176 fields the generator can express; the
/// eight it cannot -- `currentHealth`, which is initialised from another field,
/// `mapLocationOrder`, whose initialiser names `MapLocation` constants, and the
/// six immutable `ArmorStats` owners -- are appended here.
/// Emitting them from one place keeps the four scenarios that dump `GameState`
/// from drifting apart.
fn dump_game_state(dump: &mut Dump, state: &stalker_game_xlat::game_state::GameState) {
    for (key, encoded) in stalker_game_xlat::game_state_fields::entries(&state.fields) {
        dump.raw(&key, encoded);
    }
    dump.int("GameState.currentHealth", state.current_health as i32);
    dump.raw(
        "GameState.mapLocationOrder",
        format!(
            "{}:{}",
            state.map_location_order.len(),
            state
                .map_location_order
                .iter()
                .map(|v| v.to_string())
                .collect::<Vec<_>>()
                .join(",")
        ),
    );
    // Object references. Java's reflective dump cannot compare identities
    // across implementations, so it prints `<ref>` for a non-null one; the six
    // records are `final` and never cleared, so every slot is filled. Their
    // contents are compared field by field under the `armor.` keys below.
    for name in [
        "leatherJacketStats",
        "chainArmorJacketStats",
        "mercenaryOverallsStats",
        "sevaFlakJacketStats",
        "stalkerOverallsStats",
        "ecologistSsp99Stats",
    ] {
        dump.raw(&format!("GameState.{name}"), "<ref>".to_string());
    }
}

/// Mirrors `ParseOracle.scenarioItemRules`.
///
/// Pure logic with no resources, so it isolates the item economy and the
/// initial field state from parsing. Every `GameState` field the candidate
/// models is dumped, which is what makes the generated field block safe: a
/// wrong initial value fails here rather than sitting undetected.
fn scenario_item_rules() -> Result<String, String> {
    use stalker_game_xlat::game_state;
    use stalker_game_xlat::item_type::{self, ItemType};

    let mut dump = Dump::new();
    let state = game_state::GameState::new();

    for item in item_type::ALL {
        let name = item.java_name();
        dump.int(
            &format!("weightTenths.{name}"),
            game_state::item_weight_tenths(Some(item)) as i32,
        );
        dump.int(
            &format!("price.{name}"),
            game_state::item_price(Some(item)) as i32,
        );
    }

    // The raw-ID boundary, including the ends of the reviewed range.
    for raw in [99i16, 100, 101, 113, 126, 127, -1] {
        dump.int(
            &format!("weightTenthsRaw[{raw}]"),
            game_state::item_weight_tenths_raw(raw) as i32,
        );
        dump.int(
            &format!("priceRaw[{raw}]"),
            game_state::item_price_raw(raw) as i32,
        );
    }

    for (name, stats) in [
        ("leatherJacketStats", game_state::LEATHER_JACKET_STATS),
        (
            "chainArmorJacketStats",
            game_state::CHAIN_ARMOR_JACKET_STATS,
        ),
        (
            "mercenaryOverallsStats",
            game_state::MERCENARY_OVERALLS_STATS,
        ),
        ("sevaFlakJacketStats", game_state::SEVA_FLAK_JACKET_STATS),
        ("stalkerOverallsStats", game_state::STALKER_OVERALLS_STATS),
        ("ecologistSsp99Stats", game_state::ECOLOGIST_SSP_99_STATS),
    ] {
        dump.int(
            &format!("armor.{name}.bullet"),
            stats.bullet_defense_percent() as i32,
        );
        dump.int(
            &format!("armor.{name}.radiation"),
            stats.radiation_defense_percent() as i32,
        );
        dump.int(
            &format!("armor.{name}.anomaly"),
            stats.anomaly_defense_percent() as i32,
        );
        dump.int(&format!("armor.{name}.price"), stats.price() as i32);
    }

    // Every generated field, so a wrong initial value fails here.
    dump_game_state(&mut dump, &state);
    let _ = ItemType::FieldFirstAidKit;

    // The nine money pickups, through `addInventoryItem` -- money and the map
    // unlock are the two item classes that activate themselves as they land.
    //
    // The amount lives on `GameState` and the active flag and frame counter on
    // `Hud`, so all three are dumped: a reconstruction that kept them on one
    // class would still balance. This is what a hand-added `i16`
    // `money_notification_amount` on `GameState`, written instead of the
    // generated `int` one, went undetected behind.
    //
    // After the field dump above, so every key before it keeps its
    // class-initialised value.
    use stalker_game_xlat::hud::HudTimingState;
    use stalker_game_xlat::inventory;
    let mut pickups = String::new();
    for item_id in 139..=149i16 {
        let mut state = game_state::GameState::new();
        let mut timing = HudTimingState::default();
        let mut world = stalker_game_xlat::world_state::World::default();
        inventory::reset_for_new_game(&mut state, &mut timing, &mut world).unwrap();
        state.fields.money_notification_amount = -1;
        timing.money_notification_active = false;
        timing.money_notification_frame = 7;
        let balance_before = state.fields.money_balance;
        inventory::add_inventory_item(&mut state, &mut timing, &mut world, item_id).unwrap();
        pickups.push_str(&format!(
            "{item_id}={}/{}/{}/{}/{},",
            state.fields.money_notification_amount,
            state.fields.money_balance - balance_before,
            i32::from(timing.money_notification_active),
            timing.money_notification_frame,
            state.fields.inventory_item_count,
        ));
    }
    dump.raw("money.pickups", format!("\"{pickups}\""));

    // Buying and selling, the only readers of `tryApplyTradeMoneyDelta`'s
    // duplicate price table. The port derives that delta from `itemPrice`, as
    // `TradeRules` directs, so this is where the two tables are proved entry
    // for entry against retail.
    let mut trades = String::new();
    for item_id in 101..=126i16 {
        for balance in [0i16, 250, 5000] {
            let mut state = game_state::GameState::new();
            let mut timing = HudTimingState::default();
            let mut world = stalker_game_xlat::world_state::World::default();
            inventory::reset_for_new_game(&mut state, &mut timing, &mut world).unwrap();
            state.fields.money_balance = balance;
            inventory::buy_item(&mut state, &mut timing, &mut world, item_id).unwrap();
            trades.push_str(&format!(
                "buy{item_id}@{balance}={}/{}/{},",
                state.fields.money_balance,
                state.fields.inventory_item_count,
                state.fields.current_carry_weight_tenths,
            ));
            let mut state = game_state::GameState::new();
            let mut timing = HudTimingState::default();
            let mut world = stalker_game_xlat::world_state::World::default();
            inventory::reset_for_new_game(&mut state, &mut timing, &mut world).unwrap();
            state.fields.money_balance = balance;
            inventory::add_inventory_item(&mut state, &mut timing, &mut world, item_id).unwrap();
            inventory::sell_item(&mut state, &mut timing, &mut world, item_id).unwrap();
            trades.push_str(&format!(
                "sell{item_id}@{balance}={}/{}/{},",
                state.fields.money_balance,
                state.fields.inventory_item_count,
                state.fields.current_carry_weight_tenths,
            ));
        }
    }
    dump.raw("trade.buySell", format!("\"{trades}\""));

    // `upgradeAttribute`: accuracy compounds, the other two step flat, and the
    // guard stops the whole method once the counts have consumed the level.
    let mut upgrades = String::new();
    for level in 1..=4i16 {
        for attribute in 0..3i8 {
            let mut state = game_state::GameState::new();
            let mut timing = HudTimingState::default();
            let mut world = stalker_game_xlat::world_state::World::default();
            inventory::reset_for_new_game(&mut state, &mut timing, &mut world).unwrap();
            state.fields.player_level = level;
            for _ in 0..5 {
                inventory::upgrade_attribute(&mut state, attribute).unwrap();
            }
            upgrades.push_str(&format!(
                "{level}:{attribute}={}/{}/{}/{},",
                state.fields.weapon_accuracy_percent,
                state.fields.maximum_health,
                state.fields.maximum_carry_weight_tenths,
                state.fields.attribute_upgrade_counts[attribute as usize],
            ));
        }
    }
    dump.raw("trade.upgradeAttribute", format!("\"{upgrades}\""));

    Ok(dump.render("# scenario=item-rules"))
}

/// Mirrors `ParseOracle.scenarioPlatformUtil`.
///
/// Pure functions of a float, so this isolates arithmetic from parsing and from
/// wall-clock time. The probe grid deliberately straddles the three inversions
/// in the shipped sine table, where the binary search can land on either side
/// of a non-monotonic pair.
fn scenario_platform_util() -> Result<String, String> {
    use stalker_game_xlat::platform_util as util;

    let mut probes: Vec<f32> = (0..=200).map(|step| (step - 100) as f32 / 100.0).collect();
    probes.extend_from_slice(&[
        0.73, 0.73135, 0.7305, 0.732, //
        0.994968, 0.995, 0.99498, 0.9952, //
        0.997, 0.99725, 0.9971, 0.9974, //
        0.0, 1.0, -1.0, 0.5, -0.5, 0.87, 0.99999, 1.5,
    ]);

    let mut dump = Dump::new();
    for probe in probes {
        let key = probe.to_bits() as i32;
        dump.int(
            &format!("findSineIndex[{key}]"),
            util::find_sine_index(probe),
        );
        dump.raw(
            &format!("inverseSineDegrees[{key}]"),
            (util::inverse_sine_degrees(probe).to_bits() as i32).to_string(),
        );
        dump.raw(
            &format!("acosDegrees[{key}]"),
            (util::acos_degrees(probe).to_bits() as i64).to_string(),
        );
    }

    // Java renders `float[]` as `[a, b, c]` with `Arrays.toString`; matching
    // that formatting exactly is part of matching the key.
    let segments: [[f32; 4]; 3] = [
        [0.0, 0.0, 3.0, 4.0],
        [1.5, -2.25, -7.75, 11.125],
        [0.0, 0.0, 0.0, 0.0],
    ];
    for segment in segments {
        let rendered = segment
            .iter()
            .map(|value| format_java_float(*value))
            .collect::<Vec<_>>()
            .join(", ");
        dump.raw(
            &format!("distance2D[{rendered}]"),
            (util::distance_2d(segment[0], segment[1], segment[2], segment[3]).to_bits() as i32)
                .to_string(),
        );
    }
    dump.raw(
        "distance3D",
        (util::distance_3d(0.0, 0.0, 0.0, 2.0, 3.0, 6.0).to_bits() as i32).to_string(),
    );

    for value in [0i32, 1, -1, 7, -7, i32::MIN, i32::MAX] {
        dump.int(&format!("signum[{value}]"), util::signum(value));
        dump.int(&format!("absInt[{value}]"), util::abs_int(value));
    }

    Ok(dump.render("# scenario=platform-util"))
}

/// Renders a float the way `java.lang.Float.toString` does for the values used
/// as dump keys: an integral value keeps one decimal place.
fn format_java_float(value: f32) -> String {
    if value == value.trunc() && value.abs() < 1e7 {
        format!("{value:.1}")
    } else {
        format!("{value}")
    }
}

fn nested_bytes(slots: &[Option<Vec<i8>>; 2]) -> String {
    let mut out = String::from("2:");
    for (index, slot) in slots.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push('[');
        match slot {
            None => out.push_str("null"),
            Some(values) => {
                out.push_str(&values.len().to_string());
                out.push(':');
                for (position, value) in values.iter().enumerate() {
                    if position > 0 {
                        out.push(',');
                    }
                    out.push_str(&value.to_string());
                }
            }
        }
        out.push(']');
    }
    out
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().collect();
    let scenario = arguments
        .get(1)
        .cloned()
        .unwrap_or_else(|| "data-pack".into());
    let archive = match arguments.get(2) {
        Some(path) => PathBuf::from(path),
        None => {
            eprintln!("usage: stalker-parse-oracle <scenario> <archive.jar>");
            return ExitCode::from(2);
        }
    };

    let rendered = match scenario.as_str() {
        "audio-manager" => scenario_audio_manager(&archive),
        "data-pack" => scenario_data_pack(&archive),
        "platform-util" => scenario_platform_util(),
        "item-rules" => scenario_item_rules(),
        "text-layout" => scenario_text_layout(&archive),
        "level-parse" => scenario_level_parse(&archive),
        "save-round-trip" => scenario_save_round_trip(),
        "text-render" => scenario_text_render(&archive),
        "new-game" => scenario_new_game(),
        "combat-rolls" => scenario_combat_rolls(),
        "dialogue-advance" => scenario_dialogue_advance(),
        "world-camera" => scenario_world_camera(),
        "main-menu-render" => scenario_main_menu_render(&archive),
        "hud-render" => scenario_hud_render(&archive),
        "screen-routing" => scenario_screen_routing(),
        "screen-router" => scenario_screen_router(&archive),
        "debug-screen" => scenario_debug_screen(),
        "framed-render" => scenario_framed_render(&archive),
        "frame-trace" => scenario_frame_trace(),
        "gameplay-input" => scenario_gameplay_input(),
        "progression" => scenario_progression(),
        "world-mode" => scenario_world_mode(),
        "level-load" => scenario_level_load(&archive),
        "ending-cutscene" => scenario_ending_cutscene(&archive),
        "enemy-combat-frames" => scenario_enemy_combat_frames(&archive),
        "text-wrap" => scenario_text_wrap(&archive),
        "dialogue-render" => scenario_dialogue_render(&archive),
        "screen-state" => scenario_screen_state(&archive),
        "packed-png" => scenario_packed_png(&archive),
        "world-updates" => scenario_world_updates(),
        "game-level-parse" => scenario_game_level_parse(&archive),
        other => Err(format!("unknown scenario: {other}")),
    };

    match rendered {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
