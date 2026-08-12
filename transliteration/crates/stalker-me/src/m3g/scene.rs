//! The JSR-184 retained scene graph, arena-backed.
//!
//! Java nodes are references: `World.sceneWorld` holds children that the game
//! also keeps in its own arrays, `find` returns aliases, and `removeChild`
//! plus `= null` is how a level is torn down. `NodeId` handles reproduce that
//! aliasing without `Rc<RefCell<_>>` and without cycles.

use super::resources::{
    animation_property, keyframe, AnimationController, AnimationControllerId, AnimationTrack,
    AnimationTrackId, Appearance, AppearanceId, Background, BackgroundId, CompositingMode,
    CompositingModeId, Image2d, Image2dId, IndexBuffer, IndexBufferId, KeyframeSequence,
    KeyframeSequenceId, Material, MaterialId, PolygonMode, PolygonModeId, Submesh, Texture2d,
    Texture2dId, VertexArray, VertexArrayId, VertexBuffer, VertexBufferId,
};
use super::Transform;
use stalker_jvm::{JavaError, JavaResult};

/// A handle into [`Scene`]. Java's `null` is `Option<NodeId>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(pub u32);

/// Which concrete `Node` subclass a handle refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    Group,
    World,
    Camera,
    Light,
    Mesh,
    Sprite3D,
}

/// `Light` modes, as JSR-184 numbers them.
pub mod light_mode {
    pub const AMBIENT: u8 = 128;
    pub const DIRECTIONAL: u8 = 129;
    pub const OMNI: u8 = 130;
    pub const SPOT: u8 = 131;
}

/// One node's `Transformable` component plus its `Node` state.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub kind: NodeKind,
    /// `Object3D.setUserID` -- what `World.find` matches on.
    pub user_id: u32,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub rendering_enabled: bool,
    /// `Node.setScope(int)` / `getScope()`.
    ///
    /// Retained-mode lights affect a mesh only when the two scope masks share
    /// at least one bit. The JSR-184 default is all bits set; loaded M3G nodes
    /// replace it with the exact serialized value.
    pub scope: u32,
    pub translation: [f32; 3],
    /// Quaternion in JSR-184 order: x, y, z, w.
    pub orientation: [f32; 4],
    /// The ordered orientation calls that produced `orientation`.
    pub orientation_ops: Vec<OrientationOp>,
    pub scale: [f32; 3],
    /// The generic matrix applied after the component transform.
    pub general: Transform,
    // Camera-only.
    pub projection: Option<Projection>,
    // Light-only.
    pub light_mode: u8,
    pub light_color: [f32; 3],
    /// The packed value last passed to `Light.setColor(int)`, or the file's
    /// three colour bytes. Exact, unlike the normalised triple.
    pub light_color_argb: i32,
    pub light_intensity: f32,
    pub light_spot_angle: f32,
    pub light_spot_exponent: f32,
    pub light_attenuation: [f32; 3],
    // Mesh-only.
    pub vertex_buffer: Option<VertexBufferId>,
    pub submeshes: Vec<Submesh>,
    // Sprite3D-only.
    pub sprite_scaled: bool,
    pub sprite_image: Option<Image2dId>,
    pub sprite_appearance: Option<AppearanceId>,
    /// `Sprite3D.setCrop(x, y, width, height)`.
    pub sprite_crop: [i32; 4],
    /// World-only: `setActiveCamera` / `setBackground`.
    pub active_camera: Option<NodeId>,
    pub background: Option<BackgroundId>,
    /// `Object3D.getAnimationTrackCount()`.
    ///
    /// Only ever non-zero for a node loaded from an `.m3g` file, and read by
    /// `World.positionAnimatedLights` to pick the one light that animates.
    pub animation_track_count: i32,
    /// The last `world time` passed to `Object3D.animate(int)`.
    pub animate_time: i32,
    /// `Object3D.getAnimationTrack(i)` -- the tracks the loader attached.
    /// Shared arena handles, exactly as JSR-184's `duplicate()` shares track
    /// references between the copy and the original.
    pub animation_tracks: Vec<AnimationTrackId>,
    /// The evaluated pose `animate` produced, kept beside the authored
    /// transform rather than overwriting it. The composite transform prefers
    /// these; the authored fields stay what `setTranslation`/`setOrientation`
    /// wrote, which is the surface the cross-implementation digests compare --
    /// the retail harness's declaration-only stubs record `animate` without
    /// evaluating it, so evaluated state must not leak into compared fields.
    pub animated_translation: Option<[f32; 3]>,
    pub animated_orientation: Option<[f32; 4]>,
    pub animated_light_color: Option<[f32; 3]>,
    pub animated_light_intensity: Option<f32>,
}

/// One recorded orientation call.
///
/// The composed quaternion is derived through `sin`/`cos`, and two runtimes
/// that agree to within one ulp there still produce different bits. The
/// *arguments* are exact, so they are what a cross-implementation comparison
/// can use: `setOrientation` replaces the log, `preRotate` and `postRotate`
/// append to it, and the sequence determines the pose completely.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrientationOp {
    /// `0` for `setOrientation`, `1` for `preRotate`, `2` for `postRotate`.
    pub kind: u8,
    pub angle_degrees: f32,
    pub axis: [f32; 3],
}

