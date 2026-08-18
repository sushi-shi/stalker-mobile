//! Shared JSR-184 fixed-function GPU layer.
//!
//! Extracted from `stalker-web` so the museum viewer and the native Linux host
//! render from **one** shader and one set of pipeline rules rather than two
//! copies that can drift apart. See docs/RUST_PORT.md.
//!
//! This crate owns the whole render state: the shader, the vertex and instance
//! layouts, both uniform blocks, the bind group layouts, the blend/cull
//! pipeline matrix, the depth attachment, and material sampler/texture
//! creation. What it deliberately does *not* own is anything a consumer must
//! decide for itself --
//!
//! - **the camera.** The museum orbits and flies for inspection; the game
//!   follows recovered level viewpoints. Both hand the shader a
//!   [`uniform::CameraView`], and neither imposes its controller on the other.
//! - **the surface.** A canvas and a window size and reconfigure differently.
//! - **filling a texture.** The museum copies a browser `ImageBitmap`; the
//!   native host uploads bytes it decoded itself. Both fill the same texture.
//! - **visibility.** Which primitives are resident is a level/partition
//!   question, not a pipeline one.
//!
//! Both consumers are on wgpu 27, so the wgpu-typed construction that used to
//! be duplicated now lives here once.

/// The JSR-184 fixed-function shader, verbatim.
///
/// Emulates the parts of the JSR-184 pipeline the corpus actually uses:
/// ambient/diffuse/emissive lighting with JSR-184's light modes 128-131,
/// attenuation and spot exponent, MODULATE/REPLACE/BLEND/ADD texture
/// functions, alpha test, depth test/write, two-sided lighting and per-material
/// culling.
///
/// **Byte-identical to the copy `stalker-web` shipped** before extraction --
/// `shader_matches_the_museum_copy` proves it, so this move cannot have changed
/// a single rendered pixel.
pub const JSR184_SHADER: &str = include_str!("jsr184.wgsl");

/// Half of one 8-bit UNORM step.
///
/// Alpha cutoffs tolerate this much so a decoded 255 passes a source threshold
/// of 255 without letting a decoded 254 through. Dropping it reintroduces the
/// Room1 black stripes; see docs/RENDERING_TESTS.md.
pub const ALPHA_UNORM_TOLERANCE: f32 = 0.0019607843;

/// The shader's light-array bound. A scene with more lights than this must
/// select which ones to upload.
pub const MAX_SCENE_LIGHTS: u32 = 40;

/// JSR-184 light modes.
///
/// **The shader branches on three of the four.** `DIRECTIONAL` (129) is
/// declared by JSR-184 but never tested for, because no corpus M3G file
/// contains one -- the recovered scenes hold nine omni lights and one spot.
/// A directional light would therefore contribute nothing rather than being
/// rejected.
pub mod light_mode {
    pub const AMBIENT: u32 = 128;
    pub const DIRECTIONAL: u32 = 129;
    pub const OMNI: u32 = 130;
    pub const SPOT: u32 = 131;
}

pub mod frame;
pub mod geometry;
pub mod overlay;
pub mod pipeline;
pub mod texture;
pub mod uniform;
pub mod vertex;

pub use frame::{
    active_lights, encode_scene_pass, frame_vertices, level_background_color,
    material_bind_groups_from_images, needs_model_stream_update, needs_vertex_stream_update,
    primitive_visible_at, scoped_background_color, scoped_primitive_visible_at,
    set_live_orientation, set_live_translation, sky_section_slot, FrameError, FrameScope,
    LevelSceneRenderer, MaterialBindGroups, RenderScope, RgbaImage, SceneFrameParams,
    ScenePassResources, SectionLightCameras, TransparencyOrder,
};
pub use geometry::{scene_vertices_at, Draw, SceneGeometry};
pub use overlay::OverlayRenderer;
pub use pipeline::{
    camera_uniform_buffer, is_blended, material_uniform_buffer, BlendPipelines, DepthTexture,
    Jsr184Layouts, Jsr184Pipelines, DEPTH_FORMAT, HALF_BLEND_CONSTANT,
};
pub use texture::{
    display_surface_format, distinct_texture_groups, material_sampler, material_texture,
    write_white_pixel, MATERIAL_TEXTURE_FORMAT,
};
pub use uniform::{CameraUniform, CameraView, GpuLight, MaterialUniform};
pub use vertex::{GpuModel, GpuVertex, ScreenAxes};

