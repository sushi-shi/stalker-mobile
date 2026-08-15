//! The render target must not be an sRGB format.
//!
//! Everything this workspace draws is already display-encoded when it leaves
//! the shader: the recovered chrome is rasterized on the CPU straight from
//! the archive's own bytes, and the JSR-184 fragment shader clamps its
//! fixed-function lighting to [0, 1] and modulates 8-bit-derived texels. An
//! `*-srgb` target makes the GPU treat those finished values as *linear* and
//! encode them again on write, which lifts every mid-tone a long way.
//!
//! This measures that second encode through the real overlay pipeline: the
//! same buffer is drawn into an `Rgba8Unorm` target and an `Rgba8UnormSrgb`
//! one, and the two read back and compared. It is the numeric statement of
//! the rendering rule that native surfaces and headless targets are
//! explicitly non-sRGB.
//!
//! Skips only when the machine has no GPU/llvmpipe adapter at all.

use stalker_gpu::OverlayRenderer;

const WIDTH: u32 = 64;
const HEIGHT: u32 = 4;

fn adapter() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .ok()?;
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("surface color space"),
        required_features: wgpu::Features::empty(),
        required_limits: wgpu::Limits::default(),
        memory_hints: wgpu::MemoryHints::default(),
        experimental_features: wgpu::ExperimentalFeatures::disabled(),
        trace: wgpu::Trace::Off,
    }))
    .ok()
}

/// Draws `rgba` through the shared overlay pipeline into `format` and reads
/// the stored bytes back.
fn render_into(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    format: wgpu::TextureFormat,
    rgba: &[u8],
) -> Vec<u8> {
    let overlay = OverlayRenderer::new(device, format, WIDTH, HEIGHT, "color space");
    overlay.update(queue, rgba);
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("color space target"),
        size: wgpu::Extent3d {
            width: WIDTH,
            height: HEIGHT,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let bytes_per_row = (WIDTH * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
        * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("color space readback"),
        size: u64::from(bytes_per_row) * u64::from(HEIGHT),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("color space encoder"),
    });
    overlay.encode(&mut encoder, &view);
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: None,
            },
        },
        wgpu::Extent3d {
            width: WIDTH,
            height: HEIGHT,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(Some(encoder.finish()));
    let slice = readback.slice(..);
    let (sender, receiver) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = sender.send(result);
    });
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    receiver.recv().expect("map callback").expect("readback");
    let mapped = slice.get_mapped_range();
    let mut out = Vec::with_capacity((WIDTH * HEIGHT * 4) as usize);
    for row in mapped.chunks_exact(bytes_per_row as usize) {
        out.extend_from_slice(&row[..(WIDTH * 4) as usize]);
    }
    drop(mapped);
    readback.unmap();
    out
}

#[test]
fn an_srgb_target_re_encodes_already_display_encoded_output() {
    let Some((device, queue)) = adapter() else {
        eprintln!("no wgpu adapter; skipping");
        return;
    };
    // A grey ramp across the row, opaque.
    let mut source = Vec::with_capacity((WIDTH * HEIGHT * 4) as usize);
    for _ in 0..HEIGHT {
        for x in 0..WIDTH {
            let level = (x * 4) as u8;
            source.extend_from_slice(&[level, level, level, 255]);
        }
    }

    let linear = render_into(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, &source);
    let srgb = render_into(
        &device,
        &queue,
        wgpu::TextureFormat::Rgba8UnormSrgb,
        &source,
    );

    // The non-sRGB target stores exactly what was handed to it.
    assert_eq!(
        linear, source,
        "a non-sRGB target round-trips the display-encoded bytes untouched"
    );

    // The sRGB target does not: it encodes them a second time.
    let mut total_delta = 0i64;
    let mut worst = 0i64;
    let mut worst_at = (0u8, 0u8);
    let mut counted = 0i64;
    for (index, (&want, &got)) in source.iter().zip(srgb.iter()).enumerate() {
        if index % 4 == 3 {
            continue; // alpha is not color-managed
        }
        let delta = i64::from(got) - i64::from(want);
        total_delta += delta;
        if delta.abs() > worst.abs() {
            worst = delta;
            worst_at = (want, got);
        }
        counted += 1;
    }
    let mean = total_delta as f64 / counted as f64;
    eprintln!(
        "sRGB target vs non-sRGB target: mean channel delta {mean:+.1}/255, \
         worst {worst:+} (input {} stored as {})",
        worst_at.0, worst_at.1
    );
    assert!(
        mean > 20.0,
        "the second encode brightens every mid-tone (mean {mean:+.1})"
    );
    // Mid grey is the readable landmark: 128 is stored near 186.
    let mid = source
        .iter()
        .position(|&level| level == 128)
        .expect("the ramp passes through 128");
    assert!(
        (185..=188).contains(&srgb[mid]),
        "128 stored as {} on an sRGB target",
        srgb[mid]
    );
}
