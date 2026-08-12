//! `World`'s level-load path, transliterated from
//! `java/src/main/java/defpackage/World.java`
//! (original `ah.class` in `Stalker_ru_nokn70.jar`).
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
//!
//! This is the half of `World` that builds the JSR-184 scene:
//! `loadLocation` and everything it reaches -- `instantiateSublevelRuntime`,
//! `createRuntimeObject`, `loadCombatEffectSprites`,
//! `ensureThirdPersonPlayerModel` and the placement stages of
//! `loadSublevelRuntime`. The state it writes lives on
//! [`crate::world_state::World`]; the nodes it creates live in that struct's
//! `scene` arena.
//!
//! All seven `loadSublevelRuntime` stages run here. The fourth,
//! `initializeEnemyRuntime`, runs for real through
//! [`crate::enemy_runtime::initialize_enemy_runtime`], which is why
//! `loadSublevelRuntime` needs the platform RNG and the `GameState` damage
//! latch: the stage tail-calls `updateEnemyVisibility` and through it the
//! first `updateEnemyRuntime` roll. The seventh installs the actual camera and
//! computes all three aim-bound tables before advancing the loading counter.

use crate::character_model_factory::{
    load_enemy_character_model, load_interactive_character_model, CharacterModelFactoryState,
};
use crate::dialogue::{self, speaker};
use crate::game_state::GameState;
use crate::gameplay_input::GameplayInputEffect;
use crate::level_limits::{self as limits, level_record};
use crate::render_quality::MIN_FPS_FOR_WEAPON_RECOIL;
use crate::world_state::World;
use crate::z1_mesh_loader::{
    create_sprite, finish_texture_cache_pass, get_last_sprite_height, get_last_sprite_width,
    initialize_texture_cache, load_texture_2d, load_z1_mesh, z1_format, Z1MeshLoaderState,
};
use stalker_jvm::math::{f2i, i2b, iadd, idiv, imul, irem, isub};
use stalker_jvm::{java_array_3d_ref, java_array_mut, java_array_ref, JavaError, JavaResult};
use stalker_me::lcdui::{ImageId, ImageStore};
use stalker_me::m3g::resources::{blending, Image2dId};
use stalker_me::m3g::{light_mode, LoadedObject, NodeKind, Scene};
use stalker_platform::ResourceSource;

/// `RuntimeObjectRole`'s serialized codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeObjectRole {
    None,
    Scenery,
    OrientedProp,
    Light,
    EnemyTemplate,
    Interactive,
    Unknown,
}

impl RuntimeObjectRole {
    pub fn serialized_code(self) -> i8 {
        match self {
            Self::None => 0,
            Self::Scenery => 1,
            Self::OrientedProp => 2,
            Self::Light => 3,
            Self::EnemyTemplate => 4,
            Self::Interactive => 100,
            Self::Unknown => -128,
        }
    }

    /// `RuntimeObjectRole.fromSerializedCode(byte)`.
    pub fn from_serialized_code(serialized_code: i8) -> Self {
        for candidate in [
            Self::None,
            Self::Scenery,
            Self::OrientedProp,
            Self::Light,
            Self::EnemyTemplate,
            Self::Interactive,
        ] {
            if candidate.serialized_code() == serialized_code {
                return candidate;
            }
        }
        Self::Unknown
    }
}

/// `ObjectRegistryType`'s serialized codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectRegistryType {
    Unused,
    Z1Mesh,
    ScaledSprite,
    M3gLight,
    M3gMesh,
    Character,
    Unknown,
}

impl ObjectRegistryType {
    pub fn serialized_code(self) -> i8 {
        match self {
            Self::Unused => -1,
            Self::Z1Mesh => 0,
            Self::ScaledSprite => 1,
            Self::M3gLight => 2,
            Self::M3gMesh => 3,
            Self::Character => 4,
            Self::Unknown => -128,
        }
    }

    pub fn from_serialized_code(serialized_code: i8) -> Self {
        for candidate in [
            Self::Unused,
            Self::Z1Mesh,
            Self::ScaledSprite,
            Self::M3gLight,
            Self::M3gMesh,
            Self::Character,
        ] {
            if candidate.serialized_code() == serialized_code {
                return candidate;
            }
        }
        Self::Unknown
    }
}

/// The device-runtime state the load path needs that is not a `World` static.
///
/// `resources` is the JAR the player supplied; `images` is the LCDUI arena
/// behind `Image.createImage`. `z1` and `characters` are the statics of
/// `Z1MeshLoader` and `CharacterModelFactory`, which are separate classes and
/// so separate structs. HUD state is not represented here: the one canonical
/// [`crate::hud::HudRuntime`] is passed through `loadLocation`, while this
/// adapter carries the single LCDUI image arena its references point into.
pub struct Runtime<'a> {
    pub resources: &'a dyn ResourceSource,
    pub images: ImageStore,
    pub z1: Z1MeshLoaderState,
    pub characters: CharacterModelFactoryState,
    /// What `e.printStackTrace()` and `System.out.println` wrote, in order.
    pub log: Vec<String>,
}

/// The class statics a `Runtime` must **inherit** from the previous load.
///
/// `Z1MeshLoader` and `CharacterModelFactory` are ordinary Java classes: their
/// statics outlive any one `loadLocation`. A host that builds a fresh `Runtime`
/// per section -- which it must, because a `Runtime` borrows the archive -- has
/// to carry them across, or the second load runs against a
/// `Z1MeshLoader` whose texture cache was never initialised.
/// `initializeTextureCache` only runs on the **cold start**, so the second
/// section's `finishTextureCachePass` then dereferences a null table.
#[derive(Debug)]
pub struct LoaderStatics {
    pub z1: Z1MeshLoaderState,
    pub characters: CharacterModelFactoryState,
    /// The one LCDUI image arena. Java images survive location loads; the host
    /// may move this arena between short-lived borrowing adapters but must not
    /// create a fresh arena for each section.
    pub images: ImageStore,
}

impl Default for LoaderStatics {
    /// The two class initialisers.
    fn default() -> Self {
        Self {
            z1: Z1MeshLoaderState::class_init(),
            characters: CharacterModelFactoryState::default(),
            images: ImageStore::new(),
        }
    }
}

impl<'a> Runtime<'a> {
    pub fn new(resources: &'a dyn ResourceSource) -> Self {
        Self {
            resources,
            images: ImageStore::new(),
            z1: Z1MeshLoaderState::class_init(),
            characters: CharacterModelFactoryState::default(),
            log: Vec::new(),
        }
    }

    /// A second load, continuing the two loader classes' statics.
    pub fn resume(resources: &'a dyn ResourceSource, statics: LoaderStatics) -> Self {
        Self {
            resources,
            images: statics.images,
            z1: statics.z1,
            characters: statics.characters,
            log: Vec::new(),
        }
    }

    /// Hands the two loader classes' statics back for the next load.
    pub fn into_statics(self) -> (LoaderStatics, Vec<String>) {
        (
            LoaderStatics {
                z1: self.z1,
                characters: self.characters,
                images: self.images,
            },
            self.log,
        )
    }

    /// `Image.createImage(String)`.
    pub fn create_image(&mut self, path: &str) -> JavaResult<ImageId> {
        let data = self
            .resources
            .open(path)
            .ok_or_else(|| JavaError::Io(format!("{path}: no such resource")))?
            .to_vec();
        self.images.create_from_png(path, &data)
    }

    /// `new Image2D(int format, Image image)`.
    pub fn create_image2d(
        &mut self,
        scene: &mut Scene,
        format: i32,
        path: &str,
    ) -> JavaResult<Image2dId> {
        let image = self.create_image(path)?;
        Ok(self.image2d_from_image(scene, format, image))
    }

    /// `new Image2D(int format, Image image)` from an already-loaded image.
    pub fn image2d_from_image(
        &mut self,
        scene: &mut Scene,
        format: i32,
        image: ImageId,
    ) -> Image2dId {
        let (label, width, height) = match self.images.get(image) {
            Some(loaded) => (loaded.label.clone(), loaded.width, loaded.height),
            None => (String::new(), 0, 0),
        };
        scene.create_image2d(format, &label, width, height)
    }

    /// `Loader.load(String)`.
    pub fn loader_load(&mut self, scene: &mut Scene, path: &str) -> JavaResult<Vec<LoadedObject>> {
        let data = self
            .resources
            .open(path)
            .ok_or_else(|| JavaError::Io(format!("{path}: no such resource")))?
            .to_vec();
        stalker_me::m3g::load(scene, &data)
    }
}

/// `LoadingScreen.collectGarbageAndAdvanceWorldLoadCounter()`.
///
/// `System.gc()` then `Hud.loadingStepCount++`.
fn collect_garbage_and_advance_world_load_counter(loading_step_count: &mut i32) {
    // System.gc() -- no explicit collector exists for Rust-owned values.
    *loading_step_count = iadd(*loading_step_count, 1);
}

