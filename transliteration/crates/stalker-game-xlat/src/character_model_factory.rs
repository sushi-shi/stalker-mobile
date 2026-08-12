//! Transliterated from
//! `java/src/main/java/defpackage/CharacterModelFactory.java`
//! (original `z.class` in `Stalker_ru_nokn70.jar`).
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
//!
//! Builds every human figure in the game out of one `pers.m3g` template: the
//! twelve body-part meshes are duplicated into enemy group 0 once, the four
//! target anchors and the muzzle-flash light follow, and every other enemy
//! slot and every interactive character is a duplicate of that group.

use crate::world_runtime::Runtime;
use crate::world_state::World;
use stalker_jvm::math::{i2b, iadd, imul, isub};
use stalker_jvm::{java_array_get, java_array_mut, java_array_ref, JavaError, JavaResult};
use stalker_me::m3g::resources::blending;
use stalker_me::m3g::{NodeId, NodeKind};

/// `CharacterNodeId`'s `pers.m3g` user IDs.
pub mod character_node_id {
    pub const BODY_PART_FIRST: i32 = 1;
    pub const BODY_PART_LAST: i32 = 12;
    pub const BODY_PART_COUNT: i32 = 12;
    pub const ENEMY_WEAPON_FIRST: i32 = 22;
    pub const ENEMY_WEAPON_LAST: i32 = 24;
    pub const PLAYER_ATTACHMENT_MESH: i32 = 25;
    pub const TARGET_ANCHOR_FIRST: i32 = 30;
    pub const TARGET_ANCHOR_SECOND: i32 = 31;
    pub const TARGET_ANCHOR_END: i32 = 34;
    pub const MUZZLE_FLASH_LIGHT: i32 = 50;
}

/// `EnemyVariant`'s faction boundaries.
pub mod enemy_variant {
    pub const BANDIT_TIER_0: i8 = 0;
    pub const BANDIT_TIER_1: i8 = 1;
    pub const BANDIT_TIER_2: i8 = 2;
    pub const BANDIT_TIER_3: i8 = 3;
    pub const KILLER_TIER_1: i8 = 4;
    pub const KILLER_TIER_2: i8 = 5;
    pub const KILLER_TIER_3: i8 = 6;
    pub const STALKER_TIER_1: i8 = 7;
    pub const STALKER_TIER_2: i8 = 8;
    pub const STALKER_TIER_3: i8 = 9;
    pub const SOLDIER_TIER_1: i8 = 10;
    pub const SOLDIER_TIER_2: i8 = 11;
    pub const SOLDIER_TIER_3: i8 = 12;
    pub const BANDIT_FIRST: i8 = 0;
    pub const KILLER_FIRST: i8 = 4;
    pub const STALKER_FIRST: i8 = 7;
    pub const SOLDIER_FIRST: i8 = 10;
    pub const COUNT: i8 = 13;
}

/// `CharacterModelFactory`'s static fields.
///
/// `scratchMesh` and `scratchLight` are write-only holding slots: every use
/// assigns, reads once, and clears. They are kept because the clears are
/// interleaved with `System.gc()` and the field order is part of the recovered
/// shape.
#[derive(Debug, Clone, PartialEq)]
pub struct CharacterModelFactoryState {
    pub scratch_mesh: Option<NodeId>,
    pub scratch_light: Option<NodeId>,
    /// 0=unarmed, 1=AK74, 2=Groza, 3=L85; consumed by enemy attack logic.
    pub enemy_weapon_type_by_slot: Vec<i8>,
    /// Raw character body/weapon variant ID (0..12) for each enemy slot.
    pub enemy_variant_id_by_slot: Vec<i8>,
}

impl Default for CharacterModelFactoryState {
    fn default() -> Self {
        Self {
            scratch_mesh: None,
            scratch_light: None,
            enemy_weapon_type_by_slot: vec![0; crate::level_limits::MAX_ENEMIES_PER_SECTION],
            enemy_variant_id_by_slot: vec![0; crate::level_limits::MAX_ENEMIES_PER_SECTION],
        }
    }
}

