//! `javax.microedition.m3g.Graphics3D`.
//!
//! The game's whole 3D path is three calls per frame:
//!
//! ```text
//! graphics3D.bindTarget(graphics);
//! graphics3D.render(sceneWorld);
//! graphics3D.releaseTarget();
//! ```
//!
//! `render(World)` walks the graph from the active camera, so this computes the
//! view and projection matrices and the model-view-projection for every visible
//! node, then records one submission each. Filling triangles is the renderer
//! backend's job (`stalker-gpu`, or the CPU oracle); what belongs *here* is the
//! traversal and the matrix chain, which is what the recovered `World` camera
//! code actually decides.

use super::{NodeId, NodeKind, Projection, Scene, Transform};

/// One node presented for drawing, with the matrices resolved.
#[derive(Debug, Clone, PartialEq)]
pub struct Submission {
    pub node: NodeId,
    pub kind: NodeKind,
    pub user_id: u32,
    /// Local-to-world.
    pub model: Transform,
    /// Model-view-projection.
    pub mvp: Transform,
}

/// Errors `Graphics3D` can raise, mirroring JSR-184.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderError {
    /// `render(World)` with no active camera set.
    NoActiveCamera,
    /// The active camera has no projection, because `setPerspective` was
    /// rejected or never called.
    NoProjection,
    /// The camera's world transform is not invertible, so no view matrix exists.
    SingularCameraTransform,
    /// `render` called without a bound target.
    NoBoundTarget,
}

/// The singleton `Graphics3D`.
#[derive(Debug, Default, Clone)]
pub struct Graphics3D {
    bound: bool,
    /// Submissions from the last `render`, in traversal order.
    pub submissions: Vec<Submission>,
    /// Ordered call log, matching the recording style used across the port.
    pub calls: Vec<String>,
}

impl Graphics3D {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_bound(&self) -> bool {
        self.bound
    }

    /// `bindTarget(Object)`.
    pub fn bind_target(&mut self) {
        self.calls.push("bindTarget".to_string());
        self.bound = true;
    }

    /// `releaseTarget()`.
    pub fn release_target(&mut self) {
        self.calls.push("releaseTarget".to_string());
        self.bound = false;
    }

    pub fn take_calls(&mut self) -> Vec<String> {
        std::mem::take(&mut self.calls)
    }

    /// Builds the perspective projection matrix from a camera's parameters.
    ///
    /// JSR-184 defines the field of view as the **vertical** angle, and the
    /// aspect ratio as width over height -- which is why the recovered code's
    /// `176 / 208` had to be a float division to mean anything.
    pub fn projection_matrix(projection: &Projection) -> Transform {
        let mut m = [0.0f32; 16];
        if projection.parallel {
            let height = projection.field_of_view;
            let width = height * projection.aspect_ratio;
            m[0] = 2.0 / width;
            m[5] = 2.0 / height;
            m[10] = -2.0 / (projection.far - projection.near);
            m[11] = -(projection.far + projection.near) / (projection.far - projection.near);
            m[15] = 1.0;
            return Transform::from_array(m);
        }

        let half = projection.field_of_view * (std::f32::consts::PI / 360.0);
        let cotangent = 1.0 / half.tan();
        m[0] = cotangent / projection.aspect_ratio;
        m[5] = cotangent;
        m[10] = -(projection.far + projection.near) / (projection.far - projection.near);
        m[11] = -2.0 * projection.far * projection.near / (projection.far - projection.near);
        m[14] = -1.0;
        Transform::from_array(m)
    }

