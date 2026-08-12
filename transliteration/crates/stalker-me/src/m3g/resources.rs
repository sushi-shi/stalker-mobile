//! The JSR-184 objects a `Mesh` or `Sprite3D` refers to but that are not
//! themselves `Node`s: `Appearance`, `Material`, `CompositingMode`,
//! `PolygonMode`, `Texture2D`, `Image2D`, `VertexArray`, `VertexBuffer`,
//! `IndexBuffer`, and `Background`.
//!
//! The recovered `Z1MeshLoader` builds every one of these by hand for each
//! mesh it loads, so the game path cannot run without them. They live in
//! arenas beside the node arena for the same reason nodes do: Java aliases
//! them freely -- one `Appearance` is shared by twelve character body meshes,
//! and one `Texture2D` is shared by every mesh that names the same PNG.
//!
//! Defaults are JSR-184's, not zero. `CompositingMode` starts at `REPLACE`
//! blending with a zero alpha threshold, `PolygonMode` starts at `CULL_BACK`
//! with CCW winding and smooth shading, and `Texture2D` starts at
//! `FUNC_MODULATE` with `REPEAT` wrapping -- which is why the recovered loader
//! only ever *changes* the handful of values it cares about.

/// `Appearance` handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AppearanceId(pub u32);

/// `Material` handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MaterialId(pub u32);

/// `CompositingMode` handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CompositingModeId(pub u32);

/// `PolygonMode` handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PolygonModeId(pub u32);

/// `Texture2D` handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Texture2dId(pub u32);

/// `Image2D` handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Image2dId(pub u32);

/// `VertexArray` handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VertexArrayId(pub u32);

/// `VertexBuffer` handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VertexBufferId(pub u32);

/// `IndexBuffer` handle. Every one in this corpus is a `TriangleStripArray`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IndexBufferId(pub u32);

/// `Background` handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BackgroundId(pub u32);

/// `AnimationController` handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AnimationControllerId(pub u32);

/// `AnimationTrack` handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AnimationTrackId(pub u32);

/// `KeyframeSequence` handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct KeyframeSequenceId(pub u32);

/// `AnimationTrack`'s property constants -- the four the corpus animates.
///
/// The full JSR-184 range is 256..=276; `pers.m3g` carries `TRANSLATION` and
/// `ORIENTATION` node tracks, `Lights.m3g` adds `COLOR`, `INTENSITY` and
/// `ORIENTATION` on its lights. Everything else is accepted by the loader and
/// ignored by `animate`.
pub mod animation_property {
    pub const COLOR: u32 = 258;
    pub const INTENSITY: u32 = 265;
    pub const ORIENTATION: u32 = 268;
    pub const TRANSLATION: u32 = 275;
}

/// `KeyframeSequence`'s interpolation and repeat constants.
pub mod keyframe {
    pub const LINEAR: u8 = 176;
    pub const SLERP: u8 = 177;
    pub const SPLINE: u8 = 178;
    pub const SQUAD: u8 = 179;
    pub const STEP: u8 = 180;
    pub const CONSTANT: u8 = 192;
    pub const LOOP: u8 = 193;
}

/// `AnimationController`: the shared clock a track samples through.
#[derive(Debug, Clone, PartialEq)]
pub struct AnimationController {
    pub speed: f32,
    pub weight: f32,
    /// World-time interval the controller is active in; equal endpoints mean
    /// always active, as JSR-184 specifies.
    pub active_interval_start: i32,
    pub active_interval_end: i32,
    pub reference_sequence_time: f32,
    pub reference_world_time: i32,
}

impl Default for AnimationController {
    /// `new AnimationController()`: speed 1, weight 1, always active,
    /// reference times zero.
    fn default() -> Self {
        Self {
            speed: 1.0,
            weight: 1.0,
            active_interval_start: 0,
            active_interval_end: 0,
            reference_sequence_time: 0.0,
            reference_world_time: 0,
        }
    }
}

/// `AnimationTrack`: one animated property, bound to a sequence and an
/// optional controller.
#[derive(Debug, Clone, PartialEq)]
pub struct AnimationTrack {
    pub sequence: Option<KeyframeSequenceId>,
    pub controller: Option<AnimationControllerId>,
    /// One of [`animation_property`]'s constants (or another 256..=276 id the
    /// corpus never animates).
    pub property: u32,
}