/// `Hud.loadResources()`.
///
/// This is the real method over the one `HudRuntime`, not a loader-local
/// approximation. It initializes map positions before the caught image-load
/// region, preserves partial image assignments, and publishes the sole
/// `resourcesLoaded` flag only after all twelve images succeed.
fn hud_load_resources(
    runtime: &mut Runtime<'_>,
    resources: &crate::resource_manager::ResourceManagerState,
    hud: &mut crate::hud::HudRuntime,
) -> JavaResult<()> {
    crate::hud::load_resources(
        runtime.resources,
        &mut runtime.images,
        resources,
        hud,
        &mut runtime.log,
    )?;
    Ok(())
}

/// `resetLocationRuntimeState()`.
///
/// This original World method writes two GameState statics as well as its own
/// arrays. They are passed by their sole owner rather than mirrored on World;
/// omitting those cross-owner writes left the map and quest inventory alive
/// across location loads even though the translated World arrays were exact.
fn reset_location_runtime_state(world: &mut World, game_state: &mut GameState) {
    game_state.fields.map_available = false;
    game_state.fields.quest_item_ids = vec![-1; 5];
    world.enemy_visible_at_current_viewpoint = vec![false; MIN_FPS_FOR_WEAPON_RECOIL as usize];
    world.enemy_defeated_by_sublevel =
        vec![vec![false; MIN_FPS_FOR_WEAPON_RECOIL as usize]; limits::MAX_SECTIONS];
}

/// `loadLocation(int)`.
///
/// The order matters twice over. `rendererColdStart` decides between wiping the
/// texture cache and releasing the previous section, and the default enemy
/// model is seeded **before** any section is instantiated so that
/// `CharacterModelFactory`'s slot-0 template exists.
///
/// `parseLevel` and `loadObjectRegistry` are already transliterated in
/// [`crate::world`]; this drives them over the same `World` arrays.
pub fn load_location(
    runtime: &mut Runtime<'_>,
    world: &mut World,
    platform: &mut crate::platform_util::PlatformUtilState,
    game_state: &mut GameState,
    resource_manager: &crate::resource_manager::ResourceManagerState,
    hud: &mut crate::hud::HudRuntime,
    location_id: i32,
) -> JavaResult<()> {
    reset_location_runtime_state(world, game_state);
    parse_level(runtime, world, location_id);
    collect_garbage_and_advance_world_load_counter(&mut hud.state.loading_step_count);
    world.next_sublevel_id = world.current_sublevel_id;
    crate::world_mode::reset_active_sublevel_state(world, &mut hud.state.interaction_lock_visible)?;
    if world.renderer_cold_start {
        initialize_texture_cache(&mut runtime.z1);
        let mut scan_sublevel: i8 = 0;
        loop {
            let sublevel_id = scan_sublevel;
            if sublevel_id as usize >= world.loaded_scenery_object_ids.len() {
                break;
            }
            world.loaded_scenery_object_ids[sublevel_id as usize] = -1;
            scan_sublevel = i2b(iadd(sublevel_id as i32, 1));
        }
        world.renderer_cold_start = false;
    } else {
        crate::world_mode::release_current_sublevel_runtime(world);
    }
    load_object_registry(runtime, world);
    collect_garbage_and_advance_world_load_counter(&mut hud.state.loading_step_count);
    hud_load_resources(runtime, resource_manager, hud)?;
    collect_garbage_and_advance_world_load_counter(&mut hud.state.loading_step_count);
    crate::world_mode::reset_active_sublevel_state(world, &mut hud.state.interaction_lock_visible)?;
    if world.enemy_model_groups[0].is_none() {
        load_enemy_character_model(runtime, world, 1, 0)?;
    }
    instantiate_sublevel_runtime(runtime, world, hud, world.current_sublevel_id as i32)?;
    if world.third_person_transition_by_location[location_id as usize] != 1
        || world.sublevel_count <= 1
    {
        let scene_world = world.scene_world.ok_or(JavaError::NullPointer)?;
        if let Some(group) = world.third_person_player_group {
            world.scene.remove_child(scene_world, group);
        }
        world.third_person_player_group = None;
        // System.gc()
    } else {
        ensure_third_person_player_model(runtime, world)?;
    }
    finish_texture_cache_pass(&mut runtime.z1)?;
    load_sublevel_runtime(
        world,
        &mut hud.state.loading_step_count,
        platform,
        game_state,
        &mut hud.timing,
        world.current_sublevel_id,
    )?;
    world.simulation_paused = false;
    Ok(())
}

/// `parseLevel(int)` over the real `/l<n>` blob.
///
/// The parse itself is [`crate::world::parse_level`]; this is the resource
/// lookup around it, including the same `catch (Exception) { print }`.
fn parse_level(runtime: &mut Runtime<'_>, world: &mut World, location_id: i32) {
    let path = format!("/l{location_id}");
    let Some(packed) = runtime.resources.open(&path) else {
        runtime
            .log
            .push(format!("World.parseLevel: {path} missing"));
        return;
    };
    // Parse directly into the sole World owner. The method writes only the
    // rows present in the new location, so residue beyond those counts remains
    // exactly as it does in the Java statics.
    crate::world::parse_level(world, packed);
}

/// `loadObjectRegistry()` over the real `/objects` blob.
fn load_object_registry(runtime: &mut Runtime<'_>, world: &mut World) {
    if world.objects_loaded {
        return;
    }
    let Some(packed) = runtime.resources.open("/objects") else {
        runtime
            .log
            .push("World.loadObjectRegistry: /objects missing".to_string());
        return;
    };
    crate::world::load_object_registry(world, packed);
}

/// `loadSublevelRuntime(byte)`.
///
/// Seven stages in the original, each followed by a counter advance.
pub fn load_sublevel_runtime(
    world: &mut World,
    loading_step_count: &mut i32,
    platform: &mut crate::platform_util::PlatformUtilState,
    game_state: &mut GameState,
    hud: &mut crate::hud::HudTimingState,
    sublevel_id: i8,
) -> JavaResult<()> {
    configure_sublevel_environment(world, sublevel_id as i32)?;
    collect_garbage_and_advance_world_load_counter(loading_step_count);
    position_animated_lights(world, sublevel_id as i32)?;
    collect_garbage_and_advance_world_load_counter(loading_step_count);
    position_scenery_runtime(world, sublevel_id as i32)?;
    collect_garbage_and_advance_world_load_counter(loading_step_count);
    crate::enemy_runtime::initialize_enemy_runtime(
        world,
        platform,
        game_state,
        hud,
        sublevel_id as i32,
    )?;
    collect_garbage_and_advance_world_load_counter(loading_step_count);
    position_interactive_runtime(world, sublevel_id as i32)?;
    collect_garbage_and_advance_world_load_counter(loading_step_count);
    position_oriented_prop_runtime(world, sublevel_id as i32)?;
    collect_garbage_and_advance_world_load_counter(loading_step_count);
    crate::world_camera::configure_camera_and_aim_bounds(
        world,
        sublevel_id,
        world.current_connection_index,
    )?;
    collect_garbage_and_advance_world_load_counter(loading_step_count);
    Ok(())
}

/// `createRuntimeObject(byte, byte, byte)` -- the serialized-code overload.
pub fn create_runtime_object_code(
    runtime: &mut Runtime<'_>,
    world: &mut World,
    object_id: i8,
    slot_index: i8,
    serialized_role: i8,
) {
    // The typed implementation below retains this Java method's interleaved
    // System.gc() sites as explicit no-op markers around the same assignments.
    create_runtime_object(
        runtime,
        world,
        object_id,
        slot_index,
        RuntimeObjectRole::from_serialized_code(serialized_role),
    );
}

/// `createRuntimeObject(byte, byte, RuntimeObjectRole)`.
///
/// Dispatches on the registry **type** first and the placement **role**
/// second, so the same object id builds different things depending on what it
/// is being placed as. Two behaviours worth naming:
///
/// - **`enemyModelLoadingActive` short-circuits the whole method.** While
///   `instantiateSublevelRuntime` is in its enemy loop, every call loads a
///   character model regardless of the registry type or the role passed in.
/// - **A reused mesh loses its registry scale**: the branch that re-adds an
///   already-loaded scenery or interactive mesh sets an absolute `0.1` on all
///   three axes instead of multiplying the base scale by the registry entry, so
///   a mesh that appears in two sections renders at a different size the second
///   time. Preserved defect, `World.java:642` and `:667`.
///
/// The whole body is inside `try { } catch (Exception) { print type, path }`,
/// so a failure to load one object leaves the rest of the section intact.
pub fn create_runtime_object(
    runtime: &mut Runtime<'_>,
    world: &mut World,
    object_id: i8,
    slot_index: i8,
    role: RuntimeObjectRole,
) {
    let guarded = create_runtime_object_guarded(runtime, world, object_id, slot_index, role);
    if let Err(error) = guarded {
        runtime
            .log
            .push(format!("Type= {}", world.object_types[object_id as usize]));
        runtime.log.push(
            world.object_model_paths[object_id as usize]
                .clone()
                .unwrap_or_else(|| "null".to_string()),
        );
        runtime
            .log
            .push(format!("World.createRuntimeObject: {error:?}"));
    }
    // System.gc()
}

