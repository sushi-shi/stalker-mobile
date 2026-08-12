//! The presentation path, on a real GPU, checked pixel for pixel.
//!
//! `Presenter` needs a window, so this rebuilds the *same* upload and blit --
//! `Rgba8Unorm` texture, non-sRGB target, nearest sampler, `BLIT_SHADER` --
//! against an offscreen target and reads it back. That is the claim worth
//! testing: **a device pixel value arrives at the compositor unchanged.** No
//! transfer function on upload, none on write, no filtering in between.
//!
//! A window that opens without an error message proves none of that. A colour
//! managed one step too many looks plausible and is wrong in every pixel.

use stalker_linux::framebuffer::{LOGICAL_HEIGHT, LOGICAL_WIDTH};
use stalker_linux::input::HostKey;
use stalker_linux::present::{argb_to_rgba_bytes, BLIT_SHADER};

/// wgpu requires buffer copy rows to be a multiple of 256 bytes.
const COPY_ALIGNMENT: u32 = 256;

/// Mesa/Vulkan adapter and device creation is not reliable when two instances
/// race inside one test process (it has produced a native SIGSEGV rather than a
/// Rust error). The production game owns one device; serialize these two
/// independent offscreen probes to exercise that same lifetime shape and keep
/// the ordinary parallel `cargo test` command from aborting before later
/// acceptance-test binaries run.
static GPU_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
}

fn gpu() -> Option<Gpu> {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        force_fallback_adapter: false,
        compatible_surface: None,
    }))
    .ok()?;
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("present-roundtrip"),
        ..Default::default()
    }))
    .ok()?;
    Some(Gpu { device, queue })
}

/// Uploads `pixels` and blits them 1:1 into an offscreen target, returning the
/// target's bytes in RGBA order.
fn blit_and_read_back(gpu: &Gpu, pixels: &[u32], width: u32, height: u32) -> Vec<u8> {
    let source = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("device-framebuffer"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });

    let mut upload = Vec::new();
    argb_to_rgba_bytes(pixels, &mut upload);
    gpu.queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &source,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &upload,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * 4),
            rows_per_image: Some(height),
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );

    let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("window-surface"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        // The non-sRGB view the presenter renders through.
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });

    let layout = gpu
        .device
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("blit"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering),
                    count: None,
                },
            ],
        });
    let sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
        mag_filter: wgpu::FilterMode::Nearest,
        min_filter: wgpu::FilterMode::Nearest,
        mipmap_filter: wgpu::FilterMode::Nearest,
        ..Default::default()
    });
    let bind_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("blit"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(
                    &source.create_view(&wgpu::TextureViewDescriptor::default()),
                ),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
        ],
    });

    let module = gpu
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("blit"),
            source: wgpu::ShaderSource::Wgsl(BLIT_SHADER.into()),
        });
    let pipeline_layout = gpu
        .device
        .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("blit"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
    let pipeline = gpu
        .device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("blit"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vertex_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fragment_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

    let padded_row = width.next_multiple_of(COPY_ALIGNMENT / 4) * 4;
    let readback = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: (padded_row * height) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
    {
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("blit"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_viewport(0.0, 0.0, width as f32, height as f32, 0.0, 1.0);
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &target,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_row),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    gpu.queue.submit(Some(encoder.finish()));

    let slice = readback.slice(..);
    let (sender, receiver) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = sender.send(result);
    });
    gpu.device
        .poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        })
        .expect("the queue drains");
    receiver
        .recv()
        .expect("the map completes")
        .expect("the map succeeds");

    let mapped = slice.get_mapped_range();
    let mut out = Vec::with_capacity((width * height * 4) as usize);
    for row in 0..height {
        let start = (row * padded_row) as usize;
        out.extend_from_slice(&mapped[start..start + (width * 4) as usize]);
    }
    drop(mapped);
    readback.unmap();
    out
}

