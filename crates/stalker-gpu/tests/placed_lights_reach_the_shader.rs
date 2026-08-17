//! Do placed (non-ambient) lights actually reach the JSR-184 shader?
//!
//! "Rooms are dark because placed `Lights.m3g` omnis never reach the render"
//! was proposed as the cause of dark museum levels. Assembly is covered by
//! `stalker-render`'s `level_lighting` corpus gate; this is the other half --
//! the same recovered light values pushed through the real pipeline against a
//! real adapter, with the resulting pixels measured.
//!
//! The light values are `l3` section 0 exactly as recovered: a mode-128
//! ambient of 0xa3b7b7 at intensity 5.0 and two mode-130 omnis, the brighter
//! of them at intensity 4.0.

use stalker_gpu::{CameraView, DepthTexture, LevelSceneRenderer, SceneFrameParams};
use stalker_scene::{
    Bounds, LightAnimationClock, Material, NodeTransform, Primitive, Scene, SceneLight, ScreenAxes,
    UpAxis, Vertex,
};

/// `l3` section 0's recovered header ambient.
fn l3_ambient() -> SceneLight {
    SceneLight {
        user_id: 0,
        mode: 128,
        transform: NodeTransform::default(),
        color: [
            0xa3 as f32 / 255.0,
            0xb7 as f32 / 255.0,
            0xb7 as f32 / 255.0,
        ],
        intensity: 5.0,
        attenuation: [1.0, 0.0, 0.0],
        spot_angle_degrees: 45.0,
        spot_exponent: 0.0,
        color_animation: None,
        intensity_animation: None,
        animation_clock: LightAnimationClock::World,
    }
}

/// `Lights.m3g` palette entry 4 as `l3` places it, moved onto the quad's own
/// normal so `dot(N, L)` is one and the measurement is about the light
/// arriving at all rather than about its recovered angle.
fn l3_placed_omni() -> SceneLight {
    SceneLight {
        user_id: 4,
        mode: 130,
        transform: NodeTransform {
            translation: [0.0, 0.0, 10.0],
            ..NodeTransform::default()
        },
        color: [0.796_078_44, 0.858_823_54, 1.0],
        intensity: 4.0,
        attenuation: [1.0, 0.0, 0.0],
        spot_angle_degrees: 45.0,
        spot_exponent: 0.0,
        color_animation: None,
        intensity_animation: None,
        animation_clock: LightAnimationClock::World,
    }
}

/// A dark surface facing the camera: diffuse and ambient reflectances low
/// enough that neither term saturates on its own, so the two are separable in
/// the measured pixel.
fn dim_quad_scene(lights: Vec<SceneLight>) -> Scene {
    let vertex = |x: f32, y: f32| Vertex {
        position: [x, y, 0.0],
        normal: [0.0, 0.0, 1.0],
        texcoord: [0.0, 0.0],
        color: [1.0; 4],
        bone_index: None,
    };
    Scene {
        source_format: "placed-light-test".into(),
        up_axis: UpAxis::Y,
        primitives: vec![Primitive {
            source_user_id: None,
            material_index: 0,
            vertices: vec![
                vertex(-3.0, -3.0),
                vertex(3.0, -3.0),
                vertex(3.0, 3.0),
                vertex(-3.0, 3.0),
            ],
            indices: vec![0, 1, 2, 0, 2, 3],
            transform: NodeTransform::default(),
            pattern_index: None,
            sprite: None,
        }],
        materials: vec![Material {
            name: "dim".into(),
            texture: None,
            // The Z1 loader's recovered JSR-184 defaults.
            diffuse_color: [0.8, 0.8, 0.8, 1.0],
            ambient_color: [0.02; 3],
            emissive_color: [0.0; 3],
            unlit: false,
            linear_filtering: false,
            alpha_threshold: 0.0,
            blending_mode: 0,
            render_flag: 0,
            cull_back_faces: Some(false),
            two_sided_lighting: Some(false),
            use_texture_alpha: true,
        }],
        lights,
        cull_back_faces: false,
        two_sided_lighting: false,
        animation_duration_ms: None,
        skeleton: None,
        bounds: Bounds {
            minimum: [-3.0, -3.0, 0.0],
            maximum: [3.0, 3.0, 0.0],
            center: [0.0; 3],
            radius: 3.0,
        },
    }
}

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
}

fn gpu() -> Option<Gpu> {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .ok()?;
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("placed light device"),
        required_features: wgpu::Features::empty(),
        required_limits: wgpu::Limits::default(),
        memory_hints: wgpu::MemoryHints::default(),
        experimental_features: wgpu::ExperimentalFeatures::disabled(),
        trace: wgpu::Trace::Off,
    }))
    .ok()?;
    Some(Gpu { device, queue })
}

/// The centre pixel of the quad, rendered through the shared pipeline.
fn center_pixel(gpu: &Gpu, scene: Scene) -> [u8; 4] {
    const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
    let renderer = LevelSceneRenderer::new(
        &gpu.device,
        &gpu.queue,
        FORMAT,
        scene,
        Vec::new(),
        Vec::new(),
        None,
        &[None],
        "placed light",
    )
    .expect("renderer");
    let frame = SceneFrameParams {
        view: CameraView {
            view_projection: glam::Mat4::IDENTITY,
            eye_position: glam::Vec3::new(0.0, 0.0, 1.0),
            up: glam::Vec3::Y,
        },
        screen_axes: ScreenAxes::from_view(glam::Vec3::NEG_Z, glam::Vec3::Y),
        show_back_faces: true,
        active_section: None,
        animation_time_ms: 0.0,
    };
    renderer.prepare(&gpu.queue, &frame);
    let size = 16u32;
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("placed light color"),
        size: wgpu::Extent3d {
            width: size,
            height: size,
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
    let depth = DepthTexture::new(&gpu.device, size, size, "placed light depth");
    let readback = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("placed light readback"),
        size: u64::from(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * u64::from(size),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("placed light encoder"),
        });
    renderer.encode(&mut encoder, &view, &depth, &frame);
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
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
    );
    gpu.queue.submit(Some(encoder.finish()));
    let (sender, receiver) = std::sync::mpsc::channel();
    readback
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
    gpu.device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
    receiver.recv().expect("map callback").expect("map");
    let mapped = readback.slice(..).get_mapped_range();
    let row = (size as usize / 2) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize;
    let pixel = &mapped[row + (size as usize / 2) * 4..][..4];
    [pixel[0], pixel[1], pixel[2], pixel[3]]
}