/// `loadEnemyCharacterModel(byte, byte)`.
///
/// **Slot 0 is special.** The first call builds group 0 from the template and
/// leaves `enemyModelGroups[slotIndex]` untouched -- so calling this with a
/// non-zero slot before group 0 exists dereferences null. `loadLocation`
/// guarantees the ordering by seeding slot 0 with variant 1 before any section
/// is instantiated.
pub fn load_enemy_character_model(
    runtime: &mut Runtime<'_>,
    world: &mut World,
    variant_id: i8,
    slot_index: i8,
) -> JavaResult<()> {
    if world.character_template_world.is_none() {
        // catch (IOException failure) { failure.printStackTrace(); }
        match runtime.loader_load(&mut world.scene, "/pers.m3g") {
            Ok(objects) => {
                for object in objects {
                    if let Some(found) = object.as_world() {
                        world.character_template_world = Some(found);
                    }
                }
            }
            Err(error @ JavaError::Io(_)) => runtime
                .log
                .push(format!("CharacterModelFactory.load: {error:?}")),
            Err(error) => return Err(error),
        }
    }
    *java_array_mut(
        &mut runtime.characters.enemy_variant_id_by_slot,
        slot_index as i32,
    )? = variant_id;
    if java_array_ref(&world.enemy_model_groups, slot_index as i32)?.is_some() {
        attach_enemy_weapon_model(runtime, world, variant_id, slot_index)?;
        apply_enemy_body_texture(runtime, world, variant_id, slot_index)?;
        return Ok(());
    }
    if world.enemy_model_groups[0].is_none() {
        let group = world.scene.create(NodeKind::Group);
        world.enemy_model_groups[0] = Some(group);
        let template = world
            .character_template_world
            .ok_or(JavaError::NullPointer)?;
        let mut scan4: i8 = 0;
        loop {
            let body_part_index = scan4;
            if body_part_index as i32 >= character_node_id::BODY_PART_COUNT {
                break;
            }
            let candidate = world
                .scene
                .find(template, iadd(body_part_index as i32, 1) as u32);
            if let Some(candidate) = candidate {
                if world.scene.get(candidate).kind != NodeKind::Mesh {
                    return Err(JavaError::ClassCast);
                }
            }
            runtime.characters.scratch_mesh = candidate;
            let found = runtime
                .characters
                .scratch_mesh
                .ok_or(JavaError::NullPointer)?;
            let duplicate = world.scene.duplicate(found);
            world.scene.add_child(group, duplicate);
            runtime.characters.scratch_mesh = None;
            // System.gc()
            scan4 = i2b(iadd(body_part_index as i32, 1));
        }
        let mut scan6: i8 = i2b(character_node_id::TARGET_ANCHOR_FIRST);
        loop {
            let anchor_mesh_id = scan6;
            if anchor_mesh_id as i32 >= character_node_id::TARGET_ANCHOR_END {
                break;
            }
            let candidate = world.scene.find(template, anchor_mesh_id as u32);
            if let Some(candidate) = candidate {
                if world.scene.get(candidate).kind != NodeKind::Mesh {
                    return Err(JavaError::ClassCast);
                }
            }
            runtime.characters.scratch_mesh = candidate;
            let found = runtime
                .characters
                .scratch_mesh
                .ok_or(JavaError::NullPointer)?;
            let mesh_duplicate = world.scene.duplicate(found);
            world.scene.set_rendering_enable(mesh_duplicate, false);
            world.scene.add_child(group, mesh_duplicate);
            runtime.characters.scratch_mesh = None;
            // System.gc()
            scan6 = i2b(iadd(anchor_mesh_id as i32, 1));
        }
        let candidate = world
            .scene
            .find(template, character_node_id::MUZZLE_FLASH_LIGHT as u32);
        if let Some(candidate) = candidate {
            if world.scene.get(candidate).kind != NodeKind::Light {
                return Err(JavaError::ClassCast);
            }
        }
        runtime.characters.scratch_light = candidate;
        let found_light = runtime
            .characters
            .scratch_light
            .ok_or(JavaError::NullPointer)?;
        let light_duplicate = world.scene.duplicate(found_light);
        world.scene.set_rendering_enable(light_duplicate, false);
        world.scene.add_child(group, light_duplicate);
        runtime.characters.scratch_light = None;
        // System.gc()
    } else {
        // Java checks the assignment's array reference and signed index before
        // evaluating the duplicate on its right-hand side.
        java_array_ref(&world.enemy_model_groups, slot_index as i32)?;
        let template_group = world.enemy_model_groups[0].ok_or(JavaError::NullPointer)?;
        let duplicate = world.scene.duplicate(template_group);
        *java_array_mut(&mut world.enemy_model_groups, slot_index as i32)? = Some(duplicate);
    }
    let slot_group = java_array_get(&world.enemy_model_groups, slot_index as i32)?
        .ok_or(JavaError::NullPointer)?;
    world.scene.set_rendering_enable(slot_group, false);
    let scene_world = world.scene_world.ok_or(JavaError::NullPointer)?;
    let slot_group = java_array_get(&world.enemy_model_groups, slot_index as i32)?
        .ok_or(JavaError::NullPointer)?;
    world.scene.add_child(scene_world, slot_group);
    attach_enemy_weapon_model(runtime, world, variant_id, slot_index)?;
    apply_enemy_body_texture(runtime, world, variant_id, slot_index)?;
    Ok(())
}

