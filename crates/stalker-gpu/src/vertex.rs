//! The vertex and per-instance buffer layouts `jsr184.wgsl` declares.
//!
//! Locations 0-3 are per-vertex and locations 4-10 are per-instance. Both sets
//! are mirrored in the shader's `VertexInput`, so the attribute numbering here
//! is a contract with `jsr184.wgsl`, not a local choice.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

/// The screen-plane basis camera-aligned sprites project onto. It moved to
/// `stalker-scene` (with its native unit tests) so renderer-neutral camera
/// controllers can use it without depending on wgpu; the GPU layer re-exports
/// it because the instance layout below consumes it.
pub use stalker_scene::ScreenAxes;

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
