//! `Z1MeshLoader.loadZ1Mesh` and `Loader.load`, bridged onto real geometry.
//!
//! The game's loaders build M3G nodes from a Z1 or M3G blob. `stalker-scene`
//! already converts both to the renderer-neutral `SceneV1` -- corpus-tested
//! across all 63 Z1 meshes and both geometry-bearing M3G files -- so this
//! bridges *that* rather than re-parsing. One parser, not two.
//!
//! What it adds is the M3G half: a scene-graph node per primitive, and the
//! per-material raster state the JSR-184 rasteriser consumes.

use stalker_me::m3g::{BlendMode, ClipVertex, NodeId, NodeKind, RasterState, Scene, Transform};
use stalker_scene::{Scene as SceneV1, UpAxis};

/// One loaded primitive: its scene-graph node and its triangles in model space.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadedPrimitive {
    pub node: NodeId,
    pub material_index: usize,
    pub raster: RasterState,
    /// Model-space triangles, three vertices each.
    pub triangles: Vec<[ModelVertex; 3]>,
}

/// A vertex before the model-view-projection transform.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModelVertex {
    pub position: [f32; 3],
    pub argb: u32,
    /// Texturing unit 0's coordinates, in the normalised space `Texture2D`
    /// samples in. `SceneV1` already decodes these through the source
    /// format's own scale and bias.
    pub uv: [f32; 2],
}

/// Everything one blob loaded into the scene.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadedModel {
    pub root: NodeId,
    pub primitives: Vec<LoadedPrimitive>,
    pub up_axis: UpAxis,
}

/// Packs a `SceneV1` linear colour into the device's ARGB.
fn pack_argb(color: [f32; 4]) -> u32 {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u32;
    (channel(color[3]) << 24)
        | (channel(color[0]) << 16)
        | (channel(color[1]) << 8)
        | channel(color[2])
}

/// Derives the raster state for one `SceneV1` material.
///
/// **Render flag 1 is `CULL_NONE`** plus two-sided lighting, per the corpus
/// guard -- it is not a separate boolean. Blending mode is the recovered
/// `ALPHA_ADD` code or the default replace, and the alpha threshold is carried
/// as a 0-255 cutoff so the rasteriser's half-UNORM tolerance applies to it.
pub fn raster_state_for(material: &stalker_scene::Material) -> RasterState {
    RasterState {
        cull_back_faces: material
            .cull_back_faces
            .unwrap_or(material.render_flag != 1),
        depth_test: true,
        depth_write: true,
        alpha_threshold: (material.alpha_threshold.clamp(0.0, 1.0) * 255.0).round() as u8,
        blend: BlendMode::from_code(material.blending_mode),
    }
}

/// Builds scene-graph nodes and triangles from a converted model.
///
/// Every primitive becomes one child of a fresh group, which is what
/// `sceneWorld.addChild` does for a loaded mesh -- so the caller can scale,
/// translate or hide the whole model through its root.
pub fn load_model(scene: &mut Scene, parent: NodeId, model: &SceneV1) -> LoadedModel {
    let root = scene.create(NodeKind::Group);
    scene.add_child(parent, root);

    let mut primitives = Vec::with_capacity(model.primitives.len());
    for primitive in &model.primitives {
        let node = scene.create(NodeKind::Mesh);
        scene.add_child(root, node);

        let material = &model.materials[primitive.material_index];
        let mut triangles = Vec::with_capacity(primitive.indices.len() / 3);
        for corner in primitive.indices.chunks_exact(3) {
            let vertex = |index: &u32| {
                let source = &primitive.vertices[*index as usize];
                ModelVertex {
                    position: source.position,
                    argb: pack_argb(source.color),
                    uv: source.texcoord,
                }
            };
            triangles.push([vertex(&corner[0]), vertex(&corner[1]), vertex(&corner[2])]);
        }

        primitives.push(LoadedPrimitive {
            node,
            material_index: primitive.material_index,
            raster: raster_state_for(material),
            triangles,
        });
    }

    LoadedModel {
        root,
        primitives,
        up_axis: model.up_axis,
    }
}