/// `attachEnemyWeaponModel(byte, byte)`.
///
/// The five bands map a variant to a weapon mesh and to a weapon *type*, and
/// they do not agree on their boundaries: the fourth arm's condition is
/// `variantId < STALKER_FIRST || variantId >= SOLDIER_FIRST`, so it catches the
/// soldiers while the fifth catches the stalkers. Written as-is.
// The band conditions are written as the recovered Java writes them. A
// `Range::contains` rewrite reads better but hides that the fourth arm's
// bounds are *not* a range -- it is `< STALKER_FIRST || >= SOLDIER_FIRST` --
// and that asymmetry is the behaviour under test.
#[allow(clippy::manual_range_contains)]
fn attach_enemy_weapon_model(
    runtime: &mut Runtime<'_>,
    world: &mut World,
    variant_id: i8,
    slot_index: i8,
) -> JavaResult<()> {
    let weapon_mesh_id: i8;
    if variant_id == 0 {
        weapon_mesh_id = i2b(character_node_id::ENEMY_WEAPON_FIRST);
        *java_array_mut(
            &mut runtime.characters.enemy_weapon_type_by_slot,
            slot_index as i32,
        )? = i2b(isub(variant_id as i32, 0));
    } else if variant_id > 0 && variant_id < enemy_variant::KILLER_FIRST {
        weapon_mesh_id = i2b(iadd(variant_id as i32, 21));
        *java_array_mut(
            &mut runtime.characters.enemy_weapon_type_by_slot,
            slot_index as i32,
        )? = i2b(isub(variant_id as i32, 0));
    } else if variant_id >= enemy_variant::KILLER_FIRST && variant_id < enemy_variant::STALKER_FIRST
    {
        weapon_mesh_id = i2b(iadd(variant_id as i32, 18));
        *java_array_mut(
            &mut runtime.characters.enemy_weapon_type_by_slot,
            slot_index as i32,
        )? = i2b(isub(variant_id as i32, 3));
    } else if variant_id < enemy_variant::STALKER_FIRST
        || variant_id >= enemy_variant::SOLDIER_FIRST
    {
        weapon_mesh_id = i2b(iadd(variant_id as i32, 12));
        *java_array_mut(
            &mut runtime.characters.enemy_weapon_type_by_slot,
            slot_index as i32,
        )? = i2b(isub(variant_id as i32, 9));
    } else {
        weapon_mesh_id = i2b(iadd(variant_id as i32, 15));
        *java_array_mut(
            &mut runtime.characters.enemy_weapon_type_by_slot,
            slot_index as i32,
        )? = i2b(isub(variant_id as i32, 6));
    }
    let template = world
        .character_template_world
        .ok_or(JavaError::NullPointer)?;
    let candidate = world.scene.find(template, weapon_mesh_id as u32);
    if let Some(candidate) = candidate {
        if world.scene.get(candidate).kind != NodeKind::Mesh {
            return Err(JavaError::ClassCast);
        }
    }
    runtime.characters.scratch_mesh = candidate;
    // Java evaluates the Group receiver before the duplicate argument.
    let slot_group = java_array_get(&world.enemy_model_groups, slot_index as i32)?
        .ok_or(JavaError::NullPointer)?;
    let found = runtime
        .characters
        .scratch_mesh
        .ok_or(JavaError::NullPointer)?;
    let duplicate = world.scene.duplicate(found);
    world.scene.add_child(slot_group, duplicate);
    runtime.characters.scratch_mesh = None;
    Ok(())
}

