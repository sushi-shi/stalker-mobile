//! The two uniform blocks `jsr184.wgsl` declares.
//!
//! `CameraUniform` is group 0 binding 0; `MaterialUniform` is group 1 binding
//! 2. Field order and `#[repr(C)]` are a binary contract with the WGSL structs
//! -- reordering a field here silently reinterprets it in the shader.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

use crate::MAX_SCENE_LIGHTS;

const MAX_SCENE_LIGHTS_USIZE: usize = MAX_SCENE_LIGHTS as usize;

/// Where the eye is and which way is up.
///
/// Kept separate from any viewer's camera controller: the museum orbits and
/// flies, the game follows recovered level viewpoints, but both hand the
/// shader the same three facts.
#[derive(Clone, Copy, Debug)]
pub struct CameraView {
    pub view_projection: Mat4,
    pub eye_position: Vec3,
    /// Scene vertical axis in world space. The shader uses only whether this
    /// is Z-up, to pick the fallback inspection light for unlit scenes.
    pub up: Vec3,
}

/// One light, matching WGSL `Light`.
///
/// Each `vec4` packs a 3-vector plus one scalar because a WGSL uniform array
/// element must be 16-byte aligned; splitting them into separate fields would
/// pad the array to more than twice the size.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct GpuLight {
    pub position_mode: [f32; 4],
    pub direction_intensity: [f32; 4],
    pub color_spot_cos: [f32; 4],
    pub attenuation_spot_exponent: [f32; 4],
}

/// Group 0 binding 0, matching WGSL `Camera`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct CameraUniform {
    pub view_projection: [[f32; 4]; 4],
    /// `x` is the museum's two-sided inspection flag; `y` set keeps interior
    /// (back-facing) fragments on their outward normals instead of flipping
    /// them toward the camera, so the inside of an open shell falls into
    /// shadow rather than being lit as a second front. The rest is reserved.
    pub inspection: [f32; 4],
    /// `x` is the live light count, `y` is set when the scene is Z-up.
    pub light_meta: [f32; 4],
    pub eye_position: [f32; 4],
    pub lights: [GpuLight; MAX_SCENE_LIGHTS_USIZE],
}

impl CameraUniform {
    /// Evaluates `lights` at `world_time_ms` and packs the result.
    ///
    /// Lights past `MAX_SCENE_LIGHTS` are dropped rather than blended: the
    /// shader's array is fixed, and the caller decides which range of a level's
    /// lights is resident. `inspection` is a viewer preference, never a
    /// SceneV1 material fact.
    pub fn new(
        view: &CameraView,
        inspection: bool,
        lights: &[stalker_scene::SceneLight],
        world_time_ms: f32,
    ) -> Self {
        let states = lights
            .iter()
            .map(|light| light.state_at(world_time_ms))
            .collect::<Vec<_>>();
        let count = states.len().min(MAX_SCENE_LIGHTS_USIZE);
        let mut lights = [GpuLight::zeroed(); MAX_SCENE_LIGHTS_USIZE];
        for (target, state) in lights.iter_mut().zip(states).take(count) {
            *target = GpuLight {
                position_mode: [
                    state.position[0],
                    state.position[1],
                    state.position[2],
                    f32::from(state.mode),
                ],
                direction_intensity: [
                    state.direction[0],
                    state.direction[1],
                    state.direction[2],
                    state.intensity,
                ],
                color_spot_cos: [
                    state.color[0],
                    state.color[1],
                    state.color[2],
                    state.spot_angle_degrees.to_radians().cos(),
                ],
                attenuation_spot_exponent: [
                    state.attenuation[0],
                    state.attenuation[1],
                    state.attenuation[2],
                    state.spot_exponent,
                ],
            };
        }
        Self {
            view_projection: view.view_projection.to_cols_array_2d(),
            inspection: [if inspection { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0],
            light_meta: [
                count as f32,
                if view.up.z > 0.5 { 1.0 } else { 0.0 },
                0.0,
                0.0,
            ],
            eye_position: [
                view.eye_position.x,
                view.eye_position.y,
                view.eye_position.z,
                1.0,
            ],
            lights,
        }
    }

    /// Keeps interior faces on their outward normals under the two-sided
    /// inspection aid. An open authored shell (the shared character's head
    /// has no rear triangles) otherwise shows its inside lit toward the
    /// camera - a second, inverted front. Shadowed, it reads as the inside
    /// of the garment.
    pub fn with_shadowed_interiors(mut self) -> Self {
        self.inspection[1] = 1.0;
        self
    }
}

/// Group 1 binding 2, matching WGSL `Material`.
///
/// `parameters` is `[alpha_cutoff, has_texture, two_sided_lighting, unlit]`
/// and `emissive.w` is `use_texture_alpha`; the shader reads them positionally.
/// `alpha_cutoff` is [`stalker_scene::Material::effective_alpha_threshold`],
/// not the raw recovered threshold: a cutout material writes depth, so it must
/// discard the texels it does not paint.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct MaterialUniform {
    pub color: [f32; 4],
    pub parameters: [f32; 4],
    pub emissive: [f32; 4],
    pub ambient: [f32; 4],
}

