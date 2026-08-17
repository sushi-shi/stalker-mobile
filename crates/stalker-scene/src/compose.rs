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
    // The two lineages light a room from different places, so the profile
    // selects the whole policy rather than tweaking one term.
    //
    // M3G reproduces `ah.d(int)`: a mode-128 `Light` built from section-header
    // fields 5 and 6, skipped when the intensity is zero.
    //
    // Mascot reproduces `ag.c()`: one code-defined `Light` applied to every
    // renderable through `Effect3D.setLight`. Its loader reads the same header
    // fields and never uses 5 or 6, so the header ambient is dead data there
    // and adopting it would light the room from a source the build ignores.
    match manifest.runtime_profile {
        LevelRuntimeProfile::Mascot => scene.lights.push(crate::mascot_code_light()),
        LevelRuntimeProfile::M3g => {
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
                    animation_clock: crate::LightAnimationClock::default(),
                });
            }
        }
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
    // `World.positionAnimatedLights` places every light in the section but
    // records only the *last* one with animation tracks as
    // `animatedLightIndex`, and `World.animateActiveLight` animates that one
    // alone, on `simulationTimeMillis & 1000`. Every other light is never
    // `animate()`d. Playing all ten `Lights.m3g` placements on one linear world
    // clock is the museum's own invention, not the recovered behaviour.
    //
    // `animateActiveLight` is M3G's, so the search is scoped to that lineage:
    // Mascot has no placed lights to animate and its code light carries no
    // tracks, and leaving the rule unscoped would silently apply an M3G clock
    // if that ever changed.
    let animated_light = match manifest.runtime_profile {
        LevelRuntimeProfile::M3g => scene.lights.iter().rposition(SceneLight::is_animated),
        LevelRuntimeProfile::Mascot => None,
    };
    for (index, light) in scene.lights.iter_mut().enumerate() {
        // Only a light with tracks needs a clock at all: without them the
        // held and world readings are the same light, and saying `Held`
        // anyway would make the field describe the scene rather than the
        // recovered rule.
        if !light.is_animated() {
            continue;
        }
        light.animation_clock = if Some(index) == animated_light {
            crate::LightAnimationClock::MaskedWorldMillis
        } else {
            crate::LightAnimationClock::Held
        };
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
        // An animated sprite sheet is animation too. Without this a room whose
        // only moving thing is an `sfire1.png` fire reported no duration, so
        // the exhibit never started its clock and the fire stood still --
        // `needs_vertex_stream_update` was willing to re-evaluate it, but
        // nothing was advancing the time it would be evaluated at.
        if let Some(duration) = sprite.animation_duration_ms() {
            scene.animation_duration_ms = Some(
                scene
                    .animation_duration_ms
                    .map_or(duration, |current| current.max(duration)),
            );
        }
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

    /// Each lineage lights a room from the place its own loader reads.
    ///
    /// M3G builds its mode-128 `Light` from section-header fields 5 and 6
    /// (`m3g-ru-n70/ah.java:839-848`). The Mascot loader reads the same two
    /// fields (`custom-se-en-k300/ao.java:331`) and then uses only field 7, the
    /// background colour (`ao.java:548`) -- its light is the one built in code
    /// by `ag.c()` and handed to every `Effect3D.setLight`.
    #[test]
    fn each_lineage_lights_a_room_from_its_own_recovered_source() {
        let mut assets = HashMap::new();
        assets.insert(
            ("m.m3g".to_owned(), "t.png".to_owned()),
            LevelModelAsset {
                scene: Rc::new(triangle_scene(None)),
                texture_override_image: Some("override-image"),
                material_texture_images: vec![Some("material-image")],
            },
        );
        let assemble = |profile| {
            let mut built = manifest(vec![section(0, vec![instance("m.m3g", "t.png")])]);
            built.runtime_profile = profile;
            assemble_level_scene(&built, &assets, &HashMap::new()).expect("assembles")
        };

        let m3g = assemble(LevelRuntimeProfile::M3g);
        assert_eq!(m3g.scene.lights.len(), 1);
        assert_eq!(m3g.scene.lights[0].mode, 128);
        // The fixture section declares 0x00ffffff at intensity 1.0.
        assert_eq!(m3g.scene.lights[0].color, [1.0; 3]);
        assert_eq!(m3g.scene.lights[0].intensity, 1.0);

        let mascot = assemble(LevelRuntimeProfile::Mascot);
        assert_eq!(mascot.scene.lights.len(), 1);
        let light = &mascot.scene.lights[0];
        assert_eq!(light.mode, 128);
        assert_eq!(light.color, [1.0; 3]);
        assert!((light.intensity - 4_000.0 / 4_096.0).abs() < 1e-6);
        // The header intensity is 1.0 in this fixture, so a Mascot room that
        // had merely adopted the header would be indistinguishable without
        // this: the recovered value must be the code light's, not the
        // header's.
        assert_ne!(light.intensity, 1.0);
    }

    /// A Mascot room takes the code light even where the section header
    /// declares no ambient at all -- the header is not consulted.
    #[test]
    fn a_mascot_room_is_lit_even_when_its_header_ambient_is_zero() {
        let mut assets = HashMap::new();
        assets.insert(
            ("m.m3g".to_owned(), "t.png".to_owned()),
            LevelModelAsset {
                scene: Rc::new(triangle_scene(None)),
                texture_override_image: Some("override-image"),
                material_texture_images: vec![Some("material-image")],
            },
        );
        let mut built = manifest(vec![section(0, vec![instance("m.m3g", "t.png")])]);
        built.runtime_profile = LevelRuntimeProfile::Mascot;
        built.sections[0].ambient_light_intensity = 0.0;
        built.sections[0].ambient_light_color = 0;
        let assembled = assemble_level_scene(&built, &assets, &HashMap::new()).expect("assembles");
        assert_eq!(assembled.scene.lights.len(), 1);
        assert!((assembled.scene.lights[0].intensity - 4_000.0 / 4_096.0).abs() < 1e-6);

        // The same section under M3G has no light at all, which is what
        // `ah.d(int)`'s `if (f2 != 0.0f)` guard does.
        built.runtime_profile = LevelRuntimeProfile::M3g;
        let m3g = assemble_level_scene(&built, &assets, &HashMap::new()).expect("assembles");
        assert!(m3g.scene.lights.is_empty());
    }

    /// `World.positionAnimatedLights` records only the **last** animated light
    /// in a section as `animatedLightIndex`, and `animateActiveLight` advances
    /// that one alone. Every other placed light is never `animate()`d.
    #[test]
    fn one_light_per_section_animates_and_the_rest_are_held() {
        let channel = crate::AnimationChannel {
            keyframes: vec![
                crate::AnimationKeyframe {
                    time_ms: 0.0,
                    value: [0.0; 4],
                },
                crate::AnimationKeyframe {
                    time_ms: 1_000.0,
                    value: [1.0, 0.0, 0.0, 0.0],
                },
            ],
            duration_ms: 1_000.0,
            repeat_mode: 193,
            interpolation: 176,
            property_id: 258,
            controller: crate::AnimationController {
                speed: 1.0,
                weight: 1.0,
                active_interval_start: 0,
                active_interval_end: 0,
                reference_sequence_time: 0.0,
                reference_world_time: 0,
            },
        };
        let light = |user_id: u32, animated: bool| SceneLight {
            user_id,
            mode: 130,
            transform: NodeTransform::default(),
            color: [1.0; 3],
            intensity: 1.0,
            attenuation: [1.0, 0.0, 0.0],
            spot_angle_degrees: 45.0,
            spot_exponent: 0.0,
            color_animation: animated.then(|| channel.clone()),
            intensity_animation: None,
            animation_clock: crate::LightAnimationClock::World,
        };
        let mut source = triangle_scene(None);
        source.lights = vec![
            light(1, false),
            light(2, true),
            light(3, true),
            light(4, false),
        ];
        let mut assets = HashMap::new();
        assets.insert(
            ("lights.m3g".to_owned(), String::new()),
            LevelModelAsset {
                scene: Rc::new(source),
                texture_override_image: None::<&str>,
                material_texture_images: vec![None],
            },
        );
        let light_instance = |user_id: i8| LevelPlacementInstance {
            object_type: 2,
            flags: user_id,
            texture: resource(""),
            ..instance("lights.m3g", "")
        };
        assets.insert(
            ("m.m3g".to_owned(), "t.png".to_owned()),
            LevelModelAsset {
                scene: Rc::new(triangle_scene(None)),
                texture_override_image: None,
                material_texture_images: vec![None],
            },
        );
        let manifest = manifest(vec![section(
            0,
            vec![
                instance("m.m3g", "t.png"),
                light_instance(1),
                light_instance(2),
                light_instance(3),
                light_instance(4),
            ],
        )]);
        let assembled =
            assemble_level_scene(&manifest, &assets, &HashMap::new()).expect("assembles");
        // The section-header ambient plus the four placements.
        let clocks = assembled
            .scene
            .lights
            .iter()
            .map(|light| (light.user_id, light.animation_clock))
            .collect::<Vec<_>>();
        assert_eq!(clocks.len(), 5);
        let animated = clocks
            .iter()
            .filter(|(_, clock)| *clock == crate::LightAnimationClock::MaskedWorldMillis)
            .collect::<Vec<_>>();
        assert_eq!(animated.len(), 1, "exactly one animated light: {clocks:?}");
        // The *last* animated placement, not the first.
        assert_eq!(animated[0].0, 3);
        // The other animated placement is held; the two unanimated ones and
        // the header ambient have no clip to clock at all.
        assert_eq!(
            clocks
                .iter()
                .filter(|(_, clock)| *clock == crate::LightAnimationClock::Held)
                .map(|(user_id, _)| *user_id)
                .collect::<Vec<_>>(),
            [2]
        );

        // A held light really ignores its channel: the animated one moves
        // between two masked times, the held one does not move at all.
        let held = assembled
            .scene
            .lights
            .iter()
            .find(|light| light.user_id == 2)
            .unwrap();
        assert_eq!(held.state_at(0.0).color, held.state_at(600.0).color);
        let active = assembled
            .scene
            .lights
            .iter()
            .find(|light| light.user_id == 3)
            .unwrap();
        assert_ne!(active.state_at(0.0).color, active.state_at(600.0).color);
    }
}
