//! Material texture and sampler creation.
//!
//! Creating and sampling the texture is shared; *filling* it is not. The museum
//! copies a decoded `ImageBitmap` straight from the browser, and the native host
//! uploads CPU bytes it decoded itself. Both end up in the same
//! `Rgba8Unorm` texture created here, so sampling behaves identically.

/// The format every material texture uses.
///
/// `Rgba8Unorm` rather than an sRGB variant: it is the format that is a legal
/// external-copy destination on both WebGPU and Firefox's WebGL backend, and
/// colour-space conversion happens during upload instead.
pub const MATERIAL_TEXTURE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// Creates the sampler for one recovered material.
///
/// Address mode is `Repeat` on all three axes because JSR-184's default wrap is
/// repeat, and Z1 filtering is nearest -- `linear_filtering` comes from the
/// recovered material, never from a viewer preference. Mipmapping is off: the
/// corpus ships single-level textures.
pub fn material_sampler(
    device: &wgpu::Device,
    linear_filtering: bool,
    label: &str,
) -> wgpu::Sampler {
    let filter = if linear_filtering {
        wgpu::FilterMode::Linear
    } else {
        wgpu::FilterMode::Nearest
    };
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some(label),
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        address_mode_w: wgpu::AddressMode::Repeat,
        mag_filter: filter,
        min_filter: filter,
        mipmap_filter: wgpu::FilterMode::Nearest,
        ..Default::default()
    })
}

/// Creates an empty material texture ready to receive an upload.
///
/// `RENDER_ATTACHMENT` is included because Firefox's WebGL backend needs it for
/// the external-image copy path the museum uses.
pub fn material_texture(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    label: &str,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: MATERIAL_TEXTURE_FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    })
}

/// Fills a 1x1 material texture with opaque white.
///
/// This is the untextured case. White is the identity for the shader's
/// MODULATE-style `surface * color * lit`, so an untextured material renders
/// its own diffuse colour rather than black.
pub fn write_white_pixel(queue: &wgpu::Queue, texture: &wgpu::Texture) {
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &[255, 255, 255, 255],
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4),
            rows_per_image: Some(1),
        },
        wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
    );
}

/// The swapchain format every host must configure its surface with.
///
/// Everything this workspace draws leaves the shader already display-encoded:
/// the recovered chrome is rasterized on the CPU straight from the archive's
/// bytes, and the JSR-184 shader clamps its fixed-function lighting to [0, 1]
/// and modulates 8-bit-derived texels. An `*-srgb` swapchain treats those
/// finished values as linear and encodes them a second time, which lifts
/// every mid-tone (measured mean +48/255 in
/// `stalker-gpu/tests/surface_color_space.rs`). Hosts therefore prefer a
/// non-sRGB format and fall back to the first advertised one only when the
/// adapter offers nothing else.
pub fn display_surface_format(formats: &[wgpu::TextureFormat]) -> wgpu::TextureFormat {
    formats
        .iter()
        .copied()
        .find(|format| !format.is_srgb())
        .unwrap_or(formats[0])
}

#[cfg(test)]
mod tests {
    /// The picker prefers a non-sRGB swapchain wherever one is offered, in
    /// any advertised order.
    #[test]
    fn the_surface_format_picker_avoids_srgb() {
        use wgpu::TextureFormat::{Bgra8Unorm, Bgra8UnormSrgb, Rgba8Unorm, Rgba8UnormSrgb};
        assert_eq!(
            super::display_surface_format(&[Bgra8UnormSrgb, Bgra8Unorm]),
            Bgra8Unorm
        );
        assert_eq!(
            super::display_surface_format(&[Rgba8Unorm, Rgba8UnormSrgb]),
            Rgba8Unorm
        );
        // Only when the adapter offers nothing else does an sRGB format win.
        assert_eq!(
            super::display_surface_format(&[Rgba8UnormSrgb]),
            Rgba8UnormSrgb
        );
    }

    /// The texture must stay a non-sRGB format: the decode happens on upload,
    /// and an sRGB view would apply a transfer function the source never had.
    #[test]
    fn material_textures_are_not_srgb() {
        assert_eq!(
            super::MATERIAL_TEXTURE_FORMAT,
            wgpu::TextureFormat::Rgba8Unorm
        );
        assert!(!super::MATERIAL_TEXTURE_FORMAT.is_srgb());
    }
}