fn create_runtime_object_guarded(
    runtime: &mut Runtime<'_>,
    world: &mut World,
    object_id: i8,
    slot_index: i8,
    role: RuntimeObjectRole,
) -> JavaResult<()> {
    if world.enemy_model_loading_active {
        // An inner try/catch that prints "error enemy-model loading" and
        // returns; it never reaches the registry dispatch.
        if let Err(error) = load_enemy_character_model(runtime, world, object_id, slot_index) {
            runtime.log.push("error enemy-model loading".to_string());
            runtime
                .log
                .push(format!("CharacterModelFactory: {error:?}"));
        }
        return Ok(());
    }
    // System.gc()
    let object_type = ObjectRegistryType::from_serialized_code(*java_array_ref(
        &world.object_types,
        object_id as i32,
    )?);
    if object_type == ObjectRegistryType::Unused {
        return Ok(());
    }
    let path = format!(
        "/{}",
        java_array_ref(&world.object_model_paths, object_id as i32)?
            .clone()
            .unwrap_or_else(|| "null".to_string())
    );
    let scale = *java_array_ref(&world.object_scales, object_id as i32)?;
    let slot = slot_index as i32;

    match object_type {
        ObjectRegistryType::Z1Mesh | ObjectRegistryType::Character => {
            match role {
                RuntimeObjectRole::None => {}
                RuntimeObjectRole::Scenery => {
                    if java_array_ref(&world.scenery_mesh_models, slot)?.is_none() {
                        let mesh = load_z1_mesh(runtime, world, &path)?;
                        *java_array_mut(&mut world.scenery_mesh_models, slot)? = Some(mesh);
                        // System.gc()
                        let scene_world = world.scene_world.ok_or(JavaError::NullPointer)?;
                        world.scene.add_child(scene_world, mesh);
                        world.scene.get_scale(mesh, &mut world.scratch_scale_vector);
                        let mut axis_scan: i8 = 0;
                        while (axis_scan as usize) < limits::VECTOR3_LENGTH {
                            let axis = axis_scan as usize;
                            world.scratch_scale_vector[axis] *= scale;
                            axis_scan = i2b(iadd(axis_scan as i32, 1));
                        }
                        let [x, y, z] = scale_vector(world);
                        world.scene.set_scale(mesh, x, y, z);
                        world.scene.set_rendering_enable(mesh, true);
                    } else {
                        let scene_world = world.scene_world;
                        let mesh = (*java_array_ref(&world.scenery_mesh_models, slot)?)
                            .ok_or(JavaError::NullPointer)?;
                        let scene_world = scene_world.ok_or(JavaError::NullPointer)?;
                        world.scene.add_child(scene_world, mesh);
                        // Preserved defect: the registry scale is discarded.
                        world.scene.set_scale(mesh, 0.1, 0.1, 0.1);
                    }
                }
                RuntimeObjectRole::OrientedProp => {
                    let mesh = load_z1_mesh(runtime, world, &path)?;
                    *java_array_mut(&mut world.oriented_prop_models, slot)? = Some(mesh);
                    // System.gc()
                    let scene_world = world.scene_world.ok_or(JavaError::NullPointer)?;
                    world.scene.add_child(scene_world, mesh);
                    world.scene.get_scale(mesh, &mut world.scratch_scale_vector);
                    let mut axis8: i8 = 0;
                    while (axis8 as usize) < limits::VECTOR3_LENGTH {
                        let axis = axis8 as usize;
                        world.scratch_scale_vector[axis] *= scale;
                        axis8 = i2b(iadd(axis8 as i32, 1));
                    }
                    let [x, y, z] = scale_vector(world);
                    world.scene.set_scale(mesh, x, y, z);
                    world.scene.set_rendering_enable(mesh, true);
                }
                RuntimeObjectRole::Interactive => {
                    if object_type == ObjectRegistryType::Character {
                        load_interactive_character_model(runtime, world, slot_index, object_id)?;
                    } else if java_array_ref(&world.interactive_mesh_models, slot)?.is_none() {
                        let mesh = load_z1_mesh(runtime, world, &path)?;
                        *java_array_mut(&mut world.interactive_mesh_models, slot)? = Some(mesh);
                        // System.gc()
                        let scene_world = world.scene_world.ok_or(JavaError::NullPointer)?;
                        world.scene.add_child(scene_world, mesh);
                    } else {
                        let scene_world = world.scene_world;
                        let mesh = (*java_array_ref(&world.interactive_mesh_models, slot)?)
                            .ok_or(JavaError::NullPointer)?;
                        let scene_world = scene_world.ok_or(JavaError::NullPointer)?;
                        world.scene.add_child(scene_world, mesh);
                        // Preserved defect, as above.
                        world.scene.set_scale(mesh, 0.1, 0.1, 0.1);
                    }
                }
                _ => {}
            }
            world.transient_loaded_world = None;
        }
        ObjectRegistryType::ScaledSprite => {
            *java_array_mut(&mut world.scenery_mesh_models, slot)? = None;
            let sprite = create_sprite(runtime, world, object_id as i32, None)?;
            *java_array_mut(&mut world.scenery_sprite_models, slot)? = Some(sprite);
            if java_array_ref(&world.scenery_sprite_models, slot)?.is_some() {
                let texture_path = java_array_ref(&world.object_texture_paths, object_id as i32)?
                    .as_deref()
                    .ok_or(JavaError::NullPointer)?;
                if texture_path == "sfire1.png" {
                    *java_array_mut(&mut world.animated_scenery_sprite_flags, slot)? = true;
                    let frame_width = get_last_sprite_width(&runtime.z1);
                    *java_array_mut(&mut world.animated_sprite_frame_width, slot)? = frame_width;
                    let frame_height = get_last_sprite_height(&runtime.z1);
                    *java_array_mut(&mut world.animated_sprite_frame_height, slot)? = frame_height;
                    update_animated_scenery(world)?;
                }
                let scene_world = world.scene_world.ok_or(JavaError::NullPointer)?;
                world.scene.add_child(scene_world, sprite);
                world
                    .scene
                    .get_scale(sprite, &mut world.scratch_scale_vector);
                let mut axis10: i8 = 0;
                while (axis10 as usize) < limits::VECTOR3_LENGTH {
                    let axis = axis10 as usize;
                    world.scratch_scale_vector[axis] *= scale;
                    axis10 = i2b(iadd(axis10 as i32, 1));
                }
                let [x, y, z] = scale_vector(world);
                world.scene.set_scale(sprite, x, y, z);
                world.scene.set_rendering_enable(sprite, true);
            }
            world.transient_loaded_world = None;
        }
        ObjectRegistryType::M3gLight => {
            // Guarded separately: "error light loading".
            let loaded = (|| -> JavaResult<()> {
                let objects = runtime.loader_load(&mut world.scene, &path)?;
                for object in objects {
                    if let Some(found) = object.as_world() {
                        world.transient_loaded_world = Some(found);
                    }
                }
                let container = world.transient_loaded_world.ok_or(JavaError::NullPointer)?;
                let user_id = *java_array_ref(&world.object_flags, object_id as i32)? as u32;
                world.scratch_light = world.scene.find(container, user_id);
                let found = world.scratch_light.ok_or(JavaError::NullPointer)?;
                let duplicate = world.scene.duplicate(found);
                *java_array_mut(&mut world.light_nodes, slot)? = Some(duplicate);
                world.scratch_light = None;
                // System.gc()
                let scene_world = world.scene_world.ok_or(JavaError::NullPointer)?;
                world.scene.add_child(scene_world, duplicate);
                world.scene.set_rendering_enable(duplicate, true);
                Ok(())
            })();
            if let Err(error) = loaded {
                runtime.log.push("error light loading".to_string());
                runtime.log.push(format!("World.m3gLight: {error:?}"));
            }
            world.transient_loaded_world = None;
        }
        ObjectRegistryType::M3gMesh => {
            match role {
                RuntimeObjectRole::None => {
                    world.transient_loaded_world = None;
                }
                RuntimeObjectRole::Scenery => {
                    if let Err(error) = load_m3g_container(runtime, world, &path) {
                        runtime.log.push("error m3g-model loading".to_string());
                        runtime.log.push(format!("World.m3gMesh: {error:?}"));
                    }
                    let container = world.transient_loaded_world.ok_or(JavaError::NullPointer)?;
                    let user_id = *java_array_ref(&world.object_flags, object_id as i32)? as u32;
                    world.scratch_mesh = world.scene.find(container, user_id);
                    let found = world.scratch_mesh.ok_or(JavaError::NullPointer)?;
                    let duplicate = world.scene.duplicate(found);
                    *java_array_mut(&mut world.scenery_mesh_models, slot)? = Some(duplicate);
                    world.scratch_mesh = None;
                    // System.gc()
                    let scene_world = world.scene_world.ok_or(JavaError::NullPointer)?;
                    world.scene.add_child(scene_world, duplicate);
                    world
                        .scene
                        .get_scale(duplicate, &mut world.scratch_scale_vector);
                    let mut axis12: i8 = 0;
                    while (axis12 as usize) < limits::VECTOR3_LENGTH {
                        let axis = axis12 as usize;
                        world.scratch_scale_vector[axis] *= scale;
                        axis12 = i2b(iadd(axis12 as i32, 1));
                    }
                    let [x, y, z] = scale_vector(world);
                    world.scene.set_scale(duplicate, x, y, z);
                    world.scene.set_rendering_enable(duplicate, true);
                    world.transient_loaded_world = None;
                }
                RuntimeObjectRole::OrientedProp => {
                    if let Err(error) = load_m3g_container(runtime, world, &path) {
                        runtime.log.push("error m3g-model loading".to_string());
                        runtime.log.push(format!("World.m3gMesh: {error:?}"));
                    }
                    let container = world.transient_loaded_world.ok_or(JavaError::NullPointer)?;
                    let user_id = *java_array_ref(&world.object_flags, object_id as i32)? as u32;
                    world.scratch_mesh = world.scene.find(container, user_id);
                    let found = world.scratch_mesh.ok_or(JavaError::NullPointer)?;
                    let duplicate = world.scene.duplicate(found);
                    *java_array_mut(&mut world.oriented_prop_models, slot)? = Some(duplicate);
                    world.scratch_mesh = None;
                    // System.gc()
                    let scene_world = world.scene_world.ok_or(JavaError::NullPointer)?;
                    world.scene.add_child(scene_world, duplicate);
                    world
                        .scene
                        .get_scale(duplicate, &mut world.scratch_scale_vector);
                    let mut axis14: i8 = 0;
                    while (axis14 as usize) < limits::VECTOR3_LENGTH {
                        let axis = axis14 as usize;
                        world.scratch_scale_vector[axis] *= scale;
                        axis14 = i2b(iadd(axis14 as i32, 1));
                    }
                    let [x, y, z] = scale_vector(world);
                    world.scene.set_scale(duplicate, x, y, z);
                    world.scene.set_rendering_enable(duplicate, true);
                    world.transient_loaded_world = None;
                }
                _ => {
                    world.transient_loaded_world = None;
                }
            }
        }
        _ => {
            world.transient_loaded_world = None;
        }
    }
    // System.gc()
    Ok(())
}