/// One decoded keyframe: its time and its already-dequantised components.
#[derive(Debug, Clone, PartialEq)]
pub struct Keyframe {
    pub time: i32,
    pub value: Vec<f32>,
}

/// `KeyframeSequence`, with values dequantised at load exactly as the
/// corpus-validated `stalker-formats` reader does.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyframeSequence {
    pub interpolation: u8,
    pub repeat_mode: u8,
    pub duration: i32,
    pub valid_range_first: usize,
    pub valid_range_last: usize,
    pub component_count: usize,
    pub keyframes: Vec<Keyframe>,
}

/// `CompositingMode`'s blending constants.
pub mod blending {
    pub const ALPHA: i32 = 64;
    pub const ALPHA_ADD: i32 = 65;
    pub const MODULATE: i32 = 66;
    pub const MODULATE_X2: i32 = 67;
    pub const REPLACE: i32 = 68;
}

/// `PolygonMode`'s culling, shading and winding constants.
pub mod polygon {
    pub const CULL_BACK: i32 = 160;
    pub const CULL_FRONT: i32 = 161;
    pub const CULL_NONE: i32 = 162;
    pub const SHADE_FLAT: i32 = 164;
    pub const SHADE_SMOOTH: i32 = 165;
    pub const WINDING_CCW: i32 = 168;
    pub const WINDING_CW: i32 = 169;
}

/// `Texture2D`'s filtering and blending constants.
pub mod texture {
    pub const FILTER_BASE_LEVEL: i32 = 208;
    pub const FILTER_LINEAR: i32 = 209;
    pub const FILTER_NEAREST: i32 = 210;
    pub const FUNC_ADD: i32 = 224;
    pub const FUNC_BLEND: i32 = 225;
    pub const FUNC_DECAL: i32 = 226;
    pub const FUNC_MODULATE: i32 = 227;
    pub const FUNC_REPLACE: i32 = 228;
    pub const WRAP_CLAMP: i32 = 240;
    pub const WRAP_REPEAT: i32 = 241;
}

/// `Image2D`'s format constants.
pub mod image_format {
    pub const ALPHA: i32 = 96;
    pub const LUMINANCE: i32 = 97;
    pub const LUMINANCE_ALPHA: i32 = 98;
    pub const RGB: i32 = 99;
    pub const RGBA: i32 = 100;
}

/// `Material`'s colour targets.
pub mod material_target {
    pub const AMBIENT: i32 = 1024;
    pub const DIFFUSE: i32 = 2048;
    pub const EMISSIVE: i32 = 4096;
    pub const SPECULAR: i32 = 8192;
}

/// `javax.microedition.m3g.Appearance`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Appearance {
    pub layer: i32,
    pub material: Option<MaterialId>,
    pub compositing_mode: Option<CompositingModeId>,
    pub polygon_mode: Option<PolygonModeId>,
    /// One slot per texturing unit. JSR-184 devices expose one or two; the
    /// recovered code only ever uses unit 0.
    pub textures: [Option<Texture2dId>; 2],
}

/// `javax.microedition.m3g.Material`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Material {
    pub ambient_color: i32,
    pub diffuse_color: i32,
    pub emissive_color: i32,
    pub specular_color: i32,
    pub shininess: f32,
    pub vertex_color_tracking_enabled: bool,
}

impl Default for Material {
    /// JSR-184's documented defaults: ambient `0x333333`, diffuse
    /// `0xFFCCCCCC`, emissive and specular black, shininess zero.
    fn default() -> Self {
        Self {
            ambient_color: 0x0033_3333,
            diffuse_color: 0xFFCC_CCCCu32 as i32,
            emissive_color: 0,
            specular_color: 0,
            shininess: 0.0,
            vertex_color_tracking_enabled: false,
        }
    }
}

/// `javax.microedition.m3g.CompositingMode`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompositingMode {
    pub blending: i32,
    pub alpha_threshold: f32,
    pub depth_test_enabled: bool,
    pub depth_write_enabled: bool,
    pub color_write_enabled: bool,
    pub alpha_write_enabled: bool,
    pub depth_offset_factor: f32,
    pub depth_offset_units: f32,
}

impl Default for CompositingMode {
    fn default() -> Self {
        Self {
            blending: blending::REPLACE,
            alpha_threshold: 0.0,
            depth_test_enabled: true,
            depth_write_enabled: true,
            color_write_enabled: true,
            alpha_write_enabled: true,
            depth_offset_factor: 0.0,
            depth_offset_units: 0.0,
        }
    }
}