/// `Camera.setPerspective` / `setParallel` parameters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Projection {
    pub field_of_view: f32,
    pub aspect_ratio: f32,
    pub near: f32,
    pub far: f32,
    pub parallel: bool,
}

impl Node {
    fn new(kind: NodeKind) -> Self {
        Self {
            kind,
            user_id: 0,
            parent: None,
            children: Vec::new(),
            rendering_enabled: true,
            scope: u32::MAX,
            translation: [0.0; 3],
            orientation: [0.0, 0.0, 0.0, 1.0],
            orientation_ops: Vec::new(),
            scale: [1.0; 3],
            general: Transform::identity(),
            projection: None,
            light_mode: light_mode::DIRECTIONAL,
            light_color: [1.0; 3],
            light_color_argb: 0x00FF_FFFF,
            light_intensity: 1.0,
            light_spot_angle: 45.0,
            light_spot_exponent: 0.0,
            light_attenuation: [1.0, 0.0, 0.0],
            vertex_buffer: None,
            submeshes: Vec::new(),
            sprite_scaled: false,
            sprite_image: None,
            sprite_appearance: None,
            sprite_crop: [0; 4],
            active_camera: None,
            background: None,
            animation_track_count: 0,
            animate_time: 0,
            animation_tracks: Vec::new(),
            animated_translation: None,
            animated_orientation: None,
            animated_light_color: None,
            animated_light_intensity: None,
        }
    }

    /// The composite transform: translation, then orientation, then scale,
    /// then the generic matrix -- the order JSR-184 specifies. An evaluated
    /// `animate` pose overrides the authored translation/orientation, exactly
    /// as the device runtime's animated properties would.
    pub fn composite_transform(&self) -> Transform {
        let translation = self.animated_translation.unwrap_or(self.translation);
        let orientation = self.animated_orientation.unwrap_or(self.orientation);
        let mut transform = Transform::translation(translation[0], translation[1], translation[2]);
        transform.post_multiply(&Transform::from_quaternion(
            orientation[0],
            orientation[1],
            orientation[2],
            orientation[3],
        ));
        transform.post_multiply(&Transform::scaling(
            self.scale[0],
            self.scale[1],
            self.scale[2],
        ));
        transform.post_multiply(&self.general);
        transform
    }

    /// `Light.getColor()`, after animation.
    pub fn effective_light_color(&self) -> [f32; 3] {
        self.animated_light_color.unwrap_or(self.light_color)
    }

    /// `Light.getIntensity()`, after animation.
    pub fn effective_light_intensity(&self) -> f32 {
        self.animated_light_intensity
            .unwrap_or(self.light_intensity)
    }
}

/// Errors the scene graph can raise, mirroring JSR-184's exceptions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SceneError {
    /// `Camera.setPerspective` rejects any non-positive argument, and a field
    /// of view at or past 180 degrees.
    InvalidProjection(&'static str),
    /// `getTransformTo` when the two nodes are not in the same graph.
    NotInSameGraph,
}

/// The arena holding every live node, and beside it the arenas for the
/// non-`Node` objects nodes refer to.
///
/// One struct rather than several because Java's object graph is one heap:
/// `Mesh.setAppearance` reaches an `Appearance`, which reaches a `Texture2D`,
/// which reaches an `Image2D`, and the recovered loader walks all four in a
/// single method.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Scene {
    nodes: Vec<Node>,
    appearances: Vec<Appearance>,
    materials: Vec<Material>,
    compositing_modes: Vec<CompositingMode>,
    polygon_modes: Vec<PolygonMode>,
    textures: Vec<Texture2d>,
    images: Vec<Image2d>,
    vertex_arrays: Vec<VertexArray>,
    vertex_buffers: Vec<VertexBuffer>,
    index_buffers: Vec<IndexBuffer>,
    backgrounds: Vec<Background>,
    animation_controllers: Vec<AnimationController>,
    animation_tracks: Vec<AnimationTrack>,
    keyframe_sequences: Vec<KeyframeSequence>,
}

impl Scene {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn create(&mut self, kind: NodeKind) -> NodeId {
        self.nodes.push(Node::new(kind));
        NodeId(self.nodes.len() as u32 - 1)
    }

    pub fn get(&self, id: NodeId) -> &Node {
        &self.nodes[id.0 as usize]
    }

    pub fn get_mut(&mut self, id: NodeId) -> &mut Node {
        &mut self.nodes[id.0 as usize]
    }

    /// `Group.addChild(Node)`. Re-parents if the node already had a parent,
    /// which is what the Java method does.
    pub fn add_child(&mut self, parent: NodeId, child: NodeId) {
        if let Some(previous) = self.get(child).parent {
            self.remove_child(previous, child);
        }
        self.get_mut(parent).children.push(child);
        self.get_mut(child).parent = Some(parent);
    }

    /// `Group.removeChild(Node)`. Removing something that is not a child is a
    /// no-op, as in Java.
    pub fn remove_child(&mut self, parent: NodeId, child: NodeId) {
        let children = &mut self.get_mut(parent).children;
        if let Some(index) = children.iter().position(|entry| *entry == child) {
            children.remove(index);
            self.get_mut(child).parent = None;
        }
    }

