//! The JSR-184 lighting clamp is load-bearing: recovered rooms drive the
//! shader with light sums far above one (l0: ambient 0x959595 at intensity 3
//! plus two omnis), and fixed-function lighting clamps the accumulated lit
//! color to [0, 1] *before* texture modulation -- exactly like the recovered
//! device path packs vertex colors to bytes before the rasterizer. Without
//! the clamp, a 50% grey surface under a 3x white ambient renders at 100%
//! instead of 50% and every over-lit level washes out.
//!
//! Rendered through the real shared pipeline against a real native adapter;
//! skips only when the machine has no GPU/llvmpipe adapter at all.

use stalker_gpu::{CameraView, DepthTexture, LevelSceneRenderer, SceneFrameParams};
use stalker_scene::{
    Bounds, Material, NodeTransform, Primitive, Scene, SceneLight, ScreenAxes, UpAxis, Vertex,
};

fn over_lit_grey_scene() -> Scene {
    // The 50% grey lives in the *modulated* surface (the vertex color), like
    // a mid-grey texel: fixed-function lighting clamps `lit` before this
    // multiplication, so the pixel must stay mid-grey however bright the
    // lights sum. Unclamped lighting lifts it to full white instead.
    let vertex = |x: f32, y: f32| Vertex {
        position: [x, y, 0.0],
        normal: [0.0, 0.0, 1.0],
        texcoord: [0.0, 0.0],
        color: [0.5, 0.5, 0.5, 1.0],
        bone_index: None,
    };
    Scene {
        source_format: "lit-clamp-test".into(),
        up_axis: UpAxis::Y,
        primitives: vec![Primitive {
            source_user_id: None,
            material_index: 0,
            // Two triangles covering clip space entirely.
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
            name: "over-lit".into(),
            texture: None,
            diffuse_color: [1.0; 4],
            ambient_color: [1.0; 3],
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
        lights: vec![SceneLight {
            user_id: 0,
            mode: 128,
            transform: NodeTransform::default(),
            color: [1.0; 3],
            intensity: 3.0,
            attenuation: [1.0, 0.0, 0.0],
            spot_angle_degrees: 45.0,
            spot_exponent: 0.0,
            color_animation: None,
            intensity_animation: None,
            animation_clock: stalker_scene::LightAnimationClock::World,
        }],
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

#[test]
fn over_unity_light_sums_clamp_before_texture_modulation() {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        compatible_surface: None,
        force_fallback_adapter: false,
    })) else {
        eprintln!("no native wgpu adapter; skipping the lit-clamp render test");
        return;
    };
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("lit clamp device"),
        required_features: wgpu::Features::empty(),
        required_limits: wgpu::Limits::default(),
        memory_hints: wgpu::MemoryHints::default(),
        experimental_features: wgpu::ExperimentalFeatures::disabled(),
        trace: wgpu::Trace::Off,
    }))
    .expect("device");

    const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
    let renderer = LevelSceneRenderer::new(
        &device,
        &queue,
        FORMAT,
        over_lit_grey_scene(),
        Vec::new(),
        Vec::new(),
        None,
        &[None],
        "lit clamp",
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
    renderer.prepare(&queue, &frame);
    let size = 16u32;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("lit clamp color"),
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
    let depth = DepthTexture::new(&device, size, size, "lit clamp depth");
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("lit clamp readback"),
        size: u64::from(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * u64::from(size),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("lit clamp encoder"),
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
    queue.submit(Some(encoder.finish()));
    let (sender, receiver) = std::sync::mpsc::channel();
    readback
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
    receiver.recv().expect("map callback").expect("map");
    let mapped = readback.slice(..).get_mapped_range();
    // Center pixel of the fullscreen quad: a mid-grey surface under a white
    // ambient of intensity 3. Clamped lighting gives 0.5 * min(3, 1) = 0.5
    // -> 127/128. The defect this locks out gave 0.5 * 3 saturated to 255.
    let row = (size as usize / 2) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize;
    let pixel = &mapped[row + (size as usize / 2) * 4..][..4];
    assert!(
        (126..=130).contains(&pixel[0]) && pixel[0] == pixel[1] && pixel[1] == pixel[2],
        "over-unity lighting must clamp to the material's own brightness, got {pixel:?}"
    );
    assert_eq!(pixel[3], 255);
}