/// `javax.microedition.m3g.PolygonMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PolygonMode {
    pub culling: i32,
    pub shading: i32,
    pub winding: i32,
    pub two_sided_lighting_enabled: bool,
    pub local_camera_lighting_enabled: bool,
    pub perspective_correction_enabled: bool,
}

impl Default for PolygonMode {
    fn default() -> Self {
        Self {
            culling: polygon::CULL_BACK,
            shading: polygon::SHADE_SMOOTH,
            winding: polygon::WINDING_CCW,
            two_sided_lighting_enabled: false,
            local_camera_lighting_enabled: false,
            perspective_correction_enabled: false,
        }
    }
}

/// `javax.microedition.m3g.Image2D`.
///
/// `Image2D` copies its source at construction, so the dimensions and the
/// label are snapshotted here rather than followed back to the LCDUI arena.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image2d {
    pub format: i32,
    pub label: String,
    pub width: i32,
    pub height: i32,
}

/// `javax.microedition.m3g.Texture2D`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Texture2d {
    pub image: Option<Image2dId>,
    pub blend_color: i32,
    pub blending: i32,
    pub wrapping_s: i32,
    pub wrapping_t: i32,
    pub level_filter: i32,
    pub image_filter: i32,
}

impl Texture2d {
    pub fn new(image: Option<Image2dId>) -> Self {
        Self {
            image,
            blend_color: 0,
            blending: texture::FUNC_MODULATE,
            wrapping_s: texture::WRAP_REPEAT,
            wrapping_t: texture::WRAP_REPEAT,
            level_filter: texture::FILTER_BASE_LEVEL,
            image_filter: texture::FILTER_NEAREST,
        }
    }
}

/// `javax.microedition.m3g.VertexArray`.
///
/// Components are held widened to `i16` whatever the declared component size,
/// because the recovered loader only ever writes `short[]` into them and a
/// one-byte array would silently clamp the Z1 positions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VertexArray {
    pub vertex_count: i32,
    pub component_count: i32,
    pub component_size: i32,
    pub components: Vec<i16>,
}

impl VertexArray {
    /// `new VertexArray(int numVertices, int numComponents, int componentSize)`.
    pub fn new(vertex_count: i32, component_count: i32, component_size: i32) -> Self {
        let length = (vertex_count.max(0) as usize) * (component_count.max(0) as usize);
        Self {
            vertex_count,
            component_count,
            component_size,
            components: vec![0; length],
        }
    }

    /// `set(int firstVertex, int numVertices, short[] values)`.
    pub fn set(&mut self, first_vertex: i32, vertex_count: i32, values: &[i16]) {
        let stride = self.component_count.max(0) as usize;
        let start = (first_vertex.max(0) as usize) * stride;
        let count = (vertex_count.max(0) as usize) * stride;
        for offset in 0..count {
            if start + offset >= self.components.len() || offset >= values.len() {
                break;
            }
            self.components[start + offset] = values[offset];
        }
    }
}

/// One `VertexBuffer` attribute: the array plus its scale and bias.
#[derive(Debug, Clone, PartialEq)]
pub struct VertexAttribute {
    pub array: VertexArrayId,
    pub scale: f32,
    pub bias: [f32; 3],
}

/// `javax.microedition.m3g.VertexBuffer`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct VertexBuffer {
    pub positions: Option<VertexAttribute>,
    pub normals: Option<VertexArrayId>,
    pub colors: Option<VertexArrayId>,
    pub tex_coords: [Option<VertexAttribute>; 2],
    pub default_color: i32,
}

/// `javax.microedition.m3g.TriangleStripArray`, the only `IndexBuffer` the
/// corpus uses.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct IndexBuffer {
    pub indices: Vec<i32>,
    pub strip_lengths: Vec<i32>,
}

/// `javax.microedition.m3g.Background`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Background {
    pub color: i32,
    pub image: Option<Image2dId>,
    pub color_clear_enabled: bool,
    pub depth_clear_enabled: bool,
    pub crop: [i32; 4],
}

impl Default for Background {
    fn default() -> Self {
        Self {
            color: 0,
            image: None,
            color_clear_enabled: true,
            depth_clear_enabled: true,
            crop: [0; 4],
        }
    }
}

/// One `Mesh` submesh: an index buffer and the appearance drawn with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Submesh {
    pub index_buffer: Option<IndexBufferId>,
    pub appearance: Option<AppearanceId>,
}