    /// `Object3D.find(int)` -- depth-first from `root`, matching `userID`.
    ///
    /// The recovered code uses this to pull specific meshes out of `pers.m3g`
    /// by their authored user IDs.
    pub fn find(&self, root: NodeId, user_id: u32) -> Option<NodeId> {
        if self.get(root).user_id == user_id {
            return Some(root);
        }
        for child in &self.get(root).children {
            if let Some(found) = self.find(*child, user_id) {
                return Some(found);
            }
        }
        None
    }

    /// `Node.setTranslation(float, float, float)`.
    pub fn set_translation(&mut self, id: NodeId, x: f32, y: f32, z: f32) {
        self.get_mut(id).translation = [x, y, z];
    }

    /// `Node.translate(float, float, float)` -- relative.
    pub fn translate(&mut self, id: NodeId, x: f32, y: f32, z: f32) {
        let node = self.get_mut(id);
        node.translation[0] += x;
        node.translation[1] += y;
        node.translation[2] += z;
    }

    /// `Node.setOrientation(float, float, float, float)` -- angle in degrees.
    pub fn set_orientation(&mut self, id: NodeId, angle_degrees: f32, x: f32, y: f32, z: f32) {
        let node = self.get_mut(id);
        node.orientation = axis_angle_to_quaternion(angle_degrees, x, y, z);
        node.orientation_ops.clear();
        node.orientation_ops.push(OrientationOp {
            kind: 0,
            angle_degrees,
            axis: [x, y, z],
        });
    }

    /// `Light.setColor(int argb)`.
    pub fn set_light_color(&mut self, id: NodeId, argb: i32) {
        let node = self.get_mut(id);
        node.light_color_argb = argb;
        node.light_color = [
            ((argb >> 16) & 0xFF) as f32 / 255.0,
            ((argb >> 8) & 0xFF) as f32 / 255.0,
            (argb & 0xFF) as f32 / 255.0,
        ];
    }

    /// `Node.preRotate(float, float, float, float)` -- rotation applied before
    /// the existing orientation.
    pub fn pre_rotate(&mut self, id: NodeId, angle_degrees: f32, x: f32, y: f32, z: f32) {
        let rotation = axis_angle_to_quaternion(angle_degrees, x, y, z);
        let current = self.get(id).orientation;
        let node = self.get_mut(id);
        node.orientation = multiply_quaternions(rotation, current);
        node.orientation_ops.push(OrientationOp {
            kind: 1,
            angle_degrees,
            axis: [x, y, z],
        });
    }

    /// `Node.postRotate(float, float, float, float)` -- rotation applied after.
    pub fn post_rotate(&mut self, id: NodeId, angle_degrees: f32, x: f32, y: f32, z: f32) {
        let rotation = axis_angle_to_quaternion(angle_degrees, x, y, z);
        let current = self.get(id).orientation;
        let node = self.get_mut(id);
        node.orientation = multiply_quaternions(current, rotation);
        node.orientation_ops.push(OrientationOp {
            kind: 2,
            angle_degrees,
            axis: [x, y, z],
        });
    }

    /// `Node.setScale(float, float, float)`.
    pub fn set_scale(&mut self, id: NodeId, x: f32, y: f32, z: f32) {
        self.get_mut(id).scale = [x, y, z];
    }

    /// `Node.setRenderingEnable(boolean)`.
    pub fn set_rendering_enable(&mut self, id: NodeId, enabled: bool) {
        self.get_mut(id).rendering_enabled = enabled;
    }

    // -- non-`Node` object arenas ----------------------------------------

    /// `new Appearance()`.
    pub fn create_appearance(&mut self) -> AppearanceId {
        self.appearances.push(Appearance::default());
        AppearanceId(self.appearances.len() as u32 - 1)
    }

    pub fn appearance(&self, id: AppearanceId) -> &Appearance {
        &self.appearances[id.0 as usize]
    }

    pub fn appearance_mut(&mut self, id: AppearanceId) -> &mut Appearance {
        &mut self.appearances[id.0 as usize]
    }

    /// `new Material()`.
    pub fn create_material(&mut self) -> MaterialId {
        self.materials.push(Material::default());
        MaterialId(self.materials.len() as u32 - 1)
    }

    pub fn material(&self, id: MaterialId) -> &Material {
        &self.materials[id.0 as usize]
    }

    pub fn material_mut(&mut self, id: MaterialId) -> &mut Material {
        &mut self.materials[id.0 as usize]
    }

    /// `Material.setColor(int target, int argb)`.
    pub fn set_material_color(&mut self, id: MaterialId, target: i32, color: i32) {
        use super::resources::material_target;
        let material = &mut self.materials[id.0 as usize];
        match target {
            material_target::AMBIENT => material.ambient_color = color,
            material_target::DIFFUSE => material.diffuse_color = color,
            material_target::EMISSIVE => material.emissive_color = color,
            material_target::SPECULAR => material.specular_color = color,
            _ => {}
        }
    }

