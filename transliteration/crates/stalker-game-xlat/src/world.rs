//! Transliterated from `java/src/main/java/defpackage/World.java`
//! (original `ah.class` in `Stalker_ru_nokn70.jar`).
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
//!
//! Only the level and object-registry parsers are ported so far. The rest of
//! `World` is the JSR-184 scene graph and needs `stalker-me::m3g`.

use stalker_jvm::math::{iadd, isub};
use stalker_jvm::{
    java_array_2d_mut, java_array_3d_mut, java_array_3d_ref, java_array_len, java_array_mut,
    java_array_ref, DataInputStream, JavaError, JavaResult,
};

use crate::{level_limits as limits, world_state::World};

/// `readLengthPrefixedString(DataInputStream)`.
///
/// The length is a **signed** byte and each character is a signed byte widened
/// to a UTF-16 code unit, so a byte above 127 becomes a code point in the
/// 0xFF80..0xFFFF range rather than Latin-1. Corpus paths are ASCII, so this
/// never fires, but the widening is preserved rather than normalised.
fn read_length_prefixed_string(input: &mut DataInputStream<'_>) -> JavaResult<Option<String>> {
    let decoded = (|| -> JavaResult<String> {
        let length = input.read_byte()?;
        let mut chars = String::with_capacity(java_array_len(length as i32)?);
        let mut index = 0i32;
        while index < length as i32 {
            let raw = input.read_byte()?;
            chars.push(char::from_u32(raw as u16 as u32).unwrap_or('\u{fffd}'));
            index = iadd(index, 1);
        }
        Ok(chars)
    })();
    match decoded {
        Ok(chars) => Ok(Some(chars)),
        // The Java helper catches only IOException, prints it, returns null,
        // and lets the registry parser continue with the following field.
        Err(JavaError::Io(message)) => {
            eprintln!("World.readLengthPrefixedString: {message}");
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

/// `loadObjectRegistry()`.
///
/// Wrapped in `catch (Exception)` in the original, so a truncated registry
/// leaves the entries parsed so far in place and `objectsLoaded` false.
pub fn load_object_registry(world: &mut World, data: &[u8]) {
    if world.objects_loaded {
        return;
    }
    if let Err(error) = load_object_registry_inner(world, data) {
        eprintln!("World.loadObjectRegistry: {error}");
    }
}

fn load_object_registry_inner(world: &mut World, data: &[u8]) -> JavaResult<()> {
    let mut input = DataInputStream::new(data);
    // `openPackedPngStream` then `skip(2)`: the first two bytes are the packed
    // container's length prefix, not registry data.
    input.skip(2)?;
    let entry_count = input.read_byte()? as i32;
    let mut entry = 0i32;
    while entry < entry_count {
        *java_array_mut(&mut world.object_types, entry)? = input.read_byte()?;
        *java_array_mut(&mut world.object_subtypes, entry)? = input.read_byte()?;
        *java_array_mut(&mut world.object_model_paths, entry)? =
            read_length_prefixed_string(&mut input)?;
        *java_array_mut(&mut world.object_texture_paths, entry)? =
            read_length_prefixed_string(&mut input)?;
        if *java_array_ref(&world.object_types, entry)?
            == crate::world_runtime::ObjectRegistryType::Character.serialized_code()
        {
            *java_array_mut(&mut world.character_attachment_node_ids, entry)? =
                input.read_byte()?;
            *java_array_mut(&mut world.character_initial_animation_time_units, entry)? =
                input.read_byte()?;
        } else {
            *java_array_mut(&mut world.object_render_modes, entry)? = input.read_byte()?;
            *java_array_mut(&mut world.object_flags, entry)? = input.read_byte()?;
        }
        *java_array_mut(&mut world.object_scales, entry)? =
            input.read_int()? as f32 / limits::FIXED_POINT_SCALE;
        entry = iadd(entry, 1);
    }
    world.objects_loaded = true;
    // input.close() -- the classpath stream is in-memory and close has no
    // state, but Java performs it only after publishing `objectsLoaded`.
    Ok(())
}

/// `parseLevel(int)`.
///
/// Wrapped in `catch (Exception)` in the original, so a truncated level leaves
/// whatever was parsed in place and skips normalisation.
pub fn parse_level(level: &mut World, data: &[u8]) {
    if let Err(error) = parse_level_inner(level, data) {
        eprintln!("World.parseLevel: {error}");
    }
}

fn parse_level_inner(level: &mut World, data: &[u8]) -> JavaResult<()> {
    let mut input = DataInputStream::new(data);
    input.skip(2)?;
    input.read_byte()?;

    // Both indices are stored one-based and decremented on read.
    level.current_sublevel_id = isub(input.read_byte()? as i32, 1) as i8;
    level.current_connection_index = isub(input.read_byte()? as i32, 1) as i8;
    level.sublevel_count = input.read_byte()?;

    let mut sublevel_id = 0i32;
    while sublevel_id < level.sublevel_count as i32 {
        let mut header_column = 0i32;
        while header_column < limits::SECTION_HEADER_FIELDS as i32 {
            let target = java_array_2d_mut(&mut level.section_headers, sublevel_id, header_column)?;
            *target = if header_column == limits::SECTION_HEADER_BYTE_FIELD as i32 {
                input.read_byte()? as f32
            } else if header_column >= limits::SECTION_HEADER_RAW_INT_FIRST as i32 {
                input.read_int()? as f32
            } else {
                input.read_int()? as f32 / limits::FIXED_POINT_SCALE
            };
            header_column = iadd(header_column, 1);
        }

        *java_array_mut(&mut level.viewpoint_count_by_sublevel, sublevel_id)? =
            input.read_byte()?;
        let viewpoint_count =
            *java_array_ref(&level.viewpoint_count_by_sublevel, sublevel_id)? as i32;
        let mut viewpoint_index = 0i32;
        while viewpoint_index < viewpoint_count {
            let mut viewpoint_column = 0i8;
            while viewpoint_column < limits::VIEWPOINT_RECORD_FIELDS as i8 {
                let target = java_array_3d_mut(
                    &mut level.viewpoint_records,
                    sublevel_id,
                    viewpoint_index,
                    viewpoint_column as i32,
                )?;
                *target = if viewpoint_column < limits::VIEWPOINT_POSITION_FIELDS as i8 {
                    input.read_int()? as f32 / limits::FIXED_POINT_SCALE
                } else if viewpoint_column == limits::VIEWPOINT_UNSIGNED_FIRST as i8
                    || viewpoint_column == limits::VIEWPOINT_UNSIGNED_LAST as i8
                {
                    input.read_unsigned_byte()? as f32
                } else {
                    input.read_byte()? as f32
                };
                viewpoint_column = iadd(viewpoint_column as i32, 1) as i8;
            }
            if *java_array_3d_ref(
                &level.viewpoint_records,
                sublevel_id,
                viewpoint_index,
                limits::VIEWPOINT_REQUIRED_ITEM_FLAG as i32,
            )? != 0.0
            {
                let target = java_array_2d_mut(
                    &mut level.viewpoint_required_item_ids,
                    sublevel_id,
                    viewpoint_index,
                )?;
                *target = input.read_unsigned_byte()? as i16;
            }
            viewpoint_index = iadd(viewpoint_index, 1);
        }

        *java_array_mut(&mut level.transition_path_count_by_sublevel, sublevel_id)? =
            input.read_byte()?;
        let path_count =
            *java_array_ref(&level.transition_path_count_by_sublevel, sublevel_id)? as i32;
        let mut path_index = 0i8;
        while (path_index as i32) < path_count {
            let target = java_array_3d_mut(
                &mut level.transition_path_records,
                sublevel_id,
                path_index as i32,
                0,
            )?;
            let first = input.read_byte()? as i32;
            let second = input.read_byte()? as i32;
            *target = iadd(first, second) as f32;
            let mut path_column = 1i8;
            while path_column < limits::TRANSITION_PATH_RECORD_FIELDS as i8 {
                let target = java_array_3d_mut(
                    &mut level.transition_path_records,
                    sublevel_id,
                    path_index as i32,
                    path_column as i32,
                )?;
                *target = if path_column < limits::TRANSITION_PATH_FIXED_POINT_END as i8 {
                    input.read_int()? as f32 / limits::FIXED_POINT_SCALE
                } else {
                    input.read_byte()? as f32
                };
                path_column = iadd(path_column as i32, 1) as i8;
            }
            path_index = iadd(path_index as i32, 1) as i8;
        }

        *java_array_mut(&mut level.scenery_count_by_sublevel, sublevel_id)? = input.read_byte()?;
        let scenery_count = *java_array_ref(&level.scenery_count_by_sublevel, sublevel_id)? as i32;
        let mut scenery_index = 0i32;
        while scenery_index < scenery_count {
            let mut scenery_column = 0i32;
            while scenery_column < limits::SCENERY_RECORD_FIELDS as i32 {
                let target = java_array_3d_mut(
                    &mut level.scenery_instance_records,
                    sublevel_id,
                    scenery_index,
                    scenery_column,
                )?;
                *target = if scenery_column < limits::SCENERY_FIXED_POINT_FIELDS as i32
                    || scenery_column == limits::SCENERY_SCALE_FIELD as i32
                {
                    input.read_int()? as f32 / limits::FIXED_POINT_SCALE
                } else {
                    input.read_byte()? as f32
                };
                scenery_column = iadd(scenery_column, 1);
            }
            scenery_index = iadd(scenery_index, 1);
        }

        *java_array_mut(&mut level.light_count_by_sublevel, sublevel_id)? = input.read_byte()?;
        let light_count = *java_array_ref(&level.light_count_by_sublevel, sublevel_id)? as i32;
        let mut light_index = 0i32;
        while light_index < light_count {
            let mut light_column = 0i32;
            while light_column < limits::LIGHT_RECORD_FIELDS as i32 {
                let target = java_array_3d_mut(
                    &mut level.light_instance_records,
                    sublevel_id,
                    light_index,
                    light_column,
                )?;
                *target = if light_column < limits::LIGHT_FIXED_POINT_FIELDS as i32 {
                    input.read_int()? as f32 / limits::FIXED_POINT_SCALE
                } else {
                    input.read_byte()? as f32
                };
                light_column = iadd(light_column, 1);
            }
            light_index = iadd(light_index, 1);
        }

        *java_array_mut(&mut level.oriented_prop_count_by_sublevel, sublevel_id)? =
            input.read_byte()?;
        let prop_count =
            *java_array_ref(&level.oriented_prop_count_by_sublevel, sublevel_id)? as i32;
        let mut prop_index = 0i32;
        while prop_index < prop_count {
            let mut prop_column = 0i32;
            while prop_column < limits::ORIENTED_PROP_RECORD_FIELDS as i32 {
                let target = java_array_3d_mut(
                    &mut level.oriented_prop_records,
                    sublevel_id,
                    prop_index,
                    prop_column,
                )?;
                *target = if prop_column == limits::ORIENTED_PROP_OBJECT_ID_FIELD as i32 {
                    input.read_byte()? as f32
                } else {
                    input.read_int()? as f32 / limits::FIXED_POINT_SCALE
                };
                prop_column = iadd(prop_column, 1);
            }
            prop_index = iadd(prop_index, 1);
        }

        *java_array_mut(&mut level.interactive_count_by_sublevel, sublevel_id)? =
            input.read_byte()?;
        let interactive_count =
            *java_array_ref(&level.interactive_count_by_sublevel, sublevel_id)? as i32;
        let mut interactive_index = 0i32;
        while interactive_index < interactive_count {
            let mut interactive_column = 0i32;
            while interactive_column < limits::INTERACTIVE_RECORD_FIELDS as i32 {
                let target = java_array_3d_mut(
                    &mut level.interactive_records,
                    sublevel_id,
                    interactive_index,
                    interactive_column,
                )?;
                *target = if interactive_column < limits::INTERACTIVE_FIXED_POINT_FIELDS as i32 {
                    input.read_int()? as f32 / limits::FIXED_POINT_SCALE
                } else {
                    input.read_unsigned_byte()? as f32
                };
                interactive_column = iadd(interactive_column, 1);
            }
            interactive_index = iadd(interactive_index, 1);
        }

        *java_array_mut(&mut level.enemy_count_by_sublevel, sublevel_id)? = input.read_byte()?;
        let enemy_count = *java_array_ref(&level.enemy_count_by_sublevel, sublevel_id)? as i32;
        let mut enemy_index = 0i8;
        while (enemy_index as i32) < enemy_count {
            let mut enemy_column = 0i32;
            while enemy_column < limits::ENEMY_SPAWN_RECORD_FIELDS as i32 {
                let target = java_array_3d_mut(
                    &mut level.enemy_spawn_records,
                    sublevel_id,
                    enemy_index as i32,
                    enemy_column,
                )?;
                *target = if enemy_column < limits::ENEMY_FIXED_POINT_FIELDS as i32 {
                    input.read_int()? as f32 / limits::FIXED_POINT_SCALE
                } else {
                    input.read_byte()? as f32
                };
                enemy_column = iadd(enemy_column, 1);
            }
            enemy_index = iadd(enemy_index as i32, 1) as i8;
        }

        *java_array_mut(&mut level.clear_reward_count_by_sublevel, sublevel_id)? =
            input.read_byte()?;
        let reward_count =
            *java_array_ref(&level.clear_reward_count_by_sublevel, sublevel_id)? as i32;
        let mut reward_index = 0i8;
        while (reward_index as i32) < reward_count {
            let target = java_array_2d_mut(
                &mut level.sublevel_clear_reward_item_ids,
                sublevel_id,
                reward_index as i32,
            )?;
            *target = input.read_unsigned_byte()? as i16;
            reward_index = iadd(reward_index as i32, 1) as i8;
        }

        if input.read_byte()? != 0 {
            let target = java_array_mut(
                &mut level.section_link_target_or_radiation_class,
                sublevel_id,
            )?;
            *target = input.read_unsigned_byte()? as i8;
            let target = java_array_mut(&mut level.section_link_kind, sublevel_id)?;
            *target = input.read_byte()?;
        } else {
            *java_array_mut(
                &mut level.section_link_target_or_radiation_class,
                sublevel_id,
            )? = -1;
        }
        sublevel_id = iadd(sublevel_id, 1);
    }

    // input.close() -- state-free for the in-memory resource stream, and
    // ordered before both derived-state passes in the Java body.
    normalize_level_coordinates(level)?;
    derive_viewpoint_destinations(level)?;
    Ok(())
}

/// `deriveViewpointDestinations()`.
fn derive_viewpoint_destinations(level: &mut World) -> JavaResult<()> {
    let mut sublevel_id = 0i32;
    while sublevel_id < level.sublevel_count as i32 {
        let viewpoint_count =
            *java_array_ref(&level.viewpoint_count_by_sublevel, sublevel_id)? as i32;
        let mut viewpoint_index = 0i32;
        while viewpoint_index < viewpoint_count {
            let destination = java_array_3d_mut(
                &mut level.viewpoint_destinations,
                sublevel_id,
                viewpoint_index,
                0,
            )?;
            *destination = *java_array_3d_ref(
                &level.viewpoint_records,
                sublevel_id,
                viewpoint_index,
                limits::level_record::VIEWPOINT_DESTINATION_SECTION as i32,
            )? as i8;
            let destination = java_array_3d_mut(
                &mut level.viewpoint_destinations,
                sublevel_id,
                viewpoint_index,
                1,
            )?;
            *destination = *java_array_3d_ref(
                &level.viewpoint_records,
                sublevel_id,
                viewpoint_index,
                limits::level_record::VIEWPOINT_DESTINATION_VIEWPOINT as i32,
            )? as i8;
            viewpoint_index = iadd(viewpoint_index, 1);
        }
        sublevel_id = iadd(sublevel_id, 1);
    }
    Ok(())
}

/// `normalizeLevelCoordinates()` -- negates Z so the stored right-handed data
/// matches the runtime basis.
///
/// The enemy loop negates three columns, not one: Z, the scenery-scale column
/// (5) and the light-yaw column (3), because the 15-column enemy record reuses
/// those slots for its own fields.
fn normalize_level_coordinates(level: &mut World) -> JavaResult<()> {
    let mut sublevel_id = 0i32;
    while sublevel_id < level.sublevel_count as i32 {
        let value = java_array_2d_mut(&mut level.section_headers, sublevel_id, 2)?;
        *value *= -1.0;

        negate_record_column(
            &mut level.scenery_instance_records,
            sublevel_id,
            *java_array_ref(&level.scenery_count_by_sublevel, sublevel_id)? as i32,
            2,
        )?;
        let enemy_count = *java_array_ref(&level.enemy_count_by_sublevel, sublevel_id)? as i32;
        let mut enemy_index = 0i32;
        while enemy_index < enemy_count {
            let value =
                java_array_3d_mut(&mut level.enemy_spawn_records, sublevel_id, enemy_index, 1)?;
            *value *= -1.0;
            let value = java_array_3d_mut(
                &mut level.enemy_spawn_records,
                sublevel_id,
                enemy_index,
                limits::level_record::SCENERY_SCALE as i32,
            )?;
            *value *= -1.0;
            let value = java_array_3d_mut(
                &mut level.enemy_spawn_records,
                sublevel_id,
                enemy_index,
                limits::level_record::LIGHT_YAW as i32,
            )?;
            *value *= -1.0;
            enemy_index = iadd(enemy_index, 1);
        }
        negate_record_column(
            &mut level.oriented_prop_records,
            sublevel_id,
            *java_array_ref(&level.oriented_prop_count_by_sublevel, sublevel_id)? as i32,
            2,
        )?;
        negate_record_column(
            &mut level.viewpoint_records,
            sublevel_id,
            *java_array_ref(&level.viewpoint_count_by_sublevel, sublevel_id)? as i32,
            2,
        )?;
        negate_record_column(
            &mut level.interactive_records,
            sublevel_id,
            *java_array_ref(&level.interactive_count_by_sublevel, sublevel_id)? as i32,
            2,
        )?;
        negate_record_column(
            &mut level.transition_path_records,
            sublevel_id,
            *java_array_ref(&level.transition_path_count_by_sublevel, sublevel_id)? as i32,
            2,
        )?;
        negate_record_column(
            &mut level.light_instance_records,
            sublevel_id,
            *java_array_ref(&level.light_count_by_sublevel, sublevel_id)? as i32,
            2,
        )?;
        sublevel_id = iadd(sublevel_id, 1);
    }
    Ok(())
}

fn negate_record_column(
    records: &mut [Vec<Vec<f32>>],
    sublevel_id: i32,
    count: i32,
    column: i32,
) -> JavaResult<()> {
    let mut record_index = 0i32;
    while record_index < count {
        let value = java_array_3d_mut(records, sublevel_id, record_index, column)?;
        *value *= -1.0;
        record_index = iadd(record_index, 1);
    }
    Ok(())
}
