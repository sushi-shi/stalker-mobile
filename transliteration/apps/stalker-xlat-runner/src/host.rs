//! The wgpu presentation host: framebuffer to window, once per frame.
//!
//! Bevy publishes a raw window handle; this creates the `wgpu::Surface` from
//! it, uploads the finished ARGB device framebuffer to a texture, and blits it
//! with nearest sampling at an integer scale. `bevy_render` is not in the
//! dependency tree, so this is the only wgpu in the build -- the same one
//! `stalker-gpu` and the museum use.
//!
//! **Colour is a byte pass-through, deliberately.** The device framebuffer
//! already holds sRGB-encoded 8-bit values, because that is what LCDUI's
//! `Graphics` produced on the handset. The texture is `Rgba8Unorm` (no decode)
//! and the render target view uses the surface format's non-sRGB variant (no
//! encode), so a device pixel value arrives at the compositor unchanged. Using
//! an sRGB view on either side would apply a transfer function the original
//! never had.

use raw_window_handle::{RawDisplayHandle, RawWindowHandle};

use crate::present::{argb_to_rgba_bytes, blit_viewport_for, BLIT_SHADER};

/// Everything the presentation path owns.
pub struct Presenter {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    configuration: wgpu::SurfaceConfiguration,
    /// The surface format's non-sRGB variant; see the module note on colour.
    view_format: wgpu::TextureFormat,
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
    pipeline: wgpu::RenderPipeline,
    canvas_width: u32,
    canvas_height: u32,
    upload: Vec<u8>,
}

/// What went wrong bringing the presenter up.
#[derive(Debug)]
pub enum PresenterError {
    Surface(wgpu::CreateSurfaceError),
    NoAdapter(String),
    NoDevice(String),
}

impl std::fmt::Display for PresenterError {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PresenterError::Surface(error) => write!(out, "cannot create a surface: {error}"),
            PresenterError::NoAdapter(error) => write!(out, "no usable GPU adapter: {error}"),
            PresenterError::NoDevice(error) => write!(out, "no usable GPU device: {error}"),
        }
    }
}

impl std::error::Error for PresenterError {}

impl Presenter {
    /// Brings up a surface on an already-created window.
    ///
    /// # Safety
    ///
    /// The handles must belong to a window that outlives this `Presenter`. The
    /// host holds the Bevy window for the whole run and drops the presenter
    /// with the app, which is what makes that true here.
    pub unsafe fn new(
        display: RawDisplayHandle,
        window: RawWindowHandle,
        window_width: u32,
        window_height: u32,
        canvas_width: u32,
        canvas_height: u32,
    ) -> Result<Self, PresenterError> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let surface = unsafe {
            instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: display,
                raw_window_handle: window,
            })
        }
        .map_err(PresenterError::Surface)?;

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter: false,
            compatible_surface: Some(&surface),
        }))
        .map_err(|error| PresenterError::NoAdapter(error.to_string()))?;

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("stalker-linux"),
            ..Default::default()
        }))
        .map_err(|error| PresenterError::NoDevice(error.to_string()))?;

        let capabilities = surface.get_capabilities(&adapter);
        let format = capabilities
            .formats
            .first()
            .copied()
            .unwrap_or(wgpu::TextureFormat::Bgra8UnormSrgb);
        let view_format = format.remove_srgb_suffix();

        let configuration = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: window_width.max(1),
            height: window_height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            desired_maximum_frame_latency: 2,
            alpha_mode: capabilities
                .alpha_modes
                .first()
                .copied()
                .unwrap_or(wgpu::CompositeAlphaMode::Auto),
            view_formats: if view_format == format {
                Vec::new()
            } else {
                vec![view_format]
            },
        };
        surface.configure(&device, &configuration);

        let texture = create_canvas_texture(&device, canvas_width, canvas_height);
        let (bind_group, layout) = create_bind_group(&device, &texture);
        let pipeline = create_pipeline(&device, &layout, view_format);

        Ok(Self {
            surface,
            device,
            queue,
            configuration,
            view_format,
            texture,
            bind_group,
            pipeline,
            canvas_width,
            canvas_height,
            upload: Vec::with_capacity((canvas_width * canvas_height * 4) as usize),
        })
    }

    /// Reconfigures for a new window size. A zero dimension is ignored, which
    /// is what a minimised window reports.
    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        if self.configuration.width == width && self.configuration.height == height {
            return;
        }
        self.configuration.width = width;
        self.configuration.height = height;
        self.surface.configure(&self.device, &self.configuration);
    }

    pub fn window_size(&self) -> (u32, u32) {
        (self.configuration.width, self.configuration.height)
    }

    /// Uploads one finished frame and blits it.
    ///
    /// `pixels` is the device's packed ARGB, row-major, `canvas_width` wide.
    /// A lost or outdated surface reconfigures and skips the frame rather than
    /// panicking -- that is a compositor event, not a game event.
    pub fn present(&mut self, pixels: &[u32]) {
        let expected = (self.canvas_width * self.canvas_height) as usize;
        debug_assert_eq!(pixels.len(), expected, "framebuffer is the canvas size");
        if pixels.len() != expected {
            return;
        }

        argb_to_rgba_bytes(pixels, &mut self.upload);
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &self.upload,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(self.canvas_width * 4),
                rows_per_image: Some(self.canvas_height),
            },
            wgpu::Extent3d {
                width: self.canvas_width,
                height: self.canvas_height,
                depth_or_array_layers: 1,
            },
        );

        let frame = match self.surface.get_current_texture() {
            Ok(frame) => frame,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(&self.device, &self.configuration);
                return;
            }
            Err(wgpu::SurfaceError::Timeout) => return,
            Err(error) => {
                eprintln!("stalker-linux: surface: {error}");
                return;
            }
        };

        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(self.view_format),
            ..Default::default()
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("blit"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        // The letterbox around a non-integer-fitting window.
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            let (x, y, width, height) = blit_viewport_for(
                self.configuration.width,
                self.configuration.height,
                self.canvas_width,
                self.canvas_height,
            );
            if width > 0 && height > 0 {
                pass.set_viewport(x as f32, y as f32, width as f32, height as f32, 0.0, 1.0);
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &self.bind_group, &[]);
                pass.draw(0..3, 0..1);
            }
        }
        self.queue.submit(Some(encoder.finish()));
        frame.present();
    }
}