    /// `new CompositingMode()`.
    pub fn create_compositing_mode(&mut self) -> CompositingModeId {
        self.compositing_modes.push(CompositingMode::default());
        CompositingModeId(self.compositing_modes.len() as u32 - 1)
    }

    pub fn compositing_mode(&self, id: CompositingModeId) -> &CompositingMode {
        &self.compositing_modes[id.0 as usize]
    }

    pub fn compositing_mode_mut(&mut self, id: CompositingModeId) -> &mut CompositingMode {
        &mut self.compositing_modes[id.0 as usize]
    }

    /// `new PolygonMode()`.
    pub fn create_polygon_mode(&mut self) -> PolygonModeId {
        self.polygon_modes.push(PolygonMode::default());
        PolygonModeId(self.polygon_modes.len() as u32 - 1)
    }

    pub fn polygon_mode(&self, id: PolygonModeId) -> &PolygonMode {
        &self.polygon_modes[id.0 as usize]
    }

    pub fn polygon_mode_mut(&mut self, id: PolygonModeId) -> &mut PolygonMode {
        &mut self.polygon_modes[id.0 as usize]
    }

    /// `new Image2D(int format, Image image)`.
    pub fn create_image2d(
        &mut self,
        format: i32,
        label: &str,
        width: i32,
        height: i32,
    ) -> Image2dId {
        self.images.push(Image2d {
            format,
            label: label.to_string(),
            width,
            height,
        });
        Image2dId(self.images.len() as u32 - 1)
    }

    pub fn image2d(&self, id: Image2dId) -> &Image2d {
        &self.images[id.0 as usize]
    }

    /// `new Texture2D(Image2D image)`.
    pub fn create_texture2d(&mut self, image: Option<Image2dId>) -> Texture2dId {
        self.textures.push(Texture2d::new(image));
        Texture2dId(self.textures.len() as u32 - 1)
    }

    pub fn texture2d(&self, id: Texture2dId) -> &Texture2d {
        &self.textures[id.0 as usize]
    }

    pub fn texture2d_mut(&mut self, id: Texture2dId) -> &mut Texture2d {
        &mut self.textures[id.0 as usize]
    }

    /// `new VertexArray(int, int, int)`.
    pub fn create_vertex_array(
        &mut self,
        vertex_count: i32,
        component_count: i32,
        component_size: i32,
    ) -> VertexArrayId {
        self.vertex_arrays.push(VertexArray::new(
            vertex_count,
            component_count,
            component_size,
        ));
        VertexArrayId(self.vertex_arrays.len() as u32 - 1)
    }

    pub fn vertex_array(&self, id: VertexArrayId) -> &VertexArray {
        &self.vertex_arrays[id.0 as usize]
    }

    pub fn vertex_array_mut(&mut self, id: VertexArrayId) -> &mut VertexArray {
        &mut self.vertex_arrays[id.0 as usize]
    }

    /// `new VertexBuffer()`.
    pub fn create_vertex_buffer(&mut self) -> VertexBufferId {
        self.vertex_buffers.push(VertexBuffer {
            default_color: 0xFFFF_FFFFu32 as i32,
            ..VertexBuffer::default()
        });
        VertexBufferId(self.vertex_buffers.len() as u32 - 1)
    }

    pub fn vertex_buffer(&self, id: VertexBufferId) -> &VertexBuffer {
        &self.vertex_buffers[id.0 as usize]
    }

    pub fn vertex_buffer_mut(&mut self, id: VertexBufferId) -> &mut VertexBuffer {
        &mut self.vertex_buffers[id.0 as usize]
    }

    /// `new TriangleStripArray(int[] indices, int[] stripLengths)`.
    pub fn create_triangle_strip_array(
        &mut self,
        indices: Vec<i32>,
        strip_lengths: Vec<i32>,
    ) -> IndexBufferId {
        self.index_buffers.push(IndexBuffer {
            indices,
            strip_lengths,
        });
        IndexBufferId(self.index_buffers.len() as u32 - 1)
    }

    pub fn index_buffer(&self, id: IndexBufferId) -> &IndexBuffer {
        &self.index_buffers[id.0 as usize]
    }

    /// `new Background()`.
    pub fn create_background(&mut self) -> BackgroundId {
        self.backgrounds.push(Background::default());
        BackgroundId(self.backgrounds.len() as u32 - 1)
    }

    pub fn background(&self, id: BackgroundId) -> &Background {
        &self.backgrounds[id.0 as usize]
    }

    pub fn background_mut(&mut self, id: BackgroundId) -> &mut Background {
        &mut self.backgrounds[id.0 as usize]
    }

    /// `new Mesh(VertexBuffer, IndexBuffer[], Appearance[])`.
    pub fn create_mesh(
        &mut self,
        vertex_buffer: VertexBufferId,
        submesh_index_buffers: &[Option<IndexBufferId>],
        submesh_appearances: &[Option<AppearanceId>],
    ) -> NodeId {
        let id = self.create(NodeKind::Mesh);
        let node = self.get_mut(id);
        node.vertex_buffer = Some(vertex_buffer);
        node.submeshes = submesh_index_buffers
            .iter()
            .enumerate()
            .map(|(index, buffer)| Submesh {
                index_buffer: *buffer,
                appearance: submesh_appearances.get(index).copied().flatten(),
            })
            .collect();
        id
    }