    /// `render(World)`.
    ///
    /// Returns the number of submissions. Nodes are visited depth-first with
    /// `setRenderingEnable` pruning whole subtrees, so a disabled group hides
    /// its children -- the mechanism the game uses to hide enemies that are not
    /// visible from the current viewpoint.
    pub fn render(
        &mut self,
        scene: &Scene,
        world: NodeId,
        active_camera: Option<NodeId>,
    ) -> Result<usize, RenderError> {
        self.calls.push("render".to_string());
        if !self.bound {
            return Err(RenderError::NoBoundTarget);
        }
        let camera = active_camera.ok_or(RenderError::NoActiveCamera)?;
        let projection = scene
            .get(camera)
            .projection
            .ok_or(RenderError::NoProjection)?;

        // The view matrix is the inverse of the camera's world transform.
        let camera_world = scene
            .transform_to(camera, world)
            .map_err(|_| RenderError::SingularCameraTransform)?;
        let view = camera_world
            .invert()
            .ok_or(RenderError::SingularCameraTransform)?;
        let view_projection = Self::projection_matrix(&projection).multiply(&view);

        self.submissions.clear();
        for node in scene.visible_descendants(world) {
            let kind = scene.get(node).kind;
            if !matches!(kind, NodeKind::Mesh | NodeKind::Sprite3D) {
                continue;
            }
            let model = scene
                .transform_to(node, world)
                .map_err(|_| RenderError::SingularCameraTransform)?;
            self.submissions.push(Submission {
                node,
                kind,
                user_id: scene.get(node).user_id,
                model,
                mvp: view_projection.multiply(&model),
            });
        }
        Ok(self.submissions.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world_with_camera() -> (Scene, NodeId, NodeId) {
        let mut scene = Scene::new();
        let world = scene.create(NodeKind::World);
        let camera = scene.create(NodeKind::Camera);
        scene.add_child(world, camera);
        scene
            .set_perspective(camera, 50.0, 176.0 / 208.0, 0.1, 10000.0)
            .expect("valid projection");
        (scene, world, camera)
    }

    #[test]
    fn rendering_without_a_bound_target_is_an_error() {
        let (scene, world, camera) = world_with_camera();
        let mut graphics = Graphics3D::new();
        assert_eq!(
            graphics.render(&scene, world, Some(camera)),
            Err(RenderError::NoBoundTarget)
        );
    }

    #[test]
    fn rendering_without_an_active_camera_is_an_error() {
        let (scene, world, _) = world_with_camera();
        let mut graphics = Graphics3D::new();
        graphics.bind_target();
        assert_eq!(
            graphics.render(&scene, world, None),
            Err(RenderError::NoActiveCamera)
        );
    }

    /// A camera whose `setPerspective` was rejected keeps no projection, so
    /// rendering through it fails rather than drawing with a stale one.
    #[test]
    fn a_camera_without_a_projection_cannot_render() {
        let mut scene = Scene::new();
        let world = scene.create(NodeKind::World);
        let camera = scene.create(NodeKind::Camera);
        scene.add_child(world, camera);
        assert!(scene
            .set_perspective(camera, 50.0, 0.0, 0.1, 10000.0)
            .is_err());

        let mut graphics = Graphics3D::new();
        graphics.bind_target();
        assert_eq!(
            graphics.render(&scene, world, Some(camera)),
            Err(RenderError::NoProjection)
        );
    }

    #[test]
    fn only_meshes_and_sprites_are_submitted() {
        let (mut scene, world, camera) = world_with_camera();
        let group = scene.create(NodeKind::Group);
        let mesh = scene.create(NodeKind::Mesh);
        let sprite = scene.create(NodeKind::Sprite3D);
        let light = scene.create(NodeKind::Light);
        scene.add_child(world, group);
        scene.add_child(group, mesh);
        scene.add_child(group, sprite);
        scene.add_child(group, light);

        let mut graphics = Graphics3D::new();
        graphics.bind_target();
        assert_eq!(graphics.render(&scene, world, Some(camera)), Ok(2));
        let kinds: Vec<NodeKind> = graphics.submissions.iter().map(|s| s.kind).collect();
        assert_eq!(kinds, vec![NodeKind::Mesh, NodeKind::Sprite3D]);
    }

    #[test]
    fn a_disabled_group_removes_its_children_from_the_submission_list() {
        let (mut scene, world, camera) = world_with_camera();
        let group = scene.create(NodeKind::Group);
        let mesh = scene.create(NodeKind::Mesh);
        scene.add_child(world, group);
        scene.add_child(group, mesh);

        let mut graphics = Graphics3D::new();
        graphics.bind_target();
        assert_eq!(graphics.render(&scene, world, Some(camera)), Ok(1));

        scene.set_rendering_enable(group, false);
        assert_eq!(graphics.render(&scene, world, Some(camera)), Ok(0));
    }

    #[test]
    fn moving_the_camera_moves_geometry_the_opposite_way() {
        let (mut scene, world, camera) = world_with_camera();
        let mesh = scene.create(NodeKind::Mesh);
        scene.add_child(world, mesh);
        scene.set_translation(mesh, 0.0, 0.0, -10.0);

        let mut graphics = Graphics3D::new();
        graphics.bind_target();
        graphics.render(&scene, world, Some(camera)).unwrap();
        let near = graphics.submissions[0]
            .mvp
            .transform_point([0.0, 0.0, 0.0, 1.0]);

        // Pull the camera back; the same point must land further away.
        scene.set_translation(camera, 0.0, 0.0, 10.0);
        graphics.render(&scene, world, Some(camera)).unwrap();
        let far = graphics.submissions[0]
            .mvp
            .transform_point([0.0, 0.0, 0.0, 1.0]);

        assert!(far[3] > near[3], "w grows with distance: {near:?} {far:?}");
    }

    #[test]
    fn bind_and_release_are_recorded_in_order() {
        let (scene, world, camera) = world_with_camera();
        let mut graphics = Graphics3D::new();
        graphics.bind_target();
        graphics.render(&scene, world, Some(camera)).unwrap();
        graphics.release_target();
        assert_eq!(
            graphics.take_calls(),
            vec!["bindTarget", "render", "releaseTarget"]
        );
        assert!(!graphics.is_bound());
    }

    #[test]
    fn the_projection_uses_a_vertical_field_of_view() {
        let square = Graphics3D::projection_matrix(&Projection {
            field_of_view: 90.0,
            aspect_ratio: 1.0,
            near: 1.0,
            far: 100.0,
            parallel: false,
        });
        // cot(45 degrees) is 1, so both scales are 1 at a square aspect.
        assert!((square.m[0] - 1.0).abs() < 1e-5);
        assert!((square.m[5] - 1.0).abs() < 1e-5);

        let wide = Graphics3D::projection_matrix(&Projection {
            field_of_view: 90.0,
            aspect_ratio: 2.0,
            near: 1.0,
            far: 100.0,
            parallel: false,
        });
        // A wider aspect narrows the horizontal scale only.
        assert!((wide.m[0] - 0.5).abs() < 1e-5);
        assert!((wide.m[5] - 1.0).abs() < 1e-5);
    }
}
