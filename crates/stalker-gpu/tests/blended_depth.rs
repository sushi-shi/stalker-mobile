//! What a `CompositingMode.ALPHA` surface may and may not occlude.
//!
//! Two opposite defects were reported against this one material class, and the
//! tests here hold both ends at once so neither can be traded for the other.
//!
//! **A transparent texel must not occlude.** When every pipeline wrote depth
//! unconditionally, the empty space between `ForestDecors.m3g`'s
//! `texforest1.png` branches stamped a near depth value and rejected the ground
//! meshes that follow it in file order, so the museum showed the background
//! through the trees -- and only from the side that made the surface reach the
//! depth buffer first, which is the view dependence the first report described.
//!
//! **An opaque texel must occlude.** Turning the depth write off instead left
//! the branches unable to hide each other. One draw call is one whole tree
//! curtain, and nothing sorts within a draw, so the quads painted in authoring
//! order and the furthest trees drew over the nearest -- the second report,
//! whose author correctly named the draw order as the cause.
//!
//! [`stalker_scene::DrawClass::Cutout`] answers both by discarding the
//! transparent texels and keeping the depth write. The three tests below are
//! that pair of requirements plus the ordinary blend it must not break.
//!
//! Rendered through the real shared pipeline against a real native adapter;
//! skips only when the machine has no GPU/llvmpipe adapter at all.

use stalker_gpu::{CameraView, DepthTexture, LevelSceneRenderer, RgbaImage, SceneFrameParams};
use stalker_scene::{
    Bounds, Material, NodeTransform, Primitive, Scene, ScreenAxes, UpAxis, Vertex,
};

const CYAN: [u8; 4] = [0, 255, 255, 255];
const MAGENTA: [u8; 4] = [255, 0, 255, 255];
const CLEAR: [u8; 4] = [0, 0, 0, 0];
const SIZE: u32 = 32;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// A screen-facing quad spanning x in [-1, 1] at `z`, textured left-to-right
/// across a two-texel image so each half samples one texel exactly.
fn quad(z: f32) -> Primitive {
    let vertex = |x: f32, y: f32, u: f32| Vertex {
        position: [x, y, z],
        normal: [0.0, 0.0, 1.0],
        texcoord: [u, 0.5],
        color: [1.0; 4],
        bone_index: None,
    };
    Primitive {
        source_user_id: None,
        material_index: if z > 0.0 { 0 } else { 1 },
        vertices: vec![
            vertex(-1.5, -1.5, 0.0),
            vertex(1.5, -1.5, 1.0),
            vertex(1.5, 1.5, 1.0),
            vertex(-1.5, 1.5, 0.0),
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
        transform: NodeTransform::default(),
        pattern_index: None,
        sprite: None,
    }
}

/// `blending_mode` 64 is the raw JSR-184 `CompositingMode.ALPHA` the tree
/// curtains declare, with the same alpha threshold of zero: nothing discards a
/// transparent texel, so only the blend and the depth rule decide the pixel.
fn blended_material(name: &str) -> Material {
    Material {
        name: name.into(),
        texture: Some(format!("{name}.png")),
        diffuse_color: [1.0; 4],
        ambient_color: [1.0; 3],
        emissive_color: [0.0; 3],
        unlit: true,
        linear_filtering: false,
        alpha_threshold: 0.0,
        blending_mode: 64,
        render_flag: 160,
        cull_back_faces: Some(false),
        two_sided_lighting: Some(false),
        use_texture_alpha: true,
    }
}

/// The `z = +1` quad is primitive 0 and the `z = -1` quad is primitive 1.
/// Recovered file order therefore draws the quad that is nearer to a `+Z`
/// camera first, which is the interleaving `ForestDecors.m3g` has and the
/// order that made the defect appear from one side only.
fn two_blended_quads() -> Scene {
    Scene {
        source_format: "blended-depth-test".into(),
        up_axis: UpAxis::Y,
        primitives: vec![quad(1.0), quad(-1.0)],
        materials: vec![blended_material("plus-z"), blended_material("minus-z")],
        lights: Vec::new(),
        cull_back_faces: false,
        two_sided_lighting: false,
        animation_duration_ms: None,
        skeleton: None,
        bounds: Bounds {
            minimum: [-1.5, -1.5, -1.0],
            maximum: [1.5, 1.5, 1.0],
            center: [0.0; 3],
            radius: 2.0,
        },
    }
}

/// Two texels side by side: the first fills the quad's `x < 0` half and the
/// second its `x > 0` half.
fn two_texel_image(left: [u8; 4], right: [u8; 4]) -> RgbaImage {
    RgbaImage::new(2, 1, [left, right].concat()).expect("2x1 image")
}

fn frame_for(eye_z: f32) -> SceneFrameParams {
    let eye = glam::Vec3::new(0.0, 0.0, eye_z);
    let view = glam::Mat4::look_at_rh(eye, glam::Vec3::ZERO, glam::Vec3::Y);
    SceneFrameParams {
        view: CameraView {
            // Orthographic keeps both quads the same size on screen, so the
            // only thing that can change between the two directions is which
            // surface the depth buffer sees first.
            view_projection: glam::Mat4::orthographic_rh(-1.0, 1.0, -1.0, 1.0, 0.1, 10.0) * view,
            eye_position: eye,
            up: glam::Vec3::Y,
        },
        screen_axes: ScreenAxes::from_view(-eye.normalize(), glam::Vec3::Y),
        show_back_faces: true,
        active_section: None,
        animation_time_ms: 0.0,
    }
}

struct Headless {
    device: wgpu::Device,
    queue: wgpu::Queue,
}

impl Headless {
    fn new() -> Option<Self> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))
        .ok()?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("blended depth device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: wgpu::MemoryHints::default(),
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            trace: wgpu::Trace::Off,
        }))
        .expect("device");
        Some(Self { device, queue })
    }

    /// Renders one frame and returns the padded RGBA rows.
    fn capture(&self, renderer: &LevelSceneRenderer, frame: &SceneFrameParams) -> Vec<u8> {
        renderer.prepare(&self.queue, frame);
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("blended depth color"),
            size: wgpu::Extent3d {
                width: SIZE,
                height: SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let depth = DepthTexture::new(&self.device, SIZE, SIZE, "blended depth");
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("blended depth readback"),
            size: u64::from(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * u64::from(SIZE),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("blended depth encoder"),
            });
        renderer.encode(&mut encoder, &view, &depth, frame);
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d {
                width: SIZE,
                height: SIZE,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));
        let (sender, receiver) = std::sync::mpsc::channel();
        readback
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = sender.send(result);
            });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("poll");
        receiver.recv().expect("map callback").expect("map");
        let pixels = readback.slice(..).get_mapped_range().to_vec();
        readback.unmap();
        pixels
    }
}