    /// `Mesh.getAppearance(int)`.
    pub fn mesh_appearance(&self, id: NodeId, index: usize) -> Option<AppearanceId> {
        self.get(id).submeshes.get(index).and_then(|s| s.appearance)
    }

    /// `Mesh.setAppearance(int, Appearance)`.
    pub fn set_mesh_appearance(
        &mut self,
        id: NodeId,
        index: usize,
        appearance: Option<AppearanceId>,
    ) -> JavaResult<()> {
        let submeshes = &mut self.get_mut(id).submeshes;
        let length = submeshes.len();
        let submesh = submeshes
            .get_mut(index)
            .ok_or(JavaError::ArrayIndexOutOfBounds {
                index: index as i32,
                length: length as i32,
            })?;
        submesh.appearance = appearance;
        Ok(())
    }

    /// `new Sprite3D(boolean scaled, Image2D image, Appearance appearance)`.
    pub fn create_sprite3d(
        &mut self,
        scaled: bool,
        image: Option<Image2dId>,
        appearance: Option<AppearanceId>,
    ) -> NodeId {
        let id = self.create(NodeKind::Sprite3D);
        let node = self.get_mut(id);
        node.sprite_scaled = scaled;
        node.sprite_image = image;
        node.sprite_appearance = appearance;
        id
    }

    /// `Object3D.duplicate()`.
    ///
    /// JSR-184 makes this a **deep copy of the node hierarchy and a shallow
    /// copy of everything else**: duplicating a `Group` duplicates its child
    /// nodes recursively, but a duplicated `Mesh` keeps pointing at the same
    /// `VertexBuffer`, `IndexBuffer`s and `Appearance`s. That is exactly what
    /// `CharacterModelFactory` relies on -- it duplicates enemy group 0 nine
    /// times and then reassigns one shared `Appearance` across the copy's
    /// twelve body meshes.
    ///
    /// The duplicate has **no parent**, so it is not in any graph until an
    /// `addChild` puts it in one.
    pub fn duplicate(&mut self, id: NodeId) -> NodeId {
        let mut copy = self.get(id).clone();
        copy.parent = None;
        copy.children = Vec::new();
        self.nodes.push(copy);
        let new_id = NodeId(self.nodes.len() as u32 - 1);
        let children = self.get(id).children.clone();
        for child in children {
            let child_copy = self.duplicate(child);
            self.get_mut(new_id).children.push(child_copy);
            self.get_mut(child_copy).parent = Some(new_id);
        }
        new_id
    }

    /// `Node.getScale(float[])` -- JSR-184 has no such method on `Node`, but
    /// the recovered tree calls one on every scaled model, so it is part of the
    /// device runtime this port reproduces. It writes the three scale factors.
    pub fn get_scale(&self, id: NodeId, out: &mut [f32]) {
        let scale = self.get(id).scale;
        out[..3].copy_from_slice(&scale);
    }

    /// `Sprite3D.setCrop(int, int, int, int)`.
    pub fn set_crop(&mut self, id: NodeId, x: i32, y: i32, width: i32, height: i32) {
        self.get_mut(id).sprite_crop = [x, y, width, height];
    }

    /// `AnimationController` arena.
    pub fn create_animation_controller(
        &mut self,
        controller: AnimationController,
    ) -> AnimationControllerId {
        self.animation_controllers.push(controller);
        AnimationControllerId(self.animation_controllers.len() as u32 - 1)
    }

    pub fn animation_controller(&self, id: AnimationControllerId) -> &AnimationController {
        &self.animation_controllers[id.0 as usize]
    }

    /// `AnimationTrack` arena.
    pub fn create_animation_track(&mut self, track: AnimationTrack) -> AnimationTrackId {
        self.animation_tracks.push(track);
        AnimationTrackId(self.animation_tracks.len() as u32 - 1)
    }

    pub fn animation_track(&self, id: AnimationTrackId) -> &AnimationTrack {
        &self.animation_tracks[id.0 as usize]
    }

    /// `KeyframeSequence` arena.
    pub fn create_keyframe_sequence(&mut self, sequence: KeyframeSequence) -> KeyframeSequenceId {
        self.keyframe_sequences.push(sequence);
        KeyframeSequenceId(self.keyframe_sequences.len() as u32 - 1)
    }

    pub fn keyframe_sequence(&self, id: KeyframeSequenceId) -> &KeyframeSequence {
        &self.keyframe_sequences[id.0 as usize]
    }

    /// `Object3D.animate(int worldTime)`.
    ///
    /// Records the call on the target -- which node was animated at what time
    /// is what the recovered code decides, and is the compared surface -- and
    /// then evaluates every animation track on the target and its subtree into
    /// the animated-pose overlay. Track sampling follows JSR-184 and the
    /// corpus: LINEAR translation, SLERP orientation, LINEAR light colour and
    /// intensity; STEP holds; SPLINE/SQUAD hold their first bracketing value
    /// rather than being silently approximated.
    pub fn animate(&mut self, id: NodeId, world_time: i32) {
        self.get_mut(id).animate_time = world_time;
        let mut stack = vec![id];
        while let Some(node) = stack.pop() {
            stack.extend(self.get(node).children.iter().copied());
            self.animate_node(node, world_time);
        }
    }