impl MaterialUniform {
    /// Packs a recovered SceneV1 material.
    ///
    /// `scene_two_sided_lighting` is the scene-wide default a material may
    /// override; the source value is preserved either way.
    pub fn new(material: &stalker_scene::Material, scene_two_sided_lighting: bool) -> Self {
        Self {
            color: material.diffuse_color,
            parameters: [
                material.effective_alpha_threshold(),
                if material.texture.is_some() { 1.0 } else { 0.0 },
                if material
                    .two_sided_lighting
                    .unwrap_or(scene_two_sided_lighting)
                {
                    1.0
                } else {
                    0.0
                },
                if material.unlit { 1.0 } else { 0.0 },
            ],
            emissive: [
                material.emissive_color[0],
                material.emissive_color[1],
                material.emissive_color[2],
                if material.use_texture_alpha { 1.0 } else { 0.0 },
            ],
            ambient: [
                material.ambient_color[0],
                material.ambient_color[1],
                material.ambient_color[2],
                1.0,
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn material() -> stalker_scene::Material {
        stalker_scene::Material {
            name: "test".into(),
            texture: None,
            diffuse_color: [0.8, 0.8, 0.8, 1.0],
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
        }
    }

    fn view() -> CameraView {
        CameraView {
            view_projection: Mat4::IDENTITY,
            eye_position: Vec3::new(1.0, 2.0, 3.0),
            up: Vec3::Y,
        }
    }

    /// The uniform sizes must match what WGSL's std140-like layout computes for
    /// the declared structs, or the tail of the light array is truncated.
    #[test]
    fn the_uniform_sizes_match_the_shader_structs() {
        assert_eq!(std::mem::size_of::<GpuLight>(), 64);
        assert_eq!(std::mem::size_of::<MaterialUniform>(), 64);
        assert_eq!(
            std::mem::size_of::<CameraUniform>(),
            64 + 16 * 3 + 64 * MAX_SCENE_LIGHTS_USIZE
        );
        assert!(
            crate::JSR184_SHADER
                .contains(&format!("lights: array<Light, {MAX_SCENE_LIGHTS_USIZE}>")),
            "the shader's light array must be exactly MAX_SCENE_LIGHTS long"
        );
    }

    /// A scene with more lights than the shader's array uploads a prefix and
    /// reports the clamped count, rather than overrunning it.
    #[test]
    fn more_lights_than_the_shader_holds_are_clamped_not_wrapped() {
        let light = stalker_scene::SceneLight {
            user_id: 1,
            mode: 130,
            transform: stalker_scene::NodeTransform::default(),
            color: [1.0; 3],
            intensity: 1.0,
            attenuation: [1.0, 0.0, 0.0],
            spot_angle_degrees: 45.0,
            spot_exponent: 0.0,
            color_animation: None,
            intensity_animation: None,
            animation_clock: stalker_scene::LightAnimationClock::World,
        };
        let lights = vec![light; MAX_SCENE_LIGHTS_USIZE + 7];
        let uniform = CameraUniform::new(&view(), false, &lights, 0.0);
        assert_eq!(uniform.light_meta[0], MAX_SCENE_LIGHTS as f32);
    }

    /// An ambient light keeps JSR-184 mode 128 in `position_mode.w`, which is
    /// the field the shader branches on.
    #[test]
    fn the_light_mode_survives_the_round_trip_through_a_float() {
        let lights = vec![stalker_scene::SceneLight {
            user_id: 0,
            mode: crate::light_mode::AMBIENT as u8,
            transform: stalker_scene::NodeTransform::default(),
            color: [0.5, 0.25, 0.125],
            intensity: 2.0,
            attenuation: [1.0, 0.0, 0.0],
            spot_angle_degrees: 45.0,
            spot_exponent: 0.0,
            color_animation: None,
            intensity_animation: None,
            animation_clock: stalker_scene::LightAnimationClock::World,
        }];
        let uniform = CameraUniform::new(&view(), false, &lights, 0.0);
        assert_eq!(uniform.light_meta[0], 1.0);
        assert_eq!(uniform.lights[0].position_mode[3], 128.0);
        assert_eq!(uniform.lights[0].direction_intensity[3], 2.0);
        assert_eq!(
            [
                uniform.lights[0].color_spot_cos[0],
                uniform.lights[0].color_spot_cos[1],
                uniform.lights[0].color_spot_cos[2]
            ],
            [0.5, 0.25, 0.125]
        );
    }

    /// The Z-up flag exists only to choose the fallback inspection light, and
    /// is derived from the scene's vertical axis rather than a format string.
    #[test]
    fn the_vertical_axis_flag_follows_the_up_vector() {
        let mut z_up = view();
        z_up.up = Vec3::Z;
        assert_eq!(
            CameraUniform::new(&z_up, false, &[], 0.0).light_meta[1],
            1.0
        );
        assert_eq!(
            CameraUniform::new(&view(), false, &[], 0.0).light_meta[1],
            0.0
        );
    }

    /// Inspection is a viewer preference carried in the camera uniform, not a
    /// material edit -- the material bytes are identical in both modes.
    #[test]
    fn inspection_is_a_camera_flag_and_not_a_material_change() {
        let faithful = CameraUniform::new(&view(), false, &[], 0.0);
        let inspecting = CameraUniform::new(&view(), true, &[], 0.0);
        assert_eq!(faithful.inspection[0], 0.0);
        assert_eq!(inspecting.inspection[0], 1.0);
        assert_eq!(
            bytemuck::bytes_of(&MaterialUniform::new(&material(), false)),
            bytemuck::bytes_of(&MaterialUniform::new(&material(), false))
        );
    }

    /// A material may override the scene-wide two-sided lighting default; the
    /// scene default applies only when it does not.
    #[test]
    fn a_material_overrides_the_scene_two_sided_lighting_default() {
        let mut material = material();
        assert_eq!(MaterialUniform::new(&material, false).parameters[2], 0.0);
        assert_eq!(MaterialUniform::new(&material, true).parameters[2], 1.0);
        material.two_sided_lighting = Some(false);
        assert_eq!(MaterialUniform::new(&material, true).parameters[2], 0.0);
    }

    /// The alpha threshold is clamped into the shader's 0-1 domain; the raw
    /// SceneV1 value is untouched.
    #[test]
    fn the_alpha_threshold_is_clamped_for_the_shader_only() {
        let mut material = material();
        material.alpha_threshold = 1.5;
        assert_eq!(MaterialUniform::new(&material, false).parameters[0], 1.0);
        assert_eq!(material.alpha_threshold, 1.5);
    }

    /// The shader's cutoff is the *effective* one. A cutout writes depth, so
    /// the transparent texels it declines to blend must be discarded instead --
    /// `ForestDecors.m3g` ships alpha threshold zero, which discards nothing.
    #[test]
    fn a_cutout_material_reaches_the_shader_with_a_cutoff_that_discards() {
        let mut material = material();
        material.blending_mode = stalker_scene::JSR184_ALPHA_BLENDING_MODE;
        material.alpha_threshold = 0.0;
        let cutoff = MaterialUniform::new(&material, false).parameters[0];
        assert_eq!(cutoff, stalker_scene::CUTOUT_ALPHA_CUTOFF);
        // Strictly above zero, so alpha 0 is discarded, and no higher than one
        // 8-bit step, so alpha 1/255 and everything above it survives -- with
        // the shader's half-step sampling tolerance clear of both ends.
        assert!(cutoff > crate::ALPHA_UNORM_TOLERANCE);
        assert!(cutoff <= 1.0 / 255.0);
        // The SceneV1 record itself is unchanged.
        assert_eq!(material.alpha_threshold, 0.0);
    }
}
