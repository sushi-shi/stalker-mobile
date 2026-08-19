//! The reported defect, on the recovered geometry that produced it.
//!
//! A visitor flew behind the trees of `l0` section 0, looked back, and saw some
//! of the furthest trees painted over the nearest ones -- "it depends on the
//! order those trees are drawn". They were right. `ForestDecors.m3g`'s foliage
//! declares `CompositingMode.ALPHA`, blended draws did not write depth, and one
//! draw call is one whole cluster of billboards -- node 0 of that file alone is
//! 312 vertices and 504 indices. Nothing sorts triangles *inside* a draw, so
//! the quads painted in authoring order regardless of distance.
//!
//! Sorting the draws does not rescue it either, and measuring this scene shows
//! why in one line: from the camera below, the two `texforest1.png` curtains
//! span **56 to 181** units from the eye, while the five tree billboards sit
//! between 100 and 122 -- entirely *inside* that span. A per-draw sort has one
//! distance per curtain, its centroid of 108, so it orders a surface that is
//! simultaneously much nearer and much farther than the billboards as though it
//! were a single sheet at their own distance. Whichever way it decides, some
//! pixel is wrong.
//!
//! The control this test compares against is the fix's own thesis made
//! renderable: over textures whose alpha is only ever 0 or 255, this foliage is
//! *the same surface* as a plain opaque material with a cutoff, and an opaque
//! material has never been sorted and has always written depth. So the control
//! frame is depth-correct by construction, independently of the rule under
//! test, and no checked baseline is needed -- nothing here can drift with a
//! driver or a texture set. Measured against the pre-fix rule the two frames
//! differ by 7,981 pixels in one contiguous region; with the cutout rule they
//! are byte-identical.
//!
//! The original archives are intentionally not distributed; the test skips
//! cleanly when the JAR is absent, like every other corpus test.

use std::path::PathBuf;

use stalker_desktop::{import_content, initial_camera, load_level};
use stalker_gpu::{CameraView, DepthTexture, LevelSceneRenderer, RgbaImage, SceneFrameParams};
use stalker_present::up_axis_vector;
use stalker_scene::{Bounds, DrawClass, Primitive, Scene, ScreenAxes};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const WIDTH: u32 = 352;
const HEIGHT: u32 = 416;

/// How far beyond the foliage the eye stands, in cluster radii.
const PROBE_DISTANCE_IN_RADII: f32 = 1.2;

fn jar_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_originals/nokia-n70_ru.jar")
}

struct Offscreen {
    device: wgpu::Device,
    queue: wgpu::Queue,
    depth: DepthTexture,
}

impl Offscreen {
    fn new() -> Self {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))
        .expect("a native wgpu adapter (hardware Vulkan/GL or llvmpipe) is required");
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("forest depth order device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: wgpu::MemoryHints::default(),
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            trace: wgpu::Trace::Off,
        }))
        .expect("device");
        let depth = DepthTexture::new(&device, WIDTH, HEIGHT, "forest depth order depth");
        Self {
            device,
            queue,
            depth,
        }
    }

    fn capture(&self, renderer: &LevelSceneRenderer, frame: &SceneFrameParams) -> Vec<u8> {
        renderer.prepare(&self.queue, frame);
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("forest depth order color"),
            size: wgpu::Extent3d {
                width: WIDTH,
                height: HEIGHT,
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
        let padded = (WIDTH * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("forest depth order readback"),
            size: u64::from(padded) * u64::from(HEIGHT),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("forest depth order encoder"),
            });
        renderer.encode(&mut encoder, &view, &self.depth, frame);
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d {
                width: WIDTH,
                height: HEIGHT,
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
        let rows = readback.slice(..).get_mapped_range().to_vec();
        readback.unmap();
        let mut pixels = Vec::with_capacity((WIDTH * HEIGHT * 4) as usize);
        for row in 0..HEIGHT as usize {
            let start = row * padded as usize;
            pixels.extend_from_slice(&rows[start..start + (WIDTH * 4) as usize]);
        }
        pixels
    }
}

fn save_canary(name: &str, rgba: &[u8]) {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    image::RgbaImage::from_raw(WIDTH, HEIGHT, rgba.to_vec())
        .expect("canary dimensions")
        .save(&path)
        .expect("canary write");
    eprintln!("canary: {}", path.display());
}