    fn animate_node(&mut self, id: NodeId, world_time: i32) {
        let track_ids = self.get(id).animation_tracks.clone();
        for track_id in track_ids {
            let track = self.animation_track(track_id).clone();
            let Some(sequence_id) = track.sequence else {
                continue;
            };
            let Some(value) = self.sample_track(sequence_id, track.controller, world_time) else {
                continue;
            };
            let node = self.get_mut(id);
            match track.property {
                animation_property::TRANSLATION => {
                    if value.len() >= 3 {
                        node.animated_translation = Some([value[0], value[1], value[2]]);
                    }
                }
                animation_property::ORIENTATION => {
                    if value.len() >= 4 {
                        node.animated_orientation = Some(normalize_quaternion([
                            value[0], value[1], value[2], value[3],
                        ]));
                    }
                }
                animation_property::COLOR => {
                    if value.len() >= 3 {
                        node.animated_light_color = Some([value[0], value[1], value[2]]);
                    }
                }
                animation_property::INTENSITY if !value.is_empty() => {
                    node.animated_light_intensity = Some(value[0]);
                }
                _ => {}
            }
        }
    }

    /// One track's weighted sample at `world_time`, or `None` while its
    /// controller is inactive.
    fn sample_track(
        &self,
        sequence_id: KeyframeSequenceId,
        controller_id: Option<AnimationControllerId>,
        world_time: i32,
    ) -> Option<Vec<f32>> {
        let default_controller = AnimationController::default();
        let controller = match controller_id {
            Some(id) => self.animation_controller(id),
            None => &default_controller,
        };
        let world_time = world_time as f32;
        let active = controller.weight > 0.0
            && (controller.active_interval_start == controller.active_interval_end
                || (world_time >= controller.active_interval_start as f32
                    && world_time < controller.active_interval_end as f32));
        if !active {
            return None;
        }
        let sequence = self.keyframe_sequence(sequence_id);
        if sequence.keyframes.is_empty() {
            return None;
        }
        let mut sequence_time = controller.reference_sequence_time
            + controller.speed * (world_time - controller.reference_world_time as f32);
        if sequence.repeat_mode == keyframe::LOOP && sequence.duration > 0 {
            sequence_time = sequence_time.rem_euclid(sequence.duration as f32);
        }
        let range = sequence
            .keyframes
            .get(sequence.valid_range_first..=sequence.valid_range_last)
            .unwrap_or(&sequence.keyframes);
        let first = range.first()?;
        let last = range.last()?;
        let sampled: Vec<f32> = if sequence_time < first.time as f32 {
            first.value.clone()
        } else if sequence_time >= last.time as f32 {
            last.value.clone()
        } else {
            let (before, after) = range
                .windows(2)
                .find_map(|pair| {
                    (sequence_time >= pair[0].time as f32 && sequence_time < pair[1].time as f32)
                        .then_some((&pair[0], &pair[1]))
                })
                .unwrap_or((first, last));
            if sequence.interpolation == keyframe::STEP || after.time <= before.time {
                before.value.clone()
            } else {
                let amount =
                    (sequence_time - before.time as f32) / ((after.time - before.time) as f32);
                match sequence.interpolation {
                    keyframe::LINEAR => before
                        .value
                        .iter()
                        .zip(&after.value)
                        .map(|(start, end)| start + (end - start) * amount)
                        .collect(),
                    keyframe::SLERP if before.value.len() >= 4 && after.value.len() >= 4 => {
                        let blended = slerp(
                            [
                                before.value[0],
                                before.value[1],
                                before.value[2],
                                before.value[3],
                            ],
                            [
                                after.value[0],
                                after.value[1],
                                after.value[2],
                                after.value[3],
                            ],
                            amount,
                        );
                        blended.to_vec()
                    }
                    // SPLINE and SQUAD are absent from the corpus; hold rather
                    // than approximate.
                    _ => before.value.clone(),
                }
            }
        };
        Some(
            sampled
                .into_iter()
                .map(|component| component * controller.weight)
                .collect(),
        )
    }

    /// `World.setActiveCamera(Camera)`.
    pub fn set_active_camera(&mut self, world: NodeId, camera: Option<NodeId>) {
        self.get_mut(world).active_camera = camera;
    }

    /// `World.setBackground(Background)`.
    pub fn set_background(&mut self, world: NodeId, background: Option<BackgroundId>) {
        self.get_mut(world).background = background;
    }