fn load_m3g_container(runtime: &mut Runtime<'_>, world: &mut World, path: &str) -> JavaResult<()> {
    let objects = runtime.loader_load(&mut world.scene, path)?;
    for object in objects {
        if let Some(found) = object.as_world() {
            world.transient_loaded_world = Some(found);
        }
    }
    Ok(())
}

fn scale_vector(world: &World) -> [f32; 3] {
    [
        world.scratch_scale_vector[0],
        world.scratch_scale_vector[1],
        world.scratch_scale_vector[2],
    ]
}

/// `instantiateSublevelRuntime(int)`.
///
/// Five groups in a fixed order -- scenery, interactives, enemies, oriented
/// props, lights -- and only three of them record their object ids, so enemies
/// and lights cannot be diffed against the next section on a reload.
///
/// The bar advances **nine** times: once before the combat sprites, once inside
/// `loadCombatEffectSprites`, once after it, once after each of the first four
/// groups, then twice in a row on the light loop's exit path.
pub fn instantiate_sublevel_runtime(
    runtime: &mut Runtime<'_>,
    world: &mut World,
    hud: &mut crate::hud::HudRuntime,
    sublevel_id: i32,
) -> JavaResult<()> {
    collect_garbage_and_advance_world_load_counter(&mut hud.state.loading_step_count);
    load_combat_effect_sprites(runtime, world, hud)?;
    collect_garbage_and_advance_world_load_counter(&mut hud.state.loading_step_count);
    let mut scan2: i8 = 0;
    loop {
        let scenery_index = scan2;
        if scenery_index >= *java_array_ref(&world.scenery_count_by_sublevel, sublevel_id)? {
            break;
        }
        let object_id = i2b(f2i(*java_array_3d_ref(
            &world.scenery_instance_records,
            sublevel_id,
            scenery_index as i32,
            level_record::SCENERY_OBJECT_ID as i32,
        )?));
        create_runtime_object(
            runtime,
            world,
            object_id,
            scenery_index,
            RuntimeObjectRole::Scenery,
        );
        let loaded_object_id = i2b(f2i(*java_array_3d_ref(
            &world.scenery_instance_records,
            sublevel_id,
            scenery_index as i32,
            level_record::SCENERY_OBJECT_ID as i32,
        )?));
        *java_array_mut(&mut world.loaded_scenery_object_ids, scenery_index as i32)? =
            loaded_object_id;
        scan2 = i2b(iadd(scenery_index as i32, 1));
    }
    collect_garbage_and_advance_world_load_counter(&mut hud.state.loading_step_count);

    let mut scan4: i8 = 0;
    loop {
        let interactive_index = scan4;
        if interactive_index >= *java_array_ref(&world.interactive_count_by_sublevel, sublevel_id)?
        {
            break;
        }
        let object_id = i2b(f2i(*java_array_3d_ref(
            &world.interactive_records,
            sublevel_id,
            interactive_index as i32,
            level_record::INTERACTIVE_OBJECT_ID as i32,
        )?));
        create_runtime_object(
            runtime,
            world,
            object_id,
            interactive_index,
            RuntimeObjectRole::Interactive,
        );
        let loaded_object_id = i2b(f2i(*java_array_3d_ref(
            &world.interactive_records,
            sublevel_id,
            interactive_index as i32,
            level_record::INTERACTIVE_OBJECT_ID as i32,
        )?));
        *java_array_mut(
            &mut world.loaded_interactive_object_ids,
            interactive_index as i32,
        )? = loaded_object_id;
        scan4 = i2b(iadd(interactive_index as i32, 1));
    }
    collect_garbage_and_advance_world_load_counter(&mut hud.state.loading_step_count);

    world.enemy_model_loading_active = true;
    if *java_array_ref(&world.enemy_count_by_sublevel, sublevel_id)? == 0 {
        let group =
            (*java_array_ref(&world.enemy_model_groups, 0)?).ok_or(JavaError::NullPointer)?;
        world.scene.set_rendering_enable(group, false);
    }
    let mut scan6: i8 = 0;
    loop {
        let enemy_index = scan6;
        if enemy_index >= *java_array_ref(&world.enemy_count_by_sublevel, sublevel_id)? {
            break;
        }
        let object_id = i2b(f2i(*java_array_3d_ref(
            &world.enemy_spawn_records,
            sublevel_id,
            enemy_index as i32,
            level_record::ENEMY_OBJECT_ID as i32,
        )?));
        create_runtime_object(
            runtime,
            world,
            object_id,
            enemy_index,
            RuntimeObjectRole::EnemyTemplate,
        );
        scan6 = i2b(iadd(enemy_index as i32, 1));
    }
    world.enemy_model_loading_active = false;
    collect_garbage_and_advance_world_load_counter(&mut hud.state.loading_step_count);

    let mut scan8: i8 = 0;
    loop {
        let prop_index = scan8;
        if prop_index >= *java_array_ref(&world.oriented_prop_count_by_sublevel, sublevel_id)? {
            break;
        }
        let object_id = i2b(f2i(*java_array_3d_ref(
            &world.oriented_prop_records,
            sublevel_id,
            prop_index as i32,
            level_record::PROP_OBJECT_ID as i32,
        )?));
        create_runtime_object(
            runtime,
            world,
            object_id,
            prop_index,
            RuntimeObjectRole::OrientedProp,
        );
        let loaded_object_id = i2b(f2i(*java_array_3d_ref(
            &world.oriented_prop_records,
            sublevel_id,
            prop_index as i32,
            level_record::PROP_OBJECT_ID as i32,
        )?));
        *java_array_mut(
            &mut world.loaded_oriented_prop_object_ids,
            prop_index as i32,
        )? = loaded_object_id;
        scan8 = i2b(iadd(prop_index as i32, 1));
    }
    collect_garbage_and_advance_world_load_counter(&mut hud.state.loading_step_count);

    let mut scan10: i8 = 0;
    loop {
        let light_index = scan10;
        if light_index >= *java_array_ref(&world.light_count_by_sublevel, sublevel_id)? {
            collect_garbage_and_advance_world_load_counter(&mut hud.state.loading_step_count);
            collect_garbage_and_advance_world_load_counter(&mut hud.state.loading_step_count);
            world.world_unloaded = false;
            return Ok(());
        }
        let object_id = i2b(f2i(*java_array_3d_ref(
            &world.light_instance_records,
            sublevel_id,
            light_index as i32,
            level_record::LIGHT_OBJECT_ID as i32,
        )?));
        create_runtime_object(
            runtime,
            world,
            object_id,
            light_index,
            RuntimeObjectRole::Light,
        );
        scan10 = i2b(iadd(light_index as i32, 1));
    }
}