/// Every world-space vertex of a placed primitive at the bind pose.
fn world_positions(primitive: &Primitive) -> impl Iterator<Item = glam::Vec3> + '_ {
    let matrix = primitive.transform.matrix_at(0.0);
    primitive
        .vertices
        .iter()
        .map(move |vertex| matrix.transform_point3(glam::Vec3::from(vertex.position)))
}

/// The control: the same foliage declared as an ordinary *opaque* cutout.
///
/// This is the whole claim of the fix, expressed as something renderable. Over
/// textures whose alpha is only ever 0 or 255, `CompositingMode.ALPHA` with the
/// transparent texels discarded is arithmetically the same surface as a plain
/// `REPLACE` material with the same cutoff: `src*a + dst*(1-a)` is `src` at
/// `a = 1`, and the fragments at `a = 0` are gone. An opaque material has never
/// been sorted and has always written depth, so the control frame is
/// depth-correct by construction, whatever `DrawClass` currently says.
///
/// The cutoff is restated here rather than read from
/// `Material::effective_alpha_threshold`, so the control stays a genuine second
/// opinion instead of inheriting the rule it is checking.
fn opaque_cutout_control(materials: &[stalker_scene::Material]) -> Vec<stalker_scene::Material> {
    materials
        .iter()
        .map(|material| {
            if material.blending_mode != stalker_scene::JSR184_ALPHA_BLENDING_MODE {
                return material.clone();
            }
            stalker_scene::Material {
                blending_mode: 0,
                alpha_threshold: material.alpha_threshold.clamp(0.0, 1.0).max(1.0 / 255.0),
                ..material.clone()
            }
        })
        .collect()
}

fn bounds_of(primitives: &[Primitive]) -> Bounds {
    let mut minimum = glam::Vec3::splat(f32::INFINITY);
    let mut maximum = glam::Vec3::splat(f32::NEG_INFINITY);
    for primitive in primitives {
        for position in world_positions(primitive) {
            minimum = minimum.min(position);
            maximum = maximum.max(position);
        }
    }
    let center = (minimum + maximum) * 0.5;
    Bounds {
        minimum: minimum.to_array(),
        maximum: maximum.to_array(),
        center: center.to_array(),
        radius: (maximum - center).length().max(f32::MIN_POSITIVE),
    }
}

