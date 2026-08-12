//! `javax.microedition.m3g`: the JSR-184 retained-mode 3D runtime.
//!
//! The game drives a retained scene graph -- `setTranslation`, `setOrientation`,
//! `preRotate`/`postRotate`, `find`, `getTransformTo`, `addChild`/`removeChild`,
//! `setRenderingEnable` -- and then hands the whole `World` to
//! `Graphics3D.render`. Reproducing that structure is what makes the recovered
//! `World` camera and animation code transliterable unchanged.
//!
//! Only the API surface the corpus actually uses is implemented; the recovered
//! tree imports 22 M3G classes and no more.

pub mod clip;
pub mod coverage;
mod graphics3d;
mod loader;
mod raster;
pub mod resources;
pub mod sampler;
mod scene;
mod transform;

pub use clip::{clip_near, ClippedTriangles};
pub use coverage::{CoverageRules, DepthClip, ALPHA_UNORM_TOLERANCE};
pub use graphics3d::{Graphics3D, RenderError, Submission};
pub use loader::{load, LoadedObject};
pub use raster::{
    fill_triangle, fill_triangle_textured, transform_vertex, BlendMode, ClipVertex, DepthBuffer,
    RasterState,
};
pub use resources::{
    animation_property, blending, image_format, keyframe, material_target, polygon, texture,
    AnimationController, AnimationControllerId, AnimationTrack, AnimationTrackId, Appearance,
    AppearanceId, Background, BackgroundId, CompositingMode, CompositingModeId, Image2d, Image2dId,
    IndexBuffer, IndexBufferId, Keyframe, KeyframeSequence, KeyframeSequenceId, Material,
    MaterialId, PolygonMode, PolygonModeId, Submesh, Texture2d, Texture2dId, VertexArray,
    VertexArrayId, VertexAttribute, VertexBuffer, VertexBufferId,
};
pub use scene::{light_mode, Node, NodeId, NodeKind, OrientationOp, Projection, Scene, SceneError};
pub use transform::Transform;