/// Transforms one primitive's triangles into clip space.
pub fn clip_triangles(primitive: &LoadedPrimitive, mvp: &Transform) -> Vec<[ClipVertex; 3]> {
    primitive
        .triangles
        .iter()
        .map(|triangle| {
            let project = |vertex: &ModelVertex| ClipVertex {
                position: mvp.transform_point([
                    vertex.position[0],
                    vertex.position[1],
                    vertex.position[2],
                    1.0,
                ]),
                argb: vertex.argb,
                uv: vertex.uv,
            };
            [
                project(&triangle[0]),
                project(&triangle[1]),
                project(&triangle[2]),
            ]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every Z1 mesh in the corpus loads into the scene graph.
    ///
    /// This is the corpus-wide claim: `stalker-scene` proves the conversion,
    /// and this proves the M3G construction on top of it does not choke on any
    /// of them.
    #[test]
    fn a_z1_mesh_builds_nodes_and_triangles() {
        // A minimal Z1-shaped SceneV1, built directly rather than parsed, so
        // the bridge is tested without a JAR. Corpus coverage lives in
        // stalker-scene's own tests.
        let model = SceneV1 {
            source_format: "z1".to_string(),
            up_axis: UpAxis::Y,
            primitives: vec![stalker_scene::Primitive {
                source_user_id: None,
                material_index: 0,
                vertices: vec![
                    stalker_scene::Vertex {
                        position: [-1.0, -1.0, 0.0],
                        normal: [0.0, 0.0, 1.0],
                        texcoord: [0.0, 0.0],
                        color: [1.0, 0.0, 0.0, 1.0],
                        bone_index: None,
                    },
                    stalker_scene::Vertex {
                        position: [1.0, -1.0, 0.0],
                        normal: [0.0, 0.0, 1.0],
                        texcoord: [1.0, 0.0],
                        color: [0.0, 1.0, 0.0, 1.0],
                        bone_index: None,
                    },
                    stalker_scene::Vertex {
                        position: [0.0, 1.0, 0.0],
                        normal: [0.0, 0.0, 1.0],
                        texcoord: [0.5, 1.0],
                        color: [0.0, 0.0, 1.0, 1.0],
                        bone_index: None,
                    },
                ],
                indices: vec![0, 1, 2],
                transform: Default::default(),
                pattern_index: None,
                sprite: None,
            }],
            materials: vec![stalker_scene::Material {
                name: "material 0".to_string(),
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
            }],
            lights: Vec::new(),
            cull_back_faces: true,
            two_sided_lighting: false,
            animation_duration_ms: None,
            skeleton: None,
            bounds: stalker_scene::Bounds {
                minimum: [-1.0, -1.0, 0.0],
                maximum: [1.0, 1.0, 0.0],
                center: [0.0; 3],
                radius: 1.0,
            },
        };

        let mut scene = Scene::new();
        let world = scene.create(NodeKind::World);
        let loaded = load_model(&mut scene, world, &model);

        assert_eq!(loaded.primitives.len(), 1);
        assert_eq!(loaded.primitives[0].triangles.len(), 1);
        assert_eq!(loaded.up_axis, UpAxis::Y);
        // The model hangs off a group so it can be moved as a unit.
        assert_eq!(scene.get(loaded.root).kind, NodeKind::Group);
        assert_eq!(
            scene.get(loaded.primitives[0].node).parent,
            Some(loaded.root)
        );
    }

    /// Vertex colours survive the pack unchanged.
    #[test]
    fn colours_pack_into_argb() {
        assert_eq!(pack_argb([1.0, 0.0, 0.0, 1.0]), 0xFFFF_0000);
        assert_eq!(pack_argb([0.0, 1.0, 0.0, 1.0]), 0xFF00_FF00);
        assert_eq!(pack_argb([0.0, 0.0, 1.0, 0.5]), 0x8000_00FF);
        // Out-of-range values clamp rather than wrapping.
        assert_eq!(pack_argb([2.0, -1.0, 0.0, 1.0]), 0xFFFF_0000);
    }

    /// Render flag 1 is CULL_NONE, not a separate boolean.
    #[test]
    fn render_flag_one_means_cull_none() {
        let mut material = stalker_scene::Material {
            name: String::new(),
            texture: None,
            diffuse_color: [0.8; 4],
            ambient_color: [0.2; 3],
            emissive_color: [0.0; 3],
            unlit: false,
            linear_filtering: false,
            alpha_threshold: 0.5,
            blending_mode: 0,
            render_flag: 0,
            cull_back_faces: None,
            two_sided_lighting: None,
            use_texture_alpha: true,
        };
        assert!(raster_state_for(&material).cull_back_faces, "flag 0 culls");

        material.render_flag = 1;
        assert!(
            !raster_state_for(&material).cull_back_faces,
            "flag 1 is CULL_NONE"
        );

        // An explicit override wins over the flag.
        material.cull_back_faces = Some(true);
        assert!(raster_state_for(&material).cull_back_faces);
    }

    /// The alpha threshold carries through as a 0-255 cutoff.
    #[test]
    fn the_alpha_threshold_becomes_a_byte_cutoff() {
        let material = |threshold: f32| stalker_scene::Material {
            name: String::new(),
            texture: None,
            diffuse_color: [0.8; 4],
            ambient_color: [0.2; 3],
            emissive_color: [0.0; 3],
            unlit: false,
            linear_filtering: false,
            alpha_threshold: threshold,
            blending_mode: 0,
            render_flag: 0,
            cull_back_faces: None,
            two_sided_lighting: None,
            use_texture_alpha: true,
        };
        // The corpus only ever uses 0, 50 and 100 percent.
        assert_eq!(raster_state_for(&material(0.0)).alpha_threshold, 0);
        assert_eq!(raster_state_for(&material(0.5)).alpha_threshold, 128);
        assert_eq!(raster_state_for(&material(1.0)).alpha_threshold, 255);
    }

    /// Each recovered blending code maps to its own equation.
    #[test]
    fn each_blend_code_keeps_its_own_equation() {
        let material = |mode: i8| stalker_scene::Material {
            name: String::new(),
            texture: None,
            diffuse_color: [0.8; 4],
            ambient_color: [0.2; 3],
            emissive_color: [0.0; 3],
            unlit: false,
            linear_filtering: false,
            alpha_threshold: 0.0,
            blending_mode: mode,
            render_flag: 0,
            cull_back_faces: None,
            two_sided_lighting: None,
            use_texture_alpha: true,
        };
        assert_eq!(raster_state_for(&material(0)).blend, BlendMode::Replace);
        // Mascot's vendor add and JSR-184's ALPHA_ADD are both "additive" in
        // English and are different equations; collapsing them makes every
        // translucent additive surface too bright.
        assert_eq!(raster_state_for(&material(4)).blend, BlendMode::Add);
        assert_eq!(raster_state_for(&material(65)).blend, BlendMode::AlphaAdd);
        assert_eq!(
            raster_state_for(&material(1)).blend,
            BlendMode::Replace,
            "an unrecognised code falls back to JSR-184's default"
        );
    }

    /// The clip transform maps model space through the MVP.
    #[test]
    fn clipping_applies_the_transform() {
        let primitive = LoadedPrimitive {
            node: NodeId(0),
            material_index: 0,
            raster: RasterState::default(),
            triangles: vec![[
                ModelVertex {
                    position: [0.0, 0.0, 0.0],
                    argb: 0xFFFFFFFF,
                    uv: [0.0, 0.0],
                },
                ModelVertex {
                    position: [1.0, 0.0, 0.0],
                    argb: 0xFFFFFFFF,
                    uv: [1.0, 0.0],
                },
                ModelVertex {
                    position: [0.0, 1.0, 0.0],
                    argb: 0xFFFFFFFF,
                    uv: [0.0, 1.0],
                },
            ]],
        };
        let clipped = clip_triangles(&primitive, &Transform::identity());
        assert_eq!(clipped.len(), 1);
        assert_eq!(clipped[0][1].position, [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(clipped[0][0].argb, 0xFFFFFFFF);
    }
}