/// **Refutes** "placed lights never reach the shader". A recovered mode-130
/// omni changes the rendered pixel by a large margin, so the shader consumes
/// it; a room drawn only by its ambient is measurably darker.
#[test]
fn a_placed_omni_reaches_the_shader_and_dominates_the_ambient() {
    let Some(gpu) = gpu() else {
        eprintln!("no native wgpu adapter; skipping the placed-light render test");
        return;
    };
    let ambient_only = center_pixel(&gpu, dim_quad_scene(vec![l3_ambient()]));
    let with_placed = center_pixel(&gpu, dim_quad_scene(vec![l3_ambient(), l3_placed_omni()]));

    // Ambient alone: 0.02 reflectance * 0xa3..0xb7 * 5.0, a dim surface.
    assert!(
        ambient_only[0] < 40,
        "the ambient-only control must stay dim: {ambient_only:?}"
    );
    // Adding the recovered omni saturates it: 0.8 * ~0.8..1.0 * 4.0 clamps.
    assert!(
        with_placed[0] > 200 && with_placed[2] > 200,
        "a placed omni must reach the shader: {with_placed:?}"
    );
    assert!(
        u32::from(with_placed[0]) > u32::from(ambient_only[0]) * 5,
        "{ambient_only:?} -> {with_placed:?}"
    );
    assert_eq!(with_placed[3], 255);
}

/// The measured Mascot brightening, in rendered pixels.
///
/// Mascot builds place no lights at all -- `ao.java` skips the level's light
/// records -- so a Mascot room is lit by exactly one ambient term and the
/// material's ambient reflectance. The museum used to fabricate that
/// reflectance (the JSR-184 default 0.2, which the Z1 loader really does
/// construct but MBAC has no field for) and pair it with the section header's
/// ambient, which the Mascot loader reads and never uses. The recovered
/// lighting is `ag.c()`'s code light instead.
#[test]
fn the_recovered_mascot_light_renders_the_measured_2_8x_brighter() {
    let Some(gpu) = gpu() else {
        eprintln!("no native wgpu adapter; skipping the Mascot brightness test");
        return;
    };
    let mascot_quad = |ambient_reflectance: f32, light: SceneLight| {
        let mut scene = dim_quad_scene(vec![light]);
        scene.materials[0].ambient_color = [ambient_reflectance; 3];
        // A white texel stands in for the modulated surface, so the pixel is
        // the lighting term itself.
        scene.materials[0].diffuse_color = [1.0; 4];
        scene
    };
    // What the museum drew: `l0`'s header ambient 0x959595 at intensity 3
    // against a fabricated 0.2 reflectance.
    let mut header_ambient = l3_ambient();
    header_ambient.color = [0x95 as f32 / 255.0; 3];
    header_ambient.intensity = 3.0;
    let previous = center_pixel(&gpu, mascot_quad(0.2, header_ambient));
    // What the build's own code builds: white ambient at 4000/4096, against a
    // material with no ambient record and therefore no reflectance to apply.
    let recovered = center_pixel(&gpu, mascot_quad(1.0, stalker_scene::mascot_code_light()));

    assert!(
        (87..=92).contains(&previous[0]),
        "the fabricated reflectance rendered at {previous:?}"
    );
    assert!(
        (247..=252).contains(&recovered[0]),
        "the recovered code light rendered at {recovered:?}"
    );
    let ratio = f32::from(recovered[0]) / f32::from(previous[0]);
    assert!(
        (2.7..2.9).contains(&ratio),
        "measured brightening {ratio} ({previous:?} -> {recovered:?})"
    );
    // Just short of white, not clamped: 4000/4096 is 0.977, and a rule that
    // had simply been rounded up to full white would fail here.
    assert!(recovered[0] < 255);
}

/// The count the shader loops over is the number of lights handed to it, so a
/// scene whose lights were dropped somewhere upstream would fall into the
/// museum's synthetic fallback rig instead of being drawn dark. The two are
/// distinguishable, and this pins which one an empty light list produces.
#[test]
fn an_empty_light_list_takes_the_museum_fallback_rig_not_a_black_frame() {
    let Some(gpu) = gpu() else {
        eprintln!("no native wgpu adapter; skipping the fallback-rig render test");
        return;
    };
    let unlit_scene = center_pixel(&gpu, dim_quad_scene(Vec::new()));
    // `jsr184.wgsl`'s `light_meta.x < 0.5` branch: 0.8 diffuse under the
    // neutral inspection rig, never black and never the recovered lighting.
    assert!(
        unlit_scene[0] > 40,
        "the fallback rig must keep an unlit scene legible: {unlit_scene:?}"
    );
    let ambient_only = center_pixel(&gpu, dim_quad_scene(vec![l3_ambient()]));
    assert_ne!(
        unlit_scene, ambient_only,
        "the fallback rig must be distinguishable from recovered lighting"
    );
}