#[cfg(test)]
mod tests {
    use super::*;

    /// `stalker-web` renders through this crate rather than a local copy.
    ///
    /// The shader extraction was originally proved by comparing two texts byte
    /// for byte. Once the museum stopped compiling its own shader module there
    /// was no second copy left to compare, so the guard is now behavioural: the
    /// museum must neither declare shader source nor build its own pipelines.
    /// If it does either, the two implementations can drift and a golden image
    /// shifts silently.
    #[test]
    fn the_museum_renders_through_the_shared_layer() {
        let museum = include_str!("../../../apps/stalker-museum-wasm/src/lib.rs");
        assert!(
            museum.contains("stalker_gpu::Jsr184Pipelines::new"),
            "stalker-web must build its render state from the shared layer"
        );
        // Split needles so this assertion cannot match its own source text.
        for forbidden in [
            concat!("ShaderSource", "::Wgsl"),
            concat!("create_render_", "pipeline"),
            concat!("create_bind_group_", "layout"),
            concat!("const SHADER: &str = r#", "\""),
        ] {
            assert!(
                !museum.contains(forbidden),
                "stalker-web must not carry its own render state ({forbidden})"
            );
        }
    }

    /// The constants the shader declares match the ones exposed here.
    #[test]
    fn the_exposed_constants_match_the_shader_text() {
        assert!(JSR184_SHADER.contains(&format!("MAX_SCENE_LIGHTS: u32 = {MAX_SCENE_LIGHTS}u")));
        assert!(
            JSR184_SHADER.contains("ALPHA_UNORM_TOLERANCE: f32 = 0.0019607843"),
            "the tolerance literal must stay exactly this"
        );
        assert_eq!(ALPHA_UNORM_TOLERANCE, 0.0019607843);
    }

    /// Three of the four light modes are branched on; directional is not.
    #[test]
    fn directional_lights_are_never_branched_on() {
        for mode in [light_mode::AMBIENT, light_mode::OMNI, light_mode::SPOT] {
            assert!(
                JSR184_SHADER.contains(&format!("mode == {mode}u")),
                "light mode {mode} should be tested for"
            );
        }
        assert!(
            !JSR184_SHADER.contains(&format!("mode == {}u", light_mode::DIRECTIONAL)),
            "no corpus file has a directional light, and the shader reflects that"
        );
    }

    /// The shader is a vertex/fragment pair, not a compute kernel.
    #[test]
    fn the_shader_declares_both_stages() {
        assert!(JSR184_SHADER.contains("@vertex"));
        assert!(JSR184_SHADER.contains("@fragment"));
    }
}

#[cfg(test)]
mod drift_tests {
    /// The museum must not rebuild the screen basis or the camera by hand.
    ///
    /// `stalker-web` is `#![cfg(target_arch = "wasm32")]`, so nothing in it
    /// runs under a native `cargo test`. That is precisely how a second copy
    /// of the screen-basis computation -- with `Vec3::Y` substituted for the
    /// scene's up axis -- sat in the orbit-pan handler unnoticed, breaking pan
    /// for every Z-up Mascot model. The whole camera controller now lives in
    /// `stalker-present`, so the guard is that the museum consumes it rather
    /// than declaring its own. A source scan is a blunt guard, but it is the
    /// only one that runs on this side of the wasm boundary.
    #[test]
    fn the_museum_does_not_rebuild_the_screen_basis_or_the_camera() {
        let museum = include_str!("../../../apps/stalker-museum-wasm/src/lib.rs");
        assert!(
            museum.contains(".screen_axes()"),
            "the museum must derive its screen plane from the shared camera"
        );
        for forbidden in [
            "struct Camera {",
            "enum CameraMode {",
            "enum RenderScope {",
            "fn fly_pointer_direction",
            "ScreenAxes::from_view",
            "cross(Vec3::Y)",
            // The look-delta sign is up-axis dependent and was wrong here for
            // years in exactly this shape. It belongs to the shared camera's
            // `orbit_drag`/`fly_look`, never to a host-local expression.
            "camera.yaw +=",
            "camera.yaw -=",
            "clamp(-1.52",
        ] {
            assert!(
                !museum.contains(forbidden),
                "stalker-web must use the shared stalker-present camera ({forbidden})"
            );
        }
    }
}