#[test]
fn the_l0s0_forest_from_behind_matches_its_opaque_cutout_control() {
    let path = jar_path();
    if !path.exists() {
        eprintln!("original archives are intentionally not distributed; skipping");
        return;
    }
    let content = import_content(&std::fs::read(path).expect("read JAR")).expect("import");
    let loaded = load_level(&content, "levels/l0").expect("load levels/l0");
    let assembled = loaded.assembled;
    let target_marker_primitives = assembled.target_marker_primitives;
    let level = assembled.scene;
    let partitions = assembled.partitions;
    let section = partitions
        .sections
        .iter()
        .find(|section| section.index == 0)
        .expect("l0 has a section 0");

    // The foliage of l0s0, selected by the recovered `CompositingMode.ALPHA`
    // constant rather than by a model name -- and deliberately *not* by
    // `DrawClass`, which is the rule under examination. Selecting by the rule
    // would make the test's own scope collapse to nothing the moment the rule
    // regressed, turning a red into an unrelated error.
    let forest = section
        .primitive_range
        .clone()
        .filter(|index| !target_marker_primitives[*index])
        .map(|index| &level.primitives[index])
        .filter(|primitive| {
            level.materials[primitive.material_index].blending_mode
                == stalker_scene::JSR184_ALPHA_BLENDING_MODE
        })
        .cloned()
        .collect::<Vec<_>>();
    assert!(
        forest.iter().all(
            |primitive| level.materials[primitive.material_index].draw_class() == DrawClass::Cutout
        ),
        "the recovered ALPHA foliage must classify as a cutout"
    );
    assert!(
        forest.len() > 1,
        "l0s0 must place more than one cutout cluster for an order to exist; got {}",
        forest.len()
    );
    // The two `ForestDecors.m3g` curtains plus the five placed `Sprite3D` tree
    // billboards, which are cutouts because the *level* gives them render mode
    // 64. Both sources have to be present: the curtains are what a model file
    // contributes and the billboards are what the placement contributes, and
    // only their combination reproduces the arrangement the visitor flew
    // through.
    let curtains = forest
        .iter()
        .filter(|primitive| primitive.sprite.is_none())
        .count();
    assert_eq!(curtains, 2, "l0s0 places two model-side foliage curtains");
    assert_eq!(
        forest.len() - curtains,
        5,
        "l0s0 places five cutout tree billboards"
    );

    let bounds = bounds_of(&forest);
    let center = glam::Vec3::from(bounds.center);
    // Behind the trees, looking back. The recovered player start is the vantage
    // the game itself has; walking past the foliage to the far side of it and
    // turning round is the museum-only viewpoint the report describes.
    //
    // The eye stays level with the canopy rather than rising above it, which is
    // what puts the near arc of trees *in front of* the far arc instead of
    // spreading the whole ring out across the frame. Overlap is the entire
    // point: two trees that never share a pixel cannot occlude each other in
    // any order, and the test would prove nothing.
    let (player_camera, _) = initial_camera(&level, Some(&partitions), &loaded.session);
    let up = up_axis_vector(level.up_axis);
    let mut away = center - player_camera.position;
    away -= up * away.dot(up);
    let away = away.normalize_or_zero();
    let away = if away.length_squared() < 0.5 {
        glam::Vec3::X
    } else {
        away
    };
    let eye = center + away * bounds.radius * PROBE_DISTANCE_IN_RADII;
    let view = glam::Mat4::look_at_rh(eye, center, up);
    let projection = glam::Mat4::perspective_rh(
        50.0f32.to_radians(),
        WIDTH as f32 / HEIGHT as f32,
        (bounds.radius * 0.01).max(0.01),
        bounds.radius * 8.0,
    );
    let frame = SceneFrameParams {
        view: CameraView {
            view_projection: projection * view,
            eye_position: eye,
            up,
        },
        screen_axes: ScreenAxes::from_view((center - eye).normalize(), up),
        show_back_faces: true,
        active_section: None,
        animation_time_ms: 0.0,
    };

    let offscreen = Offscreen::new();
    let render_with = |materials: Vec<stalker_scene::Material>, label: &str| {
        let scene = Scene {
            source_format: level.source_format.clone(),
            up_axis: level.up_axis,
            primitives: forest.clone(),
            materials,
            lights: level.lights.clone(),
            cull_back_faces: level.cull_back_faces,
            two_sided_lighting: level.two_sided_lighting,
            animation_duration_ms: level.animation_duration_ms,
            skeleton: level.skeleton.clone(),
            bounds,
        };
        let images = assembled
            .texture_images
            .iter()
            .map(|image| image.as_deref())
            .collect::<Vec<Option<&RgbaImage>>>();
        let renderer = LevelSceneRenderer::new(
            &offscreen.device,
            &offscreen.queue,
            FORMAT,
            scene,
            Vec::new(),
            Vec::new(),
            None,
            &images,
            label,
        )
        .expect("renderer");
        offscreen.capture(&renderer, &frame)
    };

    let recovered = render_with(level.materials.clone(), "forest as recovered");
    let control = render_with(
        opaque_cutout_control(&level.materials),
        "forest as opaque cutout",
    );
    save_canary("l0s0-forest-from-behind.png", &recovered);
    save_canary("l0s0-forest-from-behind-opaque-control.png", &control);

    // Non-vacuity: the camera really is looking at foliage, not at empty sky.
    let painted = recovered
        .chunks_exact(4)
        .filter(|pixel| pixel[..3] != [0, 0, 0])
        .count();
    assert!(
        painted > 5_000,
        "the camera behind the trees sees only {painted} painted pixels"
    );

    let differing = recovered
        .chunks_exact(4)
        .zip(control.chunks_exact(4))
        .filter(|(left, right)| left != right)
        .count();
    assert_eq!(
        differing, 0,
        "{differing} pixels differ from the opaque-cutout control, so the recovered ALPHA \
         foliage is still being resolved by draw order instead of by distance"
    );
}
