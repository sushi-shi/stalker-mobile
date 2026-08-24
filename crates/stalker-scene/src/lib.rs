//! Renderer-neutral scenes shared by native tooling and the browser museum.

pub mod compose;

use serde::{Deserialize, Serialize};
use stalker_formats::m3g_objects::{
    AnimationController as M3gAnimationController, AnimationTrack as M3gAnimationTrack,
    Appearance as M3gAppearance, DecodedObject, Graph as M3gGraph,
    KeyframeSequence as M3gKeyframeSequence, Light as M3gLight, Material as M3gMaterial,
    Mesh as M3gMesh, PolygonMode as M3gPolygonMode, Texture2d as M3gTexture2d,
    Transformable as M3gTransformable, TriangleStripArray as M3gTriangleStripArray,
    VertexArray as M3gVertexArray, VertexBuffer as M3gVertexBuffer,
};
use stalker_formats::mascot::{
    BoneAction as MascotBoneAction, Keyframe1 as MascotKeyframe1, Keyframe3 as MascotKeyframe3,
};
use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub source_format: String,
    /// Explicit authoring/runtime vertical axis. Renderers must consume this
    /// field instead of inferring a coordinate system from `source_format`.
    #[serde(default)]
    pub up_axis: UpAxis,
    pub primitives: Vec<Primitive>,
    pub materials: Vec<Material>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lights: Vec<SceneLight>,
    pub cull_back_faces: bool,
    pub two_sided_lighting: bool,
    pub animation_duration_ms: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skeleton: Option<Skeleton>,
    pub bounds: Bounds,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpAxis {
    #[default]
    Y,
    Z,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneLight {
    pub user_id: u32,
    /// JSR-184 constants: 128 ambient, 129 directional, 130 omni, 131 spot.
    pub mode: u8,
    pub transform: NodeTransform,
    pub color: [f32; 3],
    pub intensity: f32,
    pub attenuation: [f32; 3],
    pub spot_angle_degrees: f32,
    pub spot_exponent: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_animation: Option<AnimationChannel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intensity_animation: Option<AnimationChannel>,
    /// What advances this light's clip. Defaults to the world clock, which is
    /// what a standalone `Lights.m3g` exhibit shows; a composed level overrides
    /// it with the recovered per-section rule.
    #[serde(default)]
    pub animation_clock: LightAnimationClock,
}

/// Neutral ambient used only by whole-level inspection while the camera is
/// outside every recovered room.
///
/// The retail game has no such vantage: it keeps one sublevel resident and
/// its fixed cameras inside it. The museum can fly between every resident
/// room, and a zero-ambient level such as `l5` otherwise becomes a set of dark
/// silhouettes between boxes despite its local placed lights. This is
/// explicitly a viewer aid, not recovered scene content; callers must drop it
/// as soon as a room contains the eye.
pub fn outside_level_inspection_light() -> SceneLight {
    SceneLight {
        user_id: 0,
        mode: 128,
        transform: NodeTransform::default(),
        color: [1.0; 3],
        intensity: 2.0,
        attenuation: [1.0, 0.0, 0.0],
        spot_angle_degrees: 45.0,
        spot_exponent: 0.0,
        color_animation: None,
        intensity_animation: None,
        animation_clock: LightAnimationClock::Held,
    }
}

/// The clock the recovered runtime advances a light's animation on.
///
/// `World.positionAnimatedLights` places every light in a section but records
/// only the **last** one carrying animation tracks as `animatedLightIndex`, and
/// `World.animateActiveLight` then animates that one alone:
///
/// ```java
/// if (animatedLightIndex != -1) {
///     lightNodes[animatedLightIndex].animate(((int) simulationTimeMillis) & 1000);
/// }
/// ```
///
/// Every other placed light is never `animate()`d, so it holds the properties
/// its `Lights.m3g` node shipped with -- it does not sit at clip frame zero,
/// it is simply never sampled.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LightAnimationClock {
    /// Sampled directly at the world clock.
    #[default]
    World,
    /// `simulationTimeMillis & 1000` -- a bitwise AND, not a modulo, so the
    /// clip time visits only the bit patterns `1000` masks in and never sweeps
    /// `0..1000` linearly.
    MaskedWorldMillis,
    /// Never sampled: the runtime animates one light per section and leaves the
    /// rest at their shipped properties.
    Held,
}