    /// `Camera.setPerspective(float, float, float, float)`.
    ///
    /// JSR-184 rejects any non-positive argument and a field of view at or past
    /// 180 degrees. Nokia's own m3gcore raises `M3G_INVALID_VALUE` and leaves
    /// the projection **unset**, so the error is reported rather than clamped --
    /// a caller that swallows it keeps whatever projection it had.
    pub fn set_perspective(
        &mut self,
        id: NodeId,
        field_of_view: f32,
        aspect_ratio: f32,
        near: f32,
        far: f32,
    ) -> Result<(), SceneError> {
        if field_of_view <= 0.0 || field_of_view >= 180.0 {
            return Err(SceneError::InvalidProjection("fovy"));
        }
        if aspect_ratio <= 0.0 {
            return Err(SceneError::InvalidProjection("aspectRatio"));
        }
        if near <= 0.0 || far <= 0.0 {
            return Err(SceneError::InvalidProjection("clip plane"));
        }
        self.get_mut(id).projection = Some(Projection {
            field_of_view,
            aspect_ratio,
            near,
            far,
            parallel: false,
        });
        Ok(())
    }

    /// The transform from a node's local space to the root of its graph.
    fn transform_to_root(&self, id: NodeId) -> Transform {
        let mut transform = self.get(id).composite_transform();
        let mut cursor = self.get(id).parent;
        while let Some(parent) = cursor {
            transform = self.get(parent).composite_transform().multiply(&transform);
            cursor = self.get(parent).parent;
        }
        transform
    }

    fn root_of(&self, id: NodeId) -> NodeId {
        let mut cursor = id;
        while let Some(parent) = self.get(cursor).parent {
            cursor = parent;
        }
        cursor
    }

    /// `Node.getTransformTo(Node, Transform)`.
    ///
    /// Composes this node's transform up to the shared root and back down
    /// through the target's inverse. Both nodes must be in the same graph, as
    /// JSR-184 requires.
    pub fn transform_to(&self, from: NodeId, to: NodeId) -> Result<Transform, SceneError> {
        if self.root_of(from) != self.root_of(to) {
            return Err(SceneError::NotInSameGraph);
        }
        let from_root = self.transform_to_root(from);
        let to_root = self.transform_to_root(to);
        let inverse = to_root.invert().ok_or(SceneError::NotInSameGraph)?;
        Ok(inverse.multiply(&from_root))
    }

    /// Every renderable node under `root`, in depth-first order, skipping any
    /// subtree whose root has rendering disabled.
    ///
    /// Disabling a group hides its children too, which is how the game hides
    /// enemies that are not visible from the current viewpoint.
    pub fn visible_descendants(&self, root: NodeId) -> Vec<NodeId> {
        let mut out = Vec::new();
        self.collect_visible(root, &mut out);
        out
    }

    fn collect_visible(&self, id: NodeId, out: &mut Vec<NodeId>) {
        if !self.get(id).rendering_enabled {
            return;
        }
        out.push(id);
        for child in &self.get(id).children {
            self.collect_visible(*child, out);
        }
    }
}

/// Normalises a quaternion, defaulting to identity when degenerate.
fn normalize_quaternion(value: [f32; 4]) -> [f32; 4] {
    let length =
        (value[0] * value[0] + value[1] * value[1] + value[2] * value[2] + value[3] * value[3])
            .sqrt();
    if length <= f32::EPSILON {
        return [0.0, 0.0, 0.0, 1.0];
    }
    value.map(|component| component / length)
}

/// Quaternion spherical interpolation, matching `stalker-scene`'s
/// corpus-exercised sampler: near-parallel inputs fall back to a normalised
/// lerp, and a degenerate sine holds the first pose.
fn slerp(first: [f32; 4], second: [f32; 4], amount: f32) -> [f32; 4] {
    let first = normalize_quaternion(first);
    let second = normalize_quaternion(second);
    let dot =
        (first[0] * second[0] + first[1] * second[1] + first[2] * second[2] + first[3] * second[3])
            .clamp(-1.0, 1.0);
    if dot > 0.9995 {
        let blended = std::array::from_fn(|component| {
            first[component] * (1.0 - amount) + second[component] * amount
        });
        return normalize_quaternion(blended);
    }
    let angle = dot.acos();
    let denominator = angle.sin();
    if denominator.abs() <= f32::EPSILON {
        return first;
    }
    let first_weight = ((1.0 - amount) * angle).sin() / denominator;
    let second_weight = (amount * angle).sin() / denominator;
    std::array::from_fn(|component| {
        first[component] * first_weight + second[component] * second_weight
    })
}

/// Axis-angle to a JSR-184-ordered quaternion (x, y, z, w).
pub(super) fn axis_angle_to_quaternion(angle_degrees: f32, x: f32, y: f32, z: f32) -> [f32; 4] {
    let length_squared = x * x + y * y + z * z;
    if length_squared == 0.0 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let length = length_squared.sqrt();
    let half = angle_degrees * (std::f32::consts::PI / 360.0);
    let sine = half.sin();
    [
        x / length * sine,
        y / length * sine,
        z / length * sine,
        half.cos(),
    ]
}

