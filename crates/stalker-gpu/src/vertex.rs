//! The vertex and per-instance buffer layouts `jsr184.wgsl` declares.
//!
//! Locations 0-3 are per-vertex and locations 4-10 are per-instance. Both sets
//! are mirrored in the shader's `VertexInput`, so the attribute numbering here
//! is a contract with `jsr184.wgsl`, not a local choice.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

/// World-space axes of the screen plane.
///
/// JSR-184 scaled `Sprite3D` nodes project their local unit X/Y rectangle onto
/// these axes, so a camera-aligned instance needs them rather than the node's
/// own rotation. `backward` is `-forward`.
#[derive(Clone, Copy, Debug)]
pub struct ScreenAxes {
    pub right: Vec3,
    pub up: Vec3,
    pub backward: Vec3,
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
    /// This lives in `stalker-gpu` rather than in a consumer because
    /// `stalker-web` is `#![cfg(target_arch = "wasm32")]` and its unit tests do
    /// not run on a native `cargo test` -- which is exactly how a duplicated
    /// copy of this computation, with `Vec3::Y` substituted, survived
    /// unnoticed. Anything worth testing belongs on this side of the boundary.
    pub fn from_view(view_direction: Vec3, up: Vec3) -> Self {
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

/// One vertex as the shader's locations 0-3 expect it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct GpuVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub texcoord: [f32; 2],
    pub color: [f32; 4],
}

impl GpuVertex {
    const ATTRIBUTES: [wgpu::VertexAttribute; 4] =
        wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x4];

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRIBUTES,
        }
    }
}

/// One instance transform as the shader's locations 4-10 expect it.
///
/// The normal matrix is the inverse transpose, stored as three `vec4` rows
/// because WGSL vertex attributes cannot be `mat3x3`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct GpuModel {
    pub model: [[f32; 4]; 4],
    pub normal: [[f32; 4]; 3],
}

impl GpuModel {
    const ATTRIBUTES: [wgpu::VertexAttribute; 7] = wgpu::vertex_attr_array![
        4 => Float32x4,
        5 => Float32x4,
        6 => Float32x4,
        7 => Float32x4,
        8 => Float32x4,
        9 => Float32x4,
        10 => Float32x4
    ];

    /// Evaluates a scene node at `animation_time_ms`.
    ///
    /// Passing `screen_axes` makes the instance camera-aligned: the node's own
    /// rotation is discarded and its per-axis scale is re-applied along the
    /// screen plane, which is what a JSR-184 scaled `Sprite3D` does. Passing
    /// `None` uses the node transform unchanged.
    pub fn new(
        transform: &stalker_scene::NodeTransform,
        animation_time_ms: f32,
        screen_axes: Option<ScreenAxes>,
    ) -> Self {
        let source = transform.matrix_at(animation_time_ms);
        let model = if let Some(axes) = screen_axes {
            let scale_x = source.transform_vector3(Vec3::X).length();
            let scale_y = source.transform_vector3(Vec3::Y).length();
            let scale_z = source.transform_vector3(Vec3::Z).length();
            Mat4::from_cols(
                (axes.right * scale_x).extend(0.0),
                (axes.up * scale_y).extend(0.0),
                (axes.backward * scale_z).extend(0.0),
                source.transform_point3(Vec3::ZERO).extend(1.0),
            )
        } else {
            source
        };
        Self::from_matrix(model)
    }

    /// Packs an already-composed world matrix and derives its normal matrix.
    pub fn from_matrix(model: Mat4) -> Self {
        let normal = model.inverse().transpose();
        let normal_columns = normal.to_cols_array_2d();
        Self {
            model: model.to_cols_array_2d(),
            normal: [normal_columns[0], normal_columns[1], normal_columns[2]],
        }
    }

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &Self::ATTRIBUTES,
        }
    }

    /// Byte stride of one instance, for slicing a per-instance buffer.
    pub const STRIDE: wgpu::BufferAddress = std::mem::size_of::<Self>() as wgpu::BufferAddress;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The attribute locations must be exactly the ones `jsr184.wgsl` declares.
    /// A silent renumbering here would bind normals to texcoords.
    #[test]
    fn the_attribute_locations_match_the_shader() {
        for location in 0..=10u32 {
            assert!(
                crate::JSR184_SHADER.contains(&format!("@location({location})")),
                "the shader must declare vertex input location {location}"
            );
        }
        let vertex_locations = GpuVertex::ATTRIBUTES
            .iter()
            .map(|attribute| attribute.shader_location)
            .collect::<Vec<_>>();
        let model_locations = GpuModel::ATTRIBUTES
            .iter()
            .map(|attribute| attribute.shader_location)
            .collect::<Vec<_>>();
        assert_eq!(vertex_locations, [0, 1, 2, 3]);
        assert_eq!(model_locations, [4, 5, 6, 7, 8, 9, 10]);
    }

    /// `array_stride` must equal the packed struct size or instancing walks
    /// the buffer at the wrong step.
    #[test]
    fn the_layout_strides_are_the_packed_struct_sizes() {
        assert_eq!(GpuVertex::layout().array_stride, 48);
        assert_eq!(GpuModel::layout().array_stride, 112);
        assert_eq!(GpuModel::STRIDE, 112);
        assert_eq!(GpuVertex::layout().step_mode, wgpu::VertexStepMode::Vertex);
        assert_eq!(GpuModel::layout().step_mode, wgpu::VertexStepMode::Instance);
    }

    /// A camera-aligned instance keeps its node's scale and position but takes
    /// its orientation from the screen plane.
    #[test]
    fn camera_alignment_replaces_rotation_and_keeps_scale() {
        let transform = stalker_scene::NodeTransform {
            translation: [3.0, 4.0, 5.0],
            scale: [2.0, 2.0, 2.0],
            ..Default::default()
        };
        let axes = ScreenAxes {
            right: Vec3::X,
            up: Vec3::Y,
            backward: Vec3::Z,
        };
        let aligned = GpuModel::new(&transform, 0.0, Some(axes));
        assert_eq!(aligned.model[3], [3.0, 4.0, 5.0, 1.0]);
        assert_eq!(aligned.model[0], [2.0, 0.0, 0.0, 0.0]);
        assert_eq!(aligned.model[1], [0.0, 2.0, 0.0, 0.0]);
        assert_eq!(aligned.model[2], [0.0, 0.0, 2.0, 0.0]);

        let plain = GpuModel::new(&transform, 0.0, None);
        assert_eq!(plain.model, transform.matrix_at(0.0).to_cols_array_2d());
    }
}

#[cfg(test)]
mod screen_axes_tests {
    use super::*;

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