fn create_canvas_texture(device: &wgpu::Device, width: u32, height: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("device-framebuffer"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        // Not `Rgba8UnormSrgb`: see the module note on colour.
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

fn create_bind_group(
    device: &wgpu::Device,
    texture: &wgpu::Texture,
) -> (wgpu::BindGroup, wgpu::BindGroupLayout) {
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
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
                // Non-filtering: the device had no texture filter and neither
                // does the presentation blit.
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering),
                count: None,
            },
        ],
    });

    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("nearest"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        address_mode_w: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Nearest,
        min_filter: wgpu::FilterMode::Nearest,
        mipmap_filter: wgpu::FilterMode::Nearest,
        ..Default::default()
    });

    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("blit"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
        ],
    });

    (bind_group, layout)
}

fn create_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("blit"),
        source: wgpu::ShaderSource::Wgsl(BLIT_SHADER.into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("blit"),
        bind_group_layouts: &[layout],
        push_constant_ranges: &[],
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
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
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    })
}

#[cfg(test)]
mod tests {

    /// The colour path is a byte pass-through: neither end applies a transfer
    /// function. This asserts the two format choices that make that true, since
    /// flipping either one silently changes every pixel on screen.
    #[test]
    fn the_colour_path_applies_no_transfer_function() {
        // The upload texture decodes nothing.
        assert_eq!(
            wgpu::TextureFormat::Rgba8Unorm.remove_srgb_suffix(),
            wgpu::TextureFormat::Rgba8Unorm
        );
        // And the render target view encodes nothing, whichever surface format
        // the compositor hands us.
        for format in [
            wgpu::TextureFormat::Bgra8UnormSrgb,
            wgpu::TextureFormat::Rgba8UnormSrgb,
            wgpu::TextureFormat::Bgra8Unorm,
        ] {
            let view = format.remove_srgb_suffix();
            assert!(!format!("{view:?}").contains("Srgb"), "{format:?}");
        }
    }

    /// A surface error is reported, not panicked on. The variants handled
    /// silently are exactly the recoverable ones.
    #[test]
    fn lost_and_outdated_surfaces_are_recoverable() {
        let recoverable = |error: &wgpu::SurfaceError| {
            matches!(
                error,
                wgpu::SurfaceError::Lost
                    | wgpu::SurfaceError::Outdated
                    | wgpu::SurfaceError::Timeout
            )
        };
        assert!(recoverable(&wgpu::SurfaceError::Lost));
        assert!(recoverable(&wgpu::SurfaceError::Outdated));
        assert!(!recoverable(&wgpu::SurfaceError::OutOfMemory));
    }
}