/// A device pixel arrives at the compositor byte for byte.
///
/// The pattern is chosen to catch every way this can go wrong at once:
/// mid-range values expose an sRGB transfer applied on either side, the pure
/// channels expose a swizzle, and the alternating columns expose filtering.
#[test]
fn the_blit_preserves_every_pixel_exactly() {
    let _gpu_guard = GPU_TEST_LOCK.lock().expect("GPU test lock");
    let Some(gpu) = gpu() else {
        eprintln!("skipping: no GPU adapter");
        return;
    };

    let (width, height) = (LOGICAL_WIDTH, LOGICAL_HEIGHT);
    let mut pixels = vec![0u32; (width * height) as usize];
    for (index, pixel) in pixels.iter_mut().enumerate() {
        let x = index as u32 % width;
        let y = index as u32 / width;
        // Alternating columns of a mid grey and a saturated colour: nearest
        // sampling keeps the edge, any filtering blurs it.
        *pixel = if x.is_multiple_of(2) {
            0xFF_80_80_80
        } else {
            0xFF_00_00_00 | ((x & 0xFF) << 16) | ((y & 0xFF) << 8) | ((x ^ y) & 0xFF)
        };
    }
    // And the four corners are the extremes.
    pixels[0] = 0xFF_00_00_00;
    pixels[(width - 1) as usize] = 0xFF_FF_FF_FF;
    pixels[((height - 1) * width) as usize] = 0xFF_FF_00_00;
    let last = pixels.len() - 1;
    pixels[last] = 0xFF_00_00_FF;

    let read_back = blit_and_read_back(&gpu, &pixels, width, height);

    let mut expected = Vec::new();
    argb_to_rgba_bytes(&pixels, &mut expected);
    assert_eq!(read_back.len(), expected.len());

    // The transfer-function claim rests entirely on mid-range values: sRGB
    // encode and decode are both the identity at 0 and at 255, so a pattern of
    // pure black and white would pass while colour-managed. Assert the pattern
    // has values where the two curves differ, or this test proves nothing.
    assert!(
        expected.iter().any(|channel| (64..=192).contains(channel)),
        "the pattern must contain mid-range values"
    );

    let mismatches = read_back
        .chunks_exact(4)
        .zip(expected.chunks_exact(4))
        .enumerate()
        .filter(|(_, (got, want))| got != want)
        .take(4)
        .map(|(index, (got, want))| {
            format!(
                "pixel {index} at ({}, {}): got {got:?}, want {want:?}",
                index as u32 % width,
                index as u32 / width
            )
        })
        .collect::<Vec<_>>();
    assert!(
        mismatches.is_empty(),
        "the blit changed pixels:\n  {}",
        mismatches.join("\n  ")
    );
}

/// The same path, fed a real frame from the player's archive.
///
/// This covers size, stride, channel order and row padding for the surface the
/// game actually produces. It does **not** carry the transfer-function claim:
/// the frame's colours are whatever the mesh happens to have, and sRGB encode
/// is the identity at 0 and 255, so a frame of pure black and white would pass
/// while colour-managed. That claim belongs to the synthetic pattern above,
/// which asserts its own mid-range coverage.
#[test]
fn a_real_frame_survives_the_blit() {
    let _gpu_guard = GPU_TEST_LOCK.lock().expect("GPU test lock");
    let path = std::path::Path::new("../../../_originals/Stalker_ru_nokn70.jar");
    if !path.exists() {
        eprintln!("skipping: _originals/ not present");
        return;
    }
    let Some(gpu) = gpu() else {
        eprintln!("skipping: no GPU adapter");
        return;
    };

    let canvas = stalker_linux::session::Canvas {
        width: LOGICAL_WIDTH,
        height: LOGICAL_HEIGHT,
    };
    // A private record-store directory: a test run must never be able to touch
    // the player's real saves.
    let storage = std::env::temp_dir().join(format!("stalker-present-{}", std::process::id()));
    let mut session = stalker_linux::session::Session::open_with_storage(path, canvas, &storage)
        .expect("the JAR opens");
    // Complete the real startup bootstrap before using the diagnostic direct
    // gameplay entry. The font/composite tables belong to LoadingScreen's
    // second paint and deliberately no longer exist at constructor return.
    session.use_virtual_clock(0);
    session.frame();
    session.frame();
    session.advance_clock(stalker_game_xlat::loading_screen::MINIMUM_SPLASH_MILLIS + 1);
    session.frame();
    session.set_key(HostKey::Backspace, true);
    session.set_key(HostKey::Backspace, false);
    // The 3D half is `GameplayScreen`'s; `GameCanvas.paint` reaches it only
    // while that screen is installed, so a boot frame is the main menu and
    // writes no world pixels at all.
    session.enter_gameplay_at(0);
    let outcome = session.frame().clone();
    assert!(outcome.pixels_written > 0, "the frame drew something");

    let read_back = blit_and_read_back(&gpu, session.pixels(), canvas.width, canvas.height);
    let mut expected = Vec::new();
    argb_to_rgba_bytes(session.pixels(), &mut expected);
    assert_eq!(
        read_back, expected,
        "the presented frame is the drawn frame"
    );

    // And the frame is not uniformly the clear colour, which would make the
    // comparison above vacuous.
    let distinct: std::collections::HashSet<u32> = session.pixels().iter().copied().collect();
    assert!(
        distinct.len() > 1,
        "the frame has more than one colour in it"
    );
    let _ = std::fs::remove_dir_all(&storage);
}
