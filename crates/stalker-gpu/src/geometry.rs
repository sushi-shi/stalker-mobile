//! Packing a `SceneV1` scene into the buffers `jsr184.wgsl` reads.
//!
//! Every primitive contributes one contiguous vertex run and one index run, and
//! draws in primitive order. Skinning and Mascot UV animation are evaluated on
//! the CPU here rather than in the shader, because the recovered Mascot runtime
//! is a per-frame table lookup, not a vertex program -- and because the
//! deterministic CPU reference renderer must be able to agree with it exactly.

use std::ops::Range;

use crate::vertex::GpuVertex;

/// One indexed draw: a slice of the index buffer, the material to bind, and
/// the instance slot holding its transform.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draw {
    pub indices: Range<u32>,
    pub material_index: usize,
    pub model_index: usize,
}

/// The immutable half of a scene's GPU buffers.
///
/// `vertices` is a snapshot at time zero; an animated scene re-evaluates it
/// with [`scene_vertices_at`] and overwrites the same buffer, which is why
/// `vertex_ranges` is retained.
pub struct SceneGeometry {
    pub vertices: Vec<GpuVertex>,
    pub indices: Vec<u32>,
    pub draws: Vec<Draw>,
    /// Where each primitive's vertices live in `vertices`, by primitive index.
    pub vertex_ranges: Vec<Range<usize>>,
}

impl SceneGeometry {
    /// Flattens a scene at time zero.
    pub fn new(scene: &stalker_scene::Scene) -> Self {
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        let mut draws = Vec::new();
        let mut vertex_ranges = Vec::new();
        let skeleton_matrices = scene.skeleton_matrices_at(0.0);
        for (model_index, primitive) in scene.primitives.iter().enumerate() {
            let first_vertex = vertices.len();
            let base = vertices.len() as u32;
            let first_index = indices.len() as u32;
            vertices.extend(primitive.vertices.iter().map(|vertex| {
                gpu_vertex(scene, primitive, vertex, skeleton_matrices.as_deref(), 0.0)
            }));
            indices.extend(primitive.indices.iter().map(|index| index + base));
            vertex_ranges.push(first_vertex..vertices.len());
            draws.push(Draw {
                indices: first_index..indices.len() as u32,
                material_index: primitive.material_index,
                model_index,
            });
        }
        Self {
            vertices,
            indices,
            draws,
            vertex_ranges,
        }
    }
}

/// Re-evaluates every vertex of a scene at `world_time_ms`.
///
/// The result is laid out exactly like [`SceneGeometry::vertices`], so it can
/// overwrite the same buffer without rebuilding indices or draws.
pub fn scene_vertices_at(scene: &stalker_scene::Scene, world_time_ms: f32) -> Vec<GpuVertex> {
    let skeleton_matrices = scene.skeleton_matrices_at(world_time_ms);
    scene
        .primitives
        .iter()
        .flat_map(|primitive| {
            primitive.vertices.iter().map(|vertex| {
                gpu_vertex(
                    scene,
                    primitive,
                    vertex,
                    skeleton_matrices.as_deref(),
                    world_time_ms,
                )
            })
        })
        .collect()
}

fn gpu_vertex(
    scene: &stalker_scene::Scene,
    primitive: &stalker_scene::Primitive,
    vertex: &stalker_scene::Vertex,
    skeleton_matrices: Option<&[glam::Mat4]>,
    world_time_ms: f32,
) -> GpuVertex {
    let vertex = scene.deform_vertex(vertex, skeleton_matrices);
    GpuVertex {
        position: vertex.position,
        normal: vertex.normal,
        texcoord: scene.primitive_texcoord_at(primitive, vertex.texcoord, world_time_ms),
        color: vertex.color,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn primitive(material_index: usize, vertex_count: usize) -> stalker_scene::Primitive {
        stalker_scene::Primitive {
            source_user_id: None,
            material_index,
            vertices: (0..vertex_count)
                .map(|index| stalker_scene::Vertex {
                    position: [index as f32, 0.0, 0.0],
                    normal: [0.0, 1.0, 0.0],
                    texcoord: [0.0, 0.0],
                    color: [1.0; 4],
                    bone_index: None,
                })
                .collect(),
            indices: (0..vertex_count as u32).collect(),
            transform: stalker_scene::NodeTransform::default(),
            pattern_index: None,
            sprite: None,
        }
    }

    fn scene(primitives: Vec<stalker_scene::Primitive>) -> stalker_scene::Scene {
        stalker_scene::Scene {
            source_format: "test".into(),
            up_axis: stalker_scene::UpAxis::Y,
            primitives,
            materials: Vec::new(),
            lights: Vec::new(),
            cull_back_faces: true,
            two_sided_lighting: false,
            animation_duration_ms: None,
            skeleton: None,
            bounds: stalker_scene::Bounds {
                minimum: [0.0; 3],
                maximum: [0.0; 3],
                center: [0.0; 3],
                radius: 1.0,
            },
        }
    }

    /// Indices are rebased onto the combined vertex buffer, and each draw
    /// covers exactly its own primitive.
    #[test]
    fn primitives_are_concatenated_and_indices_rebased() {
        let geometry = SceneGeometry::new(&scene(vec![primitive(0, 3), primitive(1, 4)]));
        assert_eq!(geometry.vertices.len(), 7);
        assert_eq!(geometry.indices, [0, 1, 2, 3, 4, 5, 6]);
        assert_eq!(geometry.vertex_ranges, [0..3, 3..7]);
        assert_eq!(
            geometry.draws,
            [
                Draw {
                    indices: 0..3,
                    material_index: 0,
                    model_index: 0
                },
                Draw {
                    indices: 3..7,
                    material_index: 1,
                    model_index: 1
                },
            ]
        );
    }

    /// Re-evaluating at a time must produce the same layout as the initial
    /// snapshot, or an animated frame would scramble the buffer.
    #[test]
    fn re_evaluation_keeps_the_initial_vertex_layout() {
        let scene = scene(vec![primitive(0, 3), primitive(1, 4)]);
        let geometry = SceneGeometry::new(&scene);
        let re_evaluated = scene_vertices_at(&scene, 0.0);
        assert_eq!(geometry.vertices.len(), re_evaluated.len());
        assert_eq!(
            bytemuck::cast_slice::<_, u8>(&geometry.vertices),
            bytemuck::cast_slice::<_, u8>(&re_evaluated)
        );
    }

    /// An empty scene is legal -- a level section may hold only lights.
    #[test]
    fn an_empty_scene_produces_empty_buffers() {
        let geometry = SceneGeometry::new(&scene(Vec::new()));
        assert!(geometry.vertices.is_empty());
        assert!(geometry.indices.is_empty());
        assert!(geometry.draws.is_empty());
        assert!(geometry.vertex_ranges.is_empty());
    }
}
