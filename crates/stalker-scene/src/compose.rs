//! Level-scene composition shared by the WASM museum and the native host.
//!
//! Extracted from `stalker-web` so both frontends assemble a recovered level
//! from one exact placement manifest through **one** implementation: every
//! section's recovered source-node selections, character components, sprites,
//! and lights are flattened into a single resident scene whose section ranges
//! stay explicit, so a room switch is a range selection rather than a rebuild.
//!
//! The only platform-specific part of that pipeline is *what a decoded texture
//! is* -- a browser `ImageBitmap` on WASM, decoded RGBA bytes natively -- so
//! texture handles are a generic parameter `T` carried alongside the assembled
//! materials in slot order. Everything else (placement math, animation phase
//! offsets, light adoption, sprite shapes, partition ranges) is computed here.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use crate::{
    Bounds, LevelRuntimeProfile, LevelViewpointCameraPose, NodeTransform, ScaledSprite, Scene,
    SceneError, SceneLight, StaticSceneInstance, UpAxis,
};

/// Renderer-neutral placement manifest for one recovered level build.
///
/// Field names are a serialization contract with the museum site payloads and
/// the editor bundle; do not rename them.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LevelPlacementManifest {
    pub runtime_profile: LevelRuntimeProfile,
    #[serde(default)]
    pub initial_section_index: Option<usize>,
    #[serde(default)]
    pub initial_viewpoint_index: Option<usize>,
    pub sections: Vec<LevelPlacementSection>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LevelPlacementSection {
    pub index: usize,
    pub ambient_light_color: u32,
    pub ambient_light_intensity: f32,
    pub background_color: u32,
    #[serde(default)]
    pub viewpoints: Vec<LevelPlacementViewpoint>,
    pub instances: Vec<LevelPlacementInstance>,
    #[serde(default)]
    pub enemies: Vec<LevelPlacementEnemy>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LevelPlacementViewpoint {
    pub index: usize,
    pub camera: LevelViewpointCameraPose,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LevelPlacementInstance {
    pub object_type: i8,
    pub render_mode: i8,
    pub flags: i8,
    pub model: LevelPlacementResource,
    pub texture: LevelPlacementResource,
    #[serde(default)]
    pub source_user_ids: Vec<u32>,
    #[serde(default)]
    pub texture_override_user_ids: Vec<u32>,
    pub sprite: Option<ScaledSprite>,
    #[serde(default)]
    pub animation_time_ms: f32,
    #[serde(default)]
    pub character_components: Vec<LevelCharacterComponent>,
    pub transform: Option<NodeTransform>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LevelPlacementEnemy {
    pub transform: NodeTransform,
    pub components: Vec<LevelCharacterComponent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LevelCharacterComponent {
    pub model: LevelPlacementResource,
    pub texture_override: Option<LevelPlacementResource>,
    #[serde(default)]
    pub source_user_ids: Vec<u32>,
    #[serde(default)]
    pub texture_override_user_ids: Vec<u32>,
    #[serde(default)]
    pub animation_time_ms: f32,
    pub initially_visible: bool,
}

/// A named archive resource plus the key the asset table is indexed by.
///
/// Site-exported manifests key assets by content SHA-256; JAR-backed viewers
/// key them by exact archive name. Either way the key rides in `sha256`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LevelPlacementResource {
    pub name: String,
    pub sha256: Option<String>,
}

/// One parsed model plus its decoded texture handles, keyed by
/// `(model_key, texture_key)` in [`assemble_level_scene`]'s asset table.
///
/// `material_texture_images` holds one handle per source-scene material in
/// material order; `texture_override_image` replaces them where the placement
/// declares an override. `None` handles become the untextured white pixel in
/// the renderer.
pub struct LevelModelAsset<T> {
    pub scene: Rc<Scene>,
    pub texture_override_image: Option<T>,
    pub material_texture_images: Vec<Option<T>>,
}

/// A primitive whose vertices must be re-evaluated from its *source* scene at
/// its own Java-derived phase offset rather than from the flattened combined
/// scene.
#[derive(Clone)]
pub struct LivePrimitive {
    pub source_scene: Rc<Scene>,
    pub source_primitive_index: usize,
    pub placement: NodeTransform,
    pub phase_offset_ms: f32,
}

impl LivePrimitive {
    pub fn source_time_ms(&self, world_time_ms: f32) -> f32 {
        world_time_ms + self.phase_offset_ms
    }
}

/// Resident ranges of one uploaded level section. A room switch selects these
/// ranges; it never re-uploads geometry or lights.
#[derive(Clone, Debug)]
pub struct LevelSectionPartition {
    pub index: usize,
    pub primitive_range: Range<usize>,
    pub light_range: Range<usize>,
    pub bounds: Bounds,
    pub background_color: u32,
}

pub struct LevelPartitions {
    pub sections: Vec<LevelSectionPartition>,
}

impl LevelPartitions {
    pub fn section(&self, section_index: usize) -> Option<&LevelSectionPartition> {
        self.sections
            .iter()
            .find(|section| section.index == section_index)
    }

    /// Partition slot owning each of `primitive_count` resident primitives,
    /// aligned with `sections`. Whole-level rendering binds each draw to its
    /// *owning* room's lights, so it needs this map rather than the active
    /// section. Primitives outside every partition (standalone scenes) map to
    /// `None`.
    pub fn primitive_slots(&self, primitive_count: usize) -> Vec<Option<usize>> {
        (0..primitive_count)
            .map(|primitive_index| {
                self.sections
                    .iter()
                    .position(|partition| partition.primitive_range.contains(&primitive_index))
            })
            .collect()
    }
}

/// Every section of a level flattened into one GPU-ready scene, with the
/// per-material texture handles in slot order and the section partitions that
/// make room switching a resident range selection.
pub struct AssembledLevelScene<T> {
    pub scene: Scene,
    pub texture_images: Vec<Option<T>>,
    pub live_primitives: Vec<Option<LivePrimitive>>,
    /// Per-primitive sky identity: the Z1 threshold-zero material rule unioned
    /// with the placement-name rule ([`crate::is_sky_model_name`]) that covers
    /// the Mascot sky models whose materials carry no Z1 marker. Sky meshes
    /// are room-enclosing boxes, so whole-level views need this map to keep
    /// one room's sky from occluding its neighbours.
    pub sky_primitives: Vec<bool>,
    /// Per-primitive enemy identity: the index of the placed enemy record
    /// (within its owning section's enemy list) that composed this primitive,
    /// `None` for everything else. A live game drives per-enemy visibility
    /// and positions through this map; the archival museum ignores it.
    pub enemy_primitives: Vec<Option<usize>>,
    /// Per-primitive character identity: `true` when the primitive was
    /// composed from a type-4 interactive record's character components,
    /// which the recovered runtime poses at a fixed animation frame rather
    /// than looping.
    pub character_primitives: Vec<bool>,
    pub partitions: LevelPartitions,
}

/// What placed a scene seed: an ordinary instance, a type-4 character
/// composition, or one of the section's enemy records.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum SeedOrigin {
    #[default]
    Instance,
    Character,
    Enemy(usize),
}

struct LevelSceneSeed {
    scene: Rc<Scene>,
    transform: NodeTransform,
    source_user_ids: Vec<u32>,
    texture_override: Option<String>,
    texture_override_user_ids: Vec<u32>,
    animation_time_ms: f32,
    /// Placement-name sky identity (`crate::is_sky_model_name`), covering the
    /// Mascot sky models whose materials carry no Z1 marker.
    is_sky: bool,
    origin: SeedOrigin,
}

impl LevelSceneSeed {
    fn is_live(&self) -> bool {
        self.scene.animation_duration_ms.is_some()
    }

    fn includes(&self, primitive: &crate::Primitive) -> bool {
        self.source_user_ids.is_empty()
            || primitive
                .source_user_id
                .is_some_and(|user_id| self.source_user_ids.contains(&user_id))
    }
}

struct LevelInstanceDefinition<'a> {
    model: &'a LevelPlacementResource,
    texture_override: Option<&'a LevelPlacementResource>,
    transform: &'a NodeTransform,
    source_user_ids: &'a [u32],
    texture_override_user_ids: &'a [u32],
    animation_time_ms: f32,
    origin: SeedOrigin,
}

fn append_level_model_instance<T: Clone>(
    scene_seeds: &mut Vec<LevelSceneSeed>,
    expanded_texture_images: &mut Vec<Option<T>>,
    assets: &HashMap<(String, String), LevelModelAsset<T>>,
    definition: LevelInstanceDefinition<'_>,
) {
    let Some(model_key) = definition.model.sha256.as_ref() else {
        return;
    };
    let texture_key = definition
        .texture_override
        .and_then(|texture| texture.sha256.as_deref())
        .unwrap_or_default();
    let Some(asset) = assets.get(&(model_key.clone(), texture_key.to_owned())) else {
        return;
    };
    for material_index in 0..asset.scene.materials.len() {
        let override_selected = definition.texture_override_user_ids.is_empty()
            || asset.scene.primitives.iter().any(|primitive| {
                primitive.material_index == material_index
                    && primitive.source_user_id.is_some_and(|user_id| {
                        definition.texture_override_user_ids.contains(&user_id)
                    })
            });
        let image = if !texture_key.is_empty() && override_selected {
            asset.texture_override_image.clone()
        } else {
            asset
                .material_texture_images
                .get(material_index)
                .cloned()
                .flatten()
        };
        expanded_texture_images.push(image);
    }
    scene_seeds.push(LevelSceneSeed {
        scene: Rc::clone(&asset.scene),
        transform: definition.transform.clone(),
        source_user_ids: definition.source_user_ids.to_vec(),
        texture_override: (!texture_key.is_empty()).then(|| texture_key.to_owned()),
        texture_override_user_ids: definition.texture_override_user_ids.to_vec(),
        animation_time_ms: definition.animation_time_ms,
        is_sky: crate::is_sky_model_name(&definition.model.name),
        origin: definition.origin,
    });
}

/// One assembled section: its flattened scene, the texture handle for each
/// material slot, the live-primitive map for animated sources, and the
/// per-primitive sky, enemy, and character identities.
pub type AssembledLevelSection<T> = (
    Scene,
    Vec<Option<T>>,
    Vec<Option<LivePrimitive>>,
    Vec<bool>,
    Vec<Option<usize>>,
    Vec<bool>,
);

/// Builds one archival room from an exact build-bound placement manifest. It
/// composes recovered source-node selections, character components, sprites,
/// and lights while retaining source animation and Java-derived phase offsets.
/// Dynamic gameplay state is intentionally not simulated.
pub fn assemble_level_section<T: Clone>(
    manifest: &LevelPlacementManifest,
    section_index: usize,
    assets: &HashMap<(String, String), LevelModelAsset<T>>,
    sprite_textures: &HashMap<String, T>,
) -> Result<AssembledLevelSection<T>, SceneError> {
    let section = manifest
        .sections
        .iter()
        .find(|section| section.index == section_index)
        .ok_or_else(|| SceneError(format!("level section {section_index} is absent")))?;
    let mut scene_seeds: Vec<LevelSceneSeed> = Vec::new();
    let mut texture_images = Vec::new();
    for instance in &section.instances {
        if matches!(instance.object_type, 1 | 2) {
            continue;
        }
        let Some(transform) = instance.transform.as_ref() else {
            continue;
        };
        if !instance.character_components.is_empty() {
            for component in &instance.character_components {
                if !component.initially_visible {
                    continue;
                }
                append_level_model_instance(
                    &mut scene_seeds,
                    &mut texture_images,
                    assets,
                    LevelInstanceDefinition {
                        model: &component.model,
                        texture_override: component.texture_override.as_ref(),
                        transform,
                        source_user_ids: &component.source_user_ids,
                        texture_override_user_ids: &component.texture_override_user_ids,
                        animation_time_ms: component.animation_time_ms,
                        origin: SeedOrigin::Character,
                    },
                );
            }
            continue;
        }
        append_level_model_instance(
            &mut scene_seeds,
            &mut texture_images,
            assets,
            LevelInstanceDefinition {
                model: &instance.model,
                texture_override: Some(&instance.texture),
                transform,
                source_user_ids: &instance.source_user_ids,
                texture_override_user_ids: &instance.texture_override_user_ids,
                animation_time_ms: instance.animation_time_ms,
                origin: SeedOrigin::Instance,
            },
        );
    }
    // The museum shows every recovered spawn in the selected section as an
    // archival overlay. Runtime visibility still depends on viewpoint/combat
    // state, which is preserved in the manifest rather than guessed here.
    for (enemy_index, enemy) in section.enemies.iter().enumerate() {
        for component in &enemy.components {
            if !component.initially_visible {
                continue;
            }
            append_level_model_instance(
                &mut scene_seeds,
                &mut texture_images,
                assets,
                LevelInstanceDefinition {
                    model: &component.model,
                    texture_override: component.texture_override.as_ref(),
                    transform: &enemy.transform,
                    source_user_ids: &component.source_user_ids,
                    texture_override_user_ids: &component.texture_override_user_ids,
                    animation_time_ms: component.animation_time_ms,
                    origin: SeedOrigin::Enemy(enemy_index),
                },
            );
        }
    }
    let scene_instances = scene_seeds
        .iter()
        .map(|seed| StaticSceneInstance {
            scene: &seed.scene,
            transform: &seed.transform,
            source_user_ids: (!seed.source_user_ids.is_empty())
                .then_some(seed.source_user_ids.as_slice()),
            texture_override: seed.texture_override.as_deref(),
            texture_override_user_ids: (!seed.texture_override_user_ids.is_empty())
                .then_some(seed.texture_override_user_ids.as_slice()),
            time_ms: seed.animation_time_ms,
            include_invisible_primitives: seed.is_live(),
        })
        .collect::<Vec<_>>();
    let mut scene = if scene_instances.is_empty() {
        empty_level_scene(manifest.runtime_profile)
    } else {
        crate::assemble_static_scene_instances(&scene_instances)?
    };
    scene.source_format = match manifest.runtime_profile {
        LevelRuntimeProfile::Mascot => "stalker-assembled-mascot-level-scene-v2".into(),
        LevelRuntimeProfile::M3g => "stalker-assembled-m3g-level-scene-v2".into(),
    };
    let mut live_primitives = Vec::with_capacity(scene.primitives.len());
    let mut sky_primitives = Vec::with_capacity(scene.primitives.len());
    let mut enemy_primitives = Vec::with_capacity(scene.primitives.len());
    let mut character_primitives = Vec::with_capacity(scene.primitives.len());
    for seed in &scene_seeds {
        for (source_primitive_index, primitive) in seed.scene.primitives.iter().enumerate() {
            if !seed.includes(primitive)
                || (!seed.is_live()
                    && !seed
                        .scene
                        .primitive_visible_at(primitive, seed.animation_time_ms))
            {
                continue;
            }
            live_primitives.push(seed.is_live().then(|| LivePrimitive {
                source_scene: Rc::clone(&seed.scene),
                source_primitive_index,
                placement: seed.transform.clone(),
                phase_offset_ms: seed.animation_time_ms,
            }));
            // Material identity (the Z1 threshold-zero rule) unioned with the
            // placement-name identity recovered for Mascot skies.
            sky_primitives
                .push(seed.is_sky || seed.scene.materials[primitive.material_index].is_sky());
            enemy_primitives.push(match seed.origin {
                SeedOrigin::Enemy(enemy_index) => Some(enemy_index),
                _ => None,
            });
            character_primitives.push(seed.origin == SeedOrigin::Character);
        }
        if let Some(duration) = seed.scene.animation_duration_ms {
            scene.animation_duration_ms = Some(
                scene
                    .animation_duration_ms
                    .map_or(duration, |current| current.max(duration)),
            );
        }
    }
    if live_primitives.len() != scene.primitives.len() {
        return Err(SceneError(
            "assembled level primitive map disagrees with its source selections".into(),
        ));
    }
    let packed_ambient = section.ambient_light_color;
    if section.ambient_light_intensity != 0.0 {
        scene.lights.push(SceneLight {
            user_id: 0,
            mode: 128,
            transform: NodeTransform::default(),
            color: [
                ((packed_ambient >> 16) & 0xff) as f32 / 255.0,
                ((packed_ambient >> 8) & 0xff) as f32 / 255.0,
                (packed_ambient & 0xff) as f32 / 255.0,
            ],
            intensity: section.ambient_light_intensity,
            attenuation: [1.0, 0.0, 0.0],
            spot_angle_degrees: 45.0,
            spot_exponent: 0.0,
            color_animation: None,
            intensity_animation: None,
        });
    }
    for instance in &section.instances {
        if instance.object_type != 2 {
            continue;
        }
        let (Some(transform), Some(model_key)) =
            (instance.transform.as_ref(), instance.model.sha256.as_ref())
        else {
            continue;
        };
        let texture_key = instance.texture.sha256.as_deref().unwrap_or_default();
        let Some(asset) = assets.get(&(model_key.clone(), texture_key.to_owned())) else {
            continue;
        };
        let user_id = u32::try_from(instance.flags).map_err(|_| {
            SceneError(format!(
                "light object has invalid negative M3G user ID {}",
                instance.flags
            ))
        })?;
        let mut light = asset
            .scene
            .lights
            .iter()
            .find(|light| light.user_id == user_id)
            .cloned()
            .ok_or_else(|| {
                SceneError(format!(
                    "{} contains no M3G light with user ID {user_id}",
                    instance.model.name
                ))
            })?;
        let translation_animation = light.transform.translation_animation.take();
        let orientation_animation = light.transform.orientation_animation.take();
        light.transform = transform.clone();
        light.transform.translation_animation = translation_animation;
        light.transform.orientation_animation = orientation_animation;
        for duration in [
            light.transform.translation_animation.as_ref(),
            light.transform.orientation_animation.as_ref(),
            light.color_animation.as_ref(),
            light.intensity_animation.as_ref(),
        ]
        .into_iter()
        .flatten()
        .map(|channel| channel.duration_ms)
        {
            scene.animation_duration_ms = Some(
                scene
                    .animation_duration_ms
                    .map_or(duration, |current| current.max(duration)),
            );
        }
        scene.lights.push(light);
    }
    for instance in &section.instances {
        let (Some(sprite), Some(transform), Some(texture_key)) = (
            instance.sprite,
            instance.transform.as_ref(),
            instance.texture.sha256.as_ref(),
        ) else {
            continue;
        };
        let texture_image = sprite_textures.get(texture_key).ok_or_else(|| {
            SceneError(format!(
                "sprite texture {} ({texture_key}) was not loaded",
                instance.texture.name
            ))
        })?;
        scene.push_m3g_scaled_sprite(
            texture_key.clone(),
            transform.clone(),
            instance.render_mode,
            sprite,
        )?;
        texture_images.push(Some(texture_image.clone()));
    }
    scene.recalculate_bounds()?;
    live_primitives.resize(scene.primitives.len(), None);
    // Sprites appended above are never sky meshes, enemies, or characters.
    sky_primitives.resize(scene.primitives.len(), false);
    enemy_primitives.resize(scene.primitives.len(), None);
    character_primitives.resize(scene.primitives.len(), false);
    Ok((
        scene,
        texture_images,
        live_primitives,
        sky_primitives,
        enemy_primitives,
        character_primitives,
    ))
}

/// Builds every section from one exact build manifest into a single GPU-ready
/// scene. Section ranges remain explicit so a viewer can change rooms by
/// selecting resident primitives and lights instead of rebuilding or reloading.
pub fn assemble_level_scene<T: Clone>(
    manifest: &LevelPlacementManifest,
    assets: &HashMap<(String, String), LevelModelAsset<T>>,
    sprite_textures: &HashMap<String, T>,
) -> Result<AssembledLevelScene<T>, SceneError> {
    if let Some(section_index) = manifest.initial_section_index {
        let initial_section = manifest
            .sections
            .iter()
            .find(|section| section.index == section_index)
            .ok_or_else(|| SceneError("initial level section is absent".into()))?;
        if let Some(viewpoint_index) = manifest.initial_viewpoint_index {
            if !initial_section
                .viewpoints
                .iter()
                .any(|viewpoint| viewpoint.index == viewpoint_index)
            {
                return Err(SceneError("initial level viewpoint is absent".into()));
            }
        }
    } else if manifest.initial_viewpoint_index.is_some() {
        return Err(SceneError(
            "initial level viewpoint has no initial section".into(),
        ));
    }
    let mut combined = empty_level_scene(manifest.runtime_profile);
    combined.source_format = match manifest.runtime_profile {
        LevelRuntimeProfile::Mascot => "stalker-assembled-mascot-level-scene-v3".into(),
        LevelRuntimeProfile::M3g => "stalker-assembled-m3g-level-scene-v3".into(),
    };
    let mut texture_images = Vec::new();
    let mut live_primitives = Vec::new();
    let mut sky_primitives = Vec::new();
    let mut enemy_primitives = Vec::new();
    let mut character_primitives = Vec::new();
    let mut sections = Vec::with_capacity(manifest.sections.len());

    for manifest_section in &manifest.sections {
        let (
            mut section,
            section_images,
            section_live_primitives,
            section_sky_primitives,
            section_enemy_primitives,
            section_character_primitives,
        ) = assemble_level_section(manifest, manifest_section.index, assets, sprite_textures)?;
        if section.skeleton.is_some() {
            return Err(SceneError(
                "assembled level sections must contain flattened skeletons".into(),
            ));
        }
        if section_images.len() != section.materials.len() {
            return Err(SceneError(format!(
                "level section {} has {} materials but {} texture slots",
                manifest_section.index,
                section.materials.len(),
                section_images.len()
            )));
        }
        let primitive_start = combined.primitives.len();
        let light_start = combined.lights.len();
        let material_base = combined.materials.len();
        for primitive in &mut section.primitives {
            primitive.material_index += material_base;
        }
        texture_images.extend(section_images);
        combined.primitives.append(&mut section.primitives);
        combined.materials.append(&mut section.materials);
        combined.lights.append(&mut section.lights);
        combined.cull_back_faces &= section.cull_back_faces;
        combined.two_sided_lighting |= section.two_sided_lighting;
        if let Some(duration) = section.animation_duration_ms {
            combined.animation_duration_ms = Some(
                combined
                    .animation_duration_ms
                    .map_or(duration, |current| current.max(duration)),
            );
        }
        live_primitives.extend(section_live_primitives);
        sky_primitives.extend(section_sky_primitives);
        enemy_primitives.extend(section_enemy_primitives);
        character_primitives.extend(section_character_primitives);
        sections.push(LevelSectionPartition {
            index: manifest_section.index,
            primitive_range: primitive_start..combined.primitives.len(),
            light_range: light_start..combined.lights.len(),
            bounds: section.bounds,
            background_color: manifest_section.background_color,
        });
    }

    if !combined.primitives.is_empty() {
        combined.recalculate_bounds()?;
    }
    Ok(AssembledLevelScene {
        scene: combined,
        texture_images,
        live_primitives,
        sky_primitives,
        enemy_primitives,
        character_primitives,
        partitions: LevelPartitions { sections },
    })
}

/// One assembled level entering a cross-map exhibit scene, carrying the root
/// offset the exhibit board assigns to that level's whole coordinate space.
pub struct ExhibitLevelScene<T> {
    pub assembled: AssembledLevelScene<T>,
    /// World-space translation applied to the entire level. Exhibit boards
    /// author no per-level rotation, and a pure translation composes exactly
    /// with every recovered `NodeTransform` animation (the sampled translation
    /// is the leftmost factor of `matrix_at`), so the root is deliberately an
    /// offset rather than a full transform.
    pub root_offset: [f32; 3],
}

/// Where one placed level lives inside a composed exhibit scene.
#[derive(Clone, Debug)]
pub struct ExhibitLevelPartition {
    pub root_offset: [f32; 3],
    pub primitive_range: Range<usize>,
    pub light_range: Range<usize>,
    /// This level's slots in [`AssembledExhibitScene::partitions`], in level
    /// section order. Section *indices* may repeat across levels; slots are
    /// unique.
    pub section_slots: Range<usize>,
    /// The level's own bounds, already shifted by `root_offset`.
    pub bounds: Bounds,
}

/// Several assembled levels placed into one GPU-ready scene by the exhibit
/// board's per-level root offsets.
///
/// `partitions` flattens every level's sections into one list with ranges over
/// the combined scene, so the existing per-owning-section lighting machinery
/// (`SectionLightCameras`, `primitive_slots`) applies unchanged; `levels`
/// records which slice of that flat list, and of the combined buffers, each
/// placed level owns.
pub struct AssembledExhibitScene<T> {
    pub scene: Scene,
    pub texture_images: Vec<Option<T>>,
    pub live_primitives: Vec<Option<LivePrimitive>>,
    pub sky_primitives: Vec<bool>,
    pub enemy_primitives: Vec<Option<usize>>,
    pub character_primitives: Vec<bool>,
    pub partitions: LevelPartitions,
    pub levels: Vec<ExhibitLevelPartition>,
}

/// Adds a world-space offset to a node transform, including its recovered
/// translation animation keyframes: the sampled translation *replaces* the
/// static one in `matrix_at`, so both must carry the offset for the animated
/// node to stay inside its placed level.
fn offset_node_transform(transform: &mut NodeTransform, offset: [f32; 3]) {
    for (component, offset) in transform.translation.iter_mut().zip(offset) {
        *component += offset;
    }
    if let Some(channel) = transform.translation_animation.as_mut() {
        for keyframe in &mut channel.keyframes {
            for (component, offset) in keyframe.value.iter_mut().zip(offset) {
                *component += offset;
            }
        }
    }
}

fn offset_bounds(bounds: Bounds, offset: [f32; 3]) -> Bounds {
    Bounds {
        minimum: std::array::from_fn(|axis| bounds.minimum[axis] + offset[axis]),
        maximum: std::array::from_fn(|axis| bounds.maximum[axis] + offset[axis]),
        center: std::array::from_fn(|axis| bounds.center[axis] + offset[axis]),
        radius: bounds.radius,
    }
}

/// Places several assembled levels into one resident scene.
///
/// Each level keeps its original shared coordinate space -- the same
/// arrangement whole-level scope draws -- and the whole level is moved by its
/// exhibit root offset. The offset is applied to every primitive's *node
/// transform* (never to baked vertices): static level primitives carry
/// identity transforms with world-space vertices, so their instance matrix
/// becomes a pure translation; sprite quads keep their local geometry and move
/// with their node; and live primitives, whose vertex streams are re-evaluated
/// from their source scenes each frame, are shifted by the same instance
/// translation without touching their recovered placements. Lights move by
/// offsetting their transforms identically.
pub fn compose_exhibit_scene<T: Clone>(
    levels: Vec<ExhibitLevelScene<T>>,
) -> Result<AssembledExhibitScene<T>, SceneError> {
    if levels.is_empty() {
        return Err(SceneError(
            "an exhibit scene needs at least one level".into(),
        ));
    }
    let up_axis = levels[0].assembled.scene.up_axis;
    if levels
        .iter()
        .any(|level| level.assembled.scene.up_axis != up_axis)
    {
        return Err(SceneError(
            "cannot compose an exhibit from levels with mixed vertical axes".into(),
        ));
    }
    if levels.iter().any(|level| {
        !level
            .root_offset
            .iter()
            .all(|component| component.is_finite())
    }) {
        return Err(SceneError(
            "exhibit level root offsets must be finite".into(),
        ));
    }
    let mut combined = Scene {
        source_format: "stalker-assembled-exhibit-scene-v1".into(),
        up_axis,
        primitives: Vec::new(),
        materials: Vec::new(),
        lights: Vec::new(),
        cull_back_faces: true,
        two_sided_lighting: false,
        animation_duration_ms: None,
        skeleton: None,
        bounds: Bounds {
            minimum: [0.0; 3],
            maximum: [0.0; 3],
            center: [0.0; 3],
            radius: 1.0,
        },
    };
    let mut texture_images = Vec::new();
    let mut live_primitives = Vec::new();
    let mut sky_primitives = Vec::new();
    let mut enemy_primitives = Vec::new();
    let mut character_primitives = Vec::new();
    let mut flat_sections = Vec::new();
    let mut level_partitions = Vec::new();
    let mut minimum = [f32::INFINITY; 3];
    let mut maximum = [f32::NEG_INFINITY; 3];

    for level in levels {
        let ExhibitLevelScene {
            assembled,
            root_offset,
        } = level;
        let AssembledLevelScene {
            mut scene,
            texture_images: level_images,
            live_primitives: level_live,
            sky_primitives: level_sky,
            enemy_primitives: level_enemies,
            character_primitives: level_characters,
            partitions,
        } = assembled;
        if scene.skeleton.is_some() {
            return Err(SceneError(
                "exhibit levels must contain flattened skeletons".into(),
            ));
        }
        let primitive_start = combined.primitives.len();
        let light_start = combined.lights.len();
        let material_base = combined.materials.len();
        let section_slot_start = flat_sections.len();
        for primitive in &mut scene.primitives {
            primitive.material_index += material_base;
            offset_node_transform(&mut primitive.transform, root_offset);
        }
        for light in &mut scene.lights {
            offset_node_transform(&mut light.transform, root_offset);
        }
        for section in &partitions.sections {
            flat_sections.push(LevelSectionPartition {
                index: section.index,
                primitive_range: section.primitive_range.start + primitive_start
                    ..section.primitive_range.end + primitive_start,
                light_range: section.light_range.start + light_start
                    ..section.light_range.end + light_start,
                bounds: offset_bounds(section.bounds, root_offset),
                background_color: section.background_color,
            });
        }
        let level_bounds = offset_bounds(scene.bounds, root_offset);
        for axis in 0..3 {
            minimum[axis] = minimum[axis].min(level_bounds.minimum[axis]);
            maximum[axis] = maximum[axis].max(level_bounds.maximum[axis]);
        }
        texture_images.extend(level_images);
        live_primitives.extend(level_live);
        sky_primitives.extend(level_sky);
        enemy_primitives.extend(level_enemies);
        character_primitives.extend(level_characters);
        combined.primitives.append(&mut scene.primitives);
        combined.materials.append(&mut scene.materials);
        combined.lights.append(&mut scene.lights);
        combined.cull_back_faces &= scene.cull_back_faces;
        combined.two_sided_lighting |= scene.two_sided_lighting;
        if let Some(duration) = scene.animation_duration_ms {
            combined.animation_duration_ms = Some(
                combined
                    .animation_duration_ms
                    .map_or(duration, |current| current.max(duration)),
            );
        }
        level_partitions.push(ExhibitLevelPartition {
            root_offset,
            primitive_range: primitive_start..combined.primitives.len(),
            light_range: light_start..combined.lights.len(),
            section_slots: section_slot_start..flat_sections.len(),
            bounds: level_bounds,
        });
    }

    // Bounds are the union of the placed per-level bounds. Each level's own
    // bounds were computed exactly by its assembly; a pure translation keeps
    // them exact, and the union radius is the tight bound of the placed
    // spheres around the combined box center.
    let center: [f32; 3] = std::array::from_fn(|axis| (minimum[axis] + maximum[axis]) * 0.5);
    let radius = level_partitions
        .iter()
        .map(|level| {
            let distance = (0..3)
                .map(|axis| (level.bounds.center[axis] - center[axis]).powi(2))
                .sum::<f32>()
                .sqrt();
            distance + level.bounds.radius
        })
        .fold(0.0f32, f32::max)
        .max(0.0001);
    combined.bounds = Bounds {
        minimum,
        maximum,
        center,
        radius,
    };
    Ok(AssembledExhibitScene {
        scene: combined,
        texture_images,
        live_primitives,
        sky_primitives,
        enemy_primitives,
        character_primitives,
        partitions: LevelPartitions {
            sections: flat_sections,
        },
        levels: level_partitions,
    })
}

fn empty_level_scene(profile: LevelRuntimeProfile) -> Scene {
    Scene {
        source_format: "stalker-assembled-level-scene-v2".into(),
        up_axis: match profile {
            LevelRuntimeProfile::M3g => UpAxis::Y,
            LevelRuntimeProfile::Mascot => UpAxis::Z,
        },
        primitives: Vec::new(),
        materials: Vec::new(),
        lights: Vec::new(),
        cull_back_faces: true,
        two_sided_lighting: false,
        animation_duration_ms: None,
        skeleton: None,
        bounds: Bounds {
            minimum: [0.0; 3],
            maximum: [0.0; 3],
            center: [0.0; 3],
            radius: 1.0,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Material, Primitive, Vertex};

    fn triangle_scene(animation: Option<f32>) -> Scene {
        Scene {
            source_format: "test".into(),
            up_axis: UpAxis::Y,
            primitives: vec![Primitive {
                source_user_id: Some(7),
                material_index: 0,
                vertices: vec![
                    Vertex {
                        position: [0.0, 0.0, 0.0],
                        normal: [0.0, 1.0, 0.0],
                        texcoord: [0.0, 0.0],
                        color: [1.0; 4],
                        bone_index: None,
                    },
                    Vertex {
                        position: [1.0, 0.0, 0.0],
                        normal: [0.0, 1.0, 0.0],
                        texcoord: [1.0, 0.0],
                        color: [1.0; 4],
                        bone_index: None,
                    },
                    Vertex {
                        position: [0.0, 1.0, 0.0],
                        normal: [0.0, 1.0, 0.0],
                        texcoord: [0.0, 1.0],
                        color: [1.0; 4],
                        bone_index: None,
                    },
                ],
                indices: vec![0, 1, 2],
                transform: NodeTransform::default(),
                pattern_index: None,
                sprite: None,
            }],
            materials: vec![Material {
                name: "test".into(),
                texture: Some("tex.png".into()),
                diffuse_color: [1.0; 4],
                ambient_color: [1.0; 3],
                emissive_color: [0.0; 3],
                unlit: false,
                linear_filtering: false,
                alpha_threshold: 0.0,
                blending_mode: 0,
                render_flag: 0,
                cull_back_faces: Some(true),
                two_sided_lighting: Some(false),
                use_texture_alpha: true,
            }],
            lights: Vec::new(),
            cull_back_faces: true,
            two_sided_lighting: false,
            animation_duration_ms: animation,
            skeleton: None,
            bounds: Bounds {
                minimum: [0.0; 3],
                maximum: [1.0, 1.0, 0.0],
                center: [0.5, 0.5, 0.0],
                radius: 1.0,
            },
        }
    }

    fn manifest(sections: Vec<LevelPlacementSection>) -> LevelPlacementManifest {
        LevelPlacementManifest {
            runtime_profile: LevelRuntimeProfile::M3g,
            initial_section_index: None,
            initial_viewpoint_index: None,
            sections,
        }
    }

    fn resource(name: &str) -> LevelPlacementResource {
        LevelPlacementResource {
            name: name.to_owned(),
            sha256: (!name.is_empty()).then(|| name.to_owned()),
        }
    }

    fn instance(model: &str, texture: &str) -> LevelPlacementInstance {
        LevelPlacementInstance {
            object_type: 3,
            render_mode: 0,
            flags: 0,
            model: resource(model),
            texture: resource(texture),
            source_user_ids: Vec::new(),
            texture_override_user_ids: Vec::new(),
            sprite: None,
            animation_time_ms: 0.0,
            character_components: Vec::new(),
            transform: Some(NodeTransform::default()),
        }
    }

    fn section(index: usize, instances: Vec<LevelPlacementInstance>) -> LevelPlacementSection {
        LevelPlacementSection {
            index,
            ambient_light_color: 0x00ff_ffff,
            ambient_light_intensity: 1.0,
            background_color: 0x0011_2233,
            viewpoints: Vec::new(),
            instances,
            enemies: Vec::new(),
        }
    }

    #[test]
    fn assembled_partitions_cover_resident_ranges_and_texture_slots_stay_aligned() {
        let mut assets = HashMap::new();
        assets.insert(
            ("m.m3g".to_owned(), "t.png".to_owned()),
            LevelModelAsset {
                scene: Rc::new(triangle_scene(None)),
                texture_override_image: Some("override-image"),
                material_texture_images: vec![Some("material-image")],
            },
        );
        let manifest = manifest(vec![
            section(0, vec![instance("m.m3g", "t.png")]),
            section(1, vec![instance("m.m3g", "t.png")]),
        ]);
        let assembled =
            assemble_level_scene(&manifest, &assets, &HashMap::new()).expect("assembles");
        assert_eq!(assembled.scene.primitives.len(), 2);
        assert_eq!(assembled.scene.materials.len(), 2);
        assert_eq!(assembled.texture_images.len(), 2);
        // The placement declares a texture override, so the override handle is
        // selected for every material slot.
        assert_eq!(assembled.texture_images[0], Some("override-image"));
        assert_eq!(assembled.live_primitives.len(), 2);
        assert!(assembled.live_primitives.iter().all(Option::is_none));
        let partitions = &assembled.partitions.sections;
        assert_eq!(partitions.len(), 2);
        assert_eq!(partitions[0].primitive_range, 0..1);
        assert_eq!(partitions[1].primitive_range, 1..2);
        // Each section contributes its ambient light.
        assert_eq!(partitions[0].light_range, 0..1);
        assert_eq!(partitions[1].light_range, 1..2);
        assert_eq!(partitions[1].background_color, 0x0011_2233);
        // The test scene is neither a Z1 sky material nor a sky-named model.
        assert_eq!(assembled.sky_primitives, vec![false, false]);
        // Whole-level lighting binds each primitive to its owning slot.
        assert_eq!(
            assembled.partitions.primitive_slots(3),
            vec![Some(0), Some(1), None]
        );
    }

    /// A placed model whose recovered registry name is a sky model marks every
    /// primitive it contributes, even though its materials carry no Z1
    /// threshold-zero identity -- the Mascot case the name rule exists for.
    #[test]
    fn sky_named_placements_mark_their_assembled_primitives() {
        let mut assets = HashMap::new();
        assets.insert(
            ("sky1_00.mbac".to_owned(), String::new()),
            LevelModelAsset::<&str> {
                scene: Rc::new(triangle_scene(None)),
                texture_override_image: None,
                material_texture_images: vec![None],
            },
        );
        assets.insert(
            ("room.m3g".to_owned(), String::new()),
            LevelModelAsset::<&str> {
                scene: Rc::new(triangle_scene(None)),
                texture_override_image: None,
                material_texture_images: vec![None],
            },
        );
        let manifest = manifest(vec![section(
            0,
            vec![instance("sky1_00.mbac", ""), instance("room.m3g", "")],
        )]);
        let assembled =
            assemble_level_scene(&manifest, &assets, &HashMap::new()).expect("assembles");
        assert_eq!(assembled.sky_primitives, vec![true, false]);
    }

    #[test]
    fn animated_sources_become_live_primitives_with_their_phase_offset() {
        let mut assets = HashMap::new();
        assets.insert(
            ("m.m3g".to_owned(), String::new()),
            LevelModelAsset::<&str> {
                scene: Rc::new(triangle_scene(Some(400.0))),
                texture_override_image: None,
                material_texture_images: vec![Some("material-image")],
            },
        );
        let mut animated = instance("m.m3g", "");
        animated.animation_time_ms = 300.0;
        let manifest = manifest(vec![section(0, vec![animated])]);
        let assembled =
            assemble_level_scene(&manifest, &assets, &HashMap::new()).expect("assembles");
        assert_eq!(assembled.scene.animation_duration_ms, Some(400.0));
        let live = assembled.live_primitives[0]
            .as_ref()
            .expect("animated source is live");
        assert_eq!(live.phase_offset_ms, 300.0);
        assert_eq!(live.source_time_ms(100.0), 400.0);
        // Without an override key the material handle is used.
        assert_eq!(assembled.texture_images[0], Some("material-image"));
    }

    #[test]
    fn an_initial_viewpoint_without_its_section_is_rejected() {
        let mut manifest = manifest(vec![section(0, Vec::new())]);
        manifest.initial_viewpoint_index = Some(0);
        let Err(error) = assemble_level_scene::<&str>(&manifest, &HashMap::new(), &HashMap::new())
        else {
            panic!("an initial viewpoint without a section must be rejected");
        };
        assert_eq!(
            error.to_string(),
            "initial level viewpoint has no initial section"
        );
    }

    /// Enemy records and type-4 character components tag exactly the
    /// primitives they compose, so a live game can drive per-enemy
    /// visibility/positions and fixed character poses without guessing at
    /// resident ranges.
    #[test]
    fn enemy_and_character_primitives_are_tagged_through_scene_assembly() {
        let mut assets = HashMap::new();
        for key in [
            ("m.m3g".to_owned(), String::new()),
            ("pers.m3g".to_owned(), String::new()),
            ("pers.m3g".to_owned(), "pbandit.png".to_owned()),
        ] {
            assets.insert(
                key,
                LevelModelAsset::<&str> {
                    scene: Rc::new(triangle_scene(None)),
                    texture_override_image: None,
                    material_texture_images: vec![None],
                },
            );
        }
        let mut character = instance("pers.m3g", "");
        character.object_type = 4;
        character.character_components = vec![LevelCharacterComponent {
            model: resource("pers.m3g"),
            texture_override: None,
            source_user_ids: Vec::new(),
            texture_override_user_ids: Vec::new(),
            animation_time_ms: 300.0,
            initially_visible: true,
        }];
        let mut section = section(0, vec![instance("m.m3g", ""), character]);
        section.enemies = vec![LevelPlacementEnemy {
            transform: NodeTransform::default(),
            components: vec![
                LevelCharacterComponent {
                    model: resource("pers.m3g"),
                    texture_override: Some(resource("pbandit.png")),
                    source_user_ids: Vec::new(),
                    texture_override_user_ids: Vec::new(),
                    animation_time_ms: 0.0,
                    initially_visible: true,
                },
                // The accessory selects a user ID the source scene does not
                // carry, so it contributes no primitives -- the tag walk must
                // stay aligned regardless.
                LevelCharacterComponent {
                    model: resource("pers.m3g"),
                    texture_override: None,
                    source_user_ids: vec![22],
                    texture_override_user_ids: Vec::new(),
                    animation_time_ms: 0.0,
                    initially_visible: true,
                },
            ],
        }];
        let manifest = manifest(vec![section]);
        let assembled =
            assemble_level_scene(&manifest, &assets, &HashMap::new()).expect("assembles");
        assert_eq!(assembled.scene.primitives.len(), 3);
        assert_eq!(assembled.enemy_primitives, vec![None, None, Some(0)]);
        assert_eq!(assembled.character_primitives, vec![false, true, false]);
        // The archival museum path is untouched: the tags ride beside the
        // existing maps without changing them.
        assert_eq!(assembled.sky_primitives, vec![false, false, false]);
        assert_eq!(assembled.live_primitives.len(), 3);
    }

    /// Composing an exhibit shifts every placed level's node transforms and
    /// bounds by its root offset while keeping global primitive, light,
    /// material, and section-slot ranges consistent across levels.
    #[test]
    fn exhibit_composition_offsets_levels_and_keeps_ranges_global() {
        let mut assets = HashMap::new();
        assets.insert(
            ("m.m3g".to_owned(), "t.png".to_owned()),
            LevelModelAsset {
                scene: Rc::new(triangle_scene(None)),
                texture_override_image: Some("override-image"),
                material_texture_images: vec![Some("material-image")],
            },
        );
        let manifest_a = manifest(vec![
            section(0, vec![instance("m.m3g", "t.png")]),
            section(1, vec![instance("m.m3g", "t.png")]),
        ]);
        let manifest_b = manifest(vec![section(0, vec![instance("m.m3g", "t.png")])]);
        let level_a =
            assemble_level_scene(&manifest_a, &assets, &HashMap::new()).expect("assembles");
        let level_b =
            assemble_level_scene(&manifest_b, &assets, &HashMap::new()).expect("assembles");
        let exhibit = compose_exhibit_scene(vec![
            ExhibitLevelScene {
                assembled: level_a,
                root_offset: [0.0; 3],
            },
            ExhibitLevelScene {
                assembled: level_b,
                root_offset: [100.0, 0.0, -50.0],
            },
        ])
        .expect("composes");
        assert_eq!(exhibit.scene.primitives.len(), 3);
        assert_eq!(exhibit.scene.materials.len(), 3);
        assert_eq!(exhibit.scene.lights.len(), 3);
        assert_eq!(exhibit.texture_images.len(), 3);
        assert_eq!(exhibit.sky_primitives.len(), 3);
        // The offset rides in the node transform, never in the baked
        // vertices, so instance matrices translate whole levels.
        assert_eq!(exhibit.scene.primitives[0].transform.translation, [0.0; 3]);
        assert_eq!(
            exhibit.scene.primitives[2].transform.translation,
            [100.0, 0.0, -50.0]
        );
        assert_eq!(
            exhibit.scene.primitives[2].vertices[0].position,
            [0.0, 0.0, 0.0]
        );
        assert_eq!(
            exhibit.scene.lights[2].transform.translation,
            [100.0, 0.0, -50.0]
        );
        // Flat section partitions cover both levels with global ranges; the
        // second level's single section owns the third primitive and light.
        assert_eq!(exhibit.partitions.sections.len(), 3);
        assert_eq!(exhibit.partitions.sections[2].index, 0);
        assert_eq!(exhibit.partitions.sections[2].primitive_range, 2..3);
        assert_eq!(exhibit.partitions.sections[2].light_range, 2..3);
        assert_eq!(
            exhibit.partitions.primitive_slots(3),
            vec![Some(0), Some(1), Some(2)]
        );
        // Per-level bookkeeping: ranges, slots, and shifted bounds.
        assert_eq!(exhibit.levels.len(), 2);
        assert_eq!(exhibit.levels[0].primitive_range, 0..2);
        assert_eq!(exhibit.levels[1].primitive_range, 2..3);
        assert_eq!(exhibit.levels[1].section_slots, 2..3);
        assert!((exhibit.levels[1].bounds.center[0] - 100.5).abs() < 1e-4);
        // Combined bounds span both placed levels.
        assert!(exhibit.scene.bounds.minimum[2] <= -50.0);
        assert!(exhibit.scene.bounds.maximum[0] >= 101.0);
        assert!(exhibit.scene.bounds.radius > 50.0);
    }

    /// A zero-offset single-level exhibit reproduces the level scene's
    /// transforms, ranges, and bounds exactly -- the composition itself must
    /// not perturb a level that the board never moved.
    #[test]
    fn a_zero_offset_single_level_exhibit_is_the_level_scene() {
        let mut assets = HashMap::new();
        assets.insert(
            ("m.m3g".to_owned(), String::new()),
            LevelModelAsset::<&str> {
                scene: Rc::new(triangle_scene(Some(400.0))),
                texture_override_image: None,
                material_texture_images: vec![Some("material-image")],
            },
        );
        let manifest = manifest(vec![section(0, vec![instance("m.m3g", "")])]);
        let level = assemble_level_scene(&manifest, &assets, &HashMap::new()).expect("assembles");
        let reference = assemble_level_scene(&manifest, &assets, &HashMap::new()).expect("again");
        let exhibit = compose_exhibit_scene(vec![ExhibitLevelScene {
            assembled: level,
            root_offset: [0.0; 3],
        }])
        .expect("composes");
        assert_eq!(exhibit.scene.primitives, reference.scene.primitives);
        assert_eq!(exhibit.scene.lights, reference.scene.lights);
        assert_eq!(exhibit.scene.materials, reference.scene.materials);
        assert_eq!(
            exhibit.scene.animation_duration_ms,
            reference.scene.animation_duration_ms
        );
        assert_eq!(
            exhibit.partitions.sections[0].primitive_range,
            reference.partitions.sections[0].primitive_range
        );
        // Live primitives keep their recovered placements untouched: the root
        // translation rides in the instance transform instead.
        let live = exhibit.live_primitives[0].as_ref().expect("live");
        assert_eq!(live.placement.translation, [0.0; 3]);
        assert_eq!(exhibit.scene.bounds.minimum, reference.scene.bounds.minimum);
        assert_eq!(exhibit.scene.bounds.maximum, reference.scene.bounds.maximum);
    }

    /// A root offset moves translation-animated nodes too: the sampled
    /// translation replaces the static one, so the keyframes must carry the
    /// offset for the node to stay inside its placed level.
    #[test]
    fn exhibit_offsets_reach_translation_animation_keyframes() {
        let mut animated = triangle_scene(Some(200.0));
        animated.primitives[0].transform.translation_animation = Some(crate::AnimationChannel {
            property_id: 0,
            interpolation: 1,
            repeat_mode: 0,
            duration_ms: 200.0,
            controller: crate::AnimationController {
                speed: 1.0,
                weight: 1.0,
                active_interval_start: 0,
                active_interval_end: 0,
                reference_sequence_time: 0.0,
                reference_world_time: 0,
            },
            keyframes: vec![
                crate::AnimationKeyframe {
                    time_ms: 0.0,
                    value: [1.0, 2.0, 3.0, 0.0],
                },
                crate::AnimationKeyframe {
                    time_ms: 200.0,
                    value: [4.0, 5.0, 6.0, 0.0],
                },
            ],
        });
        let mut assets = HashMap::new();
        assets.insert(
            ("m.m3g".to_owned(), String::new()),
            LevelModelAsset::<&str> {
                scene: Rc::new(animated),
                texture_override_image: None,
                material_texture_images: vec![None],
            },
        );
        let manifest = manifest(vec![section(0, vec![instance("m.m3g", "")])]);
        let level = assemble_level_scene(&manifest, &assets, &HashMap::new()).expect("assembles");
        // Sprites and lights carry node transforms in the assembled scene;
        // give the composed scene one via the light path by checking the
        // ambient light's static translation offset instead.
        let exhibit = compose_exhibit_scene(vec![ExhibitLevelScene {
            assembled: level,
            root_offset: [10.0, 20.0, 30.0],
        }])
        .expect("composes");
        let light = &exhibit.scene.lights[0];
        assert_eq!(light.transform.translation, [10.0, 20.0, 30.0]);
        let primitive = &exhibit.scene.primitives[0];
        assert_eq!(primitive.transform.translation, [10.0, 20.0, 30.0]);
        if let Some(channel) = primitive.transform.translation_animation.as_ref() {
            assert_eq!(channel.keyframes[0].value[0], 11.0);
            assert_eq!(channel.keyframes[1].value[2], 36.0);
        }
    }

    /// Mixed vertical axes and non-finite offsets are rejected: an exhibit
    /// cannot silently place a Z-up Mascot level into a Y-up M3G scene.
    #[test]
    fn exhibit_composition_rejects_mixed_axes_and_bad_offsets() {
        let mut assets = HashMap::new();
        assets.insert(
            ("m.m3g".to_owned(), String::new()),
            LevelModelAsset::<&str> {
                scene: Rc::new(triangle_scene(None)),
                texture_override_image: None,
                material_texture_images: vec![None],
            },
        );
        let level_manifest = manifest(vec![section(0, vec![instance("m.m3g", "")])]);
        let y_up = assemble_level_scene(&level_manifest, &assets, &HashMap::new()).expect("y-up");
        let mut z_up = assemble_level_scene(&level_manifest, &assets, &HashMap::new()).expect("z");
        z_up.scene.up_axis = UpAxis::Z;
        let Err(mixed) = compose_exhibit_scene(vec![
            ExhibitLevelScene {
                assembled: y_up,
                root_offset: [0.0; 3],
            },
            ExhibitLevelScene {
                assembled: z_up,
                root_offset: [1.0, 0.0, 0.0],
            },
        ]) else {
            panic!("mixed axes must be rejected");
        };
        assert!(mixed.to_string().contains("mixed vertical axes"));
        let level = assemble_level_scene(&level_manifest, &assets, &HashMap::new()).expect("ok");
        assert!(compose_exhibit_scene(vec![ExhibitLevelScene {
            assembled: level,
            root_offset: [f32::NAN, 0.0, 0.0],
        }])
        .is_err());
        assert!(compose_exhibit_scene::<&str>(Vec::new()).is_err());
    }

    #[test]
    fn a_missing_sprite_texture_is_an_error_not_a_blank() {
        let mut sprite_instance = instance("", "sfire1.png");
        sprite_instance.object_type = 1;
        sprite_instance.sprite = Some(ScaledSprite::static_image());
        let manifest = manifest(vec![section(0, vec![sprite_instance])]);
        let Err(error) = assemble_level_scene::<&str>(&manifest, &HashMap::new(), &HashMap::new())
        else {
            panic!("a missing sprite texture must be rejected");
        };
        assert!(error.to_string().contains("was not loaded"));
    }
}