/// `applyEnemyBodyTexture(byte, byte)`.
///
/// One `Appearance` is built and then shared by all twelve body meshes of the
/// slot, so the copy's own per-mesh appearances are discarded wholesale.
#[allow(clippy::manual_range_contains)]
fn apply_enemy_body_texture(
    runtime: &mut Runtime<'_>,
    world: &mut World,
    variant_id: i8,
    slot_index: i8,
) -> JavaResult<()> {
    let compositing_mode = world.scene.create_compositing_mode();
    let texture_name = if variant_id >= enemy_variant::BANDIT_FIRST
        && variant_id < enemy_variant::KILLER_FIRST
    {
        "pbandit.png"
    } else if variant_id < enemy_variant::KILLER_FIRST || variant_id >= enemy_variant::STALKER_FIRST
    {
        if variant_id < enemy_variant::STALKER_FIRST || variant_id >= enemy_variant::SOLDIER_FIRST {
            "psoldier.png"
        } else {
            "pstalker.png"
        }
    } else {
        "pkiller.png"
    };
    let appearance = world.scene.create_appearance();
    let texture = crate::z1_mesh_loader::load_texture_2d(runtime, world, texture_name);
    world.scene.appearance_mut(appearance).textures[0] = texture;
    world.scene.compositing_mode_mut(compositing_mode).blending = blending::REPLACE;
    let material = world.scene.create_material();
    world.scene.appearance_mut(appearance).compositing_mode = Some(compositing_mode);
    world.scene.appearance_mut(appearance).material = Some(material);
    let mut scan4: i8 = 0;
    loop {
        let body_part_index = scan4;
        if body_part_index as i32 >= character_node_id::BODY_PART_COUNT {
            return Ok(());
        }
        let slot_group = java_array_get(&world.enemy_model_groups, slot_index as i32)?
            .ok_or(JavaError::NullPointer)?;
        let mesh = world
            .scene
            .find(slot_group, iadd(body_part_index as i32, 1) as u32)
            .ok_or(JavaError::NullPointer)?;
        if world.scene.get(mesh).kind != NodeKind::Mesh {
            return Err(JavaError::ClassCast);
        }
        world.scene.set_mesh_appearance(mesh, 0, Some(appearance))?;
        // System.gc()
        scan4 = i2b(iadd(body_part_index as i32, 1));
    }
}

/// `getEnemyVariantId(byte)`.
pub fn get_enemy_variant_id(state: &CharacterModelFactoryState, slot_index: i8) -> JavaResult<i8> {
    java_array_get(&state.enemy_variant_id_by_slot, slot_index as i32)
}

/// `applyInteractiveCharacterTexture(byte, byte)`.
///
/// The enemy version's faction table with the registry's own texture path
/// substituted; otherwise identical, down to the shared `Appearance`.
fn apply_interactive_character_texture(
    runtime: &mut Runtime<'_>,
    world: &mut World,
    interactive_slot: i8,
    object_id: i8,
) -> JavaResult<()> {
    let compositing_mode = world.scene.create_compositing_mode();
    let texture_name = java_array_ref(&world.object_texture_paths, object_id as i32)?
        .as_ref()
        .ok_or(JavaError::NullPointer)?
        .clone();
    let appearance = world.scene.create_appearance();
    let texture = crate::z1_mesh_loader::load_texture_2d(runtime, world, &texture_name);
    world.scene.appearance_mut(appearance).textures[0] = texture;
    world.scene.compositing_mode_mut(compositing_mode).blending = blending::REPLACE;
    let material = world.scene.create_material();
    world.scene.appearance_mut(appearance).compositing_mode = Some(compositing_mode);
    world.scene.appearance_mut(appearance).material = Some(material);
    let mut scan4: i8 = 0;
    loop {
        let body_part_index = scan4;
        if body_part_index as i32 >= character_node_id::BODY_PART_COUNT {
            return Ok(());
        }
        let group = java_array_get(&world.interactive_model_groups, interactive_slot as i32)?
            .ok_or(JavaError::NullPointer)?;
        let mesh = world
            .scene
            .find(group, iadd(body_part_index as i32, 1) as u32)
            .ok_or(JavaError::NullPointer)?;
        if world.scene.get(mesh).kind != NodeKind::Mesh {
            return Err(JavaError::ClassCast);
        }
        world.scene.set_mesh_appearance(mesh, 0, Some(appearance))?;
        // System.gc()
        scan4 = i2b(iadd(body_part_index as i32, 1));
    }
}