/// The pixel a quarter of the way across the middle row, from the named screen
/// side.
fn pixel(rows: &[u8], from_left: bool) -> [u8; 3] {
    let row = (SIZE as usize / 2) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize;
    let column = if from_left {
        SIZE as usize / 4
    } else {
        SIZE as usize * 3 / 4
    };
    let texel = &rows[row + column * 4..][..4];
    [texel[0], texel[1], texel[2]]
}

#[test]
fn a_blended_surface_does_not_occlude_what_is_behind_its_transparent_texels() {
    let Some(headless) = Headless::new() else {
        eprintln!("no native wgpu adapter; skipping the blended-depth render test");
        return;
    };
    // The `z = +1` quad is transparent on the world's left and magenta on its
    // right; the `z = -1` quad is cyan on the left and transparent on the
    // right. Whichever direction the camera looks from, one quad's colored
    // half sits behind the other quad's transparent half.
    let plus_z_image = two_texel_image(CLEAR, MAGENTA);
    let minus_z_image = two_texel_image(CYAN, CLEAR);
    let renderer = LevelSceneRenderer::new(
        &headless.device,
        &headless.queue,
        FORMAT,
        two_blended_quads(),
        Vec::new(),
        Vec::new(),
        None,
        &[Some(&plus_z_image), Some(&minus_z_image)],
        "blended depth",
    )
    .expect("renderer");

    // Looking down -Z: world -X is on the left of the screen, and the near
    // quad is the one drawn first in recovered file order. This is the
    // direction the unsorted depth-writing pass got wrong.
    let front = headless.capture(&renderer, &frame_for(5.0));
    assert_eq!(
        pixel(&front, true),
        [0, 255, 255],
        "the far quad's cyan half must show through the near quad's transparent half"
    );
    assert_eq!(
        pixel(&front, false),
        [255, 0, 255],
        "the near quad's magenta half must still cover the far quad"
    );

    // Looking down +Z: the roles swap, and so does the screen's X direction,
    // so world -X is now on the right. The far surface must still be visible
    // through the near one's transparent half.
    let back = headless.capture(&renderer, &frame_for(-5.0));
    assert_eq!(
        pixel(&back, false),
        [0, 255, 255],
        "reversing the view must not hide the cyan half behind transparent texels"
    );
    assert_eq!(
        pixel(&back, true),
        [255, 0, 255],
        "reversing the view must not hide the magenta half behind transparent texels"
    );
}