/// `loadCombatEffectSprites()`.
///
/// Both sprites are created once and then only ever re-hidden, so a second
/// section reuses the same two nodes.
pub fn load_combat_effect_sprites(
    runtime: &mut Runtime<'_>,
    world: &mut World,
    hud: &mut crate::hud::HudRuntime,
) -> JavaResult<()> {
    if world.enemy_target_marker_sprite.is_none() {
        let sprite = create_sprite(runtime, world, z1_format::SPRITE_BLOOD, None)?;
        world.enemy_target_marker_sprite = Some(sprite);
        world.scene.set_scale(sprite, 0.6, 0.6, 0.6);
        let scene_world = world.scene_world.ok_or(JavaError::NullPointer)?;
        world.scene.add_child(scene_world, sprite);
    }
    let marker = world
        .enemy_target_marker_sprite
        .ok_or(JavaError::NullPointer)?;
    world.scene.set_rendering_enable(marker, false);
    collect_garbage_and_advance_world_load_counter(&mut hud.state.loading_step_count);
    if world.muzzle_flash_sprite.is_none() {
        let sprite = create_sprite(
            runtime,
            world,
            z1_format::SPRITE_MUZZLE_FLASH,
            hud.sprites.muzzle_flash.as_ref(),
        )?;
        world.muzzle_flash_sprite = Some(sprite);
        let scene_world = world.scene_world.ok_or(JavaError::NullPointer)?;
        world.scene.add_child(scene_world, sprite);
    }
    let flash = world.muzzle_flash_sprite.ok_or(JavaError::NullPointer)?;
    world.scene.set_rendering_enable(flash, false);
    Ok(())
}

/// `ensureThirdPersonPlayerModel()`.
///
/// **Preserved defect:** the fresh `Group` is allocated and then immediately
/// overwritten by the duplicate of enemy group 0 whenever that exists, so the
/// allocation only survives on the path where no character has been loaded --
/// which `loadLocation` has already made impossible.
pub fn ensure_third_person_player_model(
    runtime: &mut Runtime<'_>,
    world: &mut World,
) -> JavaResult<()> {
    if world.third_person_player_group.is_some() {
        return Ok(());
    }
    let fresh = world.scene.create(NodeKind::Group);
    world.third_person_player_group = Some(fresh);
    if let Some(template) = world.enemy_model_groups[0] {
        let duplicate = world.scene.duplicate(template);
        world.third_person_player_group = Some(duplicate);
    }
    configure_third_person_player_materials(runtime, world)?;
    let scene_world = world.scene_world.ok_or(JavaError::NullPointer)?;
    let group = world
        .third_person_player_group
        .ok_or(JavaError::NullPointer)?;
    world.scene.add_child(scene_world, group);
    Ok(())
}

/// `configureThirdPersonPlayerEquipment(byte)`.
///
/// The pistol slot deliberately attaches no mesh. The three long-gun slots
/// duplicate user IDs 22, 23, and 24 respectively from `pers.m3g`, then every
/// branch resets the player group with the original's unusual zero-angle,
/// zero-axis orientation call and makes it visible.
pub fn configure_third_person_player_equipment(
    world: &mut World,
    weapon_variant: i8,
) -> JavaResult<()> {
    use crate::character_model_factory::character_node_id;

    let mesh_user_id = match weapon_variant {
        crate::weapon_slot::PISTOL => 0,
        crate::weapon_slot::AK_47 => character_node_id::ENEMY_WEAPON_FIRST,
        crate::weapon_slot::GROZA_OC_14 => iadd(character_node_id::ENEMY_WEAPON_FIRST, 1),
        crate::weapon_slot::ENFIELD_L85S => character_node_id::ENEMY_WEAPON_LAST,
        _ => 0,
    };
    if mesh_user_id != 0 {
        let template = world
            .character_template_world
            .ok_or(JavaError::NullPointer)?;
        world.scratch_mesh = world.scene.find(template, mesh_user_id as u32);
        let found = world.scratch_mesh.ok_or(JavaError::NullPointer)?;
        let duplicate = world.scene.duplicate(found);
        let group = world
            .third_person_player_group
            .ok_or(JavaError::NullPointer)?;
        world.scene.add_child(group, duplicate);
        world.scratch_mesh = None;
    }
    let group = world
        .third_person_player_group
        .ok_or(JavaError::NullPointer)?;
    world.scene.set_orientation(group, 0.0, 0.0, 0.0, 0.0);
    world.scene.set_rendering_enable(group, true);
    Ok(())
}

/// `beginEndingCutscene()`.
///
/// This method crosses all three canonical owners involved in the original:
/// `GameState` supplies dialogue and weapon state, `World` owns the model and
/// timing, and the loader runtime resolves the player texture if the model has
/// not yet been built. Keeping those owners as parameters avoids recreating
/// any of their statics as a host-side mirror.
pub fn begin_ending_cutscene(
    runtime: &mut Runtime<'_>,
    world: &mut World,
    game_state: &mut GameState,
    gameplay_effects: &mut Vec<GameplayInputEffect>,
) -> JavaResult<()> {
    game_state.fields.kobold_dialogue_phase = 2;
    ensure_third_person_player_model(runtime, world)?;
    configure_third_person_player_equipment(world, game_state.fields.current_weapon_slot)?;
    dialogue::begin_dialogue(game_state, world, gameplay_effects, speaker::KOBOLD, 0);
    world.enemy_movement_cycle_millis = 500;
    world.ending_cutscene_started_at_millis = world.simulation_time_millis as i32;
    Ok(())
}

/// `configureThirdPersonPlayerMaterials()`.
///
/// The loop's **exit** arm does the attachment: once the twelve body meshes
/// have the shared appearance, the player attachment mesh is duplicated in.
fn configure_third_person_player_materials(
    runtime: &mut Runtime<'_>,
    world: &mut World,
) -> JavaResult<()> {
    use crate::character_model_factory::character_node_id;
    let compositing_mode = world.scene.create_compositing_mode();
    let appearance = world.scene.create_appearance();
    let texture = load_texture_2d(runtime, world, "pstalker.png");
    world.scene.appearance_mut(appearance).textures[0] = texture;
    world.scene.compositing_mode_mut(compositing_mode).blending = blending::REPLACE;
    let material = world.scene.create_material();
    world.scene.appearance_mut(appearance).compositing_mode = Some(compositing_mode);
    world.scene.appearance_mut(appearance).material = Some(material);
    let group = world
        .third_person_player_group
        .ok_or(JavaError::NullPointer)?;
    let mut scan2: i8 = 0;
    loop {
        let mesh_index = scan2;
        if mesh_index as i32 >= character_node_id::BODY_PART_COUNT {
            let template = world
                .character_template_world
                .ok_or(JavaError::NullPointer)?;
            world.scratch_mesh = world
                .scene
                .find(template, character_node_id::PLAYER_ATTACHMENT_MESH as u32);
            let found = world.scratch_mesh.ok_or(JavaError::NullPointer)?;
            let duplicate = world.scene.duplicate(found);
            world.scene.add_child(group, duplicate);
            world.scratch_mesh = None;
            return Ok(());
        }
        let mesh = world
            .scene
            .find(group, iadd(mesh_index as i32, 1) as u32)
            .ok_or(JavaError::NullPointer)?;
        world.scene.set_mesh_appearance(mesh, 0, Some(appearance))?;
        // System.gc()
        scan2 = i2b(iadd(mesh_index as i32, 1));
    }
}

/// `configureSublevelEnvironment(int)`.
///
/// A zero ambient intensity leaves `ambientLight` **null**, so a dark section
/// has no ambient node at all rather than a black one. The `Background` is
/// created once for the whole game and never replaced.
pub fn configure_sublevel_environment(world: &mut World, sublevel_id: i32) -> JavaResult<()> {
    let ambient_intensity =
        section_header_value(world, sublevel_id, level_record::SECTION_AMBIENT_INTENSITY)? / 100.0;
    if ambient_intensity != 0.0 {
        let light = world.scene.create(NodeKind::Light);
        world.ambient_light = Some(light);
        world.scene.get_mut(light).light_mode = light_mode::AMBIENT;
        let color = f2i(section_header_value(
            world,
            sublevel_id,
            level_record::SECTION_AMBIENT_COLOR,
        )?);
        world.scene.set_light_color(light, color);
        world.scene.get_mut(light).light_intensity = ambient_intensity;
        let scene_world = world.scene_world.ok_or(JavaError::NullPointer)?;
        world.scene.add_child(scene_world, light);
    }
    world.background_color = f2i(section_header_value(
        world,
        sublevel_id,
        level_record::SECTION_BACKGROUND_COLOR,
    )?);
    let scene_world = world.scene_world.ok_or(JavaError::NullPointer)?;
    if world.scene.get(scene_world).background.is_none() {
        let background = world.scene.create_background();
        world.scene.background_mut(background).color_clear_enabled = false;
        world.scene.set_background(scene_world, Some(background));
    }
    Ok(())
}

fn section_header_value(world: &World, sublevel_id: i32, column: usize) -> JavaResult<f32> {
    let section = java_array_ref(&world.section_headers, sublevel_id)?;
    Ok(*java_array_ref(section, column as i32)?)
}