/// Hamilton product, in (x, y, z, w) order.
fn multiply_quaternions(left: [f32; 4], right: [f32; 4]) -> [f32; 4] {
    let [lx, ly, lz, lw] = left;
    let [rx, ry, rz, rw] = right;
    [
        lw * rx + lx * rw + ly * rz - lz * ry,
        lw * ry - lx * rz + ly * rw + lz * rx,
        lw * rz + lx * ry - ly * rx + lz * rw,
        lw * rw - lx * rx - ly * ry - lz * rz,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setting_an_absent_submesh_appearance_raises_the_java_bounds_error() {
        let mut scene = Scene::new();
        let mesh = scene.create(NodeKind::Mesh);

        assert_eq!(
            scene.set_mesh_appearance(mesh, 0, None),
            Err(JavaError::ArrayIndexOutOfBounds {
                index: 0,
                length: 0,
            })
        );
    }

    #[test]
    fn a_child_inherits_its_parents_translation() {
        let mut scene = Scene::new();
        let world = scene.create(NodeKind::World);
        let group = scene.create(NodeKind::Group);
        let mesh = scene.create(NodeKind::Mesh);
        scene.add_child(world, group);
        scene.add_child(group, mesh);

        scene.set_translation(group, 10.0, 0.0, 0.0);
        scene.set_translation(mesh, 0.0, 5.0, 0.0);

        let transform = scene.transform_to(mesh, world).expect("same graph");
        assert_eq!(transform.translation_column(), [10.0, 5.0, 0.0]);
    }

    #[test]
    fn adding_a_child_reparents_it() {
        let mut scene = Scene::new();
        let first = scene.create(NodeKind::Group);
        let second = scene.create(NodeKind::Group);
        let mesh = scene.create(NodeKind::Mesh);

        scene.add_child(first, mesh);
        assert_eq!(scene.get(first).children, vec![mesh]);

        scene.add_child(second, mesh);
        assert!(scene.get(first).children.is_empty(), "must be re-parented");
        assert_eq!(scene.get(second).children, vec![mesh]);
        assert_eq!(scene.get(mesh).parent, Some(second));
    }

    #[test]
    fn removing_a_non_child_is_a_no_op() {
        let mut scene = Scene::new();
        let group = scene.create(NodeKind::Group);
        let stray = scene.create(NodeKind::Mesh);
        scene.remove_child(group, stray);
        assert!(scene.get(group).children.is_empty());
    }

    #[test]
    fn find_matches_user_ids_depth_first() {
        let mut scene = Scene::new();
        let world = scene.create(NodeKind::World);
        let group = scene.create(NodeKind::Group);
        let mesh = scene.create(NodeKind::Mesh);
        scene.add_child(world, group);
        scene.add_child(group, mesh);
        scene.get_mut(mesh).user_id = 42;

        assert_eq!(scene.find(world, 42), Some(mesh));
        assert_eq!(scene.find(world, 99), None);
    }

    #[test]
    fn disabling_a_group_hides_its_children() {
        let mut scene = Scene::new();
        let world = scene.create(NodeKind::World);
        let group = scene.create(NodeKind::Group);
        let mesh = scene.create(NodeKind::Mesh);
        scene.add_child(world, group);
        scene.add_child(group, mesh);

        assert_eq!(scene.visible_descendants(world).len(), 3);
        scene.set_rendering_enable(group, false);
        assert_eq!(scene.visible_descendants(world), vec![world]);
    }

    /// The camera-projection guard that the reconstruction's `int / int` aspect
    /// ratio would have tripped on every call.
    #[test]
    fn a_non_positive_aspect_ratio_is_rejected() {
        let mut scene = Scene::new();
        let camera = scene.create(NodeKind::Camera);

        assert_eq!(
            scene.set_perspective(camera, 50.0, 0.0, 0.1, 10000.0),
            Err(SceneError::InvalidProjection("aspectRatio"))
        );
        assert!(scene.get(camera).projection.is_none(), "must stay unset");

        // The value the original actually computes: 176 / 208.
        assert!(scene
            .set_perspective(camera, 50.0, 176.0 / 208.0, 0.1, 10000.0)
            .is_ok());
        assert!(scene.get(camera).projection.is_some());
    }

    #[test]
    fn a_field_of_view_at_or_past_180_is_rejected() {
        let mut scene = Scene::new();
        let camera = scene.create(NodeKind::Camera);
        assert!(scene
            .set_perspective(camera, 180.0, 1.0, 0.1, 100.0)
            .is_err());
        assert!(scene.set_perspective(camera, 0.0, 1.0, 0.1, 100.0).is_err());
        assert!(scene
            .set_perspective(camera, 50.0, 1.0, 0.0, 100.0)
            .is_err());
    }

    #[test]
    fn pre_and_post_rotate_differ() {
        let mut scene = Scene::new();
        let first = scene.create(NodeKind::Group);
        let second = scene.create(NodeKind::Group);

        scene.set_orientation(first, 30.0, 0.0, 1.0, 0.0);
        scene.pre_rotate(first, 60.0, 1.0, 0.0, 0.0);

        scene.set_orientation(second, 30.0, 0.0, 1.0, 0.0);
        scene.post_rotate(second, 60.0, 1.0, 0.0, 0.0);

        assert_ne!(scene.get(first).orientation, scene.get(second).orientation);
    }

    #[test]
    fn nodes_in_separate_graphs_have_no_relative_transform() {
        let mut scene = Scene::new();
        let first = scene.create(NodeKind::Group);
        let second = scene.create(NodeKind::Group);
        assert_eq!(
            scene.transform_to(first, second),
            Err(SceneError::NotInSameGraph)
        );
    }
}