/// One primitive whose own near face is transparent over its own far face.
///
/// Ordering cannot rescue this: both faces are inside a single draw call and
/// nothing sorts triangles within one. Only the depth-write rule keeps the far
/// face alive, which is why the tree curtains -- one mesh holding many
/// overlapping billboards -- were eating themselves as well as the ground.
#[test]
fn a_blended_primitive_does_not_occlude_its_own_far_faces() {
    let Some(headless) = Headless::new() else {
        eprintln!("no native wgpu adapter; skipping the self-occlusion render test");
        return;
    };
    let vertex = |x: f32, y: f32, z: f32, u: f32| Vertex {
        position: [x, y, z],
        normal: [0.0, 0.0, 1.0],
        texcoord: [u, 0.5],
        color: [1.0; 4],
        bone_index: None,
    };
    // Both faces cover the viewport. The nearer one (z = +1) samples the
    // transparent texel and is emitted first, so it reaches the depth buffer
    // before the cyan face behind it.
    let vertices = [(1.0, 0.25), (-1.0, 0.75)]
        .into_iter()
        .flat_map(|(z, u)| {
            [
                vertex(-1.5, -1.5, z, u),
                vertex(1.5, -1.5, z, u),
                vertex(1.5, 1.5, z, u),
                vertex(-1.5, 1.5, z, u),
            ]
        })
        .collect::<Vec<_>>();
    let scene = Scene {
        source_format: "blended-self-occlusion-test".into(),
        up_axis: UpAxis::Y,
        primitives: vec![Primitive {
            source_user_id: None,
            material_index: 0,
            vertices,
            indices: vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7],
            transform: NodeTransform::default(),
            pattern_index: None,
            sprite: None,
        }],
        materials: vec![blended_material("curtain")],
        lights: Vec::new(),
        cull_back_faces: false,
        two_sided_lighting: false,
        animation_duration_ms: None,
        skeleton: None,
        bounds: Bounds {
            minimum: [-1.5, -1.5, -1.0],
            maximum: [1.5, 1.5, 1.0],
            center: [0.0; 3],
            radius: 2.0,
        },
    };
    let image = two_texel_image(CLEAR, CYAN);
    let renderer = LevelSceneRenderer::new(
        &headless.device,
        &headless.queue,
        FORMAT,
        scene,
        Vec::new(),
        Vec::new(),
        None,
        &[Some(&image)],
        "blended self occlusion",
    )
    .expect("renderer");
    let rows = headless.capture(&renderer, &frame_for(5.0));
    for from_left in [true, false] {
        assert_eq!(
            pixel(&rows, from_left),
            [0, 255, 255],
            "a transparent near face inside one draw must not reject its own far face"
        );
    }
}

/// The reported defect: inside one draw, the *nearest* opaque face must win.
///
/// This is the other half of the test above and its mirror image. Both faces
/// sample an opaque texel, the nearer one is emitted first, and the farther one
/// is emitted second -- so whichever face the depth buffer does not arbitrate
/// is the one that ends up on screen. Only a depth write can decide it: nothing
/// sorts triangles inside a single draw call, and a `ForestDecors` node is one
/// draw holding a whole cluster of tree billboards. That is exactly why the
/// player saw the furthest trees painted over the nearest ones, and why they
/// were right to say it depended on the order the trees were drawn.
#[test]
fn a_cutout_primitive_lets_its_nearest_opaque_face_win() {
    let Some(headless) = Headless::new() else {
        eprintln!("no native wgpu adapter; skipping the cutout self-ordering render test");
        return;
    };
    let vertex = |x: f32, y: f32, z: f32, u: f32| Vertex {
        position: [x, y, z],
        normal: [0.0, 0.0, 1.0],
        texcoord: [u, 0.5],
        color: [1.0; 4],
        bone_index: None,
    };
    // The near face (z = +1) samples the magenta texel and is emitted first;
    // the far face (z = -1) samples the cyan texel and is emitted second.
    // Both are fully opaque, so nothing is discarded and the depth test is the
    // only thing that can keep the far face from painting over the near one.
    let vertices = [(1.0, 0.75), (-1.0, 0.25)]
        .into_iter()
        .flat_map(|(z, u)| {
            [
                vertex(-1.5, -1.5, z, u),
                vertex(1.5, -1.5, z, u),
                vertex(1.5, 1.5, z, u),
                vertex(-1.5, 1.5, z, u),
            ]
        })
        .collect::<Vec<_>>();
    let scene = Scene {
        source_format: "cutout-self-ordering-test".into(),
        up_axis: UpAxis::Y,
        primitives: vec![Primitive {
            source_user_id: None,
            material_index: 0,
            vertices,
            indices: vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7],
            transform: NodeTransform::default(),
            pattern_index: None,
            sprite: None,
        }],
        materials: vec![blended_material("curtain")],
        lights: Vec::new(),
        cull_back_faces: false,
        two_sided_lighting: false,
        animation_duration_ms: None,
        skeleton: None,
        bounds: Bounds {
            minimum: [-1.5, -1.5, -1.0],
            maximum: [1.5, 1.5, 1.0],
            center: [0.0; 3],
            radius: 2.0,
        },
    };
    let image = two_texel_image(CYAN, MAGENTA);
    let renderer = LevelSceneRenderer::new(
        &headless.device,
        &headless.queue,
        FORMAT,
        scene,
        Vec::new(),
        Vec::new(),
        None,
        &[Some(&image)],
        "cutout self ordering",
    )
    .expect("renderer");
    let rows = headless.capture(&renderer, &frame_for(5.0));
    for from_left in [true, false] {
        assert_eq!(
            pixel(&rows, from_left),
            [255, 0, 255],
            "the far face of one draw painted over its own nearer face"
        );
    }
}