/// `positionAnimatedLights(int)`.
///
/// Also picks `animatedLightIndex`: the **last** light in the section that
/// carries any animation track wins, and `-1` means none does.
pub fn position_animated_lights(world: &mut World, sublevel_id: i32) -> JavaResult<()> {
    world.animated_light_index = -1;
    let mut scan_light: i8 = 0;
    loop {
        let light_index = scan_light;
        if light_index >= *java_array_ref(&world.light_count_by_sublevel, sublevel_id)? {
            return Ok(());
        }
        let node = (*java_array_ref(&world.light_nodes, light_index as i32)?)
            .ok_or(JavaError::NullPointer)?;
        let yaw = *java_array_3d_ref(
            &world.light_instance_records,
            sublevel_id,
            light_index as i32,
            level_record::LIGHT_YAW as i32,
        )?;
        world.scene.set_orientation(node, yaw, 0.0, 1.0, 0.0);
        let x = *java_array_3d_ref(
            &world.light_instance_records,
            sublevel_id,
            light_index as i32,
            level_record::LIGHT_X as i32,
        )?;
        let y = *java_array_3d_ref(
            &world.light_instance_records,
            sublevel_id,
            light_index as i32,
            level_record::LIGHT_Y as i32,
        )?;
        let z = *java_array_3d_ref(
            &world.light_instance_records,
            sublevel_id,
            light_index as i32,
            level_record::LIGHT_Z as i32,
        )?;
        world.scene.set_translation(node, x, y, z);
        if world.scene.get(node).animation_track_count != 0 {
            world.animated_light_index = light_index;
        }
        scan_light = i2b(iadd(light_index as i32, 1));
    }
}

/// `positionSceneryRuntime(int)`.
///
/// A slot holds either a mesh or a sprite, never both, and the sprite arm sets
/// an **absolute** scale from the record while the mesh arm multiplies the
/// model's own.
pub fn position_scenery_runtime(world: &mut World, sublevel_id: i32) -> JavaResult<()> {
    let mut scenery_index = 0i32;
    while scenery_index < *java_array_ref(&world.scenery_count_by_sublevel, sublevel_id)? as i32 {
        let x = *java_array_3d_ref(
            &world.scenery_instance_records,
            sublevel_id,
            scenery_index,
            level_record::SCENERY_X as i32,
        )?;
        let y = *java_array_3d_ref(
            &world.scenery_instance_records,
            sublevel_id,
            scenery_index,
            level_record::SCENERY_Y as i32,
        )?;
        let z = *java_array_3d_ref(
            &world.scenery_instance_records,
            sublevel_id,
            scenery_index,
            level_record::SCENERY_Z as i32,
        )?;
        let scale = *java_array_3d_ref(
            &world.scenery_instance_records,
            sublevel_id,
            scenery_index,
            level_record::SCENERY_SCALE as i32,
        )?;
        if let Some(mesh) = *java_array_ref(&world.scenery_mesh_models, scenery_index)? {
            world.scene.get_scale(mesh, &mut world.scratch_scale_vector);
            let mut scan2: i8 = 0;
            loop {
                let axis = scan2;
                if axis >= 3 {
                    break;
                }
                world.scratch_scale_vector[axis as usize] *= scale;
                scan2 = i2b(iadd(axis as i32, 1));
            }
            let [sx, sy, sz] = scale_vector(world);
            world.scene.set_scale(mesh, sx, sy, sz);
            let yaw = *java_array_3d_ref(
                &world.scenery_instance_records,
                sublevel_id,
                scenery_index,
                level_record::SCENERY_YAW as i32,
            )?;
            world.scene.set_orientation(mesh, yaw, 0.0, 1.0, 0.0);
            world.scene.set_translation(mesh, x, y, z);
        } else if let Some(sprite) = *java_array_ref(&world.scenery_sprite_models, scenery_index)? {
            world.scene.set_translation(sprite, x, y, z);
            world.scene.set_scale(sprite, scale, scale, scale);
        }
        scenery_index = iadd(scenery_index, 1);
    }
    Ok(())
}

/// `positionOrientedPropRuntime(int)`.
///
/// Three `preRotate` calls in pitch, roll, yaw order -- **not** yaw first, and
/// not `setOrientation`, so they compose onto whatever the model already had.
pub fn position_oriented_prop_runtime(world: &mut World, sublevel_id: i32) -> JavaResult<()> {
    let mut prop_index = 0i32;
    while prop_index < *java_array_ref(&world.oriented_prop_count_by_sublevel, sublevel_id)? as i32
    {
        if let Some(mesh) = *java_array_ref(&world.oriented_prop_models, prop_index)? {
            let scale = *java_array_3d_ref(
                &world.oriented_prop_records,
                sublevel_id,
                prop_index,
                level_record::PROP_SCALE as i32,
            )?;
            world.scene.get_scale(mesh, &mut world.scratch_scale_vector);
            let mut scan_axis: i8 = 0;
            loop {
                let axis = scan_axis;
                if axis >= 3 {
                    break;
                }
                world.scratch_scale_vector[axis as usize] *= scale;
                scan_axis = i2b(iadd(axis as i32, 1));
            }
            let [sx, sy, sz] = scale_vector(world);
            world.scene.set_scale(mesh, sx, sy, sz);
            let x = *java_array_3d_ref(
                &world.oriented_prop_records,
                sublevel_id,
                prop_index,
                level_record::PROP_X as i32,
            )?;
            let y = *java_array_3d_ref(
                &world.oriented_prop_records,
                sublevel_id,
                prop_index,
                level_record::PROP_Y as i32,
            )?;
            let z = *java_array_3d_ref(
                &world.oriented_prop_records,
                sublevel_id,
                prop_index,
                level_record::PROP_Z as i32,
            )?;
            world.scene.set_translation(mesh, x, y, z);
            let pitch = *java_array_3d_ref(
                &world.oriented_prop_records,
                sublevel_id,
                prop_index,
                level_record::PROP_PITCH as i32,
            )?;
            world.scene.pre_rotate(mesh, pitch, 1.0, 0.0, 0.0);
            let roll = *java_array_3d_ref(
                &world.oriented_prop_records,
                sublevel_id,
                prop_index,
                level_record::PROP_ROLL as i32,
            )?;
            world.scene.pre_rotate(mesh, roll, 0.0, 0.0, 1.0);
            let yaw = *java_array_3d_ref(
                &world.oriented_prop_records,
                sublevel_id,
                prop_index,
                level_record::PROP_YAW as i32,
            )?;
            world.scene.pre_rotate(mesh, yaw, 0.0, 1.0, 0.0);
        }
        prop_index = iadd(prop_index, 1);
    }
    Ok(())
}

/// `positionInteractiveRuntime(int)`.
pub fn position_interactive_runtime(world: &mut World, sublevel_id: i32) -> JavaResult<()> {
    let mut interactive_index = 0i32;
    while interactive_index
        < *java_array_ref(&world.interactive_count_by_sublevel, sublevel_id)? as i32
    {
        let mesh = *java_array_ref(&world.interactive_mesh_models, interactive_index)?;
        let node = if mesh.is_some() {
            mesh
        } else if java_array_ref(&world.interactive_model_groups, interactive_index)?.is_some() {
            *java_array_ref(&world.interactive_model_groups, interactive_index)?
        } else {
            None
        };
        if let Some(node) = node {
            let yaw = *java_array_3d_ref(
                &world.interactive_records,
                sublevel_id,
                interactive_index,
                level_record::INTERACTIVE_YAW as i32,
            )?;
            world.scene.set_orientation(node, yaw, 0.0, 1.0, 0.0);
            let x = *java_array_3d_ref(
                &world.interactive_records,
                sublevel_id,
                interactive_index,
                level_record::INTERACTIVE_X as i32,
            )?;
            let y = *java_array_3d_ref(
                &world.interactive_records,
                sublevel_id,
                interactive_index,
                level_record::INTERACTIVE_Y as i32,
            )?;
            let z = *java_array_3d_ref(
                &world.interactive_records,
                sublevel_id,
                interactive_index,
                level_record::INTERACTIVE_Z as i32,
            )?;
            world.scene.set_translation(node, x, y, z);
        }
        interactive_index = iadd(interactive_index, 1);
    }
    Ok(())
}