impl LightAnimationClock {
    /// The clip time this clock hands the sampler, or `None` when the recovered
    /// runtime never advances the light at all.
    pub fn clip_time_ms(self, world_time_ms: f32) -> Option<f32> {
        match self {
            Self::World => Some(world_time_ms),
            Self::MaskedWorldMillis => Some((world_time_ms as i32 & 1_000) as f32),
            Self::Held => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneLightState {
    pub mode: u8,
    pub position: [f32; 3],
    pub direction: [f32; 3],
    pub color: [f32; 3],
    pub intensity: f32,
    pub attenuation: [f32; 3],
    pub spot_angle_degrees: f32,
    pub spot_exponent: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Primitive {
    /// Original node user ID when the source format exposes one. M3G loaders
    /// use this identity with World.find; retaining it is required to compose
    /// ForestDecors and character groups without drawing every mesh in a file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_user_id: Option<u32>,
    pub material_index: usize,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub transform: NodeTransform,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern_index: Option<u16>,
    /// JSR-184 scaled Sprite3D semantics. A scaled sprite is a centered unit
    /// rectangle in local XY whose final rectangle is aligned to the camera.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite: Option<ScaledSprite>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ScaledSprite {
    /// Number of equal-width columns in the source sheet.
    pub sheet_columns: u8,
    /// Number of leading columns visited by the runtime animation.
    pub frame_count: u8,
    /// Duration of each displayed frame. Zero means a static full-image crop.
    pub frame_duration_ms: f32,
    /// Per-instance offset applied before selecting the current frame.
    pub phase_offset_ms: f32,
    /// Whether the plane follows JSR-184 Sprite3D camera alignment. The
    /// crossed fire/glare inspection model keeps the same crop clock on two
    /// fixed planes, so it explicitly disables alignment for those planes.
    #[serde(default = "scaled_sprite_camera_aligned")]
    pub camera_aligned: bool,
}

const fn scaled_sprite_camera_aligned() -> bool {
    true
}

impl ScaledSprite {
    pub fn static_image() -> Self {
        Self {
            sheet_columns: 1,
            frame_count: 1,
            frame_duration_ms: 0.0,
            phase_offset_ms: 0.0,
            camera_aligned: true,
        }
    }

    pub fn texcoord_at(self, texcoord: [f32; 2], world_time_ms: f32) -> [f32; 2] {
        let columns = self.sheet_columns.max(1);
        let frames = self.frame_count.clamp(1, columns);
        let frame = if self.frame_duration_ms > 0.0 && frames > 1 {
            let loop_duration = self.frame_duration_ms * f32::from(frames);
            ((world_time_ms + self.phase_offset_ms).rem_euclid(loop_duration)
                / self.frame_duration_ms)
                .floor() as u8
        } else {
            0
        };
        [
            (f32::from(frame) + texcoord[0]) / f32::from(columns),
            texcoord[1],
        ]
    }

    pub fn animation_duration_ms(self) -> Option<f32> {
        (self.frame_duration_ms > 0.0 && self.frame_count > 1)
            .then_some(self.frame_duration_ms * f32::from(self.frame_count))
    }

    /// The recovered `setCrop` rectangles, in source-image pixels, in the
    /// order the runtime visits them.
    ///
    /// `World.updateAnimatedScenery` crops the sheet with
    /// `setCrop(frameWidth * frame, 0, frameWidth, height)` where
    /// `frameWidth = width / 8` -- one full-height column per frame, walked
    /// left to right. That is the same division [`Self::texcoord_at`] does in
    /// texture coordinates, expressed once here so a 2D consumer cycles the
    /// recovered rectangles instead of re-deriving them.
    ///
    /// A column that does not divide the image evenly truncates exactly as the
    /// integer division in the recovered expression does.
    pub fn frame_crops(self, width: u32, height: u32) -> Vec<[u32; 4]> {
        let columns = u32::from(self.sheet_columns.max(1));
        let frames = u32::from(self.frame_count.clamp(1, self.sheet_columns.max(1)));
        let frame_width = width / columns;
        (0..frames)
            .map(|frame| [frame * frame_width, 0, frame_width, height])
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeTransform {
    pub translation: [f32; 3],
    /// Quaternion components in JSR-184 order: X, Y, Z, W.
    pub orientation: [f32; 4],
    pub scale: [f32; 3],
    /// Column-major general transform applied after the component transform.
    pub general_matrix: [f32; 16],
    pub translation_animation: Option<AnimationChannel>,
    pub orientation_animation: Option<AnimationChannel>,
}

impl Default for NodeTransform {
    fn default() -> Self {
        Self {
            translation: [0.0; 3],
            orientation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
            general_matrix: glam::Mat4::IDENTITY.to_cols_array(),
            translation_animation: None,
            orientation_animation: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnimationChannel {
    pub property_id: u32,
    pub interpolation: u8,
    pub repeat_mode: u8,
    pub duration_ms: f32,
    pub controller: AnimationController,
    pub keyframes: Vec<AnimationKeyframe>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AnimationController {
    pub speed: f32,
    pub weight: f32,
    pub active_interval_start: i32,
    pub active_interval_end: i32,
    pub reference_sequence_time: f32,
    pub reference_world_time: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AnimationKeyframe {
    pub time_ms: f32,
    /// XYZ for translation; XYZW for orientation.
    pub value: [f32; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub texcoord: [f32; 2],
    pub color: [f32; 4],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bone_index: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Material {
    pub name: String,
    pub texture: Option<String>,
    pub diffuse_color: [f32; 4],
    #[serde(default = "default_ambient_color")]
    pub ambient_color: [f32; 3],
    pub emissive_color: [f32; 3],
    pub unlit: bool,
    pub linear_filtering: bool,
    pub alpha_threshold: f32,
    pub blending_mode: i8,
    pub render_flag: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cull_back_faces: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub two_sided_lighting: Option<bool>,
    #[serde(default = "default_true")]
    pub use_texture_alpha: bool,
}

impl Material {
    /// Identifies the recovered Z1 sky rule: `from_z1` makes exactly the
    /// threshold-zero materials white-emissive, and the corpus shows that
    /// combination only on the sky meshes. Sky meshes are room-enclosing
    /// boxes, so viewers that draw several rooms at once need this identity
    /// to keep one room's sky from occluding its neighbours.
    ///
    /// This is a derived identity, not a stored SceneV1 field; the source
    /// material facts remain exactly as recovered.
    pub fn is_sky(&self) -> bool {
        self.alpha_threshold == 0.0 && self.emissive_color == [1.0; 3]
    }

    /// How this material takes part in the depth buffer and the draw order.
    ///
    /// Derived from the recovered blending mode alone; see [`DrawClass`].
    pub fn draw_class(&self) -> DrawClass {
        DrawClass::from_blending_mode(self.blending_mode)
    }

    /// The alpha cutoff a renderer must actually apply.
    ///
    /// This is the recovered [`Material::alpha_threshold`] everywhere except
    /// the [`DrawClass::Cutout`] class, where it is raised to
    /// [`CUTOUT_ALPHA_CUTOFF`] so a fully transparent texel is *discarded*
    /// rather than blended. A cutout writes depth, so a texel that is not
    /// discarded stamps depth; the raise is what makes the depth write and the
    /// colour agree. `ForestDecors.m3g` declares alpha threshold zero, so
    /// without this its transparent texels would keep the very depth values
    /// that turning depth writes off was meant to avoid.
    ///
    /// SceneV1's own material record is untouched: this is a derived render
    /// state, like [`Material::is_sky`], and both rasterisers read it from
    /// here so they cannot disagree about which texels survive.
    pub fn effective_alpha_threshold(&self) -> f32 {
        let recovered = self.alpha_threshold.clamp(0.0, 1.0);
        match self.draw_class() {
            DrawClass::Cutout => recovered.max(CUTOUT_ALPHA_CUTOFF),
            DrawClass::Opaque | DrawClass::Blended => recovered,
        }
    }
}

/// The raw JSR-184 `CompositingMode.ALPHA` constant, as SceneV1 stores it.
///
/// SceneV1's `blending_mode` is two overlapping vocabularies: small values are
/// Mascot vendor codes (0 replace, 2 average, 4 add, 6 subtract) and 64..=67
/// are raw JSR-184 constants, of which 68 (`REPLACE`) is normalised to 0.
pub const JSR184_ALPHA_BLENDING_MODE: i8 = 64;

/// The smallest alpha a [`DrawClass::Cutout`] fragment may keep: one 8-bit
/// UNORM step.
///
/// Any cutoff in `(0, 1/255]` discards exactly the fully transparent texels of
/// an 8-bit texture and keeps every other one. One step is the largest such
/// value, which keeps it clear of the half-step sampling tolerance both
/// rasterisers apply.
pub const CUTOUT_ALPHA_CUTOFF: f32 = 1.0 / 255.0;

/// How a recovered material takes part in the depth buffer and the frame's
/// draw order.
///
/// # Why `ALPHA` is a cutout rather than a blend
///
/// A blended surface must not write depth: its *transparent* texels would
/// stamp a near depth value and reject whatever is drawn behind them. But a
/// surface that does not write depth is left to a draw order, and no order can
/// be right for `ForestDecors.m3g`. One draw call is a whole tree curtain, and
/// a curtain is not at one distance: seen from behind the foliage of `l0`
/// section 0, its vertices run from 56 to 181 units from the eye while the
/// tree billboards it surrounds sit between 100 and 122. A per-draw sort has
/// one number for that curtain, its 108-unit centroid, so it puts the whole
/// sheet either in front of those billboards or behind them -- and inside a
/// draw nothing is sorted at all. That is why the furthest trees drew over the
/// nearest ones.
///
/// Both artifacts disappear if the transparent texels are *discarded* instead
/// of blended, because then the draw is an ordinary opaque draw with a hole in
/// it and per-pixel depth decides everything. That substitution is exact only
/// when the surviving fragments are all fully opaque, since `ALPHA` composites
/// `src*a + dst*(1-a)`, which equals `src` exactly at `a = 1` and contributes
/// nothing at all at `a = 0`.
///
/// The corpus makes that condition a measured fact rather than an assumption.
/// Two sources produce `ALPHA` materials: `ForestDecors.m3g`'s four foliage
/// materials, which bind `texforest1.png`, and the `Sprite3D` materials
/// `Scene::push_m3g_scaled_sprite` builds for placements whose recovered
/// `render_mode` is 64, which bind `textree1.png`..`textree3.png`. Every one of
/// those textures, in every build that ships it, has an alpha channel taking
/// exactly the two values 0 and 255 with no partial texel anywhere, diffuse
/// alpha 1, and vertex alpha 1.
/// `crates/stalker-render/tests/cutout_alpha.rs` re-measures all of that from
/// the archive and fails if any build ever ships a partial-alpha texture on an
/// `ALPHA` material, so the assumption is re-examined rather than silently
/// mis-rendered.
///
/// The other blended modes stay blends. `ALPHA_ADD` (65) and the Mascot vendor
/// add (4) are additive, and an additive glow must not occlude -- `dst + src`
/// is order-independent anyway, so it needs no depth write. The Mascot average
/// (2) and subtract (6) never reduce to the source at any alpha. Mascot's own
/// alpha-tested cutouts are already mode 0 and already write depth; this rule
/// does not touch that lineage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawClass {
    /// Replaces what is behind it. Writes depth, drawn in recovered order.
    Opaque,
    /// Keeps only fully opaque fragments and discards the rest. Writes depth,
    /// drawn in recovered order.
    Cutout,
    /// Composites with what is behind it. Tests depth without writing it, and
    /// draws back to front after every occluder.
    Blended,
}

impl DrawClass {
    /// Classifies a recovered SceneV1 blending mode.
    ///
    /// This is the single owner of the split. The depth-write rule, the draw
    /// order, and the alpha cutoff are all derived from it, so no two of them
    /// can disagree about one material. An unrecovered mode stays `Blended`,
    /// the conservative answer: it composites and never occludes.
    pub fn from_blending_mode(blending_mode: i8) -> Self {
        match blending_mode {
            0 => Self::Opaque,
            JSR184_ALPHA_BLENDING_MODE => Self::Cutout,
            _ => Self::Blended,
        }
    }

    /// Whether a draw of this class stamps the depth buffer, and therefore
    /// occludes what is drawn after it.
    pub fn writes_depth(self) -> bool {
        !matches!(self, Self::Blended)
    }

    /// Whether a draw of this class must be sorted back to front against the
    /// other draws of its class. Only order-dependent compositing needs it.
    pub fn sorts_back_to_front(self) -> bool {
        matches!(self, Self::Blended)
    }
}

/// The shared per-draw depth-write decision used by both rasterizers.
///
/// Material composition supplies the ordinary rule; placement semantics can
/// only remove occlusion from an explicitly identified background. Keeping
/// the combination here prevents the CPU prerenderer and GPU renderer from
/// growing separate sky/depth policies.
pub fn depth_write_enabled(blending_mode: i8, is_background: bool) -> bool {
    DrawClass::from_blending_mode(blending_mode).writes_depth() && !is_background
}

/// Identifies a placed sky model by its recovered registry/archive name.
///
/// The material rule above only reaches the M3G lineage, whose Z1 sky
/// materials are threshold-zero. The Mascot builds place sky models as plain
/// scenery with generic materials, so the placement name is the only
/// recovered identity -- and it is corroborated across builds: the M3G object
/// registries bind `Sky1_00.z1`..`Sky3_00.z1`, which are exactly the three
/// blobs `Material::is_sky` proves, and the Mascot registries bind the
/// same-named `.mbac` models in the same level slots. `sky3_00.mbac` survives
/// only in the archive (absent from the object tables), matching the
/// reference renderer's reviewed special case.
///
/// The name comes from the recovered object registry or archive directory,
/// never from filesystem guessing; a corpus test pins the exact set of names
/// this can ever match.
pub fn is_sky_model_name(name: &str) -> bool {
    let basename = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(name)
        .to_ascii_lowercase();
    basename.starts_with("sky")
        && (basename.ends_with(".z1") || basename.ends_with(".mbac") || basename.ends_with(".m3g"))
}

fn default_true() -> bool {
    true
}

fn default_ambient_color() -> [f32; 3] {
    [0.2; 3]
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Skeleton {
    pub bones: Vec<SkeletonBone>,
    pub action: Option<SkeletonAction>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SkeletonBone {
    pub parent_index: Option<usize>,
    /// Row-major 3x4 bind transform; rotations use 1.0 units and translations
    /// use model-coordinate units, matching the Mascot runtime.
    pub bind_transform: [f32; 12],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkeletonAction {
    pub frame_count: f32,
    pub preview_frames_per_second: f32,
    pub bones: Vec<SkeletonBoneAction>,
    pub dynamic_patterns: Vec<SkeletonDynamicPattern>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SkeletonKeyframe3 {
    pub frame: f32,
    pub value: [f32; 3],
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SkeletonKeyframe1 {
    pub frame: f32,
    pub value: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SkeletonBoneAction {
    Matrix {
        matrix: [f32; 12],
    },
    Identity,
    TranslateScaleDirectionRoll {
        translation: Vec<SkeletonKeyframe3>,
        scale: Vec<SkeletonKeyframe3>,
        direction: Vec<SkeletonKeyframe3>,
        roll: Vec<SkeletonKeyframe1>,
    },
    StaticTranslateDirectionStaticRoll {
        translation: [f32; 3],
        direction: Vec<SkeletonKeyframe3>,
        roll: f32,
    },
    DirectionRoll {
        direction: Vec<SkeletonKeyframe3>,
        roll: Vec<SkeletonKeyframe1>,
    },
    Direction {
        direction: Vec<SkeletonKeyframe3>,
    },
    TranslateDirectionRoll {
        translation: Vec<SkeletonKeyframe3>,
        direction: Vec<SkeletonKeyframe3>,
        roll: Vec<SkeletonKeyframe1>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SkeletonDynamicPattern {
    pub frame: f32,
    pub pattern_mask: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Bounds {
    pub minimum: [f32; 3],
    pub maximum: [f32; 3],
    pub center: [f32; 3],
    pub radius: f32,
}

/// Where a world position lands on an image rendered with `view_projection`,
/// in that image's pixels.
///
/// `None` when the point is behind the camera, which for an overview framing
/// means it is not on the picture at all. The matrix is column-major, as a
/// renderer hands it back with the image it made.
pub fn project_to_image(
    view_projection: &[f32; 16],
    width: u32,
    height: u32,
    world: [f32; 3],
) -> Option<(f32, f32)> {
    let matrix = glam::Mat4::from_cols_array(view_projection);
    let clip = matrix * glam::Vec4::new(world[0], world[1], world[2], 1.0);
    if clip.w <= 0.0 {
        return None;
    }
    Some((
        (clip.x / clip.w + 1.0) * 0.5 * width as f32,
        (1.0 - clip.y / clip.w) * 0.5 * height as f32,
    ))
}

/// Semantic, renderer-independent view of an `l0`-`l16` room graph.
///
/// Coordinates follow the M3G runtime convention: stored fixed-point X/Y are
/// retained and stored Z is negated after division by 100.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LevelMap {
    pub source_format: String,
    pub version: u8,
    pub initial_section_index: Option<usize>,
    pub initial_viewpoint_index: Option<usize>,
    /// Same-build object registry used by the Java loader for placed records.
    /// It is absent when only an isolated level blob was available.
    pub object_registry: Option<LevelObjectRegistry>,
    pub sections: Vec<LevelMapSection>,
    pub bounds: Bounds,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LevelObjectRegistry {
    pub definitions: Vec<LevelObjectDefinition>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LevelObjectDefinition {
    pub index: usize,
    pub object_type: i8,
    pub subtype: i8,
    pub model: String,
    pub texture: String,
    pub render_mode: i8,
    pub flags: i8,
    pub scale: f32,
}

/// Reviewed meanings of the serialized `/objects` loader byte.
///
/// The raw byte remains on manifests for provenance, but consumers branch on
/// this type so recovered wire constants do not spread through render logic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LevelObjectType {
    Unused,
    Z1Mesh,
    ScaledSprite,
    M3gLight,
    M3gMesh,
    Character,
    Unknown(i8),
}

impl LevelObjectType {
    pub const fn from_raw(value: i8) -> Self {
        match value {
            -1 => Self::Unused,
            0 => Self::Z1Mesh,
            1 => Self::ScaledSprite,
            2 => Self::M3gLight,
            3 => Self::M3gMesh,
            4 => Self::Character,
            other => Self::Unknown(other),
        }
    }
}

impl LevelObjectDefinition {
    pub const fn object_type_kind(&self) -> LevelObjectType {
        LevelObjectType::from_raw(self.object_type)
    }
}

/// Build-lineage-specific placement graph ready for resource resolution.
/// Geometry remains referenced by its registry name so the exporter can bind
/// it to the exact same-build resource rather than guessing by filename.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LevelPlacementGraph {
    pub runtime_profile: LevelRuntimeProfile,
    pub sections: Vec<LevelPlacementSection>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LevelPlacementSection {
    pub index: usize,
    pub instances: Vec<LevelResolvedInstance>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LevelResolvedInstance {
    pub kind: LevelInstanceKind,
    /// Index in the Java runtime's parallel array for this record group.
    pub kind_index: usize,
    pub object_index: u8,
    pub object_type: i8,
    pub subtype: i8,
    pub model: String,
    pub texture: String,
    pub render_mode: i8,
    pub flags: i8,
    pub registry_scale: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite: Option<ScaledSprite>,
    pub transform: Option<NodeTransform>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unresolved_reason: Option<LevelPlacementUnresolvedReason>,
}

impl LevelResolvedInstance {
    pub const fn object_type_kind(&self) -> LevelObjectType {
        LevelObjectType::from_raw(self.object_type)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LevelPlacementUnresolvedReason {
    PlaceholderRegistryEntry,
    MascotSkippedLight,
}

impl LevelMap {
    /// Resolves every placed object through the attached same-build registry
    /// and applies the selected runtime's exact placement convention.
    pub fn placement_graph(
        &self,
        runtime_profile: LevelRuntimeProfile,
    ) -> Result<LevelPlacementGraph, SceneError> {
        let registry = self.object_registry.as_ref().ok_or_else(|| {
            SceneError("level placement graph requires a same-build objects registry".into())
        })?;
        let mut sections = Vec::with_capacity(self.sections.len());
        for section in &self.sections {
            let mut instances = Vec::with_capacity(section.instances.len());
            let mut kind_counts = [0usize; 4];
            for instance in &section.instances {
                let object_index = instance.object_index.ok_or_else(|| {
                    SceneError(format!(
                        "section {} {:?} has no object registry index",
                        section.index, instance.kind
                    ))
                })?;
                let definition = registry
                    .definitions
                    .get(usize::from(object_index))
                    .ok_or_else(|| {
                        SceneError(format!(
                            "section {} {:?} references object {object_index}, but the registry has {} entries",
                            section.index,
                            instance.kind,
                            registry.definitions.len()
                        ))
                    })?;
                let object_type = definition.object_type_kind();
                let placeholder = object_type == LevelObjectType::Unused
                    || definition.model.is_empty()
                    || definition.model == "*";
                let kind_slot = match instance.kind {
                    LevelInstanceKind::Scenery => 0,
                    LevelInstanceKind::Light => 1,
                    LevelInstanceKind::OrientedProp => 2,
                    LevelInstanceKind::Interactive => 3,
                };
                let kind_index = kind_counts[kind_slot];
                kind_counts[kind_slot] += 1;
                let transform =
                    instance.placement_transform(runtime_profile, definition.scale, object_type);
                let sprite = (runtime_profile == LevelRuntimeProfile::M3g
                    && instance.kind == LevelInstanceKind::Scenery
                    && object_type == LevelObjectType::ScaledSprite)
                    .then(|| {
                        if definition.texture == "sfire1.png" {
                            // ah.J selects five 200 ms frames from an
                            // eight-column sheet and offsets slot N by N*300 ms.
                            ScaledSprite {
                                sheet_columns: 8,
                                frame_count: 5,
                                frame_duration_ms: 200.0,
                                phase_offset_ms: kind_index as f32 * 300.0,
                                camera_aligned: true,
                            }
                        } else {
                            ScaledSprite::static_image()
                        }
                    });
                let unresolved_reason = if transform.is_none() {
                    Some(LevelPlacementUnresolvedReason::MascotSkippedLight)
                } else if placeholder {
                    Some(LevelPlacementUnresolvedReason::PlaceholderRegistryEntry)
                } else {
                    None
                };
                instances.push(LevelResolvedInstance {
                    kind: instance.kind,
                    kind_index,
                    object_index,
                    object_type: definition.object_type,
                    subtype: definition.subtype,
                    model: if runtime_profile == LevelRuntimeProfile::M3g
                        && object_type == LevelObjectType::Character
                        && definition.model == "*"
                    {
                        // ah.a delegates type-4 interactive records to z.b,
                        // which duplicates the shared pers.m3g character group.
                        "pers.m3g".to_owned()
                    } else {
                        definition.model.clone()
                    },
                    texture: definition.texture.clone(),
                    render_mode: definition.render_mode,
                    flags: definition.flags,
                    registry_scale: definition.scale,
                    sprite,
                    transform,
                    unresolved_reason,
                });
            }
            sections.push(LevelPlacementSection {
                index: section.index,
                instances,
            });
        }
        Ok(LevelPlacementGraph {
            runtime_profile,
            sections,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LevelMapSection {
    pub index: usize,
    pub anchor: [f32; 3],
    pub heading_degrees: f32,
    pub tag: i8,
    pub ambient_light_color: u32,
    pub ambient_light_intensity: f32,
    pub background_color: u32,
    pub viewpoints: Vec<LevelViewpoint>,
    pub transition_paths: Vec<LevelTransitionPath>,
    pub instances: Vec<LevelInstance>,
    pub enemies: Vec<LevelEnemy>,
    pub indices: Vec<u8>,
    pub link: Option<LevelSectionLink>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LevelViewpoint {
    pub position: [f32; 3],
    pub destination_section_index: Option<usize>,
    pub destination_viewpoint_index: Option<usize>,
    pub yaw_limits_degrees: [u8; 2],
    pub transition_kind: i8,
    pub transition_index: Option<u8>,
}

/// Camera state recovered for entering a level section at one viewpoint.
/// Position is expressed in the selected renderer's SceneV1 coordinate basis;
/// yaw preserves the Java camera's local -Z forward convention.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LevelViewpointCameraPose {
    pub position: [f32; 3],
    pub yaw_degrees: f32,
    pub yaw_limits_degrees: [u8; 2],
}

impl LevelMapSection {
    pub fn viewpoint_camera_pose(
        &self,
        profile: LevelRuntimeProfile,
        viewpoint_index: usize,
    ) -> Option<LevelViewpointCameraPose> {
        let viewpoint = self.viewpoints.get(viewpoint_index)?;
        let delta_x = self.anchor[0] - viewpoint.position[0];
        let delta_z = self.anchor[2] - viewpoint.position[2];
        // Both recovered Java cameras initialize their yaw by measuring the
        // signed angle from local -Z to the section anchor. atan2 is the exact
        // closed-form equivalent of their cosine-law plus cross-product sign.
        let source_yaw_degrees = (-delta_x).atan2(-delta_z).to_degrees();
        let yaw_degrees = match profile {
            LevelRuntimeProfile::M3g => source_yaw_degrees,
            LevelRuntimeProfile::Mascot => {
                // Mascot maps the M3G horizontal plane as (x, z) ->
                // (x, -z). Its shared inspection camera looks down local -Y,
                // so preserving the same source direction requires π-yaw.
                (180.0 - source_yaw_degrees + 180.0).rem_euclid(360.0) - 180.0
            }
        };
        Some(LevelViewpointCameraPose {
            position: level_runtime_position(viewpoint.position, profile),
            yaw_degrees,
            yaw_limits_degrees: viewpoint.yaw_limits_degrees,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LevelTransitionPath {
    pub endpoint_codes: [i8; 2],
    pub combined_endpoint_code: i16,
    pub position: [f32; 3],
    pub duration_codes: [i8; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LevelInstanceKind {
    Scenery,
    Light,
    OrientedProp,
    Interactive,
}

/// Java 3D runtime used by a particular game build.
///
/// Both lineages consume the same level bytes, but they do not use the same
/// coordinate basis or rotation order. Keeping the profile explicit prevents
/// an assembled map from accidentally applying the M3G convention to Mascot
/// models (or vice versa).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LevelRuntimeProfile {
    M3g,
    Mascot,
}

/// The `com.mascotcapsule.micro3d.v3.Light` the Mascot build constructs in
/// code, and applies to every renderable through `Effect3D.setLight`.
///
/// Recovered from `custom-se-en-k300/ag.java:59-63`, the only surviving
/// Mascot-lineage build:
///
/// ```java
/// public static void c() {
///     var_..._Vector3D_a = new Vector3D();
///     var_..._Light_a = new Light(var_..._Vector3D_a, 2000, 2500);
///     var_..._Light_a.setAmbientIntensity(4000);
/// }
/// ```
///
/// `ag.c()` runs once, from `ab.java:105`, and the resulting singleton is
/// handed to all eight `Effect3D.setLight` sites in `ao.java` (651, 654, 657,
/// 680, 698, 716, 725, 729). No `setDirection`, `setDirIntensity`, or
/// `Vector3D` mutation exists anywhere in the build, so this is the entire
/// lighting state of every Mascot scene.
pub mod mascot_light {
    /// Constructor `dirIntensity`. **Dead**: see [`DIRECTION`].
    pub const DIRECTIONAL_INTENSITY_RAW: i32 = 2_000;
    /// Constructor `ambIntensity`, overwritten on the next line before the
    /// light is ever used. Retained because dropping a recovered constant
    /// would hide that the constructor and the setter disagree.
    pub const CONSTRUCTED_AMBIENT_INTENSITY_RAW: i32 = 2_500;
    /// `setAmbientIntensity` argument: the value every Mascot pixel is lit by.
    pub const AMBIENT_INTENSITY_RAW: i32 = 4_000;
    /// The direction vector handed to the constructor. `new Vector3D()` is the
    /// no-argument constructor, so the parallel light points nowhere and its
    /// diffuse term `dot(N, normalize(0))` cannot contribute. **Evidence** for
    /// the zero vector; **inference** that a degenerate direction contributes
    /// nothing rather than raising or producing NaN -- Mascot has no reference
    /// implementation in this project.
    pub const DIRECTION: [i32; 3] = [0, 0, 0];

    /// Fixed-point unit for `micro3d.v3` integer intensities: 4,096 is 1.0.
    ///
    /// **Inference.** The vendor API is integer fixed-point throughout and the
    /// same 4,096 unit is *proven* for MBAC vertices, affine translations, and
    /// normals (`docs/FORMATS.md`), but no surviving artifact in this project
    /// states the unit for `Light` intensity. It is corroborated only by the
    /// recovered values themselves: 4,000/4,096 = 0.977 is a near-full ambient,
    /// which is the reading that matches a build whose levels are *not* dark,
    /// and every recovered argument lies inside 0..4,096.
    pub const INTENSITY_SCALE: f32 = 4_096.0;

    /// The recovered ambient as a renderer intensity.
    pub const fn ambient_intensity() -> f32 {
        AMBIENT_INTENSITY_RAW as f32 / INTENSITY_SCALE
    }
}

/// The single code-defined light every Mascot-lineage scene is drawn under.
///
/// Emitted as a JSR-184 mode-128 ambient because that is the only term the
/// recovered `Light` actually contributes: its parallel component has a zero
/// direction vector ([`mascot_light::DIRECTION`]). The colour is white because
/// `micro3d.v3.Light` carries an intensity and no colour at all -- this is not
/// an invented white, it is the absence of a colour channel in the API.
///
/// Deliberately *not* the M3G per-section header ambient. Both lineages parse
/// the same `l0`-`l16` section header, but the Mascot loader reads fields 5 and
/// 6 (`ao.java:331`) and then uses only field 7, the background colour
/// (`ao.java:548`), while the M3G loader builds its mode-128 `Light` from
/// exactly 5 and 6 (`m3g-ru-n70/ah.java:839-848`). The header ambient is dead
/// data in a Mascot build.
pub fn mascot_code_light() -> SceneLight {
    SceneLight {
        user_id: 0,
        mode: 128,
        transform: NodeTransform::default(),
        color: [1.0; 3],
        intensity: mascot_light::ambient_intensity(),
        attenuation: [1.0, 0.0, 0.0],
        spot_angle_degrees: 45.0,
        spot_exponent: 0.0,
        color_animation: None,
        intensity_animation: None,
        animation_clock: LightAnimationClock::default(),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LevelInstance {
    pub kind: LevelInstanceKind,
    pub position: [f32; 3],
    pub rotation_degrees: [f32; 3],
    pub scale: f32,
    pub object_index: Option<u8>,
    /// Fields whose use is not yet established by cross-build Java evidence.
    pub raw_controls: Vec<f32>,
    /// Mutable script/dialogue state for interactive records.
    pub state: Option<u8>,
}

impl LevelInstance {
    /// Reproduces the placement operations used by the selected Java runtime.
    ///
    /// `object_scale` is the scale stored in the same-build `objects` entry.
    /// M3G evidence is in `m3g-en-nokia6630/ah.java` (`g`, `h`, and `i`);
    /// Mascot evidence is in `custom-se-en-k300/ao.java` (`e`, `f`, and `g`).
    /// Mascot light records are deliberately absent: that loader skips their
    /// 17-byte records rather than constructing renderable scene nodes.
    pub fn placement_transform(
        &self,
        profile: LevelRuntimeProfile,
        object_scale: f32,
        object_type: LevelObjectType,
    ) -> Option<NodeTransform> {
        if profile == LevelRuntimeProfile::Mascot && self.kind == LevelInstanceKind::Light {
            return None;
        }

        let radians = self.rotation_degrees.map(f32::to_radians);
        let is_m3g_sprite = profile == LevelRuntimeProfile::M3g
            && self.kind == LevelInstanceKind::Scenery
            && object_type == LevelObjectType::ScaledSprite;
        let rotation = if is_m3g_sprite {
            // ah.g never applies the scenery yaw to Sprite3D nodes. Their
            // rectangle is aligned by the JSR-184 renderer instead.
            glam::Quat::IDENTITY
        } else {
            match (profile, self.kind) {
                (LevelRuntimeProfile::M3g, LevelInstanceKind::OrientedProp) => {
                    // JSR-184 preRotate calls are X, Z, Y. Each call prepends its
                    // rotation, giving Ry * Rz * Rx for column vectors.
                    glam::Quat::from_rotation_y(radians[1])
                        * glam::Quat::from_rotation_z(radians[2])
                        * glam::Quat::from_rotation_x(radians[0])
                }
                (LevelRuntimeProfile::Mascot, LevelInstanceKind::OrientedProp) => {
                    // The Mascot wrapper prepends X, -Y, Z rotations.
                    glam::Quat::from_rotation_z(radians[1])
                        * glam::Quat::from_rotation_y(-radians[2])
                        * glam::Quat::from_rotation_x(radians[0])
                }
                (LevelRuntimeProfile::M3g, _) => glam::Quat::from_rotation_y(radians[1]),
                (LevelRuntimeProfile::Mascot, _) => glam::Quat::from_rotation_z(radians[1]),
            }
        }
        .normalize();

        let translation = level_runtime_position(self.position, profile);
        let scale = match self.kind {
            LevelInstanceKind::Scenery | LevelInstanceKind::OrientedProp => {
                if is_m3g_sprite {
                    // ah.g calls Sprite3D.setScale(recordScale) and therefore
                    // replaces the registry scale applied during object load.
                    self.scale
                } else {
                    object_scale * self.scale
                }
            }
            // The Java loaders do not apply the registry scale to light or
            // interactive placements.
            LevelInstanceKind::Light | LevelInstanceKind::Interactive => 1.0,
        };

        Some(NodeTransform {
            translation,
            orientation: rotation.to_array(),
            scale: [scale; 3],
            ..NodeTransform::default()
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LevelEnemy {
    pub position: [f32; 3],
    pub alternate_positions: [[f32; 3]; 2],
    pub yaw_degrees: f32,
    pub viewpoint_index: Option<usize>,
    pub direction_flags: [i8; 5],
    pub archetype: i8,
}

impl LevelEnemy {
    /// Initial spawn transform shared by each component of the runtime's
    /// composed character (body, weapon/accessory, and optional flash).
    pub fn placement_transform(&self, profile: LevelRuntimeProfile) -> NodeTransform {
        let (translation, orientation) = match profile {
            LevelRuntimeProfile::M3g => (
                self.position,
                glam::Quat::from_rotation_y(self.yaw_degrees.to_radians()),
            ),
            LevelRuntimeProfile::Mascot => (
                level_runtime_position(self.position, profile),
                glam::Quat::from_rotation_z(self.yaw_degrees.to_radians()),
            ),
        };
        NodeTransform {
            translation,
            orientation: orientation.to_array(),
            ..NodeTransform::default()
        }
    }
}

/// Converts shared level coordinates into the renderer basis used by the
/// selected original runtime. Keeping cameras and placed assets on this one
/// path prevents portal entry from drifting away from Mascot geometry.
pub fn level_runtime_position(position: [f32; 3], profile: LevelRuntimeProfile) -> [f32; 3] {
    match profile {
        LevelRuntimeProfile::M3g => position,
        LevelRuntimeProfile::Mascot => {
            // The loader maps source (x, y, z) to (x, -z, y) after the level
            // parser has already negated stored Z, then applies ag.java's
            // recovered world-to-model factor.
            [
                position[0] * MASCOT_LEVEL_WORLD_TO_MODEL,
                -position[2] * MASCOT_LEVEL_WORLD_TO_MODEL,
                position[1] * MASCOT_LEVEL_WORLD_TO_MODEL,
            ]
        }
    }
}

/// Recovered `ag.var_float_a` factor used when the Mascot runtime places a
/// level-coordinate object into its 4,096-unit model space.
pub const MASCOT_LEVEL_WORLD_TO_MODEL: f32 = 0.0245;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LevelSectionLink {
    pub section_index: Option<usize>,
    pub raw_kind: i8,
}

/// Fits a pixel render target inside a device's maximum 2D texture extent
/// without changing its aspect ratio. Both returned dimensions are non-zero.
pub fn fit_render_target(width: u32, height: u32, maximum_extent: u32) -> (u32, u32) {
    let width = width.max(1);
    let height = height.max(1);
    let maximum_extent = maximum_extent.max(1);
    if width <= maximum_extent && height <= maximum_extent {
        return (width, height);
    }
    if width >= height {
        (
            maximum_extent,
            ((u64::from(height) * u64::from(maximum_extent) / u64::from(width)).max(1)) as u32,
        )
    } else {
        (
            ((u64::from(width) * u64::from(maximum_extent) / u64::from(height)).max(1)) as u32,
            maximum_extent,
        )
    }
}

/// Bounds-relative camera clip planes used by the interactive GPU viewer.
/// Keeping this pure and shared makes depth precision a tested scene contract
/// rather than an unreviewed browser-renderer constant.
pub fn inspection_clip_planes(radius: f32, camera_distance: f32) -> [f32; 2] {
    let radius = radius.max(0.0001);
    let distance = camera_distance.max(0.0);
    let near = (radius * 0.01).max(0.000001);
    let far = (distance + radius * 12.0).max(near * 100.0);
    [near, far]
}

/// World-space axes of the screen plane.
///
/// JSR-184 scaled `Sprite3D` nodes project their local unit X/Y rectangle onto
/// these axes, so a camera-aligned instance needs them rather than the node's
/// own rotation. `backward` is `-forward`.
#[derive(Clone, Copy, Debug)]
pub struct ScreenAxes {
    pub right: glam::Vec3,
    pub up: glam::Vec3,
    pub backward: glam::Vec3,
}

impl ScreenAxes {
    /// Derives the screen plane from a view direction and the scene's up axis.
    ///
    /// **`up` is a parameter for a reason.** `SceneV1` declares `up_axis`
    /// explicitly because Z1 and M3G are Y-up while Mascot is Z-up, and
    /// CLAUDE.md forbids inferring it. Hardcoding `Vec3::Y` here builds the
    /// basis against the wrong axis for every Mascot model: the result is no
    /// longer in the screen plane, and it collapses to zero as the view
    /// direction approaches the hardcoded axis.
    ///
    /// This lives in the shared scene crate rather than in a consumer because
    /// `stalker-web` is `#![cfg(target_arch = "wasm32")]` and its unit tests do
    /// not run on a native `cargo test` -- which is exactly how a duplicated
    /// copy of this computation, with `Vec3::Y` substituted, survived
    /// unnoticed. Anything worth testing belongs on this side of the boundary.
    pub fn from_view(view_direction: glam::Vec3, up: glam::Vec3) -> Self {
        let forward = view_direction.normalize_or_zero();
        let right = forward.cross(up).normalize_or_zero();
        let up = right.cross(forward).normalize_or_zero();
        Self {
            right,
            up,
            backward: -forward,
        }
    }
}

/// The world matrix one primitive's node contributes at `animation_time_ms`.
///
/// Passing `screen_axes` makes the instance camera-aligned: the node's own
/// rotation is discarded and its per-axis scale re-applied along the screen
/// plane, which is what a JSR-184 scaled `Sprite3D` does. Passing `None` uses
/// the node transform unchanged.
///
/// Renderer-neutral on purpose. The GPU instance buffer and the CPU reference
/// renderer both place a sprite with this, so a billboard cannot face the
/// camera in the museum and lie flat in the encyclopedia still of the same
/// scene.
pub fn model_matrix(
    transform: &NodeTransform,
    animation_time_ms: f32,
    screen_axes: Option<ScreenAxes>,
) -> glam::Mat4 {
    let source = transform.matrix_at(animation_time_ms);
    let Some(axes) = screen_axes else {
        return source;
    };
    let scale = |axis| source.transform_vector3(axis).length();
    glam::Mat4::from_cols(
        (axes.right * scale(glam::Vec3::X)).extend(0.0),
        (axes.up * scale(glam::Vec3::Y)).extend(0.0),
        (axes.backward * scale(glam::Vec3::Z)).extend(0.0),
        source.transform_point3(glam::Vec3::ZERO).extend(1.0),
    )
}

/// The mean of a primitive's recovered vertex positions, in its own local
/// space.
///
/// Skinned and sprite-sheet primitives move their vertices per frame; the
/// resident centroid is deliberately the bind-pose one, because re-averaging
/// every vertex of every blended primitive each frame would cost far more than
/// the ordering is worth and a sort key only has to be approximately right.
pub fn primitive_centroid(primitive: &Primitive) -> glam::Vec3 {
    if primitive.vertices.is_empty() {
        return glam::Vec3::ZERO;
    }
    let sum = primitive
        .vertices
        .iter()
        .fold(glam::Vec3::ZERO, |sum, vertex| {
            sum + glam::Vec3::from(vertex.position)
        });
    sum / primitive.vertices.len() as f32
}

/// The order one frame draws a scene's primitives in: everything that stamps
/// depth first, in recovered file order, then the order-dependent blends back
/// to front.
///
/// JSR-184 sorts nothing for the application. The retained
/// `Graphics3D.render(World)` call the game makes exposes exactly one ordering
/// control, `Appearance.layer`, and every appearance the corpus ships is
/// layer 0 -- so the content encodes no ordering at all, and
/// `ForestDecors.m3g` interleaves a tree curtain (primitive 1) ahead of two
/// opaque ground meshes (primitives 2 and 3). Nothing here has to repair that:
/// every draw in the head writes depth, so its position in the head cannot
/// change a pixel.
///
/// The split is [`DrawClass`], and only the genuinely order-dependent modes
/// reach the sorted tail. Sorting is the weaker mechanism and is used only
/// where a depth buffer cannot help, because the sort key is one world-space
/// centroid distance **per primitive** -- not per triangle. Two interpenetrating
/// blends still cannot both be right, which is the standard limit of sorted
/// transparency; a [`DrawClass::Cutout`] is no longer subject to it, because it
/// resolves per pixel in the depth buffer instead.
///
/// This lives in the scene crate rather than in either renderer because both of
/// them order the same scene, and a still whose transparent surfaces composite
/// in a different order from the live view is precisely the divergence the
/// CPU/GPU differential exists to catch.
pub struct TransparencyOrder {
    /// Primitive indices that stamp depth -- replace and cutout alike -- in
    /// recovered file order. These never move.
    opaque: Vec<usize>,
    /// Primitive indices that composite without occluding, re-sorted every
    /// frame.
    blended: Vec<usize>,
    /// Each primitive's local-space centroid. Only the blended entries are ever
    /// read; the vector is kept dense so a primitive index addresses it.
    centroids: Vec<glam::Vec3>,
}

impl TransparencyOrder {
    /// Splits a scene's primitives into the opaque head and the blended tail
    /// and records the centroid each blended primitive sorts by.
    pub fn new(scene: &Scene) -> Self {
        let mut opaque = Vec::new();
        let mut blended = Vec::new();
        let mut centroids = Vec::with_capacity(scene.primitives.len());
        for (index, primitive) in scene.primitives.iter().enumerate() {
            let sorted = scene
                .materials
                .get(primitive.material_index)
                .is_some_and(|material| material.draw_class().sorts_back_to_front());
            if sorted {
                blended.push(index);
            } else {
                opaque.push(index);
            }
            centroids.push(primitive_centroid(primitive));
        }
        Self {
            opaque,
            blended,
            centroids,
        }
    }

    /// This frame's primitive order for the camera at `eye`.
    ///
    /// Node transforms are evaluated at `animation_time_ms`, so an animated
    /// primitive sorts by where it actually is this frame. A camera-aligned
    /// sprite sorts by its node origin, which is the one point of it the
    /// screen-plane basis does not move.
    pub fn frame_order(
        &self,
        transforms: &[NodeTransform],
        camera_aligned: &[bool],
        eye: glam::Vec3,
        animation_time_ms: f32,
        background_primitives: &[bool],
    ) -> Vec<usize> {
        let mut order = self.opaque.clone();
        if !self.blended.is_empty() {
            let distance = |primitive: usize| {
                let matrix = transforms[primitive].matrix_at(animation_time_ms);
                let origin = if camera_aligned[primitive] {
                    matrix.transform_point3(glam::Vec3::ZERO)
                } else {
                    matrix.transform_point3(self.centroids[primitive])
                };
                (origin - eye).length_squared()
            };
            let mut sorted = self
                .blended
                .iter()
                .map(|primitive| (distance(*primitive), *primitive))
                .collect::<Vec<_>>();
            // Farthest first. `total_cmp` keeps a NaN centroid from making the sort
            // order depend on comparison order, and the primitive index breaks ties
            // so two coincident surfaces keep recovered file order.
            sorted.sort_by(|left, right| {
                right
                    .0
                    .total_cmp(&left.0)
                    .then_with(|| left.1.cmp(&right.1))
            });
            order.extend(sorted.into_iter().map(|(_, primitive)| primitive));
        }

        // Placed level skies are enclosing geometry, not occluders. Moving
        // explicitly identified backgrounds to the head pairs with disabled
        // depth writes so later scenery can protrude through the sky box. An
        // empty slice is the ordinary exhibit path and leaves `order` intact.
        order
            .iter()
            .copied()
            .filter(|&primitive| {
                background_primitives
                    .get(primitive)
                    .copied()
                    .unwrap_or(false)
            })
            .chain(order.iter().copied().filter(|&primitive| {
                !background_primitives
                    .get(primitive)
                    .copied()
                    .unwrap_or(false)
            }))
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneError(String);

impl fmt::Display for SceneError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for SceneError {}

fn index(value: i16, length: usize, field: &str) -> Result<usize, SceneError> {
    let value = usize::try_from(value)
        .map_err(|_| SceneError(format!("negative {field} index {value}")))?;
    if value >= length {
        return Err(SceneError(format!(
            "{field} index {value} exceeds element count {length}"
        )));
    }
    Ok(value)
}

fn normalized(value: [i8; 3]) -> [f32; 3] {
    let value = value.map(f32::from);
    let length = (value[0] * value[0] + value[1] * value[1] + value[2] * value[2]).sqrt();
    if length > f32::EPSILON {
        value.map(|component| component / length)
    } else {
        [0.0, 1.0, 0.0]
    }
}

impl AnimationChannel {
    pub fn sample(&self, world_time_ms: f32) -> Option<[f32; 4]> {
        let controller = self.controller;
        let active = controller.weight > 0.0
            && (controller.active_interval_start == controller.active_interval_end
                || (world_time_ms >= controller.active_interval_start as f32
                    && world_time_ms < controller.active_interval_end as f32));
        if !active || self.keyframes.is_empty() {
            return None;
        }
        let mut sequence_time = controller.reference_sequence_time
            + controller.speed * (world_time_ms - controller.reference_world_time as f32);
        if self.repeat_mode == 193 && self.duration_ms > 0.0 {
            sequence_time = sequence_time.rem_euclid(self.duration_ms);
        }
        let first = self.keyframes.first().copied()?;
        let last = self.keyframes.last().copied()?;
        let sampled = if sequence_time < first.time_ms {
            first.value
        } else if sequence_time >= last.time_ms {
            last.value
        } else {
            let (first, second) = self
                .keyframes
                .windows(2)
                .find_map(|pair| {
                    (sequence_time >= pair[0].time_ms && sequence_time < pair[1].time_ms)
                        .then_some((pair[0], pair[1]))
                })
                .unwrap_or((first, last));
            if self.interpolation == 180 || second.time_ms <= first.time_ms {
                first.value
            } else {
                let amount = (sequence_time - first.time_ms) / (second.time_ms - first.time_ms);
                match self.interpolation {
                    stalker_formats::m3g_objects::interpolation::LINEAR => {
                        std::array::from_fn(|component| {
                            first.value[component]
                                + (second.value[component] - first.value[component]) * amount
                        })
                    }
                    stalker_formats::m3g_objects::interpolation::SLERP => {
                        slerp(first.value, second.value, amount)
                    }
                    // The corpus does not use spline or SQUAD tracks. Keep
                    // unsupported modes visible rather than approximating them.
                    _ => first.value,
                }
            }
        };
        Some(sampled.map(|component| component * controller.weight))
    }
}

fn slerp(first: [f32; 4], second: [f32; 4], amount: f32) -> [f32; 4] {
    let first = glam::Quat::from_array(first).normalize();
    let second = glam::Quat::from_array(second).normalize();
    let dot = first.dot(second).clamp(-1.0, 1.0);
    if dot > 0.9995 {
        let blended = std::array::from_fn(|component| {
            first.to_array()[component] * (1.0 - amount) + second.to_array()[component] * amount
        });
        return glam::Quat::from_array(blended).normalize().to_array();
    }
    let angle = dot.acos();
    let denominator = angle.sin();
    if denominator.abs() <= f32::EPSILON {
        return first.to_array();
    }
    let first_weight = ((1.0 - amount) * angle).sin() / denominator;
    let second_weight = (amount * angle).sin() / denominator;
    std::array::from_fn(|component| {
        first.to_array()[component] * first_weight + second.to_array()[component] * second_weight
    })
}

impl NodeTransform {
    /// The transform with no animation channel sampled, for nodes the
    /// recovered runtime never calls `animate()` on.
    pub fn static_matrix(&self) -> glam::Mat4 {
        glam::Mat4::from_translation(glam::Vec3::from_array(self.translation))
            * glam::Mat4::from_quat(glam::Quat::from_array(self.orientation).normalize())
            * glam::Mat4::from_scale(glam::Vec3::from_array(self.scale))
            * glam::Mat4::from_cols_array(&self.general_matrix)
    }

    pub fn matrix_at(&self, world_time_ms: f32) -> glam::Mat4 {
        let translation = self
            .translation_animation
            .as_ref()
            .and_then(|channel| channel.sample(world_time_ms))
            .map(|value| [value[0], value[1], value[2]])
            .unwrap_or(self.translation);
        let orientation = self
            .orientation_animation
            .as_ref()
            .and_then(|channel| channel.sample(world_time_ms))
            .map(glam::Quat::from_array)
            .unwrap_or_else(|| glam::Quat::from_array(self.orientation))
            .normalize();
        glam::Mat4::from_translation(glam::Vec3::from_array(translation))
            * glam::Mat4::from_quat(orientation)
            * glam::Mat4::from_scale(glam::Vec3::from_array(self.scale))
            * glam::Mat4::from_cols_array(&self.general_matrix)
    }
}

fn affine_matrix(values: [f32; 12]) -> glam::Mat4 {
    glam::Mat4::from_cols_array(&[
        values[0], values[4], values[8], 0.0, values[1], values[5], values[9], 0.0, values[2],
        values[6], values[10], 0.0, values[3], values[7], values[11], 1.0,
    ])
}

fn sample_skeleton3(keys: &[SkeletonKeyframe3], frame: f32, default: [f32; 3]) -> [f32; 3] {
    let Some(first) = keys.first().copied() else {
        return default;
    };
    if frame <= first.frame {
        return first.value;
    }
    let Some(last) = keys.last().copied() else {
        return first.value;
    };
    if frame >= last.frame {
        return last.value;
    }
    let pair = keys
        .windows(2)
        .find(|pair| frame >= pair[0].frame && frame < pair[1].frame)
        .unwrap_or(&keys[..2]);
    let amount = (frame - pair[0].frame) / (pair[1].frame - pair[0].frame);
    std::array::from_fn(|axis| {
        pair[0].value[axis] + (pair[1].value[axis] - pair[0].value[axis]) * amount
    })
}

fn sample_skeleton1(keys: &[SkeletonKeyframe1], frame: f32, default: f32) -> f32 {
    let Some(first) = keys.first().copied() else {
        return default;
    };
    if frame <= first.frame {
        return first.value;
    }
    let Some(last) = keys.last().copied() else {
        return first.value;
    };
    if frame >= last.frame {
        return last.value;
    }
    let pair = keys
        .windows(2)
        .find(|pair| frame >= pair[0].frame && frame < pair[1].frame)
        .unwrap_or(&keys[..2]);
    let amount = (frame - pair[0].frame) / (pair[1].frame - pair[0].frame);
    pair[0].value + (pair[1].value - pair[0].value) * amount
}

fn direction_matrix(direction: [f32; 3]) -> glam::Mat4 {
    let [mut x, mut y, mut z] = direction;
    let length = (x * x + y * y + z * z).sqrt();
    if length <= f32::EPSILON {
        return glam::Mat4::IDENTITY;
    }
    x /= length;
    y /= length;
    z /= length;
    let xx = x * x;
    let yy = y * y;
    let values = if xx > 0.0 || yy > 0.0 {
        let a = (1.0 - z) / (yy + xx);
        let b = -x * y * a;
        [z + yy * a, b, x, 0.0, b, z + xx * a, y, 0.0, -x, -y, z, 0.0]
    } else {
        [1.0, 0.0, 0.0, 0.0, 0.0, z, 0.0, 0.0, 0.0, 0.0, z, 0.0]
    };
    affine_matrix(values)
}

impl SkeletonAction {
    pub fn frame_at(&self, world_time_ms: f32) -> f32 {
        if self.frame_count <= 0.0 || self.preview_frames_per_second <= 0.0 {
            return 0.0;
        }
        (world_time_ms * self.preview_frames_per_second / 1_000.0).rem_euclid(self.frame_count)
    }

    pub fn duration_ms(&self) -> f32 {
        self.frame_count / self.preview_frames_per_second * 1_000.0
    }

    /// Whether this action changes anything as its frame advances.
    ///
    /// An action with no bone channels and at most one dynamic-pattern entry
    /// evaluates identically at every frame: the bone matrices are all
    /// identity and the pattern mask is constant. Reporting a duration for it
    /// would offer the viewer a timeline that cannot move.
    pub fn animates(&self) -> bool {
        !self.bones.is_empty() || self.dynamic_patterns.len() > 1
    }

    fn bone_matrix(&self, bone: &SkeletonBoneAction, frame: f32) -> glam::Mat4 {
        let compose = |translation: [f32; 3], direction: [f32; 3], roll: f32, scale: [f32; 3]| {
            glam::Mat4::from_translation(glam::Vec3::from_array(translation))
                * direction_matrix(direction)
                * glam::Mat4::from_rotation_z(roll)
                * glam::Mat4::from_scale(glam::Vec3::from_array(scale))
        };
        match bone {
            SkeletonBoneAction::Matrix { matrix } => affine_matrix(*matrix),
            SkeletonBoneAction::Identity => glam::Mat4::IDENTITY,
            SkeletonBoneAction::TranslateScaleDirectionRoll {
                translation,
                scale,
                direction,
                roll,
            } => compose(
                sample_skeleton3(translation, frame, [0.0; 3]),
                sample_skeleton3(direction, frame, [0.0, 0.0, 1.0]),
                sample_skeleton1(roll, frame, 0.0),
                sample_skeleton3(scale, frame, [1.0; 3]),
            ),
            SkeletonBoneAction::StaticTranslateDirectionStaticRoll {
                translation,
                direction,
                roll,
            } => compose(
                *translation,
                sample_skeleton3(direction, frame, [0.0, 0.0, 1.0]),
                *roll,
                [1.0; 3],
            ),
            SkeletonBoneAction::DirectionRoll { direction, roll } => compose(
                [0.0; 3],
                sample_skeleton3(direction, frame, [0.0, 0.0, 1.0]),
                sample_skeleton1(roll, frame, 0.0),
                [1.0; 3],
            ),
            SkeletonBoneAction::Direction { direction } => compose(
                [0.0; 3],
                sample_skeleton3(direction, frame, [0.0, 0.0, 1.0]),
                0.0,
                [1.0; 3],
            ),
            SkeletonBoneAction::TranslateDirectionRoll {
                translation,
                direction,
                roll,
            } => compose(
                sample_skeleton3(translation, frame, [0.0; 3]),
                sample_skeleton3(direction, frame, [0.0, 0.0, 1.0]),
                sample_skeleton1(roll, frame, 0.0),
                [1.0; 3],
            ),
        }
    }

    pub fn pattern_mask_at(&self, world_time_ms: f32) -> u32 {
        let frame = self.frame_at(world_time_ms);
        self.dynamic_patterns
            .iter()
            .rev()
            .find(|entry| entry.frame <= frame)
            .map_or(0, |entry| entry.pattern_mask)
    }
}

impl Skeleton {
    pub fn matrices_at(&self, world_time_ms: f32) -> Vec<glam::Mat4> {
        let frame = self
            .action
            .as_ref()
            .map_or(0.0, |action| action.frame_at(world_time_ms));
        let mut matrices = Vec::with_capacity(self.bones.len());
        for (index, bone) in self.bones.iter().enumerate() {
            let bind = affine_matrix(bone.bind_transform);
            let parent = bone
                .parent_index
                .and_then(|parent| matrices.get(parent).copied())
                .unwrap_or(glam::Mat4::IDENTITY);
            let action = self
                .action
                .as_ref()
                .and_then(|action| {
                    action
                        .bones
                        .get(index)
                        .map(|bone| action.bone_matrix(bone, frame))
                })
                .unwrap_or(glam::Mat4::IDENTITY);
            matrices.push(parent * bind * action);
        }
        matrices
    }

    pub fn pattern_visible(&self, pattern_index: Option<u16>, world_time_ms: f32) -> bool {
        let Some(pattern_index) = pattern_index else {
            return true;
        };
        if pattern_index == 0 {
            return true;
        }
        let mask = self
            .action
            .as_ref()
            .map_or(0, |action| action.pattern_mask_at(world_time_ms));
        1_u32
            .checked_shl(u32::from(pattern_index))
            .is_some_and(|pattern| mask & pattern == pattern)
    }
}

impl SceneLight {
    /// Whether this light carries any animation the runtime could advance.
    /// `World.positionAnimatedLights` selects `animatedLightIndex` by the same
    /// question (`getAnimationTrackCount() != 0`).
    pub fn is_animated(&self) -> bool {
        self.color_animation.is_some()
            || self.intensity_animation.is_some()
            || self.transform.translation_animation.is_some()
            || self.transform.orientation_animation.is_some()
    }

    /// The light as placed, with no animation channel sampled at all.
    fn static_state(&self) -> SceneLightState {
        let transform = self.transform.static_matrix();
        SceneLightState {
            mode: self.mode,
            position: transform.transform_point3(glam::Vec3::ZERO).to_array(),
            direction: transform
                .transform_vector3(glam::Vec3::NEG_Z)
                .normalize_or_zero()
                .to_array(),
            color: self.color.map(|value| value.max(0.0)),
            intensity: self.intensity.max(0.0),
            attenuation: self.attenuation,
            spot_angle_degrees: self.spot_angle_degrees,
            spot_exponent: self.spot_exponent,
        }
    }

    pub fn state_at(&self, world_time_ms: f32) -> SceneLightState {
        // A held light is never `animate()`d, so no channel is sampled and its
        // shipped properties and placed transform stand.
        let Some(clip_time_ms) = self.animation_clock.clip_time_ms(world_time_ms) else {
            return self.static_state();
        };
        let transform = self.transform.matrix_at(clip_time_ms);
        let color = self
            .color_animation
            .as_ref()
            .and_then(|channel| channel.sample(clip_time_ms))
            .map(|value| [value[0], value[1], value[2]])
            .unwrap_or(self.color)
            .map(|value| value.max(0.0));
        let intensity = self
            .intensity_animation
            .as_ref()
            .and_then(|channel| channel.sample(clip_time_ms))
            .map(|value| value[0])
            .unwrap_or(self.intensity)
            .max(0.0);
        SceneLightState {
            mode: self.mode,
            position: transform.transform_point3(glam::Vec3::ZERO).to_array(),
            // JSR-184 defines a light's direction as its transformed local -Z.
            direction: transform
                .transform_vector3(glam::Vec3::NEG_Z)
                .normalize_or_zero()
                .to_array(),
            color,
            intensity,
            attenuation: self.attenuation,
            spot_angle_degrees: self.spot_angle_degrees,
            spot_exponent: self.spot_exponent,
        }
    }
}

impl Scene {
    /// Builds a normalized inspection scene for a recovered fire or glare
    /// texture. The in-game effect is two sprite planes intersecting at 90
    /// degrees. They remain fixed in that crossed arrangement while retaining
    /// the recovered texture-crop clock (when the source effect has one).
    pub fn m3g_scaled_sprite_exhibit(
        texture_name: String,
        blending_mode: i8,
        sprite: ScaledSprite,
    ) -> Result<Self, SceneError> {
        let mut scene = Self {
            source_format: "stalker-crossed-sprite-exhibit-v1".into(),
            up_axis: UpAxis::Y,
            primitives: Vec::new(),
            materials: Vec::new(),
            lights: Vec::new(),
            cull_back_faces: false,
            two_sided_lighting: false,
            animation_duration_ms: None,
            skeleton: None,
            bounds: Bounds {
                minimum: [0.0; 3],
                maximum: [0.0; 3],
                center: [0.0; 3],
                radius: 0.0,
            },
        };
        let crossed_sprite = ScaledSprite {
            camera_aligned: false,
            ..sprite
        };
        scene.push_m3g_scaled_sprite(
            texture_name,
            NodeTransform::default(),
            blending_mode,
            crossed_sprite,
        )?;
        scene.push_m3g_scaled_sprite(
            scene.materials[0]
                .texture
                .clone()
                .expect("sprite material has a texture"),
            NodeTransform {
                orientation: glam::Quat::from_rotation_y(std::f32::consts::FRAC_PI_2).to_array(),
                ..NodeTransform::default()
            },
            blending_mode,
            crossed_sprite,
        )?;
        scene.recalculate_bounds()?;
        Ok(scene)
    }

    pub fn light_states_at(&self, world_time_ms: f32) -> Vec<SceneLightState> {
        self.lights
            .iter()
            .map(|light| light.state_at(world_time_ms))
            .collect()
    }

    pub fn skeleton_matrices_at(&self, world_time_ms: f32) -> Option<Vec<glam::Mat4>> {
        self.skeleton
            .as_ref()
            .map(|skeleton| skeleton.matrices_at(world_time_ms))
    }

    pub fn primitive_visible_at(&self, primitive: &Primitive, world_time_ms: f32) -> bool {
        self.skeleton
            .as_ref()
            .is_none_or(|skeleton| skeleton.pattern_visible(primitive.pattern_index, world_time_ms))
    }

    pub fn deform_vertex(
        &self,
        vertex: &Vertex,
        skeleton_matrices: Option<&[glam::Mat4]>,
    ) -> Vertex {
        let Some(matrix) = vertex.bone_index.and_then(|bone| {
            skeleton_matrices.and_then(|matrices| matrices.get(usize::from(bone)))
        }) else {
            return *vertex;
        };
        let mut vertex = *vertex;
        vertex.position = matrix
            .transform_point3(glam::Vec3::from_array(vertex.position))
            .to_array();
        vertex.normal = matrix
            .transform_vector3(glam::Vec3::from_array(vertex.normal))
            .normalize_or_zero()
            .to_array();
        vertex
    }

    /// Applies a Sprite3D crop sheet to a primitive's base 0..1 texture
    /// coordinates. Non-sprite primitives are returned unchanged.
    pub fn primitive_texcoord_at(
        &self,
        primitive: &Primitive,
        texcoord: [f32; 2],
        world_time_ms: f32,
    ) -> [f32; 2] {
        primitive.sprite.map_or(texcoord, |sprite| {
            sprite.texcoord_at(texcoord, world_time_ms)
        })
    }

    /// Adds the exact retained-mode shape of a scaled JSR-184 Sprite3D: a
    /// centered unit XY rectangle. The renderer aligns this rectangle to the
    /// camera when `Primitive::sprite` is present.
    pub fn push_m3g_scaled_sprite(
        &mut self,
        texture_name: String,
        transform: NodeTransform,
        blending_mode: i8,
        sprite: ScaledSprite,
    ) -> Result<(), SceneError> {
        if sprite.sheet_columns == 0 {
            return Err(SceneError(
                "sprite sheet must contain at least one column".into(),
            ));
        }
        if sprite.frame_count == 0 || sprite.frame_count > sprite.sheet_columns {
            return Err(SceneError(format!(
                "sprite frame count {} is outside sheet width {}",
                sprite.frame_count, sprite.sheet_columns
            )));
        }
        if !sprite.frame_duration_ms.is_finite()
            || sprite.frame_duration_ms < 0.0
            || !sprite.phase_offset_ms.is_finite()
        {
            return Err(SceneError(
                "sprite timing is not finite and non-negative".into(),
            ));
        }

        let material_index = self.materials.len();
        self.materials.push(Material {
            name: format!("M3G Sprite3D {texture_name}"),
            texture: Some(texture_name),
            diffuse_color: [1.0; 4],
            ambient_color: [1.0; 3],
            emissive_color: [0.0; 3],
            // Sprite3D ignores the Material and Texture2D components of its
            // Appearance; its Image2D pixels are composited directly.
            unlit: true,
            linear_filtering: false,
            alpha_threshold: 1.0,
            blending_mode,
            render_flag: 0,
            cull_back_faces: Some(false),
            two_sided_lighting: Some(false),
            use_texture_alpha: true,
        });
        self.primitives.push(Primitive {
            source_user_id: None,
            material_index,
            vertices: vec![
                Vertex {
                    position: [-0.5, -0.5, 0.0],
                    normal: [0.0, 0.0, 1.0],
                    texcoord: [0.0, 1.0],
                    color: [1.0; 4],
                    bone_index: None,
                },
                Vertex {
                    position: [0.5, -0.5, 0.0],
                    normal: [0.0, 0.0, 1.0],
                    texcoord: [1.0, 1.0],
                    color: [1.0; 4],
                    bone_index: None,
                },
                Vertex {
                    position: [0.5, 0.5, 0.0],
                    normal: [0.0, 0.0, 1.0],
                    texcoord: [1.0, 0.0],
                    color: [1.0; 4],
                    bone_index: None,
                },
                Vertex {
                    position: [-0.5, 0.5, 0.0],
                    normal: [0.0, 0.0, 1.0],
                    texcoord: [0.0, 0.0],
                    color: [1.0; 4],
                    bone_index: None,
                },
            ],
            indices: vec![0, 1, 2, 0, 2, 3],
            transform,
            pattern_index: None,
            sprite: Some(sprite),
        });
        if let Some(duration) = sprite.animation_duration_ms() {
            self.animation_duration_ms = Some(
                self.animation_duration_ms
                    .map_or(duration, |current| current.max(duration)),
            );
        }
        Ok(())
    }

    pub fn recalculate_bounds(&mut self) -> Result<(), SceneError> {
        self.bounds = bounds(&self.primitives, self.skeleton.as_ref())?;
        Ok(())
    }
}

/// One source scene placed into a static composite such as a recovered room.
/// Source skeletal and node animation is evaluated at `time_ms`; callers keep
/// animated individual exhibits separate from this archival room pose.
pub struct StaticSceneInstance<'a> {
    pub scene: &'a Scene,
    pub transform: &'a NodeTransform,
    /// The original level runtime whose placement is being reconstructed.
    /// `None` keeps standalone/museum presentation transforms intact.
    pub runtime_profile: Option<LevelRuntimeProfile>,
    /// Optional M3G World.find-style node selection.
    pub source_user_ids: Option<&'a [u32]>,
    pub texture_override: Option<&'a str>,
    /// Limits a texture override to materials used by these source nodes.
    /// `None` preserves the historical all-material override for Z1/Mascot.
    pub texture_override_user_ids: Option<&'a [u32]>,
    pub time_ms: f32,
    /// Retains source primitives hidden at `time_ms` so a caller with its own
    /// live visibility evaluator can reveal them later. Static composites
    /// should leave this disabled.
    pub include_invisible_primitives: bool,
}

/// Evaluates one source primitive at `time_ms`, deforms any Mascot skeleton,
/// and applies the recovered room placement before the source-node transform.
/// Keeping this operation in the shared scene crate lets static exports and
/// live WASM rooms use exactly the same transform and normal semantics.
pub fn placed_primitive_vertices_at(
    scene: &Scene,
    primitive: &Primitive,
    placement: &NodeTransform,
    time_ms: f32,
) -> Vec<Vertex> {
    placed_primitive_vertices_for_runtime(scene, primitive, placement, time_ms, None)
}

/// Evaluates a source primitive for a recovered level runtime.
///
/// Standalone MBAC exhibits carry a 180-degree Z presentation rotation so the
/// shared inspection camera opens on their useful face. The Mascot game never
/// made that rotation part of an object's local transform: composing it after
/// a level placement turns every placed model around. Remove only that known
/// exhibit transform here; standalone scenes continue to render unchanged.
pub fn placed_level_primitive_vertices_at(
    scene: &Scene,
    primitive: &Primitive,
    placement: &NodeTransform,
    time_ms: f32,
    runtime_profile: LevelRuntimeProfile,
) -> Vec<Vertex> {
    placed_primitive_vertices_for_runtime(
        scene,
        primitive,
        placement,
        time_ms,
        Some(runtime_profile),
    )
}

fn placed_primitive_vertices_for_runtime(
    scene: &Scene,
    primitive: &Primitive,
    placement: &NodeTransform,
    time_ms: f32,
    runtime_profile: Option<LevelRuntimeProfile>,
) -> Vec<Vertex> {
    let skeleton_matrices = scene.skeleton_matrices_at(time_ms);
    let mut source_matrix = primitive.transform.matrix_at(time_ms);
    if runtime_profile == Some(LevelRuntimeProfile::Mascot) && scene.source_format == "mascot-mbac"
    {
        let presentation = glam::Mat4::from_quat(glam::Quat::from_rotation_z(std::f32::consts::PI));
        source_matrix *= presentation.inverse();
    }
    let placement_matrix = match runtime_profile {
        Some(LevelRuntimeProfile::M3g) => exact_m3g_cardinal_placement(placement, time_ms),
        None | Some(LevelRuntimeProfile::Mascot) => placement.matrix_at(time_ms),
    };
    let exact_terrain_texcoords = runtime_profile == Some(LevelRuntimeProfile::M3g)
        && scene.source_format == "z1"
        && scene
            .materials
            .get(primitive.material_index)
            .and_then(|material| material.texture.as_deref())
            .and_then(|name| name.rsplit('/').next())
            == Some("texgr2.png");
    let matrix = placement_matrix * source_matrix;
    let normal_matrix = matrix.inverse().transpose();
    primitive
        .vertices
        .iter()
        .map(|vertex| {
            let mut vertex = scene.deform_vertex(vertex, skeleton_matrices.as_deref());
            vertex.position = matrix
                .transform_point3(glam::Vec3::from_array(vertex.position))
                .to_array();
            vertex.normal = normal_matrix
                .transform_vector3(glam::Vec3::from_array(vertex.normal))
                .normalize_or_zero()
                .to_array();
            if exact_terrain_texcoords && vertex.normal[1] > 0.999 {
                // GrassPlot1/2 encode their horizontal surface at a nominal
                // half-repeat per level unit. The independent u8 + scale
                // quantization makes that 0.5005284 for one tile and 0.4982
                // for the other, so the same texel grid visibly breaks at an
                // otherwise exact shared edge. Resolve only the placed,
                // upward-facing grass surface in world space; the immutable
                // Z1 scene and its vertical edging keep their recovered UVs.
                vertex.texcoord = [vertex.position[0] * 0.5, vertex.position[2] * 0.5];
            }
            vertex.bone_index = None;
            vertex
        })
        .collect()
}

/// Makes axis-aligned M3G level placements watertight across separate draws.
///
/// The level records express prop rotations in degrees, but a quaternion for
/// a recovered quarter turn produces matrix residue around `1e-7`. Two meshes
/// which share an authored edge can therefore reach the rasterizer at, for
/// example, `-9.000001` and `-9.0`. A single indexed mesh is watertight under
/// the top-left fill rule; separate placed meshes are not, and expose the
/// background as a one-pixel terrain seam.
///
/// Only a complete cardinal basis is canonicalized. Arbitrary rotations,
/// animated/general transforms, standalone scenes, and the Mascot coordinate
/// path retain their exact recovered floating-point matrices.
fn exact_m3g_cardinal_placement(placement: &NodeTransform, time_ms: f32) -> glam::Mat4 {
    let matrix = placement.matrix_at(time_ms);
    if placement.translation_animation.is_some()
        || placement.orientation_animation.is_some()
        || placement.general_matrix != glam::Mat4::IDENTITY.to_cols_array()
    {
        return matrix;
    }

    let columns = [
        matrix.x_axis.truncate(),
        matrix.y_axis.truncate(),
        matrix.z_axis.truncate(),
    ];
    let mut occupied = [false; 3];
    let mut exact = [glam::Vec3::ZERO; 3];
    for (column_index, column) in columns.into_iter().enumerate() {
        let scale = placement.scale[column_index].abs();
        if !scale.is_finite() || scale <= f32::EPSILON {
            return matrix;
        }
        let normalized = column / scale;
        let (axis, component) = normalized
            .to_array()
            .into_iter()
            .enumerate()
            .max_by(|(_, left), (_, right)| left.abs().total_cmp(&right.abs()))
            .expect("a three-component axis has a maximum");
        const CARDINAL_EPSILON: f32 = 1.0e-5;
        if occupied[axis]
            || (component.abs() - 1.0).abs() > CARDINAL_EPSILON
            || normalized
                .to_array()
                .into_iter()
                .enumerate()
                .any(|(other, value)| other != axis && value.abs() > CARDINAL_EPSILON)
        {
            return matrix;
        }
        occupied[axis] = true;
        exact[column_index][axis] = component.signum() * scale;
    }

    glam::Mat4::from_cols(
        exact[0].extend(0.0),
        exact[1].extend(0.0),
        exact[2].extend(0.0),
        matrix.w_axis,
    )
}

/// Flattens multiple independently transformed scenes into one renderer-neutral
/// static SceneV1 while preserving material culling/blending semantics.
pub fn assemble_static_scene_instances(
    instances: &[StaticSceneInstance<'_>],
) -> Result<Scene, SceneError> {
    let up_axis = instances
        .first()
        .map_or(UpAxis::Y, |instance| instance.scene.up_axis);
    if instances
        .iter()
        .any(|instance| instance.scene.up_axis != up_axis)
    {
        return Err(SceneError(
            "cannot assemble scenes with mixed vertical axes without an explicit basis transform"
                .into(),
        ));
    }
    let mut primitives = Vec::new();
    let mut materials = Vec::new();
    for instance in instances {
        let first_material = materials.len();
        for (material_index, material) in instance.scene.materials.iter().enumerate() {
            let mut material = material.clone();
            material.cull_back_faces = Some(
                material
                    .cull_back_faces
                    .unwrap_or(instance.scene.cull_back_faces),
            );
            material.two_sided_lighting = Some(
                material
                    .two_sided_lighting
                    .unwrap_or(instance.scene.two_sided_lighting),
            );
            let override_selected = instance.texture_override_user_ids.is_none_or(|user_ids| {
                instance.scene.primitives.iter().any(|primitive| {
                    primitive.material_index == material_index
                        && primitive
                            .source_user_id
                            .is_some_and(|user_id| user_ids.contains(&user_id))
                })
            });
            if material.texture.is_some() && override_selected {
                if let Some(texture) = instance.texture_override {
                    material.texture = Some(texture.to_owned());
                }
            }
            materials.push(material);
        }
        for primitive in &instance.scene.primitives {
            if instance.source_user_ids.is_some_and(|user_ids| {
                primitive
                    .source_user_id
                    .is_none_or(|user_id| !user_ids.contains(&user_id))
            }) {
                continue;
            }
            if !instance.include_invisible_primitives
                && !instance
                    .scene
                    .primitive_visible_at(primitive, instance.time_ms)
            {
                continue;
            }
            let vertices = match instance.runtime_profile {
                Some(runtime_profile) => placed_level_primitive_vertices_at(
                    instance.scene,
                    primitive,
                    instance.transform,
                    instance.time_ms,
                    runtime_profile,
                ),
                None => placed_primitive_vertices_at(
                    instance.scene,
                    primitive,
                    instance.transform,
                    instance.time_ms,
                ),
            };
            primitives.push(Primitive {
                source_user_id: None,
                material_index: first_material + primitive.material_index,
                vertices,
                indices: primitive.indices.clone(),
                transform: NodeTransform::default(),
                pattern_index: None,
                sprite: None,
            });
        }
    }
    let bounds = bounds(&primitives, None)?;
    Ok(Scene {
        source_format: "stalker-assembled-static-scene-v1".into(),
        up_axis,
        primitives,
        materials,
        lights: Vec::new(),
        cull_back_faces: true,
        two_sided_lighting: false,
        animation_duration_ms: None,
        skeleton: None,
        bounds,
    })
}

/// Animation-sampled bounds of a set of primitives.
///
/// Composed views draw a *subset* of a source file -- the museum's character
/// exhibit shows the twelve body meshes plus one weapon and hides the rest --
/// so framing them needs the bounds of what is actually drawn rather than
/// [`Scene::bounds`], which covers every mesh in the file.
pub fn primitive_bounds(
    primitives: &[Primitive],
    skeleton: Option<&Skeleton>,
) -> Result<Bounds, SceneError> {
    bounds(primitives, skeleton)
}

/// Bounds of a set of primitives at one exact pose. This is distinct from
/// [`primitive_bounds`], which deliberately covers the complete animation
/// sweep. Static node exhibits use this so their camera target matches the
/// pose being drawn instead of an unseen bind pose or later animation frame.
pub fn primitive_bounds_at(
    primitives: &[Primitive],
    skeleton: Option<&Skeleton>,
    time_ms: f32,
) -> Result<Bounds, SceneError> {
    if !time_ms.is_finite() {
        return Err(SceneError("bounds time is not finite".into()));
    }
    bounds_for_sample_times(primitives, skeleton, vec![time_ms])
}

/// Default profile-view orbit angles for an elongated model at one pose.
///
/// The principal component gives the weapon's longitudinal/bore axis. Looking
/// along its cross product with the declared up axis makes the viewing
/// direction perpendicular to the barrel: a side-on, profile, or broadside
/// presentation without baking a museum-only rotation into recovered geometry.
pub fn primitive_profile_camera_angles_at(
    scene: &Scene,
    primitives: &[Primitive],
    time_ms: f32,
) -> Option<[f32; 2]> {
    if !time_ms.is_finite() {
        return None;
    }
    let identity = NodeTransform::default();
    let positions = primitives
        .iter()
        .flat_map(|primitive| {
            placed_primitive_vertices_at(scene, primitive, &identity, time_ms)
                .into_iter()
                .map(|vertex| glam::Vec3::from_array(vertex.position))
        })
        .collect::<Vec<_>>();
    let first = *positions.first()?;
    let center = positions.iter().copied().sum::<glam::Vec3>() / positions.len() as f32;
    let mut principal = positions.iter().copied().max_by(|left, right| {
        left.distance_squared(first)
            .total_cmp(&right.distance_squared(first))
    })? - first;
    if principal.length_squared() <= f32::EPSILON {
        return None;
    }
    principal = principal.normalize();
    // Power iteration over the covariance matrix. Weapons are strongly
    // elongated, so a small fixed iteration count converges on the barrel
    // axis without introducing a second geometry or orientation database.
    for _ in 0..12 {
        let next = positions.iter().fold(glam::Vec3::ZERO, |sum, position| {
            let delta = *position - center;
            sum + delta * delta.dot(principal)
        });
        if next.length_squared() <= f32::EPSILON {
            break;
        }
        principal = next.normalize();
    }
    let up = match scene.up_axis {
        UpAxis::Y => glam::Vec3::Y,
        UpAxis::Z => glam::Vec3::Z,
    };
    let mut profile = principal.cross(up).normalize_or_zero();
    if profile.length_squared() <= f32::EPSILON {
        return None;
    }
    let horizontal_forward = if scene.up_axis == UpAxis::Z {
        glam::Vec3::Y
    } else {
        glam::Vec3::Z
    };
    let default_horizontal = glam::Vec3::X * 0.75_f32.sin() + horizontal_forward * 0.75_f32.cos();
    if profile.dot(default_horizontal) < 0.0 {
        profile = -profile;
    }
    Some([
        profile
            .dot(glam::Vec3::X)
            .atan2(profile.dot(horizontal_forward)),
        0.0,
    ])
}

fn bounds(primitives: &[Primitive], skeleton: Option<&Skeleton>) -> Result<Bounds, SceneError> {
    let mut sample_times = vec![0.0];
    for channel in primitives.iter().flat_map(|primitive| {
        [
            primitive.transform.translation_animation.as_ref(),
            primitive.transform.orientation_animation.as_ref(),
        ]
        .into_iter()
        .flatten()
    }) {
        sample_times.extend(channel.keyframes.iter().map(|keyframe| keyframe.time_ms));
    }
    sample_times.sort_by(f32::total_cmp);
    sample_times.dedup();
    if let Some(action) = skeleton.and_then(|skeleton| skeleton.action.as_ref()) {
        sample_times.extend(
            (0..=action.frame_count as u32)
                .map(|frame| frame as f32 / action.preview_frames_per_second * 1_000.0),
        );
    }
    sample_times.sort_by(f32::total_cmp);
    sample_times.dedup();
    bounds_for_sample_times(primitives, skeleton, sample_times)
}

fn bounds_for_sample_times(
    primitives: &[Primitive],
    skeleton: Option<&Skeleton>,
    sample_times: Vec<f32>,
) -> Result<Bounds, SceneError> {
    let mut minimum = [f32::INFINITY; 3];
    let mut maximum = [f32::NEG_INFINITY; 3];
    let vertex_count = primitives
        .iter()
        .map(|primitive| primitive.vertices.len())
        .sum::<usize>();
    if vertex_count == 0 {
        return Err(SceneError("scene contains no vertices".into()));
    }
    for time in &sample_times {
        let skeleton_matrices = skeleton.map(|skeleton| skeleton.matrices_at(*time));
        for primitive in primitives {
            let transform = primitive.transform.matrix_at(*time);
            if primitive.sprite.is_some_and(|sprite| sprite.camera_aligned) {
                let center = transform.transform_point3(glam::Vec3::ZERO).to_array();
                let radius = 0.5
                    * (transform.transform_vector3(glam::Vec3::X).length()
                        + transform.transform_vector3(glam::Vec3::Y).length());
                for axis in 0..3 {
                    minimum[axis] = minimum[axis].min(center[axis] - radius);
                    maximum[axis] = maximum[axis].max(center[axis] + radius);
                }
                continue;
            }
            for vertex in &primitive.vertices {
                let vertex = if let Some(matrix) = vertex.bone_index.and_then(|bone| {
                    skeleton_matrices
                        .as_deref()
                        .and_then(|matrices| matrices.get(usize::from(bone)))
                }) {
                    Vertex {
                        position: matrix
                            .transform_point3(glam::Vec3::from_array(vertex.position))
                            .to_array(),
                        normal: vertex.normal,
                        ..*vertex
                    }
                } else {
                    *vertex
                };
                let position = transform
                    .transform_point3(glam::Vec3::from_array(vertex.position))
                    .to_array();
                for axis in 0..3 {
                    minimum[axis] = minimum[axis].min(position[axis]);
                    maximum[axis] = maximum[axis].max(position[axis]);
                }
            }
        }
    }
    let center = std::array::from_fn(|axis| (minimum[axis] + maximum[axis]) * 0.5);
    let mut radius = 0.0f32;
    for time in sample_times {
        let skeleton_matrices = skeleton.map(|skeleton| skeleton.matrices_at(time));
        for primitive in primitives {
            let transform = primitive.transform.matrix_at(time);
            if primitive.sprite.is_some_and(|sprite| sprite.camera_aligned) {
                let sprite_center = transform.transform_point3(glam::Vec3::ZERO);
                let sprite_radius = 0.5
                    * (transform.transform_vector3(glam::Vec3::X).length()
                        + transform.transform_vector3(glam::Vec3::Y).length());
                radius = radius
                    .max(sprite_center.distance(glam::Vec3::from_array(center)) + sprite_radius);
                continue;
            }
            for vertex in &primitive.vertices {
                let position = vertex
                    .bone_index
                    .and_then(|bone| {
                        skeleton_matrices
                            .as_deref()
                            .and_then(|matrices| matrices.get(usize::from(bone)))
                    })
                    .map(|matrix| matrix.transform_point3(glam::Vec3::from_array(vertex.position)))
                    .unwrap_or_else(|| glam::Vec3::from_array(vertex.position));
                let position = transform.transform_point3(position).to_array();
                let distance = position
                    .iter()
                    .zip(center)
                    .map(|(value, center)| (value - center).powi(2))
                    .sum::<f32>()
                    .sqrt();
                radius = radius.max(distance);
            }
        }
    }
    Ok(Bounds {
        minimum,
        maximum,
        center,
        radius,
    })
}

fn fixed_100(value: i32) -> f32 {
    value as f32 / 100.0
}

fn level_position(values: [i32; 3]) -> [f32; 3] {
    [
        fixed_100(values[0]),
        fixed_100(values[1]),
        -fixed_100(values[2]),
    ]
}

fn one_based_i8(value: i8) -> Option<usize> {
    (value > 0).then(|| usize::from(value as u8) - 1)
}

fn one_based_u8(value: u8) -> Option<usize> {
    (value > 0).then(|| usize::from(value) - 1)
}

fn object_index(value: i8) -> Option<u8> {
    u8::try_from(value).ok()
}

fn level_bounds(positions: &[[f32; 3]]) -> Result<Bounds, SceneError> {
    let Some(first) = positions.first().copied() else {
        return Err(SceneError("level map contains no positions".into()));
    };
    let mut minimum = first;
    let mut maximum = first;
    for position in &positions[1..] {
        for axis in 0..3 {
            minimum[axis] = minimum[axis].min(position[axis]);
            maximum[axis] = maximum[axis].max(position[axis]);
        }
    }
    let center = std::array::from_fn(|axis| (minimum[axis] + maximum[axis]) * 0.5);
    let radius = positions
        .iter()
        .map(|position| {
            position
                .iter()
                .zip(center)
                .map(|(value, center)| (value - center).powi(2))
                .sum::<f32>()
                .sqrt()
        })
        .fold(0.0_f32, f32::max);
    Ok(Bounds {
        minimum,
        maximum,
        center,
        radius,
    })
}

/// Converts the level records according to their proven consumers in the M3G
/// and Mascot loaders while retaining still-unknown controls explicitly.
pub fn from_level(data: &[u8]) -> Result<LevelMap, SceneError> {
    let level =
        stalker_formats::level::parse(data).map_err(|error| SceneError(error.to_string()))?;
    let mut positions = Vec::new();
    let mut sections = Vec::with_capacity(level.sections.len());
    for (section_index, section) in level.sections.iter().enumerate() {
        let anchor = level_position([
            section.header.fixed_100_0_to_3[0],
            section.header.fixed_100_0_to_3[1],
            section.header.fixed_100_0_to_3[2],
        ]);
        positions.push(anchor);
        let viewpoints = section
            .records_a
            .iter()
            .map(|record| {
                let position = level_position(record.fixed_100_0_to_2);
                positions.push(position);
                LevelViewpoint {
                    position,
                    destination_section_index: one_based_i8(record.signed_3),
                    destination_viewpoint_index: one_based_i8(record.signed_4),
                    yaw_limits_degrees: [record.unsigned_5, record.unsigned_6],
                    transition_kind: record.signed_7,
                    transition_index: record.optional_index,
                }
            })
            .collect();
        let transition_paths = section
            .records_b
            .iter()
            .map(|record| {
                let position = [
                    fixed_100(record.fixed_100_1_to_2[0]),
                    anchor[1],
                    -fixed_100(record.fixed_100_1_to_2[1]),
                ];
                positions.push(position);
                LevelTransitionPath {
                    endpoint_codes: record.first_pair,
                    combined_endpoint_code: i16::from(record.first_pair[0])
                        + i16::from(record.first_pair[1]),
                    position,
                    duration_codes: record.signed_3_to_4,
                }
            })
            .collect();
        let mut instances = Vec::new();
        for record in &section.records_c {
            let position = level_position([
                record.fixed_100_0_to_3[0],
                record.fixed_100_0_to_3[1],
                record.fixed_100_0_to_3[2],
            ]);
            positions.push(position);
            instances.push(LevelInstance {
                kind: LevelInstanceKind::Scenery,
                position,
                rotation_degrees: [0.0, fixed_100(record.fixed_100_0_to_3[3]), 0.0],
                scale: fixed_100(record.fixed_100_5),
                object_index: object_index(record.signed_4),
                raw_controls: Vec::new(),
                state: None,
            });
        }
        for record in &section.records_d {
            let position = level_position([
                record.fixed_100_0_to_3[0],
                record.fixed_100_0_to_3[1],
                record.fixed_100_0_to_3[2],
            ]);
            positions.push(position);
            instances.push(LevelInstance {
                kind: LevelInstanceKind::Light,
                position,
                rotation_degrees: [0.0, fixed_100(record.fixed_100_0_to_3[3]), 0.0],
                scale: 1.0,
                object_index: object_index(record.signed_4),
                raw_controls: Vec::new(),
                state: None,
            });
        }
        for record in &section.records_e {
            let position = level_position([
                record.fixed_100_0_to_5[0],
                record.fixed_100_0_to_5[1],
                record.fixed_100_0_to_5[2],
            ]);
            positions.push(position);
            instances.push(LevelInstance {
                kind: LevelInstanceKind::OrientedProp,
                position,
                rotation_degrees: [
                    fixed_100(record.fixed_100_0_to_5[3]),
                    fixed_100(record.fixed_100_0_to_5[4]),
                    fixed_100(record.fixed_100_0_to_5[5]),
                ],
                scale: fixed_100(record.fixed_100_7),
                object_index: object_index(record.signed_6),
                raw_controls: Vec::new(),
                state: None,
            });
        }
        for record in &section.records_f {
            let position = level_position([
                record.fixed_100_0_to_5[0],
                record.fixed_100_0_to_5[1],
                record.fixed_100_0_to_5[2],
            ]);
            positions.push(position);
            instances.push(LevelInstance {
                kind: LevelInstanceKind::Interactive,
                position,
                rotation_degrees: [0.0, fixed_100(record.fixed_100_0_to_5[4]), 0.0],
                scale: 1.0,
                object_index: Some(record.unsigned_6_to_7[0]),
                raw_controls: vec![
                    fixed_100(record.fixed_100_0_to_5[3]),
                    fixed_100(record.fixed_100_0_to_5[5]),
                ],
                state: Some(record.unsigned_6_to_7[1]),
            });
        }
        let enemies = section
            .records_g
            .iter()
            .map(|record| {
                let elevation = record.fixed_100_0_to_7[6];
                let position = level_position([
                    record.fixed_100_0_to_7[0],
                    elevation,
                    record.fixed_100_0_to_7[1],
                ]);
                let alternate_positions = [
                    level_position([
                        record.fixed_100_0_to_7[2],
                        elevation,
                        record.fixed_100_0_to_7[3],
                    ]),
                    level_position([
                        record.fixed_100_0_to_7[4],
                        elevation,
                        record.fixed_100_0_to_7[5],
                    ]),
                ];
                positions.push(position);
                positions.extend(alternate_positions);
                LevelEnemy {
                    position,
                    alternate_positions,
                    yaw_degrees: fixed_100(record.fixed_100_0_to_7[7]),
                    viewpoint_index: one_based_i8(record.signed_8_to_14[0]),
                    direction_flags: record.signed_8_to_14[1..6]
                        .try_into()
                        .expect("five direction flags"),
                    archetype: record.signed_8_to_14[6],
                }
            })
            .collect();
        sections.push(LevelMapSection {
            index: section_index,
            anchor,
            heading_degrees: fixed_100(section.header.fixed_100_0_to_3[3]),
            tag: section.header.tag_4,
            ambient_light_color: section.header.raw_i32_5_to_7[0] as u32,
            ambient_light_intensity: section.header.raw_i32_5_to_7[1] as f32 / 100.0,
            background_color: section.header.raw_i32_5_to_7[2] as u32,
            viewpoints,
            transition_paths,
            instances,
            enemies,
            indices: section.indices.clone(),
            link: section.link.map(|(target, raw_kind)| LevelSectionLink {
                section_index: one_based_u8(target),
                raw_kind,
            }),
        });
    }
    Ok(LevelMap {
        source_format: "stalker-level-map-v1".into(),
        version: level.header.version,
        initial_section_index: one_based_i8(level.header.field_a_1_based),
        initial_viewpoint_index: one_based_i8(level.header.field_b_1_based),
        object_registry: None,
        sections,
        bounds: level_bounds(&positions)?,
    })
}

/// Converts a level together with the same-build `objects` registry that the
/// original Java loader indexes when it creates placed scene nodes.
pub fn from_level_with_objects(
    level_data: &[u8],
    object_data: &[u8],
) -> Result<LevelMap, SceneError> {
    let mut map = from_level(level_data)?;
    let table = stalker_formats::objects::parse(object_data)
        .map_err(|error| SceneError(error.to_string()))?;
    for section in &map.sections {
        for instance in &section.instances {
            if let Some(index) = instance.object_index {
                if usize::from(index) >= table.objects.len() {
                    return Err(SceneError(format!(
                        "section {} {:?} references object {index}, but the registry has {} entries",
                        section.index,
                        instance.kind,
                        table.objects.len()
                    )));
                }
            }
        }
    }
    map.object_registry = Some(LevelObjectRegistry {
        definitions: table
            .objects
            .into_iter()
            .enumerate()
            .map(|(index, definition)| LevelObjectDefinition {
                index,
                object_type: definition.object_type,
                subtype: definition.subtype,
                model: definition.model,
                texture: definition.texture,
                render_mode: definition.render_mode,
                flags: definition.flags,
                scale: definition.scale_fixed_100 as f32 / 100.0,
            })
            .collect(),
    });
    Ok(map)
}

/// Converts the Z1 representation exactly as the Java M3G loader constructs it:
/// signed-byte positions are scaled by the final mesh scale of 0.1, normals are
/// normalized, and biased unsigned UVs use the stored scale divided by 1,000,000.
pub fn from_z1(data: &[u8]) -> Result<Scene, SceneError> {
    let mesh = stalker_formats::z1::parse(data).map_err(|error| SceneError(error.to_string()))?;
    let materials = mesh
        .materials
        .iter()
        .enumerate()
        .map(|(material_index, material)| Material {
            name: format!("material {material_index}"),
            texture: (!material.texture.is_empty()).then(|| material.texture.clone()),
            // The loader creates a default JSR-184 Material (diffuse 0.8) and
            // makes threshold-zero materials white-emissive for sky geometry.
            diffuse_color: [0.8, 0.8, 0.8, 1.0],
            ambient_color: [0.2; 3],
            emissive_color: if material.alpha_threshold_percent == 0 {
                [1.0, 1.0, 1.0]
            } else {
                [0.0, 0.0, 0.0]
            },
            unlit: false,
            // ac.java calls Texture2D.setFiltering(FILTER_BASE_LEVEL,
            // FILTER_NEAREST) for every custom Z1 texture.
            linear_filtering: false,
            alpha_threshold: f32::from(material.alpha_threshold_percent) / 100.0,
            blending_mode: material.blending_mode,
            render_flag: i32::from(material.flags),
            cull_back_faces: None,
            two_sided_lighting: None,
            use_texture_alpha: true,
        })
        .collect::<Vec<_>>();
    let mut primitives = (0..materials.len())
        .map(|material_index| Primitive {
            source_user_id: None,
            material_index,
            vertices: Vec::new(),
            indices: Vec::new(),
            transform: NodeTransform::default(),
            pattern_index: None,
            sprite: None,
        })
        .collect::<Vec<_>>();
    let uv_scale = mesh.texcoord_scale as f32 / 1_000_000.0;

    for (triangle_index, triangle) in mesh.triangles.iter().enumerate() {
        let material_index = usize::try_from(triangle.material_index).map_err(|_| {
            SceneError(format!(
                "triangle {triangle_index} has negative material index {}",
                triangle.material_index
            ))
        })?;
        let primitive = primitives.get_mut(material_index).ok_or_else(|| {
            SceneError(format!(
                "triangle {triangle_index} material index {material_index} exceeds {} materials",
                materials.len()
            ))
        })?;
        if triangle.strip_length != 3 {
            return Err(SceneError(format!(
                "triangle {triangle_index} has unsupported strip length {}",
                triangle.strip_length
            )));
        }
        let first = primitive.vertices.len() as u32;
        for corner in 0..3 {
            let position = mesh.positions[index(
                triangle.position_indices[corner],
                mesh.positions.len(),
                "position",
            )?]
            .map(|component| f32::from(component) * 0.1);
            let normal = normalized(
                mesh.normals[index(
                    triangle.normal_indices[corner],
                    mesh.normals.len(),
                    "normal",
                )?],
            );
            let raw_uv = mesh.texcoords[index(
                triangle.texcoord_indices[corner],
                mesh.texcoords.len(),
                "texture coordinate",
            )?];
            let texcoord = [
                (f32::from(raw_uv[0]) + mesh.texcoord_bias[0] as f32) * uv_scale,
                (f32::from(raw_uv[1]) + mesh.texcoord_bias[1] as f32) * uv_scale,
            ];
            primitive.vertices.push(Vertex {
                position,
                normal,
                texcoord,
                color: [1.0; 4],
                bone_index: None,
            });
        }
        primitive
            .indices
            .extend_from_slice(&[first, first + 1, first + 2]);
    }
    primitives.retain(|primitive| !primitive.vertices.is_empty());
    let bounds = bounds(&primitives, None)?;
    Ok(Scene {
        source_format: "z1".into(),
        up_axis: UpAxis::Y,
        primitives,
        materials,
        lights: Vec::new(),
        cull_back_faces: mesh
            .materials
            .first()
            // The Java loader maps flag 1 to JSR-184 CULL_NONE (162) and
            // every other observed value to CULL_BACK (160).
            .is_some_and(|material| material.flags != 1),
        two_sided_lighting: mesh.materials.iter().any(|material| material.flags == 1),
        animation_duration_ms: None,
        skeleton: None,
        bounds,
    })
}

/// Number of Mascot model-space units corresponding to one converted Z1 unit.
///
/// Z1 positions are signed bytes multiplied by `0.1`. Equivalent MBAC assets
/// store the same authored coordinate at ten times the integer precision and
/// divide it by 4,096, so their exact presentation ratio is `100 / 4,096`.
/// This is deliberately distinct from [`MASCOT_LEVEL_WORLD_TO_MODEL`], the
/// separately recovered `0.0245` approximation used for level placement.
pub const Z1_TO_MASCOT_MODEL_SCALE: f32 = 100.0 / 4_096.0;

/// Converts Z1 into the shared standalone inspection basis used by MBAC.
///
/// The M3G runtime consumes Z1 as Y-up `(x, y, z)`, while the equivalent
/// Mascot payload stores `(x, -z, y) * 100 / 4,096` and is Z-up. Museum
/// previews are easier to compare when equivalent models share that latter
/// basis *and unit*, rather than only sharing an axis while differing in size
/// by 40.96. They also share the reviewed 180-degree turn around the declared
/// up axis, which opens the useful face toward the default inspection camera.
/// Level assembly must keep using [`from_z1`], because its placements and
/// cameras are in the recovered M3G basis.
pub fn from_z1_presentation(data: &[u8]) -> Result<Scene, SceneError> {
    let mut scene = from_z1(data)?;
    let y_up_to_z_up = glam::Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    let face_camera = glam::Quat::from_rotation_z(std::f32::consts::PI);
    for primitive in &mut scene.primitives {
        for vertex in &mut primitive.vertices {
            vertex.position =
                (y_up_to_z_up * glam::Vec3::from_array(vertex.position) * Z1_TO_MASCOT_MODEL_SCALE)
                    .to_array();
            vertex.normal = (y_up_to_z_up * glam::Vec3::from_array(vertex.normal)).to_array();
        }
        let orientation = face_camera * glam::Quat::from_array(primitive.transform.orientation);
        primitive.transform.orientation = orientation.to_array();
    }
    scene.up_axis = UpAxis::Z;
    scene.bounds = bounds(&scene.primitives, None)?;
    Ok(scene)
}

const MASCOT_FIXED_POINT: f32 = 1.0 / 4_096.0;
const MASCOT_CHARACTER_BONE_COUNT: usize = 12;
const MASCOT_CHARACTER_HEAD_BONE_COUNT: usize = 2;
/// The Sony body art leaves a narrow open neck when projected through the M3G
/// third-person camera. Lowering both authored head halves by two Mascot
/// fixed-point source units closes that gap without changing any animation
/// channel or the one-bone weapon companions.
const MASCOT_CHARACTER_HEAD_SEAM_CORRECTION: f32 = 2.0 * MASCOT_FIXED_POINT;

fn mascot_keyframes3(keyframes: &[MascotKeyframe3], scale: f32) -> Vec<SkeletonKeyframe3> {
    keyframes
        .iter()
        .map(|keyframe| SkeletonKeyframe3 {
            frame: f32::from(keyframe.frame),
            value: keyframe.value.map(|component| f32::from(component) * scale),
        })
        .collect()
}

fn mascot_keyframes1(keyframes: &[MascotKeyframe1]) -> Vec<SkeletonKeyframe1> {
    keyframes
        .iter()
        .map(|keyframe| SkeletonKeyframe1 {
            frame: f32::from(keyframe.frame),
            value: f32::from(keyframe.value) * std::f32::consts::PI / 2_048.0,
        })
        .collect()
}

fn mascot_affine(values: [i16; 12]) -> [f32; 12] {
    values.map(|value| f32::from(value) * MASCOT_FIXED_POINT)
}

fn mascot_bone_action(action: &MascotBoneAction) -> SkeletonBoneAction {
    match action {
        MascotBoneAction::Matrix(matrix) => SkeletonBoneAction::Matrix {
            matrix: mascot_affine(*matrix),
        },
        MascotBoneAction::Identity => SkeletonBoneAction::Identity,
        MascotBoneAction::TranslateScaleDirectionRoll {
            translation,
            scale,
            direction,
            roll,
        } => SkeletonBoneAction::TranslateScaleDirectionRoll {
            translation: mascot_keyframes3(translation, MASCOT_FIXED_POINT),
            scale: mascot_keyframes3(scale, 1.0 / 4_096.0),
            direction: mascot_keyframes3(direction, 1.0),
            roll: mascot_keyframes1(roll),
        },
        MascotBoneAction::StaticTranslateDirectionStaticRoll {
            translation,
            direction,
            roll,
        } => SkeletonBoneAction::StaticTranslateDirectionStaticRoll {
            translation: translation.map(|value| f32::from(value) * MASCOT_FIXED_POINT),
            direction: mascot_keyframes3(direction, 1.0),
            roll: f32::from(*roll) * std::f32::consts::PI / 2_048.0,
        },
        MascotBoneAction::DirectionRoll { direction, roll } => SkeletonBoneAction::DirectionRoll {
            direction: mascot_keyframes3(direction, 1.0),
            roll: mascot_keyframes1(roll),
        },
        MascotBoneAction::Direction { direction } => SkeletonBoneAction::Direction {
            direction: mascot_keyframes3(direction, 1.0),
        },
        MascotBoneAction::TranslateDirectionRoll {
            translation,
            direction,
            roll,
        } => SkeletonBoneAction::TranslateDirectionRoll {
            translation: mascot_keyframes3(translation, MASCOT_FIXED_POINT),
            direction: mascot_keyframes3(direction, 1.0),
            roll: mascot_keyframes1(roll),
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct MascotMaterialKey {
    flags: u16,
    texture_index: Option<u16>,
    color: Option<[u16; 3]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct MascotPrimitiveKey {
    material: MascotMaterialKey,
    pattern_index: u16,
}

fn mascot_pattern_polygon_count(pattern: &stalker_formats::mascot::Pattern) -> usize {
    usize::from(pattern.colored_triangles)
        + usize::from(pattern.colored_quads)
        + pattern
            .textures
            .iter()
            .map(|texture| usize::from(texture.triangles) + usize::from(texture.quads))
            .sum::<usize>()
}

/// Converts one Mascot Capsule Micro3D model and its optional action table to
/// SceneV1. UVs in MBAC are atlas-pixel coordinates, so the matching texture's
/// dimensions are required for faithful normalized coordinates.
pub fn from_mascot(
    model_data: &[u8],
    texture_name: &str,
    texture_size: [u32; 2],
    action_data: Option<&[u8]>,
) -> Result<Scene, SceneError> {
    if texture_size[0] == 0 || texture_size[1] == 0 {
        return Err(SceneError(
            "Mascot texture dimensions must be non-zero".into(),
        ));
    }
    let model = stalker_formats::mascot::parse_model(model_data)
        .map_err(|error| SceneError(error.to_string()))?;
    if model.texture_count > 1 {
        return Err(SceneError(format!(
            "Mascot scene conversion currently accepts one texture, model declares {}",
            model.texture_count
        )));
    }

    let action = if let Some(data) = action_data {
        let table = stalker_formats::mascot::parse_action_table(data)
            .map_err(|error| SceneError(error.to_string()))?;
        if usize::from(table.bone_count) != model.bones.len() {
            return Err(SceneError(format!(
                "Mascot action has {} bones but model has {}",
                table.bone_count,
                model.bones.len()
            )));
        }
        let action = table
            .actions
            .first()
            .ok_or_else(|| SceneError("Mascot action table contains no actions".into()))?;
        Some(SkeletonAction {
            frame_count: f32::from(action.frame_count),
            // MTRA stores abstract key frames. The game drives those frames at
            // several context-specific rates; 30 Hz is the deterministic
            // museum preview rate and remains explicit in exported SceneV1.
            preview_frames_per_second: 30.0,
            // A single-bone Figure still receives its ActionTable posture.
            // The recovered Mascot game does exactly that for `weap_*` and
            // `flash`: it gives each Figure the same world transform as the
            // body, then calls setPosture on the body and companion with the
            // same frame. The weapon root channel is therefore the authored
            // hand attachment transform, not disposable standalone motion.
            bones: action.bones.iter().map(mascot_bone_action).collect(),
            dynamic_patterns: action
                .dynamic_patterns
                .iter()
                .map(|pattern| SkeletonDynamicPattern {
                    frame: f32::from(pattern.frame),
                    pattern_mask: pattern.pattern_mask,
                })
                .collect(),
        })
    } else if model.patterns.len() > 1
        && mascot_pattern_polygon_count(&model.patterns[0]) == 0
        && model.patterns[1..]
            .iter()
            .all(|pattern| mascot_pattern_polygon_count(pattern) > 0)
    {
        // Fire1_00.mbac is a five-frame effect with an intentionally empty
        // pattern zero. The recovered game loop calls
        // `setPattern(1 << (frame + 1))` at 200 ms intervals. Represent that
        // source-authored pattern animation in SceneV1 so an absent MTRA table
        // does not leave every primitive hidden under the default zero mask.
        let frame_count = model.patterns.len() - 1;
        Some(SkeletonAction {
            frame_count: frame_count as f32,
            preview_frames_per_second: 5.0,
            bones: Vec::new(),
            dynamic_patterns: (0..frame_count)
                .map(|frame| SkeletonDynamicPattern {
                    frame: frame as f32,
                    pattern_mask: 1_u32 << (frame + 1),
                })
                .collect(),
        })
    } else {
        None
    };

    let mut vertex_bones = vec![None; model.vertices.len()];
    let mut first_vertex = 0usize;
    let mut skeleton_bones = Vec::with_capacity(model.bones.len());
    for (bone_index, bone) in model.bones.iter().enumerate() {
        let end = first_vertex + usize::from(bone.vertex_count);
        for vertex_bone in &mut vertex_bones[first_vertex..end] {
            *vertex_bone = Some(bone_index as u16);
        }
        let parent_index = usize::try_from(bone.parent_index).ok();
        if parent_index.is_some_and(|parent| parent >= bone_index) {
            return Err(SceneError(format!(
                "Mascot bone {bone_index} has non-ancestral parent {}",
                bone.parent_index
            )));
        }
        skeleton_bones.push(SkeletonBone {
            parent_index,
            bind_transform: mascot_affine(bone.transform),
        });
        first_vertex = end;
    }
    let skeleton = Skeleton {
        bones: skeleton_bones,
        action,
    };

    let mut materials = Vec::<Material>::new();
    let mut material_indices = BTreeMap::<MascotMaterialKey, usize>::new();
    let mut primitives = Vec::<Primitive>::new();
    let mut primitive_indices = BTreeMap::<MascotPrimitiveKey, usize>::new();
    let normal_at = |index: usize| {
        model.normals.get(index).map_or([0.0, 0.0, 1.0], |normal| {
            glam::Vec3::from_array(normal.map(|component| f32::from(component) / 4_096.0))
                .normalize_or_zero()
                .to_array()
        })
    };

    let mut append_polygon = |flags: u16,
                              pattern_index: u16,
                              texture_index: Option<u16>,
                              color: Option<[u16; 3]>,
                              indices: &[u16],
                              texcoords: Option<&[[u16; 2]]>|
     -> Result<(), SceneError> {
        let material_key = MascotMaterialKey {
            flags,
            texture_index,
            color,
        };
        let material_index = if let Some(index) = material_indices.get(&material_key).copied() {
            index
        } else {
            let index = materials.len();
            let diffuse_color = color.map_or([1.0; 4], |color| {
                [
                    f32::from(color[0]) / 255.0,
                    f32::from(color[1]) / 255.0,
                    f32::from(color[2]) / 255.0,
                    1.0,
                ]
            });
            materials.push(Material {
                name: format!("Mascot material 0x{flags:04x}"),
                texture: texture_index.map(|_| texture_name.to_owned()),
                diffuse_color,
                // Unity, not a reflectance. MBAC carries no ambient record
                // (`docs/FORMATS.md`) and `micro3d.v3` has no material ambient
                // term to carry one, so the recovered runtime modulates the
                // surface by `Light`'s ambient intensity directly. The 0.2 that
                // used to sit here was the JSR-184 default `Material` ambient
                // copied out of the Z1 loader, where it is genuinely
                // constructed; here it was an invented reflectance that made
                // every Mascot room ~2.8x too dark.
                ambient_color: [1.0; 3],
                emissive_color: [0.0; 3],
                unlit: flags & 32 == 0,
                linear_filtering: false,
                alpha_threshold: if flags & 1 != 0 { 0.5 } else { 0.0 },
                blending_mode: (flags & 6) as i8,
                render_flag: i32::from(flags),
                cull_back_faces: Some(flags & 16 == 0),
                two_sided_lighting: Some(false),
                use_texture_alpha: flags & 1 != 0,
            });
            material_indices.insert(material_key, index);
            index
        };
        let primitive_key = MascotPrimitiveKey {
            material: material_key,
            pattern_index,
        };
        let primitive_index = if let Some(index) = primitive_indices.get(&primitive_key).copied() {
            index
        } else {
            let index = primitives.len();
            primitives.push(Primitive {
                source_user_id: None,
                material_index,
                vertices: Vec::new(),
                indices: Vec::new(),
                // Normalized museum/world convention: recovered MBAC models
                // otherwise face away from the shared default camera and from
                // the other model families. Rotate around their declared Z-up
                // axis without changing handedness or skeletal deformation.
                transform: NodeTransform {
                    orientation: [0.0, 0.0, 1.0, 0.0],
                    ..NodeTransform::default()
                },
                pattern_index: Some(pattern_index),
                sprite: None,
            });
            primitive_indices.insert(primitive_key, index);
            index
        };
        let primitive = &mut primitives[primitive_index];
        let first = primitive.vertices.len() as u32;
        for (corner, source_index) in indices.iter().copied().enumerate() {
            let source_index = usize::from(source_index);
            let position = model.vertices.get(source_index).ok_or_else(|| {
                SceneError(format!("Mascot polygon vertex {source_index} is missing"))
            })?;
            let texcoord = texcoords.map_or([0.0; 2], |texcoords| {
                [
                    f32::from(texcoords[corner][0]) / texture_size[0] as f32,
                    f32::from(texcoords[corner][1]) / texture_size[1] as f32,
                ]
            });
            primitive.vertices.push(Vertex {
                // MBAC spatial values share AffineTrans's 4,096 fixed-point
                // unit. Keeping raw integers made independently correct room
                // translations tiny beside enormous model bounds, visually
                // piling every placed asset at the section origin.
                position: position.map(|value| f32::from(value) * MASCOT_FIXED_POINT),
                normal: normal_at(source_index),
                texcoord,
                color: [1.0; 4],
                bone_index: vertex_bones[source_index],
            });
        }
        // Capsule Micro3D's projection looks down +Z (`w = z`), whereas
        // SceneV1 uses the conventional right-handed camera looking down -Z.
        // Preserve the source front face across that handedness boundary by
        // reversing every triangle. Keeping the source order here made MBAC
        // geometry consistently oppose its decoded outward vertex normals,
        // so back-of-head/building surfaces won over the intended front ones.
        match indices.len() {
            3 => primitive
                .indices
                .extend_from_slice(&[first + 2, first + 1, first]),
            4 => primitive.indices.extend_from_slice(&[
                first + 2,
                first + 1,
                first,
                first + 3,
                first + 1,
                first + 2,
            ]),
            count => {
                return Err(SceneError(format!(
                    "Mascot polygon has unsupported {count}-vertex topology"
                )))
            }
        }
        Ok(())
    };

    for polygon in &model.textured_polygons {
        if polygon.texture_index >= model.texture_count {
            return Err(SceneError(format!(
                "Mascot polygon texture {} exceeds declared count {}",
                polygon.texture_index, model.texture_count
            )));
        }
        append_polygon(
            polygon.material,
            polygon.pattern_index,
            Some(polygon.texture_index),
            None,
            &polygon.indices,
            Some(&polygon.texcoords),
        )?;
    }
    for polygon in &model.colored_polygons {
        append_polygon(
            polygon.material,
            polygon.pattern_index,
            None,
            Some(polygon.color),
            &polygon.indices,
            None,
        )?;
    }
    let animation_duration_ms = skeleton
        .action
        .as_ref()
        .filter(|action| action.animates())
        .map(SkeletonAction::duration_ms);
    let bounds = bounds(&primitives, Some(&skeleton))?;
    Ok(Scene {
        source_format: "mascot-mbac".into(),
        up_axis: UpAxis::Z,
        primitives,
        materials,
        lights: Vec::new(),
        cull_back_faces: true,
        two_sided_lighting: false,
        animation_duration_ms,
        skeleton: Some(skeleton),
        bounds,
    })
}

/// Re-bases a recovered Mascot character into the M3G gameplay coordinate
/// contract without changing its mesh, skeleton, or authored postures.
///
/// This is intentionally narrower than a second runtime renderer. The Sony
/// Ericsson character artwork is Z-up and authored in the 4,096-unit Mascot
/// model space; the live game places characters in the N70 M3G Y-up world.
/// Applying the inverse of [`level_runtime_position`] to the primitive roots
/// lets those bodies replace `pers.m3g` while every gameplay transform and
/// animation-code timestamp stays exactly where it was.
pub fn port_mascot_character_to_m3g(mut scene: Scene) -> Result<Scene, SceneError> {
    if scene.source_format != "mascot-mbac" || scene.up_axis != UpAxis::Z {
        return Err(SceneError(
            "the M3G character port requires a Z-up Mascot MBAC scene".into(),
        ));
    }

    let scale = 1.0 / MASCOT_LEVEL_WORLD_TO_MODEL;
    if let Some(skeleton) = scene.skeleton.as_mut() {
        if skeleton.bones.len() == MASCOT_CHARACTER_BONE_COUNT {
            for head in skeleton
                .bones
                .iter_mut()
                .take(MASCOT_CHARACTER_HEAD_BONE_COUNT)
            {
                // AffineTrans is a row-major 3x4 matrix. Slot 11 is its Z
                // translation, which becomes vertical Y below.
                head.bind_transform[11] -= MASCOT_CHARACTER_HEAD_SEAM_CORRECTION;
            }
        }
    }
    // Mascot -> M3G: (x, y, z) becomes (x, z, -y), then returns from the
    // Mascot world's 0.0245 placement scale to the M3G metre-like scale.
    let mascot_to_m3g = glam::Mat4::from_cols(
        glam::Vec4::new(scale, 0.0, 0.0, 0.0),
        glam::Vec4::new(0.0, 0.0, -scale, 0.0),
        glam::Vec4::new(0.0, scale, 0.0, 0.0),
        glam::Vec4::W,
    );
    for primitive in &mut scene.primitives {
        // `from_mascot`'s half-turn is a standalone-inspection presentation
        // aid. A placed M3G character already gets its recovered world yaw.
        primitive.transform.orientation = [0.0, 0.0, 0.0, 1.0];
        primitive.transform.general_matrix = mascot_to_m3g.to_cols_array();
    }
    if let Some(action) = scene
        .skeleton
        .as_mut()
        .and_then(|skeleton| skeleton.action.as_mut())
    {
        // M3G character codes are sampled at code*100 ms. Mascot's matching
        // posture is frame code*10, so 100 source frames per second preserves
        // the existing runtime clock and yields the same 2.8 s full action.
        action.preview_frames_per_second = 100.0;
    }
    scene.source_format = "mascot-mbac-m3g-character-port-v1".into();
    scene.up_axis = UpAxis::Y;
    scene.animation_duration_ms = scene
        .skeleton
        .as_ref()
        .and_then(|skeleton| skeleton.action.as_ref())
        .filter(|action| action.animates())
        .map(SkeletonAction::duration_ms);
    scene.bounds = bounds(&scene.primitives, scene.skeleton.as_ref())?;
    Ok(scene)
}

fn m3g_reference<'a>(
    graph: &'a M3gGraph,
    reference: u32,
    field: &str,
) -> Result<&'a DecodedObject, SceneError> {
    graph.get(reference).ok_or_else(|| {
        SceneError(format!(
            "{field} reference {reference} is null or outside the M3G object graph"
        ))
    })
}

fn m3g_vertex_array<'a>(
    graph: &'a M3gGraph,
    reference: u32,
    field: &str,
) -> Result<&'a M3gVertexArray, SceneError> {
    match m3g_reference(graph, reference, field)? {
        DecodedObject::VertexArray(array) => Ok(array),
        object => Err(SceneError(format!(
            "{field} reference {reference} points to {:?}, not VertexArray",
            object.object_type()
        ))),
    }
}

fn m3g_vertex_buffer(graph: &M3gGraph, reference: u32) -> Result<&M3gVertexBuffer, SceneError> {
    match m3g_reference(graph, reference, "mesh vertex buffer")? {
        DecodedObject::VertexBuffer(buffer) => Ok(buffer),
        object => Err(SceneError(format!(
            "mesh vertex buffer reference {reference} points to {:?}",
            object.object_type()
        ))),
    }
}

fn m3g_triangle_strip(
    graph: &M3gGraph,
    reference: u32,
) -> Result<&M3gTriangleStripArray, SceneError> {
    match m3g_reference(graph, reference, "mesh index buffer")? {
        DecodedObject::TriangleStripArray(strip) => Ok(strip),
        object => Err(SceneError(format!(
            "mesh index reference {reference} points to {:?}",
            object.object_type()
        ))),
    }
}

fn m3g_appearance(graph: &M3gGraph, reference: u32) -> Result<&M3gAppearance, SceneError> {
    match m3g_reference(graph, reference, "mesh appearance")? {
        DecodedObject::Appearance(appearance) => Ok(appearance),
        object => Err(SceneError(format!(
            "mesh appearance reference {reference} points to {:?}",
            object.object_type()
        ))),
    }
}

fn m3g_polygon_mode<'a>(
    graph: &'a M3gGraph,
    appearance: &M3gAppearance,
) -> Result<Option<&'a M3gPolygonMode>, SceneError> {
    if appearance.polygon_mode == 0 {
        return Ok(None);
    }
    match m3g_reference(graph, appearance.polygon_mode, "appearance polygon mode")? {
        DecodedObject::PolygonMode(mode) => Ok(Some(mode)),
        object => Err(SceneError(format!(
            "appearance polygon mode {} points to {:?}",
            appearance.polygon_mode,
            object.object_type()
        ))),
    }
}

fn m3g_texture<'a>(
    graph: &'a M3gGraph,
    appearance: &M3gAppearance,
) -> Result<Option<&'a M3gTexture2d>, SceneError> {
    let Some(reference) = appearance.textures.first().copied() else {
        return Ok(None);
    };
    if reference == 0 {
        return Ok(None);
    }
    match m3g_reference(graph, reference, "appearance texture")? {
        DecodedObject::Texture2d(texture) => Ok(Some(texture)),
        object => Err(SceneError(format!(
            "appearance texture {reference} points to {:?}",
            object.object_type()
        ))),
    }
}

fn m3g_material<'a>(
    graph: &'a M3gGraph,
    appearance: &M3gAppearance,
) -> Result<Option<&'a M3gMaterial>, SceneError> {
    if appearance.material == 0 {
        return Ok(None);
    }
    match m3g_reference(graph, appearance.material, "appearance material")? {
        DecodedObject::Material(material) => Ok(Some(material)),
        object => Err(SceneError(format!(
            "appearance material {} points to {:?}",
            appearance.material,
            object.object_type()
        ))),
    }
}

fn m3g_texture_name(
    graph: &M3gGraph,
    texture: Option<&M3gTexture2d>,
) -> Result<Option<String>, SceneError> {
    let Some(texture) = texture else {
        return Ok(None);
    };
    if texture.image == 0 {
        return Ok(None);
    }
    match m3g_reference(graph, texture.image, "texture image")? {
        DecodedObject::ExternalReference(path) => Ok(Some(path.clone())),
        object => Err(SceneError(format!(
            "texture image {} points to {:?}, not an external image",
            texture.image,
            object.object_type()
        ))),
    }
}

fn m3g_general_matrix(transformable: &M3gTransformable) -> glam::Mat4 {
    transformable
        .general_matrix
        .map(|row_major| {
            let column_major = std::array::from_fn(|column_row| {
                let column = column_row / 4;
                let row = column_row % 4;
                row_major[row * 4 + column]
            });
            glam::Mat4::from_cols_array(&column_major)
        })
        .unwrap_or(glam::Mat4::IDENTITY)
}

fn m3g_matrix(transformable: &M3gTransformable) -> glam::Mat4 {
    let component = transformable.component.as_ref();
    let translation = component
        .map(|value| glam::Mat4::from_translation(glam::Vec3::from_array(value.translation)))
        .unwrap_or(glam::Mat4::IDENTITY);
    let rotation = component
        .filter(|value| value.orientation_angle_degrees.abs() > f32::EPSILON)
        .map(|value| {
            let axis = glam::Vec3::from_array(value.orientation_axis).normalize_or_zero();
            glam::Mat4::from_axis_angle(axis, value.orientation_angle_degrees.to_radians())
        })
        .unwrap_or(glam::Mat4::IDENTITY);
    let scale = component
        .map(|value| glam::Mat4::from_scale(glam::Vec3::from_array(value.scale)))
        .unwrap_or(glam::Mat4::IDENTITY);
    translation * rotation * scale * m3g_general_matrix(transformable)
}

fn m3g_animation_track(graph: &M3gGraph, reference: u32) -> Result<&M3gAnimationTrack, SceneError> {
    match m3g_reference(graph, reference, "animation track")? {
        DecodedObject::AnimationTrack(track) => Ok(track),
        object => Err(SceneError(format!(
            "animation track reference {reference} points to {:?}",
            object.object_type()
        ))),
    }
}

fn m3g_keyframe_sequence(
    graph: &M3gGraph,
    reference: u32,
) -> Result<&M3gKeyframeSequence, SceneError> {
    match m3g_reference(graph, reference, "keyframe sequence")? {
        DecodedObject::KeyframeSequence(sequence) => Ok(sequence),
        object => Err(SceneError(format!(
            "keyframe sequence reference {reference} points to {:?}",
            object.object_type()
        ))),
    }
}

fn m3g_animation_controller(
    graph: &M3gGraph,
    reference: u32,
) -> Result<&M3gAnimationController, SceneError> {
    match m3g_reference(graph, reference, "animation controller")? {
        DecodedObject::AnimationController(controller) => Ok(controller),
        object => Err(SceneError(format!(
            "animation controller reference {reference} points to {:?}",
            object.object_type()
        ))),
    }
}

fn m3g_animation_channel(
    graph: &M3gGraph,
    track: &M3gAnimationTrack,
) -> Result<AnimationChannel, SceneError> {
    let (expected_components, expected_interpolation, normalize_quaternion) =
        match track.property_id {
            stalker_formats::m3g_objects::animation_property::TRANSLATION => (
                3,
                stalker_formats::m3g_objects::interpolation::LINEAR,
                false,
            ),
            stalker_formats::m3g_objects::animation_property::ORIENTATION => {
                (4, stalker_formats::m3g_objects::interpolation::SLERP, true)
            }
            property => {
                return Err(SceneError(format!(
                    "unsupported M3G mesh animation property {property}"
                )));
            }
        };
    m3g_animation_channel_typed(
        graph,
        track,
        expected_components,
        expected_interpolation,
        normalize_quaternion,
    )
}

fn m3g_animation_channel_typed(
    graph: &M3gGraph,
    track: &M3gAnimationTrack,
    expected_components: u32,
    expected_interpolation: u8,
    normalize_quaternion: bool,
) -> Result<AnimationChannel, SceneError> {
    let sequence = m3g_keyframe_sequence(graph, track.keyframe_sequence)?;
    let controller = m3g_animation_controller(graph, track.animation_controller)?;
    if sequence.valid_range_first > sequence.valid_range_last {
        return Err(SceneError(
            "wrapped M3G keyframe valid ranges are not supported yet".into(),
        ));
    }
    if sequence.component_count != expected_components {
        return Err(SceneError(format!(
            "M3G property {} uses {} components, expected {expected_components}",
            track.property_id, sequence.component_count
        )));
    }
    if sequence.interpolation != expected_interpolation {
        return Err(SceneError(format!(
            "M3G property {} uses unsupported interpolation {}",
            track.property_id, sequence.interpolation
        )));
    }
    let first = sequence.valid_range_first as usize;
    let last = sequence.valid_range_last as usize;
    let selected = &sequence.keyframes[first..=last];
    if selected.windows(2).any(|pair| pair[0].time > pair[1].time)
        || selected
            .last()
            .is_some_and(|keyframe| keyframe.time > sequence.duration)
    {
        return Err(SceneError("invalid M3G keyframe timing".into()));
    }
    let keyframes = selected
        .iter()
        .map(|keyframe| {
            let mut value = [0.0; 4];
            value[..expected_components as usize].copy_from_slice(&keyframe.value);
            if normalize_quaternion {
                value = glam::Quat::from_array(value).normalize().to_array();
            }
            AnimationKeyframe {
                time_ms: keyframe.time as f32,
                value,
            }
        })
        .collect();
    Ok(AnimationChannel {
        property_id: track.property_id,
        interpolation: sequence.interpolation,
        repeat_mode: sequence.repeat_mode,
        duration_ms: sequence.duration as f32,
        controller: AnimationController {
            speed: controller.speed,
            weight: controller.weight,
            active_interval_start: controller.active_interval_start,
            active_interval_end: controller.active_interval_end,
            reference_sequence_time: controller.reference_sequence_time,
            reference_world_time: controller.reference_world_time,
        },
        keyframes,
    })
}

fn m3g_node_transform(
    graph: &M3gGraph,
    transformable: &M3gTransformable,
) -> Result<NodeTransform, SceneError> {
    let component = transformable.component.as_ref();
    let orientation = component
        .filter(|value| value.orientation_angle_degrees.abs() > f32::EPSILON)
        .map(|value| {
            glam::Quat::from_axis_angle(
                glam::Vec3::from_array(value.orientation_axis).normalize_or_zero(),
                value.orientation_angle_degrees.to_radians(),
            )
            .to_array()
        })
        .unwrap_or([0.0, 0.0, 0.0, 1.0]);
    let mut result = NodeTransform {
        translation: component.map_or([0.0; 3], |value| value.translation),
        orientation,
        scale: component.map_or([1.0; 3], |value| value.scale),
        general_matrix: m3g_general_matrix(transformable).to_cols_array(),
        translation_animation: None,
        orientation_animation: None,
    };
    for &reference in &transformable.object.animation_tracks {
        let track = m3g_animation_track(graph, reference)?;
        if !matches!(
            track.property_id,
            stalker_formats::m3g_objects::animation_property::ORIENTATION
                | stalker_formats::m3g_objects::animation_property::TRANSLATION
        ) {
            continue;
        }
        let channel = m3g_animation_channel(graph, track)?;
        let target =
            if track.property_id == stalker_formats::m3g_objects::animation_property::TRANSLATION {
                &mut result.translation_animation
            } else {
                &mut result.orientation_animation
            };
        if target.replace(channel).is_some() {
            return Err(SceneError(format!(
                "multiple M3G tracks target property {} on one mesh",
                track.property_id
            )));
        }
    }
    Ok(result)
}

fn m3g_scene_light(graph: &M3gGraph, light: &M3gLight) -> Result<SceneLight, SceneError> {
    let mut color_animation = None;
    let mut intensity_animation = None;
    for &reference in &light.node.transformable.object.animation_tracks {
        let track = m3g_animation_track(graph, reference)?;
        let target = match track.property_id {
            // Light.COLOR and Light.INTENSITY from the JSR-184 property IDs.
            stalker_formats::m3g_objects::animation_property::COLOR => &mut color_animation,
            stalker_formats::m3g_objects::animation_property::INTENSITY => &mut intensity_animation,
            // Node orientation and translation are already retained by
            // m3g_node_transform. The latter occurs on an embedded model
            // light even though the shared Lights.m3g only animates rotation.
            stalker_formats::m3g_objects::animation_property::ORIENTATION
            | stalker_formats::m3g_objects::animation_property::TRANSLATION => continue,
            property => {
                return Err(SceneError(format!(
                    "unsupported M3G light animation property {property}"
                )));
            }
        };
        let expected_components =
            if track.property_id == stalker_formats::m3g_objects::animation_property::COLOR {
                3
            } else {
                1
            };
        let channel = m3g_animation_channel_typed(
            graph,
            track,
            expected_components,
            stalker_formats::m3g_objects::interpolation::LINEAR,
            false,
        )?;
        if target.replace(channel).is_some() {
            return Err(SceneError(format!(
                "multiple M3G tracks target light property {}",
                track.property_id
            )));
        }
    }
    Ok(SceneLight {
        user_id: light.node.transformable.object.user_id,
        mode: light.mode,
        transform: m3g_node_transform(graph, &light.node.transformable)?,
        color: normalized_color(light.color),
        intensity: light.intensity,
        attenuation: light.attenuation,
        spot_angle_degrees: light.spot_angle_degrees,
        spot_exponent: light.spot_exponent,
        color_animation,
        intensity_animation,
        animation_clock: LightAnimationClock::default(),
    })
}

fn m3g_components<const N: usize>(
    array: &M3gVertexArray,
    vertex: usize,
    field: &str,
) -> Result<[f32; N], SceneError> {
    if usize::from(array.component_count) < N {
        return Err(SceneError(format!(
            "{field} array has {} components, expected at least {N}",
            array.component_count
        )));
    }
    if vertex >= usize::from(array.vertex_count) {
        return Err(SceneError(format!(
            "{field} vertex {vertex} exceeds {} entries",
            array.vertex_count
        )));
    }
    let start = vertex * usize::from(array.component_count);
    Ok(std::array::from_fn(|component| {
        f32::from(array.components[start + component])
    }))
}

fn normalized_color<const N: usize>(value: [u8; N]) -> [f32; N] {
    value.map(|component| f32::from(component) / 255.0)
}

fn m3g_vertex_color(
    array: Option<&M3gVertexArray>,
    default_color: [u8; 4],
    vertex: usize,
) -> Result<[f32; 4], SceneError> {
    let Some(array) = array else {
        return Ok(normalized_color(default_color));
    };
    if array.component_size != 1 || !matches!(array.component_count, 3 | 4) {
        return Err(SceneError(format!(
            "M3G color array uses {} components of {} bytes, expected RGB or RGBA bytes",
            array.component_count, array.component_size
        )));
    }
    if vertex >= usize::from(array.vertex_count) {
        return Err(SceneError(format!(
            "color vertex {vertex} exceeds {} entries",
            array.vertex_count
        )));
    }
    let start = vertex * usize::from(array.component_count);
    let component = |offset: usize| f32::from(array.components[start + offset] as i8 as u8) / 255.0;
    Ok([
        component(0),
        component(1),
        component(2),
        if array.component_count == 4 {
            component(3)
        } else {
            1.0
        },
    ])
}

fn m3g_indices(
    strip: &M3gTriangleStripArray,
    winding: u8,
    vertex_count: usize,
) -> Result<Vec<u32>, SceneError> {
    let mut triangles = Vec::new();
    let mut start = 0usize;
    for &length in &strip.strip_lengths {
        let length = length as usize;
        if length < 3 || start + length > strip.indices.len() {
            return Err(SceneError(format!(
                "invalid M3G triangle strip length {length} at index {start}"
            )));
        }
        for triangle in 0..length - 2 {
            let mut values = [
                strip.indices[start + triangle],
                strip.indices[start + triangle + 1],
                strip.indices[start + triangle + 2],
            ];
            if triangle % 2 == 1 {
                values.swap(0, 1);
            }
            // M3G constant WINDING_CW is 169; SceneV1 stores CCW triangles.
            if winding == 169 {
                values.swap(1, 2);
            }
            if values.iter().any(|index| *index as usize >= vertex_count) {
                return Err(SceneError(format!(
                    "M3G triangle index {:?} exceeds vertex count {vertex_count}",
                    values
                )));
            }
            if values[0] != values[1] && values[1] != values[2] && values[0] != values[2] {
                triangles.extend_from_slice(&values);
            }
        }
        start += length;
    }
    Ok(triangles)
}

fn m3g_primitive(
    graph: &M3gGraph,
    mesh: &M3gMesh,
    submesh_index: usize,
    material_index: usize,
) -> Result<(Primitive, Material, u8, bool), SceneError> {
    let submesh = mesh
        .submeshes
        .get(submesh_index)
        .ok_or_else(|| SceneError(format!("missing M3G submesh {submesh_index}")))?;
    let buffer = m3g_vertex_buffer(graph, mesh.vertex_buffer)?;
    let positions = m3g_vertex_array(graph, buffer.positions, "positions")?;
    let normals = (buffer.normals != 0)
        .then(|| m3g_vertex_array(graph, buffer.normals, "normals"))
        .transpose()?;
    let texcoord = buffer
        .texcoord_arrays
        .first()
        .map(|reference| {
            m3g_vertex_array(graph, reference.tex_coords, "texture coordinates")
                .map(|array| (array, reference))
        })
        .transpose()?;
    let strip = m3g_triangle_strip(graph, submesh.index_buffer)?;
    let appearance = m3g_appearance(graph, submesh.appearance)?;
    let polygon = m3g_polygon_mode(graph, appearance)?;
    let texture = m3g_texture(graph, appearance)?;
    let material = m3g_material(graph, appearance)?;
    let colors = (buffer.colors != 0)
        .then(|| m3g_vertex_array(graph, buffer.colors, "colors"))
        .transpose()?;
    let uses_vertex_color = material.is_none_or(|material| material.vertex_color_tracking_enabled);
    let node_transform = m3g_node_transform(graph, &mesh.node.transformable)?;
    let texture_matrix = texture
        .map(|texture| m3g_matrix(&texture.transformable))
        .unwrap_or(glam::Mat4::IDENTITY);
    let vertex_count = usize::from(positions.vertex_count);
    if normals.is_some_and(|array| usize::from(array.vertex_count) != vertex_count)
        || texcoord.is_some_and(|(array, _)| usize::from(array.vertex_count) != vertex_count)
        || colors.is_some_and(|array| usize::from(array.vertex_count) != vertex_count)
    {
        return Err(SceneError(
            "M3G vertex arrays disagree on vertex count".into(),
        ));
    }
    let mut vertices = Vec::with_capacity(vertex_count);
    for vertex_index in 0..vertex_count {
        let raw_position = m3g_components::<3>(positions, vertex_index, "position")?;
        let position = std::array::from_fn(|axis| {
            raw_position[axis] * buffer.position_scale + buffer.position_bias[axis]
        });
        let normal = if let Some(normals) = normals {
            let raw = glam::Vec3::from_array(m3g_components::<3>(normals, vertex_index, "normal")?);
            raw.normalize_or_zero().to_array()
        } else {
            [0.0, 1.0, 0.0]
        };
        let texcoord = if let Some((array, reference)) = texcoord {
            let raw = m3g_components::<2>(array, vertex_index, "texture coordinate")?;
            let value = glam::Vec3::new(
                raw[0] * reference.scale + reference.bias[0],
                raw[1] * reference.scale + reference.bias[1],
                reference.bias[2],
            );
            let transformed = texture_matrix.transform_point3(value);
            [transformed.x, transformed.y]
        } else {
            [0.0, 0.0]
        };
        vertices.push(Vertex {
            position,
            normal,
            texcoord,
            color: if uses_vertex_color {
                m3g_vertex_color(colors, buffer.default_color, vertex_index)?
            } else {
                [1.0; 4]
            },
            bone_index: None,
        });
    }
    let winding = polygon.map_or(168, |mode| mode.winding);
    let indices = m3g_indices(strip, winding, vertex_count)?;
    let (alpha_threshold, blending_mode) = if appearance.compositing_mode == 0 {
        (0.0, 0)
    } else {
        match m3g_reference(graph, appearance.compositing_mode, "compositing mode")? {
            DecodedObject::CompositingMode(mode) => (
                f32::from(mode.alpha_threshold) / 255.0,
                if mode.blending == 68 {
                    0
                } else {
                    mode.blending as i8
                },
            ),
            object => {
                return Err(SceneError(format!(
                    "compositing reference {} points to {:?}",
                    appearance.compositing_mode,
                    object.object_type()
                )));
            }
        }
    };
    let culling = polygon.map_or(160, |mode| mode.culling);
    let two_sided = polygon.is_some_and(|mode| mode.two_sided_lighting_enabled);
    let (diffuse_color, ambient_color, emissive_color, unlit) = material.map_or_else(
        || ([1.0; 4], [0.2; 3], [0.0; 3], true),
        |material| {
            (
                if material.vertex_color_tracking_enabled {
                    [1.0; 4]
                } else {
                    normalized_color(material.diffuse_color)
                },
                normalized_color(material.ambient_color),
                normalized_color(material.emissive_color),
                false,
            )
        },
    );
    Ok((
        Primitive {
            source_user_id: Some(mesh.node.transformable.object.user_id),
            material_index,
            vertices,
            indices,
            transform: node_transform,
            pattern_index: None,
            sprite: None,
        },
        Material {
            name: format!("M3G appearance {}", submesh.appearance),
            texture: m3g_texture_name(graph, texture)?,
            diffuse_color,
            ambient_color,
            emissive_color,
            unlit,
            linear_filtering: texture.is_some_and(|texture| texture.image_filter == 209),
            alpha_threshold,
            blending_mode,
            render_flag: culling as i32,
            cull_back_faces: None,
            two_sided_lighting: None,
            use_texture_alpha: true,
        },
        culling,
        two_sided,
    ))
}

/// Converts the mesh and node-animation subset used by the three game M3G
/// files into SceneV1.
pub fn from_m3g(data: &[u8]) -> Result<Scene, SceneError> {
    let file = stalker_formats::m3g::parse(data).map_err(|error| SceneError(error.to_string()))?;
    let graph = stalker_formats::m3g_objects::decode(&file)
        .map_err(|error| SceneError(error.to_string()))?;
    let meshes = graph
        .objects
        .iter()
        .filter_map(|object| match object {
            DecodedObject::Mesh(mesh) if mesh.node.rendering_enabled => Some(mesh),
            _ => None,
        })
        .collect::<Vec<_>>();
    let mut primitives = Vec::new();
    let mut materials = Vec::new();
    let mut culling_modes = Vec::new();
    let mut two_sided_lighting = false;
    for mesh in meshes {
        for submesh_index in 0..mesh.submeshes.len() {
            let (primitive, material, culling, two_sided) =
                m3g_primitive(&graph, mesh, submesh_index, materials.len())?;
            if !primitive.indices.is_empty() {
                primitives.push(primitive);
                materials.push(material);
                culling_modes.push(culling);
                two_sided_lighting |= two_sided;
            }
        }
    }
    let lights = graph
        .objects
        .iter()
        .filter_map(|object| match object {
            DecodedObject::Light(light) if light.node.rendering_enabled => Some(light),
            _ => None,
        })
        .map(|light| m3g_scene_light(&graph, light))
        .collect::<Result<Vec<_>, _>>()?;
    let bounds = if primitives.is_empty() {
        let positions = lights
            .iter()
            .map(|light| {
                light
                    .transform
                    .matrix_at(0.0)
                    .transform_point3(glam::Vec3::ZERO)
                    .to_array()
            })
            .collect::<Vec<_>>();
        let mut bounds = level_bounds(&positions)?;
        bounds.radius = bounds.radius.max(1.0);
        bounds
    } else {
        bounds(&primitives, None)?
    };
    let primitive_animation_duration = primitives
        .iter()
        .flat_map(|primitive| {
            [
                primitive.transform.translation_animation.as_ref(),
                primitive.transform.orientation_animation.as_ref(),
            ]
        })
        .flatten()
        .map(|channel| channel.duration_ms)
        .reduce(f32::max);
    let light_animation_duration = lights
        .iter()
        .flat_map(|light| {
            [
                light.transform.translation_animation.as_ref(),
                light.transform.orientation_animation.as_ref(),
                light.color_animation.as_ref(),
                light.intensity_animation.as_ref(),
            ]
        })
        .flatten()
        .map(|channel| channel.duration_ms)
        .reduce(f32::max);
    let animation_duration_ms = match (primitive_animation_duration, light_animation_duration) {
        (Some(first), Some(second)) => Some(first.max(second)),
        (first, second) => first.or(second),
    };
    Ok(Scene {
        source_format: "m3g".into(),
        up_axis: UpAxis::Y,
        primitives,
        materials,
        lights,
        cull_back_faces: !culling_modes.is_empty()
            && culling_modes.iter().all(|culling| *culling == 160),
        two_sided_lighting,
        animation_duration_ms,
        skeleton: None,
        bounds,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn material(blending_mode: i8, alpha_threshold: f32) -> Material {
        Material {
            name: "test".into(),
            texture: Some("texforest1.png".into()),
            diffuse_color: [1.0; 4],
            ambient_color: [1.0; 3],
            emissive_color: [0.0; 3],
            unlit: false,
            linear_filtering: false,
            alpha_threshold,
            blending_mode,
            render_flag: 160,
            cull_back_faces: None,
            two_sided_lighting: None,
            use_texture_alpha: true,
        }
    }

    /// `REPLACE` occludes, `ALPHA` becomes a cutout that also occludes, and
    /// every other recovered mode composites. An unrecovered mode composites
    /// too, which is the conservative answer: it never stamps depth.
    #[test]
    fn the_draw_class_splits_the_recovered_blending_modes() {
        assert_eq!(DrawClass::from_blending_mode(0), DrawClass::Opaque);
        assert_eq!(
            DrawClass::from_blending_mode(JSR184_ALPHA_BLENDING_MODE),
            DrawClass::Cutout
        );
        // Mascot average/add/subtract and JSR-184 `ALPHA_ADD`.
        for mode in [2i8, 4, 6, 65] {
            assert_eq!(
                DrawClass::from_blending_mode(mode),
                DrawClass::Blended,
                "mode {mode}"
            );
        }
        for mode in [1i8, 3, 66, 67, -1, i8::MIN, i8::MAX] {
            assert_eq!(
                DrawClass::from_blending_mode(mode),
                DrawClass::Blended,
                "unrecovered mode {mode} must not become an occluder"
            );
        }
    }

    /// Depth writing and back-to-front sorting are the two halves of one
    /// choice: exactly the draws that do not stamp depth need an order.
    #[test]
    fn depth_writing_and_sorting_are_complementary() {
        for class in [DrawClass::Opaque, DrawClass::Cutout, DrawClass::Blended] {
            assert_eq!(class.writes_depth(), !class.sorts_back_to_front());
        }
        assert!(depth_write_enabled(0, false));
        assert!(depth_write_enabled(JSR184_ALPHA_BLENDING_MODE, false));
        assert!(!depth_write_enabled(65, false));
        assert!(!depth_write_enabled(0, true));
        assert!(!depth_write_enabled(JSR184_ALPHA_BLENDING_MODE, true));
    }

    /// The cutout's cutoff has to *discard* something. `ForestDecors.m3g`
    /// declares alpha threshold zero, which discards nothing, so a depth write
    /// on the recovered threshold would stamp depth from a transparent texel --
    /// exactly the defect the depth write was originally turned off to avoid.
    #[test]
    fn the_cutout_cutoff_discards_fully_transparent_texels_and_nothing_else() {
        let cutout = material(JSR184_ALPHA_BLENDING_MODE, 0.0);
        assert_eq!(cutout.draw_class(), DrawClass::Cutout);
        assert_eq!(cutout.effective_alpha_threshold(), CUTOUT_ALPHA_CUTOFF);
        // Strictly above the recovered zero, which is what makes the discard
        // happen at all.
        assert!(cutout.effective_alpha_threshold() > cutout.alpha_threshold);
        // One 8-bit step: alpha 1/255 is the smallest value a decoded texture
        // can carry above zero, and it survives.
        assert_eq!(CUTOUT_ALPHA_CUTOFF, 1.0 / 255.0);
        // The recovered SceneV1 record is not rewritten.
        assert_eq!(cutout.alpha_threshold, 0.0);
    }

    /// A cutout that already discards more keeps its own threshold, and no
    /// other class is touched at all.
    #[test]
    fn the_effective_cutoff_only_ever_rises_and_only_for_cutouts() {
        assert_eq!(
            material(JSR184_ALPHA_BLENDING_MODE, 0.5).effective_alpha_threshold(),
            0.5
        );
        for mode in [0i8, 2, 4, 6, 65] {
            for threshold in [0.0, 0.5, 1.0] {
                assert_eq!(
                    material(mode, threshold).effective_alpha_threshold(),
                    threshold,
                    "mode {mode} threshold {threshold}"
                );
            }
        }
        // Out-of-range thresholds still clamp into the shader's domain.
        assert_eq!(material(0, 1.5).effective_alpha_threshold(), 1.0);
        assert_eq!(material(0, -1.0).effective_alpha_threshold(), 0.0);
    }

    /// Pins the recovered Mascot lighting constants and, with them, the two
    /// facts that make the whole model: the constructor's ambient is dead, and
    /// the parallel light points nowhere.
    #[test]
    fn the_mascot_code_light_is_the_recovered_ambient_and_nothing_else() {
        assert_eq!(mascot_light::DIRECTIONAL_INTENSITY_RAW, 2_000);
        assert_eq!(mascot_light::CONSTRUCTED_AMBIENT_INTENSITY_RAW, 2_500);
        assert_eq!(mascot_light::AMBIENT_INTENSITY_RAW, 4_000);
        // `setAmbientIntensity(4000)` runs on the next line, so the value the
        // renderer must use is never the one handed to the constructor.
        assert_ne!(
            mascot_light::AMBIENT_INTENSITY_RAW,
            mascot_light::CONSTRUCTED_AMBIENT_INTENSITY_RAW
        );
        // `new Vector3D()` has no direction, so `dot(N, normalize(0))` is zero
        // however it is evaluated and the 2,000 parallel term cannot appear.
        assert_eq!(mascot_light::DIRECTION, [0, 0, 0]);

        let light = mascot_code_light();
        assert_eq!(light.mode, 128, "the only live term is ambient");
        assert_eq!(
            light.color, [1.0; 3],
            "micro3d.v3 Light has an intensity and no colour channel"
        );
        assert!((light.intensity - 4_000.0 / 4_096.0).abs() < 1e-6);
        assert!((light.intensity - 0.976_562_5).abs() < 1e-6);
        assert!(light.color_animation.is_none() && light.intensity_animation.is_none());
    }

    /// The measured cause of the dark Mascot rooms, held as a number.
    ///
    /// `jsr184.wgsl`'s mode-128 branch accumulates
    /// `material.ambient * light.color * light.intensity` and clamps to 1
    /// before texture modulation, so this is exactly the factor every Mascot
    /// texel was multiplied by.
    #[test]
    fn the_recovered_mascot_lighting_is_not_the_invented_ambient_reflectance() {
        // What the code light produces, against a material that reflects
        // ambient fully because MBAC carries no ambient record at all.
        let recovered = (1.0_f32 * 1.0 * mascot_code_light().intensity).clamp(0.0, 1.0);
        // What the museum used to produce: the `l0` section header's ambient
        // (0x959595 at intensity 3.0) against a fabricated 0.2 reflectance.
        let previous = (0.2_f32 * (0x95 as f32 / 255.0) * 3.0).clamp(0.0, 1.0);
        assert!((recovered - 0.976_562_5).abs() < 1e-6, "{recovered}");
        assert!((previous - 0.350_588_25).abs() < 1e-5, "{previous}");
        let ratio = recovered / previous;
        assert!((2.7..2.9).contains(&ratio), "brightening factor {ratio}");
    }

    /// `simulationTimeMillis & 1000` is a bitwise AND. A modulo would be a
    /// different animation, and the two agree below 1,000 ms, so a test that
    /// only sampled early times would pass either way.
    #[test]
    fn the_animated_light_clock_masks_rather_than_wraps() {
        let masked = LightAnimationClock::MaskedWorldMillis;
        assert_eq!(masked.clip_time_ms(0.0), Some(0.0));
        assert_eq!(masked.clip_time_ms(999.0), Some(992.0));
        assert_ne!(masked.clip_time_ms(999.0), Some(999.0 % 1_000.0));
        assert_eq!(masked.clip_time_ms(1_500.0), Some(456.0));
        assert_ne!(masked.clip_time_ms(1_500.0), Some(500.0));
        assert_eq!(masked.clip_time_ms(1_024.0), Some(0.0));

        assert_eq!(
            LightAnimationClock::World.clip_time_ms(1_500.0),
            Some(1500.0)
        );
        assert_eq!(LightAnimationClock::Held.clip_time_ms(1_500.0), None);
        assert_eq!(LightAnimationClock::default(), LightAnimationClock::World);
    }

    #[test]
    fn clamps_high_dpi_surface_to_webgl_limit_without_distortion() {
        assert_eq!(fit_render_target(2220, 1290, 2048), (2048, 1190));
        assert_eq!(fit_render_target(1290, 2220, 2048), (1190, 2048));
        assert_eq!(fit_render_target(1280, 720, 2048), (1280, 720));
    }

    #[test]
    fn inspection_clip_planes_bound_depth_precision_across_scene_scales() {
        for radius in [0.5, 5.424_021, 161.012_42, 10_000.0] {
            let distance = radius * 2.7;
            let [near, far] = inspection_clip_planes(radius, distance);
            assert!(near.is_finite() && far.is_finite());
            assert!(near > 0.0 && far > distance + radius);
            assert!(far / near <= 1_500.0, "{radius}: {near}..{far}");
        }
    }

    #[test]
    fn applies_runtime_specific_level_placement_conventions() {
        let instance = LevelInstance {
            kind: LevelInstanceKind::OrientedProp,
            position: [100.0, 200.0, -300.0],
            rotation_degrees: [10.0, 20.0, 30.0],
            scale: 1.5,
            object_index: Some(7),
            raw_controls: Vec::new(),
            state: None,
        };
        let m3g = instance
            .placement_transform(LevelRuntimeProfile::M3g, 0.5, LevelObjectType::Z1Mesh)
            .unwrap();
        assert_eq!(m3g.translation, instance.position);
        assert_eq!(m3g.scale, [0.75; 3]);
        let m3g_expected = glam::Quat::from_rotation_y(20_f32.to_radians())
            * glam::Quat::from_rotation_z(30_f32.to_radians())
            * glam::Quat::from_rotation_x(10_f32.to_radians());
        assert!(glam::Quat::from_array(m3g.orientation).abs_diff_eq(m3g_expected, 1e-6));

        let mascot = instance
            .placement_transform(LevelRuntimeProfile::Mascot, 0.5, LevelObjectType::Z1Mesh)
            .unwrap();
        assert_eq!(mascot.translation, [2.45, 7.35, 4.9]);
        assert_eq!(mascot.scale, [0.75; 3]);
        let mascot_expected = glam::Quat::from_rotation_z(20_f32.to_radians())
            * glam::Quat::from_rotation_y(-30_f32.to_radians())
            * glam::Quat::from_rotation_x(10_f32.to_radians());
        assert!(glam::Quat::from_array(mascot.orientation).abs_diff_eq(mascot_expected, 1e-6));

        let light = LevelInstance {
            kind: LevelInstanceKind::Light,
            ..instance.clone()
        };
        assert!(light
            .placement_transform(LevelRuntimeProfile::Mascot, 1.0, LevelObjectType::M3gLight)
            .is_none());
        let interactive = LevelInstance {
            kind: LevelInstanceKind::Interactive,
            ..instance
        };
        assert_eq!(
            interactive
                .placement_transform(LevelRuntimeProfile::M3g, 12.0, LevelObjectType::Character,)
                .unwrap()
                .scale,
            [1.0; 3]
        );
    }

    #[test]
    fn m3g_cardinal_level_placements_keep_shared_edges_watertight() {
        let turned = NodeTransform {
            translation: [-7.2, 0.0, -4.0],
            orientation: glam::Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2).to_array(),
            ..NodeTransform::default()
        };
        let neighbour = NodeTransform {
            translation: [-7.2, 0.0, -11.0],
            ..NodeTransform::default()
        };
        let turned_corner = glam::Vec3::new(-5.0, 0.2, 2.0);
        let neighbour_corner = glam::Vec3::new(-2.0, 0.2, 2.0);

        assert_ne!(
            turned.static_matrix().transform_point3(turned_corner),
            neighbour.static_matrix().transform_point3(neighbour_corner),
            "the quaternion residue must make this regression test non-vacuous"
        );
        assert_eq!(
            exact_m3g_cardinal_placement(&turned, 0.0).transform_point3(turned_corner),
            exact_m3g_cardinal_placement(&neighbour, 0.0).transform_point3(neighbour_corner),
            "the separately placed plots must submit the same shared endpoint"
        );
    }

    #[test]
    fn placed_m3g_grass_uses_one_texel_grid_across_tile_rotations() {
        let scene = Scene {
            source_format: "z1".into(),
            up_axis: UpAxis::Y,
            primitives: Vec::new(),
            materials: vec![Material {
                name: "grass".into(),
                texture: Some("texgr2.png".into()),
                diffuse_color: [1.0; 4],
                ambient_color: [0.2; 3],
                emissive_color: [0.0; 3],
                unlit: false,
                linear_filtering: false,
                alpha_threshold: 1.0,
                blending_mode: 0,
                render_flag: 0,
                cull_back_faces: None,
                two_sided_lighting: None,
                use_texture_alpha: true,
            }],
            lights: Vec::new(),
            cull_back_faces: true,
            two_sided_lighting: false,
            bounds: Bounds {
                minimum: [0.0; 3],
                maximum: [0.0; 3],
                center: [0.0; 3],
                radius: 0.0,
            },
            skeleton: None,
            animation_duration_ms: None,
        };
        let primitive = Primitive {
            source_user_id: None,
            material_index: 0,
            vertices: vec![Vertex {
                position: [2.0, 0.2, 2.0],
                normal: [0.0, 1.0, 0.0],
                texcoord: [0.0, 0.0],
                color: [1.0; 4],
                bone_index: None,
            }],
            indices: vec![0],
            transform: NodeTransform::default(),
            pattern_index: None,
            sprite: None,
        };
        let placement = NodeTransform {
            translation: [-7.2, 0.0, -11.0],
            ..NodeTransform::default()
        };
        let vertex = placed_level_primitive_vertices_at(
            &scene,
            &primitive,
            &placement,
            0.0,
            LevelRuntimeProfile::M3g,
        )[0];
        assert_eq!(vertex.position, [-5.2, 0.2, -9.0]);
        assert_eq!(vertex.texcoord, [-2.6, -4.5]);
    }

    #[test]
    fn recovers_viewpoint_camera_pose_in_each_runtime_basis() {
        let section = LevelMapSection {
            index: 0,
            anchor: [10.0, 2.0, -5.0],
            heading_degrees: 0.0,
            tag: 0,
            ambient_light_color: 0,
            ambient_light_intensity: 0.0,
            background_color: 0,
            viewpoints: vec![LevelViewpoint {
                position: [4.0, 1.6, -5.0],
                destination_section_index: None,
                destination_viewpoint_index: None,
                yaw_limits_degrees: [54, 65],
                transition_kind: 0,
                transition_index: None,
            }],
            transition_paths: Vec::new(),
            instances: Vec::new(),
            enemies: Vec::new(),
            indices: Vec::new(),
            link: None,
        };
        let m3g = section
            .viewpoint_camera_pose(LevelRuntimeProfile::M3g, 0)
            .unwrap();
        assert_eq!(m3g.position, [4.0, 1.6, -5.0]);
        assert!((m3g.yaw_degrees + 90.0).abs() < 1e-5);
        assert_eq!(m3g.yaw_limits_degrees, [54, 65]);

        let mascot = section
            .viewpoint_camera_pose(LevelRuntimeProfile::Mascot, 0)
            .unwrap();
        assert!(glam::Vec3::from_array(mascot.position)
            .abs_diff_eq(glam::Vec3::new(0.098, 0.1225, 0.0392), 1e-6));
        assert!((mascot.yaw_degrees + 90.0).abs() < 1e-5);
        assert!(section
            .viewpoint_camera_pose(LevelRuntimeProfile::M3g, 1)
            .is_none());
    }

    #[test]
    fn m3g_sprite_placement_replaces_registry_scale_and_animates_crop() {
        let instance = LevelInstance {
            kind: LevelInstanceKind::Scenery,
            position: [2.0, 3.0, 4.0],
            rotation_degrees: [0.0, 75.0, 0.0],
            scale: 1.25,
            object_index: Some(10),
            raw_controls: Vec::new(),
            state: None,
        };
        let transform = instance
            .placement_transform(LevelRuntimeProfile::M3g, 9.0, LevelObjectType::ScaledSprite)
            .unwrap();
        assert_eq!(transform.translation, instance.position);
        assert_eq!(transform.scale, [1.25; 3]);
        assert_eq!(transform.orientation, glam::Quat::IDENTITY.to_array());

        let sprite = ScaledSprite {
            sheet_columns: 8,
            frame_count: 5,
            frame_duration_ms: 200.0,
            phase_offset_ms: 300.0,
            camera_aligned: true,
        };
        assert_eq!(sprite.texcoord_at([0.0, 0.5], 0.0), [0.125, 0.5]);
        assert_eq!(sprite.texcoord_at([1.0, 0.5], 0.0), [0.25, 0.5]);
        assert_eq!(sprite.texcoord_at([0.0, 0.5], 700.0), [0.0, 0.5]);
        assert_eq!(sprite.animation_duration_ms(), Some(1_000.0));
    }

    /// The pixel crops a 2D exhibit cycles are the runtime's own `setCrop`
    /// rectangles, and they agree with the texture coordinates a level frame
    /// samples with.
    #[test]
    fn sprite_frame_crops_are_the_recovered_set_crop_rectangles() {
        let sprite = ScaledSprite {
            sheet_columns: 8,
            frame_count: 5,
            frame_duration_ms: 200.0,
            phase_offset_ms: 0.0,
            camera_aligned: true,
        };
        // `World.updateAnimatedScenery`:
        // `setCrop(frameWidth * (((t + i*300) % 1000) / 200), 0, frameWidth, h)`
        // with `frameWidth = width / 8`. Five leading columns of a 128x32 sheet.
        let crops = sprite.frame_crops(128, 32);
        assert_eq!(
            crops,
            vec![
                [0, 0, 16, 32],
                [16, 0, 16, 32],
                [32, 0, 16, 32],
                [48, 0, 16, 32],
                [64, 0, 16, 32],
            ]
        );
        // The same division `texcoord_at` performs, so the 2D exhibit and a
        // level frame cannot disagree about which frame is which.
        for (frame, crop) in crops.iter().enumerate() {
            let time = sprite.frame_duration_ms * frame as f32;
            assert_eq!(
                sprite.texcoord_at([0.0, 0.0], time)[0] * 128.0,
                crop[0] as f32,
                "frame {frame}"
            );
        }
        // Integer division truncates exactly as the recovered expression does.
        assert_eq!(sprite.frame_crops(130, 32)[1], [16, 0, 16, 32]);
        // A static sprite is one full-image crop, and no animation at all.
        let static_sprite = ScaledSprite::static_image();
        assert_eq!(static_sprite.frame_crops(64, 64), vec![[0, 0, 64, 64]]);
        assert_eq!(static_sprite.animation_duration_ms(), None);
        // A frame count beyond the sheet cannot walk off the right edge.
        let overrun = ScaledSprite {
            sheet_columns: 2,
            frame_count: 9,
            frame_duration_ms: 50.0,
            phase_offset_ms: 0.0,
            camera_aligned: true,
        };
        assert_eq!(overrun.frame_crops(10, 4), vec![[0, 0, 5, 4], [5, 0, 5, 4]]);
    }

    #[test]
    fn standalone_effect_uses_two_fixed_crossed_sprite_planes() {
        let sprite = ScaledSprite {
            sheet_columns: 8,
            frame_count: 5,
            frame_duration_ms: 200.0,
            phase_offset_ms: 0.0,
            camera_aligned: true,
        };
        let scene = Scene::m3g_scaled_sprite_exhibit("sfire1.png".into(), 65, sprite)
            .expect("scaled sprite exhibit");
        assert_eq!(scene.source_format, "stalker-crossed-sprite-exhibit-v1");
        assert_eq!(scene.primitives.len(), 2);
        assert!(scene.primitives.iter().all(|primitive| {
            primitive
                .sprite
                .is_some_and(|sprite| !sprite.camera_aligned)
        }));
        assert_eq!(scene.materials[0].blending_mode, 65);
        assert_eq!(scene.materials[0].texture.as_deref(), Some("sfire1.png"));
        assert_eq!(scene.animation_duration_ms, Some(1_000.0));
        assert!(scene.primitives.iter().all(|primitive| {
            primitive.sprite.is_some_and(|sprite| {
                !sprite.camera_aligned
                    && sprite.frame_count == 5
                    && sprite.frame_duration_ms == 200.0
            })
        }));
        assert_eq!(scene.bounds.center, [0.0; 3]);
        assert!(
            glam::Vec3::from_array(scene.bounds.minimum).abs_diff_eq(glam::Vec3::splat(-0.5), 1e-6)
        );
        assert!(
            glam::Vec3::from_array(scene.bounds.maximum).abs_diff_eq(glam::Vec3::splat(0.5), 1e-6)
        );
    }

    #[test]
    fn assembles_static_scene_instances_in_parent_then_local_order() {
        let local_transform = NodeTransform {
            translation: [2.0, 0.0, 0.0],
            ..NodeTransform::default()
        };
        let source = Scene {
            source_format: "fixture".into(),
            up_axis: UpAxis::Y,
            primitives: vec![Primitive {
                source_user_id: None,
                material_index: 0,
                vertices: vec![
                    Vertex {
                        position: [1.0, 0.0, 0.0],
                        normal: [0.0, 1.0, 0.0],
                        texcoord: [0.0, 0.0],
                        color: [1.0; 4],
                        bone_index: None,
                    },
                    Vertex {
                        position: [0.0, 1.0, 0.0],
                        normal: [0.0, 1.0, 0.0],
                        texcoord: [0.0, 0.0],
                        color: [1.0; 4],
                        bone_index: None,
                    },
                    Vertex {
                        position: [0.0, 0.0, 1.0],
                        normal: [0.0, 1.0, 0.0],
                        texcoord: [0.0, 0.0],
                        color: [1.0; 4],
                        bone_index: None,
                    },
                ],
                indices: vec![0, 1, 2],
                transform: local_transform,
                pattern_index: None,
                sprite: None,
            }],
            materials: vec![Material {
                name: "fixture".into(),
                texture: Some("old.png".into()),
                diffuse_color: [1.0; 4],
                ambient_color: [0.2; 3],
                emissive_color: [0.0; 3],
                unlit: false,
                linear_filtering: false,
                alpha_threshold: 0.0,
                blending_mode: 0,
                render_flag: 0,
                cull_back_faces: None,
                two_sided_lighting: None,
                use_texture_alpha: true,
            }],
            lights: Vec::new(),
            cull_back_faces: false,
            two_sided_lighting: true,
            animation_duration_ms: None,
            skeleton: None,
            bounds: Bounds {
                minimum: [0.0; 3],
                maximum: [1.0; 3],
                center: [0.5; 3],
                radius: 1.0,
            },
        };
        let placement = NodeTransform {
            translation: [10.0, 0.0, 0.0],
            ..NodeTransform::default()
        };
        let assembled = assemble_static_scene_instances(&[StaticSceneInstance {
            scene: &source,
            transform: &placement,
            runtime_profile: None,
            source_user_ids: None,
            texture_override: Some("exact-texture-sha256"),
            texture_override_user_ids: None,
            time_ms: 0.0,
            include_invisible_primitives: false,
        }])
        .unwrap();
        assert_eq!(
            assembled.primitives[0].vertices[0].position,
            [13.0, 0.0, 0.0]
        );
        assert_eq!(
            assembled.materials[0].texture.as_deref(),
            Some("exact-texture-sha256")
        );
        assert_eq!(assembled.materials[0].cull_back_faces, Some(false));
        assert_eq!(assembled.materials[0].two_sided_lighting, Some(true));
        assert!(assembled.skeleton.is_none());
        assert!(assembled.animation_duration_ms.is_none());

        let mut initially_hidden = source.clone();
        initially_hidden.primitives[0].pattern_index = Some(1);
        initially_hidden.animation_duration_ms = Some(1_000.0);
        initially_hidden.skeleton = Some(Skeleton {
            bones: Vec::new(),
            action: Some(SkeletonAction {
                frame_count: 10.0,
                preview_frames_per_second: 10.0,
                bones: Vec::new(),
                dynamic_patterns: vec![
                    SkeletonDynamicPattern {
                        frame: 0.0,
                        pattern_mask: 0,
                    },
                    SkeletonDynamicPattern {
                        frame: 5.0,
                        pattern_mask: 1 << 1,
                    },
                ],
            }),
        });
        assert!(!initially_hidden.primitive_visible_at(&initially_hidden.primitives[0], 0.0));
        assert!(initially_hidden.primitive_visible_at(&initially_hidden.primitives[0], 500.0));
        let retained = assemble_static_scene_instances(&[StaticSceneInstance {
            scene: &initially_hidden,
            transform: &placement,
            runtime_profile: None,
            source_user_ids: None,
            texture_override: None,
            texture_override_user_ids: None,
            time_ms: 0.0,
            include_invisible_primitives: true,
        }])
        .unwrap();
        assert_eq!(retained.primitives.len(), 1);
    }

    #[test]
    fn mascot_level_placement_does_not_compose_the_standalone_presentation_turn() {
        let primitive = Primitive {
            source_user_id: None,
            material_index: 0,
            vertices: vec![Vertex {
                position: [1.0, 0.0, 0.0],
                normal: [1.0, 0.0, 0.0],
                texcoord: [0.0; 2],
                color: [1.0; 4],
                bone_index: None,
            }],
            indices: vec![0],
            transform: NodeTransform {
                orientation: [0.0, 0.0, 1.0, 0.0],
                ..NodeTransform::default()
            },
            pattern_index: None,
            sprite: None,
        };
        let scene = Scene {
            source_format: "mascot-mbac".into(),
            up_axis: UpAxis::Z,
            primitives: vec![primitive.clone()],
            materials: Vec::new(),
            lights: Vec::new(),
            cull_back_faces: true,
            two_sided_lighting: false,
            animation_duration_ms: None,
            skeleton: None,
            bounds: Bounds {
                minimum: [-1.0, 0.0, 0.0],
                maximum: [-1.0, 0.0, 0.0],
                center: [-1.0, 0.0, 0.0],
                radius: 0.0,
            },
        };
        let standalone =
            placed_primitive_vertices_at(&scene, &primitive, &NodeTransform::default(), 0.0);
        let placed = placed_level_primitive_vertices_at(
            &scene,
            &primitive,
            &NodeTransform::default(),
            0.0,
            LevelRuntimeProfile::Mascot,
        );
        assert!(standalone[0].position[0] < -0.999);
        assert!(placed[0].position[0] > 0.999);
    }

    #[test]
    fn converts_every_unique_level_to_a_finite_semantic_map() {
        let database = rusqlite::Connection::open("../../_reference/resources.sqlite3").unwrap();
        let mut statement = database
            .prepare(
                "SELECT DISTINCT level.sha256, level.data, registry.sha256, registry.data \
                 FROM resources level \
                 JOIN occurrences level_occurrence ON level_occurrence.resource_id=level.id \
                 JOIN occurrences registry_occurrence ON registry_occurrence.build_id=level_occurrence.build_id \
                 JOIN resources registry ON registry.id=registry_occurrence.resource_id \
                 WHERE level.kind='custom/level' AND registry.kind='custom/objects' \
                 ORDER BY level.sha256, registry.sha256",
            )
            .unwrap();
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Vec<u8>>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Vec<u8>>(3)?,
                ))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(rows.len(), 34);
        let mut totals = [0_usize; 8];
        let mut m3g_sprite_count = 0usize;
        let mut m3g_fire_sprite_count = 0usize;
        for (sha256, data, registry_sha256, registry_data) in rows {
            let map = from_level_with_objects(&data, &registry_data)
                .unwrap_or_else(|error| panic!("{sha256} + {registry_sha256}: {error}"));
            assert_eq!(map.version, 1, "{sha256} version");
            assert!(!map.sections.is_empty(), "{sha256} sections");
            assert!(map.bounds.radius.is_finite(), "{sha256} bounds");
            assert!(map.bounds.radius > 0.0, "{sha256} radius");
            let registry = map.object_registry.as_ref().expect("attached registry");
            let (expected_definition_count, runtime_profile) = match registry_sha256.as_str() {
                "a827b319675d7129b7382119f0012091bdd2d3d2b4fd4e96c81015fc95170975" => {
                    (99, LevelRuntimeProfile::M3g)
                }
                "b5aaf6a390389c16275d2fc0e07505ae8863c04f7f75818fc815654c2a5879fb" => {
                    (89, LevelRuntimeProfile::Mascot)
                }
                _ => panic!("unexpected objects registry {registry_sha256}"),
            };
            assert_eq!(
                registry.definitions.len(),
                expected_definition_count,
                "{registry_sha256}"
            );
            assert!(registry
                .definitions
                .iter()
                .enumerate()
                .all(
                    |(index, definition)| definition.index == index && definition.scale.is_finite()
                ));
            let placement_graph = map
                .placement_graph(runtime_profile)
                .unwrap_or_else(|error| panic!("{sha256} placement graph: {error}"));
            assert_eq!(placement_graph.sections.len(), map.sections.len());
            assert_eq!(
                placement_graph
                    .sections
                    .iter()
                    .map(|section| section.instances.len())
                    .sum::<usize>(),
                map.sections
                    .iter()
                    .map(|section| section.instances.len())
                    .sum::<usize>()
            );
            assert!(placement_graph
                .sections
                .iter()
                .all(|section| section.instances.iter().all(|instance| instance
                    .transform
                    .as_ref()
                    .is_none_or(|transform| {
                        transform.translation.into_iter().all(f32::is_finite)
                            && transform.orientation.into_iter().all(f32::is_finite)
                            && transform.scale.into_iter().all(f32::is_finite)
                    }))));
            for (placed_section, source_section) in
                placement_graph.sections.iter().zip(&map.sections)
            {
                let source_positions = placed_section
                    .instances
                    .iter()
                    .zip(&source_section.instances)
                    .filter(|(placed, _)| placed.transform.is_some())
                    .map(|(_, source)| source.position.map(f32::to_bits))
                    .collect::<std::collections::BTreeSet<_>>();
                let runtime_positions = placed_section
                    .instances
                    .iter()
                    .filter_map(|placed| placed.transform.as_ref())
                    .map(|transform| transform.translation.map(f32::to_bits))
                    .collect::<std::collections::BTreeSet<_>>();
                assert_eq!(
                    runtime_positions.len(),
                    source_positions.len(),
                    "{sha256} section {} collapsed distinct placements",
                    placed_section.index
                );
                for kind in [
                    LevelInstanceKind::Scenery,
                    LevelInstanceKind::Light,
                    LevelInstanceKind::OrientedProp,
                    LevelInstanceKind::Interactive,
                ] {
                    assert!(placed_section
                        .instances
                        .iter()
                        .filter(|instance| instance.kind == kind)
                        .enumerate()
                        .all(|(index, instance)| instance.kind_index == index));
                }
                for (placed, source) in placed_section
                    .instances
                    .iter()
                    .zip(&source_section.instances)
                {
                    let expected_sprite = runtime_profile == LevelRuntimeProfile::M3g
                        && placed.kind == LevelInstanceKind::Scenery
                        && placed.object_type == 1;
                    assert_eq!(placed.sprite.is_some(), expected_sprite);
                    if let Some(sprite) = placed.sprite {
                        m3g_sprite_count += 1;
                        let transform = placed.transform.as_ref().expect("M3G sprite transform");
                        assert_eq!(transform.scale, [source.scale; 3]);
                        assert_eq!(transform.orientation, glam::Quat::IDENTITY.to_array());
                        if placed.texture == "sfire1.png" {
                            m3g_fire_sprite_count += 1;
                            assert_eq!(sprite.sheet_columns, 8);
                            assert_eq!(sprite.frame_count, 5);
                            assert_eq!(sprite.frame_duration_ms, 200.0);
                            assert_eq!(sprite.phase_offset_ms, placed.kind_index as f32 * 300.0);
                        } else {
                            assert_eq!(sprite, ScaledSprite::static_image());
                        }
                    }
                }
            }
            if let Some(initial_section) = map.initial_section_index {
                assert!(
                    initial_section < map.sections.len(),
                    "{sha256} initial section"
                );
                if let Some(initial_viewpoint) = map.initial_viewpoint_index {
                    assert!(
                        initial_viewpoint < map.sections[initial_section].viewpoints.len(),
                        "{sha256} initial viewpoint"
                    );
                }
            }
            totals[0] += map.sections.len();
            for section in &map.sections {
                totals[1] += section.viewpoints.len();
                totals[2] += section.transition_paths.len();
                for (viewpoint_index, viewpoint) in section.viewpoints.iter().enumerate() {
                    let pose = section
                        .viewpoint_camera_pose(runtime_profile, viewpoint_index)
                        .unwrap_or_else(|| {
                            panic!(
                                "{sha256} section {} viewpoint {viewpoint_index} pose",
                                section.index
                            )
                        });
                    assert!(
                        pose.position.into_iter().all(f32::is_finite)
                            && pose.yaw_degrees.is_finite(),
                        "{sha256} section {} viewpoint {viewpoint_index} finite pose",
                        section.index
                    );
                    let anchor = glam::Vec3::from_array(level_runtime_position(
                        section.anchor,
                        runtime_profile,
                    ));
                    let position = glam::Vec3::from_array(pose.position);
                    let yaw = pose.yaw_degrees.to_radians();
                    let (direction, forward) = match runtime_profile {
                        LevelRuntimeProfile::M3g => (
                            glam::Vec3::new(anchor.x - position.x, 0.0, anchor.z - position.z),
                            glam::Vec3::new(-yaw.sin(), 0.0, -yaw.cos()),
                        ),
                        LevelRuntimeProfile::Mascot => (
                            glam::Vec3::new(anchor.x - position.x, anchor.y - position.y, 0.0),
                            glam::Vec3::new(-yaw.sin(), -yaw.cos(), 0.0),
                        ),
                    };
                    assert!(
                        direction.normalize_or_zero().dot(forward) > 0.999,
                        "{sha256} section {} viewpoint {viewpoint_index} faces anchor",
                        section.index
                    );
                    if let Some(destination_section) = viewpoint.destination_section_index {
                        assert!(
                            destination_section < map.sections.len(),
                            "{sha256} section {} destination",
                            section.index
                        );
                        if let Some(destination_viewpoint) = viewpoint.destination_viewpoint_index {
                            assert!(
                                destination_viewpoint
                                    < map.sections[destination_section].viewpoints.len(),
                                "{sha256} section {} destination viewpoint",
                                section.index
                            );
                        }
                    }
                }
                assert!(section.instances.iter().all(|instance| {
                    instance.position.into_iter().all(f32::is_finite)
                        && instance.rotation_degrees.into_iter().all(f32::is_finite)
                        && instance.scale.is_finite()
                        && instance
                            .object_index
                            .is_none_or(|index| usize::from(index) < registry.definitions.len())
                }));
                totals[3] += section
                    .instances
                    .iter()
                    .filter(|instance| instance.kind == LevelInstanceKind::Scenery)
                    .count();
                totals[4] += section
                    .instances
                    .iter()
                    .filter(|instance| instance.kind == LevelInstanceKind::Light)
                    .count();
                totals[5] += section
                    .instances
                    .iter()
                    .filter(|instance| instance.kind == LevelInstanceKind::OrientedProp)
                    .count();
                totals[6] += section
                    .instances
                    .iter()
                    .filter(|instance| instance.kind == LevelInstanceKind::Interactive)
                    .count();
                totals[7] += section.enemies.len();
            }
        }
        assert_eq!(totals, [182, 338, 186, 1_428, 310, 1_034, 128, 432]);
        assert_eq!(m3g_sprite_count, 121);
        assert!(m3g_fire_sprite_count > 0);
    }

    #[test]
    fn converts_z1_fixture_to_finite_scene() {
        let data = include_bytes!("../../stalker-formats/tests/fixtures/Asphalt1_00.z1");
        let scene = from_z1(data).unwrap();
        assert!(!scene.primitives.is_empty());
        assert!(scene.bounds.radius.is_finite());
        assert!(scene.bounds.radius > 0.0);
        assert_eq!(
            scene.cull_back_faces,
            scene
                .materials
                .first()
                .is_some_and(|material| material.render_flag != 1)
        );
        assert_eq!(
            scene.two_sided_lighting,
            scene
                .materials
                .iter()
                .any(|material| material.render_flag == 1)
        );
        assert!(scene
            .primitives
            .iter()
            .flat_map(|primitive| &primitive.vertices)
            .all(|vertex| vertex.position.into_iter().all(f32::is_finite)));

        let presentation = from_z1_presentation(data).unwrap();
        assert_eq!(scene.up_axis, UpAxis::Y);
        assert_eq!(presentation.up_axis, UpAxis::Z);
        let runtime = scene.primitives[0].vertices[0].position;
        let presented = presentation.primitives[0].vertices[0].position;
        assert!(glam::Vec3::from_array(presented).abs_diff_eq(
            glam::Vec3::new(runtime[0], -runtime[2], runtime[1]) * Z1_TO_MASCOT_MODEL_SCALE,
            1e-6
        ));
        assert!(
            glam::Quat::from_array(presentation.primitives[0].transform.orientation)
                .abs_diff_eq(glam::Quat::from_rotation_z(std::f32::consts::PI), 1e-6)
        );
    }

    #[test]
    fn mascot_scene_winding_agrees_with_decoded_surface_normals() {
        let database = rusqlite::Connection::open("../../_reference/resources.sqlite3").unwrap();
        let mut statement = database
            .prepare(
                "SELECT sha256, data FROM resources \
                 WHERE kind='model/mascot-mbac' ORDER BY sha256",
            )
            .unwrap();
        let rows = statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(rows.len(), 164);

        let mut corpus_aligned = 0usize;
        let mut corpus_opposed = 0usize;
        for (sha256, data) in rows {
            let scene = from_mascot(&data, "texture.bmp", [256, 256], None)
                .unwrap_or_else(|error| panic!("{sha256}: {error}"));
            assert!(scene
                .primitives
                .iter()
                .all(|primitive| primitive.transform.orientation == [0.0, 0.0, 1.0, 0.0]));
            let mut aligned = 0usize;
            let mut opposed = 0usize;
            for primitive in &scene.primitives {
                for triangle in primitive.indices.chunks_exact(3) {
                    let vertices = [
                        &primitive.vertices[triangle[0] as usize],
                        &primitive.vertices[triangle[1] as usize],
                        &primitive.vertices[triangle[2] as usize],
                    ];
                    let positions = vertices.map(|vertex| glam::Vec3::from_array(vertex.position));
                    let face_normal =
                        (positions[1] - positions[0]).cross(positions[2] - positions[0]);
                    let vertex_normal = vertices
                        .iter()
                        .map(|vertex| glam::Vec3::from_array(vertex.normal))
                        .sum::<glam::Vec3>();
                    if face_normal.length_squared() <= f32::MIN_POSITIVE
                        || vertex_normal.length_squared() <= f32::MIN_POSITIVE
                    {
                        continue;
                    }
                    let agreement = face_normal.normalize().dot(vertex_normal.normalize());
                    aligned += usize::from(agreement > 0.05);
                    opposed += usize::from(agreement < -0.05);
                }
            }
            assert!(
                aligned > opposed,
                "{sha256}: {aligned} aligned, {opposed} opposed"
            );
            corpus_aligned += aligned;
            corpus_opposed += opposed;
        }
        assert!(
            corpus_aligned > corpus_opposed * 20,
            "MBAC corpus has {corpus_aligned} aligned and {corpus_opposed} opposed triangles"
        );
    }

    #[test]
    fn mascot_spatial_values_use_affine_fixed_point_units() {
        let database = rusqlite::Connection::open("../../_reference/resources.sqlite3").unwrap();
        let data: Vec<u8> = database
            .query_row(
                "SELECT data FROM resources WHERE sha256=?1",
                ["9a9ff9bae634fdbd5ec753e8329549cb32656973da803d2d189000445c31a760"],
                |row| row.get(0),
            )
            .unwrap();
        let scene = from_mascot(&data, "t1.bmp", [256, 256], None).unwrap();
        assert!((scene.bounds.radius - 8_012.028_3 / 4_096.0).abs() < 1e-5);
        assert!(scene
            .primitives
            .iter()
            .flat_map(|primitive| &primitive.vertices)
            .flat_map(|vertex| vertex.position)
            .all(|component| component.abs() < 2.0));
    }

    /// Every Mascot model that the recovered runtime binds to an MTRA action
    /// table, checked against the real corpus.
    ///
    /// The rule under test is the recovered pairing, never an inferred
    /// filename animation: the four twelve-bone `pers_*` bodies use
    /// `anim_pers.mtra`, while the single-bone `weap_AK74`, `weap_groza`, and
    /// `weap_l85` companions use `anim_weap.mtra`. Their root channel is the
    /// authored hand attachment, so it must advance at the same posture frame
    /// as the body when the two Figures are composed in a level.
    /// What separates the two surviving payloads of every Mascot model name.
    ///
    /// All 82 `.mbac` names ship as exactly two payloads: one in the seven
    /// Sony Ericsson builds that carry 196x196 atlases, one in the two K750
    /// builds that carry 256x256 ones. Their geometry is byte-identical --
    /// same vertices, normals, bones, and vertex indices -- and their texture
    /// coordinates index the different atlas. That is the claim the museum
    /// makes when it lists one card per model and offers an atlas switcher, so
    /// it is checked here against the whole corpus rather than sampled.
    ///
    /// "Identical apart from the texture coordinates" would be too strong, so
    /// it is deliberately not asserted. Every one of the 82 pairs also differs
    /// in the first ten bytes of the retained 20-byte footer, whose second
    /// half is always equal -- the shape of a content digest over data that
    /// includes the coordinates. And two names change their polygon material
    /// word as well (bit 9 against bit 8): `Fire1_00`, and `flash`, which is
    /// what makes `flash` the only pair whose payloads differ in size, 201
    /// against 198 bytes -- eight polygons times three fewer material bits.
    /// Those two are named here rather than hidden.
    #[test]
    fn each_mascot_model_name_survives_as_two_atlas_variants() {
        let database = rusqlite::Connection::open("../../_reference/resources.sqlite3").unwrap();
        let mut statement = database
            .prepare(
                "SELECT o.path, r.sha256, r.data, b.archive FROM occurrences o \
                 JOIN resources r ON r.id=o.resource_id JOIN builds b ON b.id=o.build_id \
                 WHERE r.kind='model/mascot-mbac' ORDER BY o.path, r.sha256, b.archive",
            )
            .unwrap();
        let rows: Vec<(String, String, Vec<u8>, String)> = statement
            .query_map([], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();

        /// One byte-distinct payload of a model name and the builds shipping it.
        struct Payload {
            data: Vec<u8>,
            archives: Vec<String>,
        }
        let mut names: BTreeMap<String, BTreeMap<String, Payload>> = BTreeMap::new();
        for (path, sha256, data, archive) in rows {
            names
                .entry(path)
                .or_default()
                .entry(sha256)
                .or_insert(Payload {
                    data,
                    archives: Vec::new(),
                })
                .archives
                .push(archive);
        }
        assert_eq!(names.len(), 82, "distinct Mascot model names");

        // Builds whose shared atlases are 196x196; the two K750 builds are
        // the 256x256 side. Read from the corpus, not assumed.
        let atlas_width = |archive: &str| -> u32 {
            let data: Vec<u8> = database
                .query_row(
                    "SELECT r.data FROM occurrences o JOIN resources r ON r.id=o.resource_id \
                     JOIN builds b ON b.id=o.build_id WHERE b.archive=?1 AND o.path='t1.bmp'",
                    [archive],
                    |row| row.get(0),
                )
                .unwrap_or_else(|error| panic!("{archive} t1.bmp: {error}"));
            stalker_formats::mascot::parse_bitmap(&data).unwrap().width
        };

        let mut material_word_exceptions = Vec::new();
        for (name, payloads) in &names {
            assert_eq!(payloads.len(), 2, "{name} payload count");
            let parsed = payloads
                .iter()
                .map(|(sha256, payload)| {
                    let model = stalker_formats::mascot::parse_model(&payload.data)
                        .unwrap_or_else(|error| panic!("{name} {sha256}: {error}"));
                    let width = atlas_width(&payload.archives[0]);
                    assert!(
                        payload
                            .archives
                            .iter()
                            .all(|archive| atlas_width(archive) == width),
                        "{name} {sha256} spans mixed atlas sizes"
                    );
                    (model, width)
                })
                .collect::<Vec<_>>();
            let [(left, left_atlas), (right, right_atlas)] = &parsed[..] else {
                unreachable!("payload count was asserted");
            };

            // Geometry is byte-identical on both sides.
            assert_eq!(left.vertices, right.vertices, "{name} vertices");
            assert_eq!(left.normals, right.normals, "{name} normals");
            assert_eq!(left.bones, right.bones, "{name} bones");
            assert_eq!(left.patterns, right.patterns, "{name} patterns");
            assert_eq!(left.colored_polygons, right.colored_polygons, "{name}");
            assert_eq!(
                left.textured_polygons.len(),
                right.textured_polygons.len(),
                "{name} polygon count"
            );
            for (index, (a, b)) in left
                .textured_polygons
                .iter()
                .zip(&right.textured_polygons)
                .enumerate()
            {
                assert_eq!(a.indices, b.indices, "{name} polygon {index} indices");
                assert_ne!(a.texcoords, b.texcoords, "{name} polygon {index} UVs");
                if a.material != b.material {
                    material_word_exceptions.push(name.clone());
                }
            }

            // The two atlases differ, and each payload's coordinates stay
            // inside the atlas its builds ship.
            assert_ne!(left_atlas, right_atlas, "{name} atlas sizes");
            for (model, atlas) in &parsed {
                let widest = model
                    .textured_polygons
                    .iter()
                    .flat_map(|polygon| &polygon.texcoords)
                    .flat_map(|texcoord| texcoord.iter().copied())
                    .max()
                    .unwrap_or(0);
                assert!(
                    u32::from(widest) < *atlas,
                    "{name}: texel {widest} outside its {atlas}px atlas"
                );
            }
        }
        material_word_exceptions.sort_unstable();
        material_word_exceptions.dedup();
        assert_eq!(
            material_word_exceptions,
            vec!["Fire1_00.mbac".to_owned(), "flash.mbac".to_owned()],
            "models differing by more than their texture coordinates"
        );
    }

    #[test]
    fn single_bone_mascot_figures_retain_posture_motion() {
        let database = rusqlite::Connection::open("../../_reference/resources.sqlite3").unwrap();
        let payload = |path: &str, archive: &str| -> Vec<u8> {
            database
                .query_row(
                    "SELECT r.data FROM occurrences o JOIN resources r ON r.id=o.resource_id \
                     JOIN builds b ON b.id=o.build_id WHERE o.path=?1 AND b.archive=?2",
                    [path, archive],
                    |row| row.get(0),
                )
                .unwrap_or_else(|error| panic!("{path} in {archive}: {error}"))
        };
        // Both Mascot atlas variants ship every one of these models.
        for archive in ["sony-ericsson-k300_en.jar", "sony-ericsson-k750_en.jar"] {
            for (model, track, bones) in [
                ("weap_AK74.mbac", "anim_weap.mtra", 1),
                ("weap_groza.mbac", "anim_weap.mtra", 1),
                ("weap_l85.mbac", "anim_weap.mtra", 1),
                ("flash.mbac", "flash.mtra", 1),
                ("pers_bandit.mbac", "anim_pers.mtra", 12),
                ("pers_killer.mbac", "anim_pers.mtra", 12),
                ("pers_soldier.mbac", "anim_pers.mtra", 12),
                ("pers_stalker.mbac", "anim_pers.mtra", 12),
            ] {
                let action = payload(track, archive);
                let scene = from_mascot(
                    &payload(model, archive),
                    "t3.bmp",
                    [256, 256],
                    Some(&action),
                )
                .unwrap_or_else(|error| panic!("{model} in {archive}: {error}"));
                let skeleton = scene
                    .skeleton
                    .as_ref()
                    .expect("Mascot models carry a skeleton");
                assert_eq!(skeleton.bones.len(), bones, "{model} bone count");
                let table = skeleton.action.as_ref().expect("the MTRA table was read");
                assert_eq!(table.dynamic_patterns.len(), 1, "{model} pattern channel");
                assert_eq!(table.bones.len(), bones, "{model} bone channel");
                assert!(scene.animation_duration_ms.is_some(), "{model}");

                // Figure.setPosture changes every one of these Figures,
                // including the one-bone weapon and muzzle-flash companions.
                let start = skeleton.matrices_at(0.0);
                let mut widest = 0.0f32;
                for frame in 0..280 {
                    let now = skeleton.matrices_at(frame as f32 * 1_000.0 / 30.0);
                    for (bind, posed) in start.iter().zip(&now) {
                        widest = widest.max(
                            (*bind - *posed)
                                .to_cols_array()
                                .iter()
                                .fold(0.0f32, |worst, value| worst.max(value.abs())),
                        );
                    }
                }
                assert!(widest > scene.bounds.radius, "{model} moved {widest}");
                assert!(scene
                    .primitives
                    .iter()
                    .all(|primitive| scene.primitive_visible_at(primitive, 4_000.0)));
            }
        }
    }

    #[test]
    fn the_m3g_character_port_closes_only_the_two_part_head_seam() {
        let database = rusqlite::Connection::open("../../_reference/resources.sqlite3").unwrap();
        let payload = |path: &str| -> Vec<u8> {
            database
                .query_row(
                    "SELECT r.data FROM occurrences o JOIN resources r ON r.id=o.resource_id \
                     JOIN builds b ON b.id=o.build_id WHERE o.path=?1 AND b.archive='sony-ericsson-k750_en.jar'",
                    [path],
                    |row| row.get(0),
                )
                .unwrap()
        };
        let scene = from_mascot(
            &payload("pers_stalker.mbac"),
            "t3.bmp",
            [256, 256],
            Some(&payload("anim_pers.mtra")),
        )
        .unwrap();
        let before = scene.skeleton.as_ref().unwrap().bones.clone();
        assert_eq!(before.len(), MASCOT_CHARACTER_BONE_COUNT);
        let ported = port_mascot_character_to_m3g(scene).unwrap();
        let after = &ported.skeleton.as_ref().unwrap().bones;
        for (index, (before, after)) in before.iter().zip(after).enumerate() {
            let mut expected = *before;
            if index < MASCOT_CHARACTER_HEAD_BONE_COUNT {
                expected.bind_transform[11] -= MASCOT_CHARACTER_HEAD_SEAM_CORRECTION;
            }
            assert_eq!(*after, expected, "bone {index}");
        }
    }

    #[test]
    fn mascot_weapon_postures_stay_attached_to_every_armed_body() {
        let database = rusqlite::Connection::open("../../_reference/resources.sqlite3").unwrap();
        let payload = |path: &str| -> Vec<u8> {
            database
                .query_row(
                    "SELECT r.data FROM occurrences o JOIN resources r ON r.id=o.resource_id \
                     JOIN builds b ON b.id=o.build_id WHERE o.path=?1 AND b.archive='sony-ericsson-k300_en.jar'",
                    [path],
                    |row| row.get(0),
                )
                .unwrap()
        };
        let body_action = payload("anim_pers.mtra");
        let weapon_action = payload("anim_weap.mtra");
        for (body_name, weapon_name) in [
            ("pers_bandit.mbac", "weap_AK74.mbac"),
            ("pers_bandit.mbac", "weap_groza.mbac"),
            ("pers_bandit.mbac", "weap_l85.mbac"),
            ("pers_killer.mbac", "weap_AK74.mbac"),
            ("pers_killer.mbac", "weap_groza.mbac"),
            ("pers_killer.mbac", "weap_l85.mbac"),
            ("pers_stalker.mbac", "weap_AK74.mbac"),
            ("pers_stalker.mbac", "weap_groza.mbac"),
            ("pers_stalker.mbac", "weap_l85.mbac"),
            ("pers_soldier.mbac", "weap_AK74.mbac"),
            ("pers_soldier.mbac", "weap_groza.mbac"),
            ("pers_soldier.mbac", "weap_l85.mbac"),
        ] {
            let body = from_mascot(
                &payload(body_name),
                "t3.bmp",
                [256, 256],
                Some(&body_action),
            )
            .unwrap();
            let weapon = from_mascot(
                &payload(weapon_name),
                "t2.bmp",
                [256, 256],
                Some(&weapon_action),
            )
            .unwrap();
            // L6's armed stalker/soldier interactives hold posture code 23;
            // include that late clip frame rather than proving only the first
            // half of the shared action table.
            for frame in [20.0_f32, 50.0, 80.0, 110.0, 140.0, 230.0] {
                let at = frame * 1_000.0 / 30.0;
                let bounds = |scene: &Scene| {
                    scene
                        .primitives
                        .iter()
                        .flat_map(|primitive| {
                            placed_level_primitive_vertices_at(
                                scene,
                                primitive,
                                &NodeTransform::default(),
                                at,
                                LevelRuntimeProfile::Mascot,
                            )
                        })
                        .fold(
                            ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]),
                            |(mut min, mut max), vertex| {
                                for axis in 0..3 {
                                    min[axis] = min[axis].min(vertex.position[axis]);
                                    max[axis] = max[axis].max(vertex.position[axis]);
                                }
                                (min, max)
                            },
                        )
                };
                let (body_min, body_max) = bounds(&body);
                let (weapon_min, weapon_max) = bounds(&weapon);
                for axis in 0..3 {
                    assert!(
                        body_min[axis] <= weapon_max[axis] && weapon_min[axis] <= body_max[axis],
                        "{weapon_name} left {body_name} at posture frame {frame}: \
                         body {body_min:?}..{body_max:?}, weapon {weapon_min:?}..{weapon_max:?}",
                    );
                }
            }
        }
    }

    #[test]
    fn mascot_fire_recovers_the_java_five_pattern_cycle() {
        let database = rusqlite::Connection::open("../../_reference/resources.sqlite3").unwrap();
        for sha256 in [
            "72305b613dc9cc25104f81d54f3275ce72a5a3d9f19c6830dd601dd37ff61061",
            "e29d46ba73e76f0856cb81304beba599296f35b13319da498ee7b1d0ee7a319c",
        ] {
            let data: Vec<u8> = database
                .query_row(
                    "SELECT data FROM resources WHERE sha256=?1",
                    [sha256],
                    |row| row.get(0),
                )
                .unwrap();
            let scene = from_mascot(&data, "t3.bmp", [256, 256], None).unwrap();
            let action = scene.skeleton.as_ref().unwrap().action.as_ref().unwrap();
            assert_eq!(scene.animation_duration_ms, Some(1_000.0));
            assert_eq!(action.preview_frames_per_second, 5.0);
            assert_eq!(action.dynamic_patterns.len(), 5);
            for frame in 0..5 {
                let time_ms = frame as f32 * 200.0;
                let visible = scene
                    .primitives
                    .iter()
                    .filter(|primitive| scene.primitive_visible_at(primitive, time_ms))
                    .map(|primitive| primitive.pattern_index.unwrap())
                    .collect::<Vec<_>>();
                assert_eq!(visible, vec![frame + 1], "{sha256} frame {frame}");
            }
        }
    }

    /// The composed character's recovered orientation, pinned after the
    /// museum exhibit was reported as drawing enemies back to front. The
    /// tempting repair would have been to give M3G the 180-degree
    /// presentation rotation Mascot gets, and that would have been the actual
    /// defect: `pers.m3g` is already in the runtime convention.
    ///
    /// The evidence that it needs none:
    ///
    /// - the file contains no `Group` at all, so this flat mesh walk drops no
    ///   parent transform -- and the runtime re-parents the duplicated meshes
    ///   under a fresh identity `Group` anyway
    ///   (`CharacterModelFactory.loadEnemyCharacterModel`);
    /// - nothing in `CharacterModelFactory` rotates a node, and `World` only
    ///   ever yaws the finished group about +Y by the recovered spawn angle.
    ///   The two `+180` constants in `World` orient the third-person *player*
    ///   group, never an enemy;
    /// - so the rig's forward is authored into the file, and it is +Z. The
    ///   muzzle-flash light -- duplicated with rendering disabled and read
    ///   only for its world transform, so it marks the barrel's tip -- stands
    ///   well ahead of every body mesh along +Z, and the target-marker
    ///   anchors climb straight up the body's own axis.
    ///
    /// Paired with `camera::tests::the_default_camera_stands_in_front_of_a
    /// _y_up_rig`, this is the whole contract: the exhibit opens on the
    /// enemy's front. Mascot reaches the same convention through its own
    /// recovered rotation, which `mascot_scene_winding_agrees_with_decoded
    /// _surface_normals` pins separately.
    #[test]
    fn the_composed_m3g_character_rig_is_authored_facing_forward() {
        let database = rusqlite::Connection::open("../../_reference/resources.sqlite3").unwrap();
        let data: Vec<u8> = database
            .query_row(
                "SELECT data FROM resources WHERE sha256=?1",
                ["642315ad490375c0db7cce99069e75b66cc2b016185296eed14f15cac3940c06"],
                |row| row.get(0),
            )
            .unwrap();
        let scene = from_m3g(&data).unwrap();

        // No injected presentation rotation anywhere: every decoded
        // orientation is the file's own component transform, and Mascot's
        // 180-degree Z marker never appears on an M3G node.
        assert!(scene
            .primitives
            .iter()
            .map(|primitive| primitive.transform.orientation)
            .chain(scene.lights.iter().map(|light| light.transform.orientation))
            .all(|orientation| orientation != [0.0, 0.0, 1.0, 0.0]));

        // The rig's forward. The frontmost body mesh reaches +0.124; the
        // muzzle flash sits at +0.717, nearly six times further along the
        // same axis, which is only true of a rig whose weapon points +Z.
        let body_front = scene
            .primitives
            .iter()
            .filter(|primitive| (1..=12).contains(&primitive.source_user_id.unwrap_or_default()))
            .map(|primitive| primitive.transform.translation[2])
            .fold(f32::MIN, f32::max);
        let flash = scene
            .lights
            .iter()
            .find(|light| light.user_id == 50)
            .expect("pers.m3g carries the muzzle-flash light");
        assert!(
            flash.transform.translation[2] > body_front + 0.5,
            "muzzle flash {} is not ahead of the body front {body_front}",
            flash.transform.translation[2]
        );

        // The three enemy weapon meshes are alternatives for one hand slot,
        // so they share a transform exactly. A weapon "oriented for a
        // different attachment point" is therefore not a thing this file can
        // express -- swapping the archetype cannot move or turn the weapon.
        let weapons = scene
            .primitives
            .iter()
            .filter(|primitive| (22..=24).contains(&primitive.source_user_id.unwrap_or_default()))
            .map(|primitive| {
                (
                    primitive.transform.translation,
                    primitive.transform.orientation,
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(weapons.len(), 3);
        assert!(weapons.windows(2).all(|pair| pair[0] == pair[1]));
    }

    #[test]
    fn converts_both_geometry_m3g_files_from_the_catalog() {
        let database = rusqlite::Connection::open("../../_reference/resources.sqlite3").unwrap();
        for sha256 in [
            "69e03807ddb703512aa188a12ec2aadadcb9e577b6cbdfac4cd23f9937c1a901",
            "642315ad490375c0db7cce99069e75b66cc2b016185296eed14f15cac3940c06",
        ] {
            let data: Vec<u8> = database
                .query_row(
                    "SELECT data FROM resources WHERE sha256=?1",
                    [sha256],
                    |row| row.get(0),
                )
                .unwrap();
            let scene = from_m3g(&data).unwrap();
            assert_eq!(scene.source_format, "m3g");
            assert!(!scene.primitives.is_empty());
            assert_eq!(scene.primitives.len(), scene.materials.len());
            let source_user_ids = scene
                .primitives
                .iter()
                .map(|primitive| primitive.source_user_id.expect("M3G mesh user ID"))
                .collect::<std::collections::BTreeSet<_>>();
            assert!(scene.bounds.radius.is_finite());
            assert!(scene.bounds.radius > 0.0);
            assert!(scene
                .primitives
                .iter()
                .flat_map(|primitive| &primitive.vertices)
                .all(|vertex| vertex.position.into_iter().all(f32::is_finite)));
            assert!(scene
                .primitives
                .iter()
                .flat_map(|primitive| &primitive.vertices)
                .all(|vertex| vertex.color == [1.0; 4]));
            assert!(scene
                .materials
                .iter()
                .all(|material| { !material.unlit && material.emissive_color == [0.0; 3] }));

            let diffuse_colors = scene
                .materials
                .iter()
                .map(|material| {
                    material
                        .diffuse_color
                        .map(|component| (component * 255.0).round() as u8)
                })
                .collect::<std::collections::BTreeSet<_>>();
            let expected = if sha256.starts_with("69e038") {
                std::collections::BTreeSet::from([[255, 255, 255, 255]])
            } else {
                std::collections::BTreeSet::from([[149, 149, 149, 255], [255, 255, 255, 255]])
            };
            assert_eq!(diffuse_colors, expected);
            if sha256.starts_with("69e038") {
                assert_eq!(source_user_ids, (1..=7).collect());
                assert_eq!(scene.animation_duration_ms, None);
                assert!(scene.primitives.iter().all(|primitive| {
                    primitive.transform.translation_animation.is_none()
                        && primitive.transform.orientation_animation.is_none()
                }));
            } else {
                assert_eq!(
                    source_user_ids,
                    std::collections::BTreeSet::from([
                        1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 22, 23, 24, 25, 30, 31, 32, 33,
                    ])
                );
                assert_eq!(scene.animation_duration_ms, Some(2_800.0));
                assert_eq!(
                    scene
                        .primitives
                        .iter()
                        .filter(|primitive| primitive.transform.translation_animation.is_some())
                        .count(),
                    16
                );
                assert_eq!(
                    scene
                        .primitives
                        .iter()
                        .filter(|primitive| primitive.transform.orientation_animation.is_some())
                        .count(),
                    16
                );
                assert!(scene.primitives.iter().any(|primitive| {
                    primitive.transform.matrix_at(0.0) != primitive.transform.matrix_at(700.0)
                }));
                assert!(scene.primitives.iter().all(|primitive| {
                    primitive.transform.matrix_at(0.0) == primitive.transform.matrix_at(2_800.0)
                }));
                let animated = scene
                    .primitives
                    .iter()
                    .find(|primitive| primitive.transform.translation_animation.is_some())
                    .unwrap();
                let placement = NodeTransform {
                    translation: [10.0, 0.0, 0.0],
                    ..NodeTransform::default()
                };
                let pose_zero = placed_primitive_vertices_at(&scene, animated, &placement, 0.0);
                let pose_mid = placed_primitive_vertices_at(&scene, animated, &placement, 700.0);
                let pose_loop = placed_primitive_vertices_at(&scene, animated, &placement, 2_800.0);
                assert!(pose_zero
                    .iter()
                    .zip(&pose_mid)
                    .any(|(zero, mid)| zero.position != mid.position));
                assert_eq!(pose_zero, pose_loop);
                let body_material = scene
                    .primitives
                    .iter()
                    .find(|primitive| primitive.source_user_id == Some(1))
                    .unwrap()
                    .material_index;
                let accessory_material = scene
                    .primitives
                    .iter()
                    .find(|primitive| primitive.source_user_id == Some(22))
                    .unwrap()
                    .material_index;
                let assembled = assemble_static_scene_instances(&[StaticSceneInstance {
                    scene: &scene,
                    transform: &NodeTransform::default(),
                    runtime_profile: None,
                    source_user_ids: Some(&[1, 22]),
                    texture_override: Some("exact-skin-sha256"),
                    texture_override_user_ids: Some(&[1]),
                    time_ms: 0.0,
                    include_invisible_primitives: false,
                }])
                .unwrap();
                assert_eq!(assembled.primitives.len(), 2);
                assert_eq!(
                    assembled.materials[body_material].texture.as_deref(),
                    Some("exact-skin-sha256")
                );
                assert_eq!(
                    assembled.materials[accessory_material].texture.as_deref(),
                    Some("texobj2.png")
                );
            }
        }
    }

    #[test]
    fn converts_lights_m3g_with_animated_properties() {
        let database = rusqlite::Connection::open("../../_reference/resources.sqlite3").unwrap();
        let data: Vec<u8> = database
            .query_row(
                "SELECT data FROM resources WHERE sha256=?1",
                ["dbdd8302b00dcf6c08ef0f656c4933c82eeb85d2e2aeda983aeb5a95e31232e2"],
                |row| row.get(0),
            )
            .unwrap();
        let scene = from_m3g(&data).unwrap();
        assert!(scene.primitives.is_empty());
        assert!(scene.materials.is_empty());
        assert_eq!(scene.lights.len(), 10);
        assert_eq!(scene.animation_duration_ms, Some(1_000.0));
        assert_eq!(
            scene
                .lights
                .iter()
                .map(|light| light.user_id)
                .collect::<Vec<_>>(),
            (1..=10).collect::<Vec<_>>()
        );
        assert_eq!(
            scene
                .lights
                .iter()
                .filter(|light| light.mode == 131)
                .count(),
            1
        );
        let animated = &scene.lights[1];
        assert!(animated.intensity_animation.is_some());
        assert!(animated.color_animation.is_some());
        assert_ne!(
            animated.state_at(0.0).intensity,
            animated.state_at(200.0).intensity
        );
        assert_ne!(animated.state_at(0.0).color, animated.state_at(200.0).color);
        let rotating = &scene.lights[5];
        assert!(rotating.transform.orientation_animation.is_some());
        assert_ne!(
            rotating.state_at(0.0).direction,
            rotating.state_at(200.0).direction
        );
    }

    #[test]
    fn jsr184_slerp_does_not_force_the_shortest_orientation_path() {
        let end = glam::Quat::from_axis_angle(glam::Vec3::Y, 270.0f32.to_radians()).to_array();
        let channel = AnimationChannel {
            property_id: 268,
            interpolation: 177,
            repeat_mode: 192,
            duration_ms: 1_000.0,
            controller: AnimationController {
                speed: 1.0,
                weight: 1.0,
                active_interval_start: 0,
                active_interval_end: 0,
                reference_sequence_time: 0.0,
                reference_world_time: 0,
            },
            keyframes: vec![
                AnimationKeyframe {
                    time_ms: 0.0,
                    value: [0.0, 0.0, 0.0, 1.0],
                },
                AnimationKeyframe {
                    time_ms: 1_000.0,
                    value: end,
                },
            ],
        };
        let halfway = channel.sample(500.0).unwrap();
        assert!(halfway[1] > 0.9, "expected the encoded 135-degree path");
        assert!((halfway[3] - 0.382_683_43).abs() < 0.000_01);
    }

    #[test]
    fn z1_emissive_rule_matches_only_the_three_sky_meshes() {
        let database = rusqlite::Connection::open("../../_reference/resources.sqlite3").unwrap();
        let mut statement = database
            .prepare("SELECT sha256, data FROM resources WHERE kind='custom/z1' ORDER BY sha256")
            .unwrap();
        let rows = statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        let emissive = rows
            .iter()
            .filter_map(|(sha256, data)| {
                let scene = from_z1(data).unwrap();
                assert!(scene
                    .materials
                    .iter()
                    .all(|material| material.diffuse_color == [0.8, 0.8, 0.8, 1.0]));
                // `Material::is_sky` must agree with the emissive rule on the
                // whole Z1 corpus: the white-emissive materials are exactly
                // the threshold-zero sky materials, nothing else.
                for material in &scene.materials {
                    assert_eq!(material.is_sky(), material.emissive_color == [1.0; 3]);
                }
                scene
                    .materials
                    .iter()
                    .any(|material| material.emissive_color == [1.0; 3])
                    .then_some(sha256.as_str())
            })
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(
            emissive,
            std::collections::BTreeSet::from([
                "056c1a82e96ef623bc01407e6990f2de8f5e7c30954b596900332fbd0bea1a1a",
                "1666017415cdfa39fe3c458a379c37f69a3da7db83c9728c5b2c5784194f5244",
                "6c3c409a3103561aab75c152c10c4b9b64d7820b8472183fc587e94b18a54da7",
            ])
        );
    }

    /// The sky identity is a Z1 rule; no recovered M3G or Mascot material may
    /// satisfy it, or a whole-level viewer would hide real geometry when the
    /// sky layer is toggled off.
    #[test]
    fn sky_identity_matches_no_m3g_or_mascot_material() {
        let database = rusqlite::Connection::open("../../_reference/resources.sqlite3").unwrap();
        let mut statement = database
            .prepare(
                "SELECT sha256, data, kind FROM resources \
                 WHERE kind IN ('model/m3g', 'model/mascot-mbac') ORDER BY sha256",
            )
            .unwrap();
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Vec<u8>>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert!(!rows.is_empty());
        for (sha256, data, kind) in rows {
            let scene = if kind == "model/m3g" {
                from_m3g(&data).unwrap()
            } else {
                from_mascot(&data, "texture.bmp", [256, 256], None)
                    .unwrap_or_else(|error| panic!("{sha256}: {error}"))
            };
            for material in &scene.materials {
                assert!(
                    !material.is_sky(),
                    "{kind} {sha256} material {} wrongly matches the Z1 sky identity",
                    material.name
                );
            }
        }
    }

    /// The name-based placement identity is pinned to the corpus: on Z1
    /// occurrences it must agree exactly with the proven material rule, it
    /// must never match an M3G occurrence, and on Mascot occurrences it may
    /// select only the recovered sky models -- the same-named cross-build
    /// counterparts of the three proven Z1 sky meshes.
    #[test]
    fn sky_model_names_bind_exactly_to_the_proven_sky_meshes() {
        let database = rusqlite::Connection::open("../../_reference/resources.sqlite3").unwrap();
        let mut statement = database
            .prepare(
                "SELECT DISTINCT r.sha256, r.kind, o.path FROM occurrences o \
                 JOIN resources r ON r.id=o.resource_id \
                 WHERE r.kind IN ('custom/z1', 'model/mascot-mbac', 'model/m3g') \
                 ORDER BY r.sha256, o.path",
            )
            .unwrap();
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert!(!rows.is_empty());
        let proven_z1_skies = [
            "056c1a82e96ef623bc01407e6990f2de8f5e7c30954b596900332fbd0bea1a1a",
            "1666017415cdfa39fe3c458a379c37f69a3da7db83c9728c5b2c5784194f5244",
            "6c3c409a3103561aab75c152c10c4b9b64d7820b8472183fc587e94b18a54da7",
        ];
        let mut mascot_sky_blobs = std::collections::BTreeSet::new();
        for (sha256, kind, path) in rows {
            match kind.as_str() {
                "custom/z1" => assert_eq!(
                    is_sky_model_name(&path),
                    proven_z1_skies.contains(&sha256.as_str()),
                    "Z1 name rule and material rule disagree for {path} ({sha256})"
                ),
                "model/m3g" => assert!(
                    !is_sky_model_name(&path),
                    "M3G occurrence {path} wrongly matches the sky name rule"
                ),
                _ => {
                    if is_sky_model_name(&path) {
                        mascot_sky_blobs.insert((
                            path.rsplit(['/', '\\'])
                                .next()
                                .expect("split yields at least one segment")
                                .to_ascii_lowercase(),
                            sha256.clone(),
                        ));
                    }
                }
            }
        }
        assert_eq!(
            mascot_sky_blobs
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<std::collections::BTreeSet<_>>(),
            std::collections::BTreeSet::from(["sky1_00.mbac", "sky2_00.mbac", "sky3_00.mbac"]),
            "the Mascot sky set must stay exactly the recovered cross-build sky names"
        );
        assert_eq!(
            mascot_sky_blobs.len(),
            6,
            "each Mascot sky name has exactly its two build-variant blobs"
        );
    }

    #[test]
    fn z1_cull_none_matches_the_three_flag_one_meshes() {
        let database = rusqlite::Connection::open("../../_reference/resources.sqlite3").unwrap();
        let mut statement = database
            .prepare("SELECT sha256, data FROM resources WHERE kind='custom/z1' ORDER BY sha256")
            .unwrap();
        let rows = statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        let cull_none = rows
            .iter()
            .filter_map(|(sha256, data)| {
                let scene = from_z1(data).unwrap();
                (!scene.cull_back_faces).then_some(sha256.as_str())
            })
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(
            cull_none,
            std::collections::BTreeSet::from([
                "1c007258bb6b86ef25c6ab5f1b62161b4822c6e65b9125b749147cb0d7458b0e",
                "298b17fda6a95461bc05d7f49a062e392eca2b9c4551f928190c49a780a30d9a",
                "e5298305bf96301e845b64f63f626acced3f3d546e600215f983ddef950f81d4",
            ])
        );
    }
}

#[cfg(test)]
mod screen_axes_tests {
    use super::ScreenAxes;
    use glam::Vec3;

    /// The basis is orthonormal and lies in the screen plane, for **both**
    /// vertical axes the corpus uses. A `Vec3::Y` hardcoded in place of `up`
    /// passes the Y-up half of this and fails the Z-up half.
    ///
    /// A view along the up axis has no screen plane at all; that case is
    /// genuinely degenerate and belongs to the test below, not here.
    #[test]
    fn the_basis_is_orthonormal_for_both_up_axes() {
        let mut checked = 0;
        for up in [Vec3::Y, Vec3::Z] {
            for view in [
                Vec3::new(1.0, 0.0, 0.0),
                Vec3::new(0.0, 0.0, -1.0),
                Vec3::new(1.0, -1.0, 1.0),
                Vec3::new(-0.3, 0.9, 0.2),
            ] {
                if view.normalize().dot(up).abs() > 0.999 {
                    continue;
                }
                checked += 1;
                let axes = ScreenAxes::from_view(view, up);
                assert!(
                    (axes.right.length() - 1.0).abs() < 1e-5,
                    "right not unit for up={up:?} view={view:?}"
                );
                assert!(
                    (axes.up.length() - 1.0).abs() < 1e-5,
                    "up not unit for up={up:?} view={view:?}"
                );
                assert!(
                    axes.right.dot(axes.up).abs() < 1e-5,
                    "right and up not perpendicular for up={up:?} view={view:?}"
                );
                // And the plane really is the screen plane: both axes are
                // perpendicular to the view direction.
                let forward = -axes.backward;
                assert!(axes.right.dot(forward).abs() < 1e-5);
                assert!(axes.up.dot(forward).abs() < 1e-5);
            }
        }
        assert_eq!(checked, 7, "the sweep must not skip itself into vacuity");
    }

    /// For a Z-up scene the screen right stays perpendicular to Z, which is
    /// what keeps a pan in the plane the model is standing on. Building the
    /// basis against `Vec3::Y` instead tilts it out of that plane.
    #[test]
    fn a_z_up_scene_pans_in_its_own_plane() {
        let view = Vec3::new(0.4, 0.9, -0.2).normalize();
        let correct = ScreenAxes::from_view(view, Vec3::Z);
        assert!(
            correct.right.dot(Vec3::Z).abs() < 1e-5,
            "right leaves the ground plane: {:?}",
            correct.right
        );

        let wrong = ScreenAxes::from_view(view, Vec3::Y);
        assert!(
            wrong.right.dot(Vec3::Z).abs() > 0.1,
            "the defect this guards against no longer differs, so the test is vacuous"
        );
    }

    /// A view direction parallel to the up axis degenerates to zero rather
    /// than to a NaN basis -- and that is exactly why the axis must be the
    /// scene's own: a Z-up model viewed along +Y is an ordinary camera, but
    /// with `Vec3::Y` substituted it would collapse and pan would stop.
    #[test]
    fn a_view_along_the_up_axis_degenerates_predictably() {
        let axes = ScreenAxes::from_view(Vec3::Z, Vec3::Z);
        assert_eq!(axes.right, Vec3::ZERO);
        assert!(axes.right.is_finite() && axes.up.is_finite());

        // The same camera in a Z-up scene is perfectly ordinary.
        let ordinary = ScreenAxes::from_view(Vec3::Y, Vec3::Z);
        assert!((ordinary.right.length() - 1.0).abs() < 1e-5);
    }
}