/// `loadInteractiveCharacterModel(byte, byte)`.
///
/// The attachment node and the initial animation time are the two `type-4`
/// registry bytes: a `pers.m3g` user ID to graft onto the figure, and a time in
/// hundredths of a second. They are not generic render flags.
pub fn load_interactive_character_model(
    runtime: &mut Runtime<'_>,
    world: &mut World,
    interactive_slot: i8,
    object_id: i8,
) -> JavaResult<()> {
    if let Some(template_group) = world.enemy_model_groups[0] {
        // Java resolves the destination array slot before duplicating group 0.
        java_array_ref(&world.interactive_model_groups, interactive_slot as i32)?;
        let duplicate = world.scene.duplicate(template_group);
        *java_array_mut(&mut world.interactive_model_groups, interactive_slot as i32)? =
            Some(duplicate);
    }
    let group = java_array_get(&world.interactive_model_groups, interactive_slot as i32)?
        .ok_or(JavaError::NullPointer)?;
    world.scene.set_rendering_enable(group, true);
    let scene_world = world.scene_world.ok_or(JavaError::NullPointer)?;
    let group = java_array_get(&world.interactive_model_groups, interactive_slot as i32)?
        .ok_or(JavaError::NullPointer)?;
    world.scene.add_child(scene_world, group);
    let attachment_node_id =
        java_array_get(&world.character_attachment_node_ids, object_id as i32)?;
    if attachment_node_id != 0 {
        let template = world
            .character_template_world
            .ok_or(JavaError::NullPointer)?;
        let candidate = world.scene.find(template, attachment_node_id as u32);
        if let Some(candidate) = candidate {
            if world.scene.get(candidate).kind != NodeKind::Mesh {
                return Err(JavaError::ClassCast);
            }
        }
        runtime.characters.scratch_mesh = candidate;
        // Java evaluates the Group receiver before scratchMesh.duplicate().
        let group = java_array_get(&world.interactive_model_groups, interactive_slot as i32)?
            .ok_or(JavaError::NullPointer)?;
        let found = runtime
            .characters
            .scratch_mesh
            .ok_or(JavaError::NullPointer)?;
        let duplicate = world.scene.duplicate(found);
        world.scene.add_child(group, duplicate);
        runtime.characters.scratch_mesh = None;
    }
    apply_interactive_character_texture(runtime, world, interactive_slot, object_id)?;
    let group = java_array_get(&world.interactive_model_groups, interactive_slot as i32)?
        .ok_or(JavaError::NullPointer)?;
    let animation_time_units = java_array_get(
        &world.character_initial_animation_time_units,
        object_id as i32,
    )?;
    let animation_time = imul(animation_time_units as i32, 100);
    world.scene.animate(group, animation_time);
    // System.gc()
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The weapon-type bands, read straight off the five arms.
    #[test]
    #[allow(clippy::manual_range_contains)]
    fn the_weapon_type_bands_do_not_share_a_boundary() {
        // Bands: 0 -> 0, 1..3 -> id, 4..6 -> id-3, 7..9 -> id-6, 10.. -> id-9.
        let expected: [i8; 13] = [0, 1, 2, 3, 1, 2, 3, 1, 2, 3, 1, 2, 3];
        for variant in 0..enemy_variant::COUNT {
            let computed = if variant == 0 {
                0
            } else if variant > 0 && variant < enemy_variant::KILLER_FIRST {
                variant
            } else if variant >= enemy_variant::KILLER_FIRST
                && variant < enemy_variant::STALKER_FIRST
            {
                variant - 3
            } else if variant < enemy_variant::STALKER_FIRST
                || variant >= enemy_variant::SOLDIER_FIRST
            {
                variant - 9
            } else {
                variant - 6
            };
            assert_eq!(computed, expected[variant as usize], "variant {variant}");
        }
    }
}