/// `updateAnimatedScenery()`.
///
/// An eight-frame sheet advanced every 200 ms with a 1000 ms period, offset by
/// 300 ms per sprite slot -- so the fires in one section are out of phase with
/// each other. The frame width is an **integer** division of the sheet width by
/// eight, so a sheet whose width is not a multiple of eight loses the remainder.
pub fn update_animated_scenery(world: &mut World) -> JavaResult<()> {
    let mut scan2: i8 = 0;
    loop {
        let sprite_index = scan2;
        if sprite_index as usize >= limits::MAX_INSTANCES_PER_SECTION {
            return Ok(());
        }
        if world.animated_scenery_sprite_flags[sprite_index as usize] {
            let frame_width = idiv(world.animated_sprite_frame_width[sprite_index as usize], 8)
                .expect("division by a literal 8");
            let phase = world
                .simulation_time_millis
                .wrapping_add(imul(sprite_index as i32, 300) as i64) as i32;
            let frame = idiv(irem(phase, 1000).expect("literal 1000"), 200).expect("literal 200");
            let sprite =
                world.scenery_sprite_models[sprite_index as usize].ok_or(JavaError::NullPointer)?;
            world.scene.set_crop(
                sprite,
                imul(frame_width, frame),
                0,
                frame_width,
                world.animated_sprite_frame_height[sprite_index as usize],
            );
        }
        scan2 = i2b(iadd(sprite_index as i32, 1));
    }
}

/// A deterministic textual rendering of the scene graph under `sceneWorld`.
///
/// Object identity is not comparable across implementations, so the tree is
/// keyed by **structure**: depth-first order, with each node's kind, user ID,
/// rendering flag, transform components and type-specific state. Floats are raw
/// IEEE bits, never decimals.
pub fn scene_digest(world: &World) -> String {
    let mut out = String::new();
    if let Some(root) = world.scene_world {
        write_node(world, root, 0, &mut out);
    }
    out
}

/// A composed float, quantised to 2^-20.
///
/// Every other float here is compared as raw IEEE bits, and should be: the
/// game's own trigonometry is lookup-table based and exactly reproducible.
/// This one is not. `Node.setOrientation` is JSR-184 platform code, so the
/// quaternion goes through `sin`/`cos`, and HotSpot's and Rust's differ by one
/// unit in the last place -- an observed 1-ULP gap, not a defect in either.
///
/// Quantising is the alternative to not comparing at all, which is what let a
/// factor-of-57.3 radians-versus-degrees error pass every gate. The tolerance
/// is ~1e-6: four decimal orders coarser than the noise it absorbs, and many
/// orders finer than any real mistake.
fn quantized(value: f32) -> String {
    ((value as f64 * 1_048_576.0 + 0.5).floor() as i64).to_string()
}

fn bits(value: f32) -> String {
    (value.to_bits() as i32).to_string()
}

fn write_node(world: &World, id: stalker_me::m3g::NodeId, depth: usize, out: &mut String) {
    let node = world.scene.get(id);
    out.push_str(&format!("{depth}|"));
    out.push_str(match node.kind {
        NodeKind::Group => "Group",
        NodeKind::World => "World",
        NodeKind::Camera => "Camera",
        NodeKind::Light => "Light",
        NodeKind::Mesh => "Mesh",
        NodeKind::Sprite3D => "Sprite3D",
    });
    out.push_str(&format!(
        "|u{}|r{}|t{},{},{}|s{},{},{}|q{},{},{},{}|o{}",
        node.user_id,
        node.rendering_enabled,
        bits(node.translation[0]),
        bits(node.translation[1]),
        bits(node.translation[2]),
        bits(node.scale[0]),
        bits(node.scale[1]),
        bits(node.scale[2]),
        // The composed orientation, not just the arguments that produced it:
        // without this the quaternion arithmetic runs on one side only and is
        // compared against nothing. Quantised rather than bit-compared -- see
        // `quantized` for why this one float cannot be exact.
        quantized(node.orientation[0]),
        quantized(node.orientation[1]),
        quantized(node.orientation[2]),
        quantized(node.orientation[3]),
        node.orientation_ops.len(),
    ));
    for operation in &node.orientation_ops {
        out.push_str(&format!(
            ":{}{},{},{},{}",
            operation.kind,
            bits(operation.angle_degrees),
            bits(operation.axis[0]),
            bits(operation.axis[1]),
            bits(operation.axis[2]),
        ));
    }
    match node.kind {
        NodeKind::Mesh => {
            out.push_str(&format!("|sub{}", node.submeshes.len()));
            for submesh in &node.submeshes {
                match submesh.appearance {
                    None => out.push_str("|a-"),
                    Some(appearance) => {
                        let entry = world.scene.appearance(appearance);
                        let texture = entry.textures[0]
                            .and_then(|id| world.scene.texture2d(id).image)
                            .map(|id| world.scene.image2d(id).label.clone())
                            .unwrap_or_else(|| "none".to_string());
                        let blending = entry
                            .compositing_mode
                            .map(|id| world.scene.compositing_mode(id).blending)
                            .unwrap_or(-1);
                        let threshold = entry
                            .compositing_mode
                            .map(|id| world.scene.compositing_mode(id).alpha_threshold)
                            .unwrap_or(0.0);
                        let culling = entry
                            .polygon_mode
                            .map(|id| world.scene.polygon_mode(id).culling)
                            .unwrap_or(-1);
                        let two_sided = entry
                            .polygon_mode
                            .map(|id| world.scene.polygon_mode(id).two_sided_lighting_enabled)
                            .unwrap_or(false);
                        let emissive = entry
                            .material
                            .map(|id| world.scene.material(id).emissive_color)
                            .unwrap_or(0);
                        out.push_str(&format!(
                            "|a{texture}/{blending}/{}/{culling}/{two_sided}/{emissive}",
                            bits(threshold)
                        ));
                    }
                }
            }
        }
        NodeKind::Sprite3D => {
            let texture = node
                .sprite_appearance
                .and_then(|id| world.scene.appearance(id).textures[0])
                .and_then(|id| world.scene.texture2d(id).image)
                .map(|id| world.scene.image2d(id).label.clone())
                .unwrap_or_else(|| "none".to_string());
            let blending = node
                .sprite_appearance
                .and_then(|id| world.scene.appearance(id).compositing_mode)
                .map(|id| world.scene.compositing_mode(id).blending)
                .unwrap_or(-1);
            out.push_str(&format!(
                "|sprite{texture}/{blending}/{}/{}/{}/{}/{}",
                node.sprite_scaled,
                node.sprite_crop[0],
                node.sprite_crop[1],
                node.sprite_crop[2],
                node.sprite_crop[3],
            ));
        }
        NodeKind::Light => {
            out.push_str(&format!(
                "|light{}/{}/{}",
                node.light_mode,
                bits(node.light_intensity),
                node.light_color_argb,
            ));
        }
        _ => {}
    }
    if node.animate_time != 0 {
        out.push_str(&format!("|anim{}", node.animate_time));
    }
    out.push(';');
    for child in &node.children {
        write_node(world, *child, isub(depth as i32, -1) as usize, out);
    }
}

// ---------------------------------------------------------------------------
// Serialisation, matching `OracleDump.dumpClass` exactly.
// ---------------------------------------------------------------------------

fn encode_array<T>(items: &[T], encode: impl Fn(&T) -> String) -> String {
    let mut out = format!("{}:", items.len());
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str(&encode(item));
    }
    out
}

/// A reference array: every element is bracketed, `null` included.
fn encode_reference_array<T>(items: &[Option<T>]) -> String {
    encode_array(items, |item| match item {
        None => "[null]".to_string(),
        Some(_) => "[<ref>]".to_string(),
    })
}

fn encode_nullable_reference_array<T>(items: &Option<Vec<Option<T>>>) -> String {
    items
        .as_deref()
        .map(encode_reference_array)
        .unwrap_or_else(|| "null".to_string())
}

fn encode_string_array(items: &[Option<String>]) -> String {
    encode_array(items, |item| match item {
        None => "[null]".to_string(),
        Some(text) => format!("[\"{text}\"]"),
    })
}

fn encode_nullable_string_array(items: &Option<Vec<Option<String>>>) -> String {
    items
        .as_deref()
        .map(encode_string_array)
        .unwrap_or_else(|| "null".to_string())
}

fn encode_nullable_array<T>(items: &Option<Vec<T>>, encode: impl Fn(&T) -> String) -> String {
    items
        .as_deref()
        .map(|items| encode_array(items, encode))
        .unwrap_or_else(|| "null".to_string())
}

fn encode_reference<T>(value: &Option<T>) -> String {
    match value {
        None => "null".to_string(),
        Some(_) => "<ref>".to_string(),
    }
}

/// `OracleDump.dumpClass(Z1MeshLoader.class)`.
pub fn dump_z1_mesh_loader(dump: &mut crate::dump::Dump, state: &Z1MeshLoaderState) {
    dump.int("Z1MeshLoader.lastSpriteHeight", state.last_sprite_height);
    dump.int("Z1MeshLoader.lastSpriteWidth", state.last_sprite_width);
    dump.raw(
        "Z1MeshLoader.normalVertexArray",
        encode_reference(&state.normal_vertex_array),
    );
    dump.raw(
        "Z1MeshLoader.positionVertexArray",
        encode_reference(&state.position_vertex_array),
    );
    dump.raw(
        "Z1MeshLoader.sourceNormals",
        encode_nullable_array(&state.source_normals, |value| value.to_string()),
    );
    dump.int(
        "Z1MeshLoader.sourcePositionCount",
        state.source_position_count as i32,
    );
    dump.raw(
        "Z1MeshLoader.sourcePositions",
        encode_nullable_array(&state.source_positions, |value| value.to_string()),
    );
    dump.raw(
        "Z1MeshLoader.sourceTexCoords",
        encode_nullable_array(&state.source_tex_coords, |value| value.to_string()),
    );
    dump.raw(
        "Z1MeshLoader.submeshIndexBuffers",
        encode_nullable_reference_array(&state.submesh_index_buffers),
    );
    dump.raw(
        "Z1MeshLoader.submeshVertexIndicesScratch",
        encode_nullable_array(&state.submesh_vertex_indices_scratch, |value| {
            value.to_string()
        }),
    );
    dump.raw(
        "Z1MeshLoader.textureCache",
        encode_nullable_reference_array(&state.texture_cache),
    );
    dump.raw(
        "Z1MeshLoader.textureCacheEntryReused",
        encode_nullable_array(&state.texture_cache_entry_reused, |value| value.to_string()),
    );
    dump.int(
        "Z1MeshLoader.textureCacheInsertionIndex",
        state.texture_cache_insertion_index as i32,
    );
    dump.raw(
        "Z1MeshLoader.textureCacheNames",
        encode_nullable_string_array(&state.texture_cache_names),
    );
    dump.raw(
        "Z1MeshLoader.vertexBuffer",
        encode_reference(&state.vertex_buffer),
    );
}

/// `OracleDump.dumpClass(CharacterModelFactory.class)`.
pub fn dump_character_model_factory(
    dump: &mut crate::dump::Dump,
    state: &CharacterModelFactoryState,
) {
    dump.raw(
        "CharacterModelFactory.enemyVariantIdBySlot",
        encode_array(&state.enemy_variant_id_by_slot, |value| value.to_string()),
    );
    dump.raw(
        "CharacterModelFactory.enemyWeaponTypeBySlot",
        encode_array(&state.enemy_weapon_type_by_slot, |value| value.to_string()),
    );
    dump.raw(
        "CharacterModelFactory.scratchLight",
        encode_reference(&state.scratch_light),
    );
    dump.raw(
        "CharacterModelFactory.scratchMesh",
        encode_reference(&state.scratch_mesh),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use stalker_platform::MemoryResourceSource;

    /// `UNUSED` returns before reading either path or scene state. Exercise the
    /// actual scene-mutating dispatcher so a future refactor cannot replace
    /// that early return with a merely equivalent-looking effect description.
    #[test]
    fn unused_runtime_objects_do_not_touch_the_live_scene() {
        let resources = MemoryResourceSource::new();
        let mut runtime = Runtime::new(&resources);
        let mut world = World::default();
        world.object_types[0] = ObjectRegistryType::Unused.serialized_code();
        world.object_model_paths[0] = None;
        let root = world.scene_world.expect("class initializer creates World");
        let node_count = world.scene.len();
        let root_children = world.scene.get(root).children.clone();

        create_runtime_object(&mut runtime, &mut world, 0, 0, RuntimeObjectRole::Scenery);

        assert_eq!(world.scene.len(), node_count);
        assert_eq!(world.scene.get(root).children, root_children);
        assert!(runtime.log.is_empty());
    }

    /// The second placement of a cached scenery mesh preserves the retail
    /// defect: it reparents the actual node and overwrites its scale with 0.1,
    /// discarding the registry's scale. This is intentionally a test of the
    /// live `Scene`, not a parallel dispatch table.
    #[test]
    fn reused_scenery_mesh_is_reparented_at_the_retail_fixed_scale() {
        let resources = MemoryResourceSource::new();
        let mut runtime = Runtime::new(&resources);
        let mut world = World::default();
        world.object_types[0] = ObjectRegistryType::Z1Mesh.serialized_code();
        world.object_model_paths[0] = Some("unused-because-cached.z1".to_string());
        world.object_scales[0] = 2.5;
        let root = world.scene_world.expect("class initializer creates World");
        let old_parent = world.scene.create(NodeKind::Group);
        let mesh = world.scene.create(NodeKind::Mesh);
        world.scene.set_scale(mesh, 7.0, 8.0, 9.0);
        world.scene.set_rendering_enable(mesh, false);
        world.scene.add_child(old_parent, mesh);
        world.scenery_mesh_models[2] = Some(mesh);

        create_runtime_object(&mut runtime, &mut world, 0, 2, RuntimeObjectRole::Scenery);

        let placed = world.scene.get(mesh);
        assert_eq!(placed.parent, Some(root));
        assert_eq!(placed.scale, [0.1, 0.1, 0.1]);
        assert!(
            !placed.rendering_enabled,
            "the reused arm does not run the fresh mesh's setRenderingEnable call"
        );
        assert!(!world.scene.get(old_parent).children.contains(&mesh));
        assert_eq!(world.scene.get(root).children.last(), Some(&mesh));
        assert!(runtime.log.is_empty());
    }

    /// During the enemy loop the first boolean guard replaces the entire
    /// object-type/role dispatch. Even a deliberately invalid registry entry
    /// must therefore be treated as a character variant, and a failed template
    /// load is swallowed by the inner enemy-model catch rather than the outer
    /// `Type=/path` catch.
    #[test]
    fn enemy_loading_short_circuits_registry_dispatch_on_the_live_path() {
        let resources = MemoryResourceSource::new();
        let mut runtime = Runtime::new(&resources);
        let mut world = World {
            enemy_model_loading_active: true,
            ..World::default()
        };
        world.object_types[0] = ObjectRegistryType::Unknown.serialized_code();
        world.object_model_paths[0] = None;

        create_runtime_object(&mut runtime, &mut world, 0, 0, RuntimeObjectRole::Unknown);

        assert_eq!(runtime.characters.enemy_variant_id_by_slot[0], 0);
        assert!(world.enemy_model_groups[0].is_some());
        assert!(runtime
            .log
            .iter()
            .any(|line| line == "error enemy-model loading"));
        assert!(
            runtime.log.iter().all(|line| !line.starts_with("Type= ")),
            "the registry/path catch proves the short circuit was not taken: {:?}",
            runtime.log
        );
    }

    #[test]
    fn third_person_equipment_maps_the_three_long_guns_to_template_meshes() {
        use crate::character_model_factory::character_node_id;

        let mut world = World::default();
        let template = world.scene.create(NodeKind::Group);
        world.character_template_world = Some(template);
        for user_id in character_node_id::ENEMY_WEAPON_FIRST..=character_node_id::ENEMY_WEAPON_LAST
        {
            let mesh = world.scene.create(NodeKind::Mesh);
            world.scene.get_mut(mesh).user_id = user_id as u32;
            world.scene.add_child(template, mesh);
        }
        let player = world.scene.create(NodeKind::Group);
        world.scene.set_rendering_enable(player, false);
        world.third_person_player_group = Some(player);

        configure_third_person_player_equipment(&mut world, 0).expect("pistol slot");
        assert!(world.scene.get(player).children.is_empty());

        for (slot, expected_user_id) in [(1, 22), (2, 23), (3, 24)] {
            let previous_count = world.scene.get(player).children.len();
            configure_third_person_player_equipment(&mut world, slot).expect("long gun slot");
            let player_node = world.scene.get(player);
            assert_eq!(player_node.children.len(), previous_count + 1);
            let attached = *player_node.children.last().expect("attached weapon");
            assert_eq!(world.scene.get(attached).user_id, expected_user_id);
            assert_eq!(world.scene.get(attached).parent, Some(player));
        }

        let player_node = world.scene.get(player);
        assert!(player_node.rendering_enabled);
        assert_eq!(player_node.orientation_ops.len(), 1);
        assert_eq!(player_node.orientation_ops[0].angle_degrees, 0.0);
        assert_eq!(player_node.orientation_ops[0].axis, [0.0, 0.0, 0.0]);
        assert_eq!(world.scratch_mesh, None);
    }

    /// The five roles the level records use, plus the unknown fallback.
    #[test]
    fn the_interactive_role_is_an_outlier() {
        assert_eq!(RuntimeObjectRole::Interactive.serialized_code(), 100);
        assert_eq!(
            RuntimeObjectRole::from_serialized_code(100),
            RuntimeObjectRole::Interactive
        );
        assert_eq!(
            RuntimeObjectRole::from_serialized_code(5),
            RuntimeObjectRole::Unknown
        );
        for code in [0i8, 1, 2, 3, 4] {
            assert_ne!(
                RuntimeObjectRole::from_serialized_code(code),
                RuntimeObjectRole::Unknown
            );
        }
    }

    /// `-1` is `UNUSED`, not "unknown"; `-128` is the unknown sentinel.
    #[test]
    fn the_registry_type_codes_round_trip() {
        for code in [-1i8, 0, 1, 2, 3, 4] {
            let resolved = ObjectRegistryType::from_serialized_code(code);
            assert_ne!(resolved, ObjectRegistryType::Unknown, "code {code}");
            assert_eq!(resolved.serialized_code(), code);
        }
        assert_eq!(
            ObjectRegistryType::from_serialized_code(7),
            ObjectRegistryType::Unknown
        );
    }
}
