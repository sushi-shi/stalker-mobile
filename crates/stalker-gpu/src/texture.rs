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

/// Groups material slots that sample the *same* decoded image, so each
/// distinct texture is uploaded to the GPU exactly once.
///
/// A material slot is per *placement*, not per model: `compose` clones one
/// source material -- and its decoded image handle -- once for every instance
/// of that model in the level, and once again for every section. A level that
/// places one tree ninety times therefore arrives here as ninety slots holding
/// ninety clones of one handle, and uploading each of them multiplies texture
/// memory by the placement count for a pixel-for-pixel identical result.
///
/// Identity is the **handle**, never a name. Both producers already cache
/// decodes -- the browser keys its `ImageBitmap` cache by asset URL, which is
/// the content SHA-256, and the native host keys its `Rc<RgbaImage>` cache by
/// archive name -- so one handle means one payload by construction. A name
/// would not: two builds ship different bytes under `texobj2.png`, and several
/// builds are resident at once. Aliased payloads reached through two different
/// handles simply stay separate, which costs memory rather than correctness.
///
/// Returns the group of every slot, and the representative slot of every
/// group in first-use order, so the caller uploads `representatives` and binds
/// `slots`.
pub fn distinct_texture_groups<T>(
    images: &[T],
    same: impl Fn(&T, &T) -> bool,
) -> (Vec<usize>, Vec<usize>) {
    let mut slots = Vec::with_capacity(images.len());
    let mut representatives: Vec<usize> = Vec::new();
    for (index, image) in images.iter().enumerate() {
        let existing = representatives
            .iter()
            .position(|&representative| same(&images[representative], image));
        slots.push(match existing {
            Some(group) => group,
            None => {
                representatives.push(index);
                representatives.len() - 1
            }
        });
    }
    (slots, representatives)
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

    /// Slots holding one handle collapse to one upload, and the slot map still
    /// names the right image for every slot.
    #[test]
    fn repeated_handles_collapse_to_one_upload() {
        use std::rc::Rc;
        let grass = Rc::new("grass");
        let road = Rc::new("road");
        // The shape a placed level produces: one model placed three times,
        // another twice, interleaved by section order.
        let images = vec![
            Some(Rc::clone(&grass)),
            Some(Rc::clone(&road)),
            Some(Rc::clone(&grass)),
            None,
            Some(Rc::clone(&road)),
            Some(Rc::clone(&grass)),
            None,
        ];
        let (slots, representatives) = super::distinct_texture_groups(&images, same_handle);
        assert_eq!(slots, vec![0, 1, 0, 2, 1, 0, 2]);
        assert_eq!(representatives, vec![0, 1, 3]);
        // Every slot must resolve to a handle equal to its own, or the map
        // would be binding one model's texture to another's material.
        for (slot, image) in slots.iter().zip(&images) {
            assert!(same_handle(&images[representatives[*slot]], image));
        }
    }

    /// Equal *contents* behind two handles are deliberately not merged: the
    /// rule is handle identity, and this pins that it is not quietly value
    /// equality, which would be unimplementable on a browser `ImageBitmap`.
    #[test]
    fn equal_contents_behind_two_handles_stay_separate() {
        use std::rc::Rc;
        let first = Rc::new("grass");
        let second = Rc::new("grass");
        assert_eq!(first, second, "the two handles hold equal contents");
        let images = vec![Some(first), Some(second)];
        let (slots, representatives) = super::distinct_texture_groups(&images, same_handle);
        assert_eq!(slots, vec![0, 1]);
        assert_eq!(representatives, vec![0, 1]);
    }

    /// A scene whose slots are all distinct must not be collapsed at all, so a
    /// green run above cannot be the grouper merging everything.
    #[test]
    fn distinct_handles_are_never_merged() {
        use std::rc::Rc;
        let images: Vec<Option<Rc<usize>>> = (0..8).map(|index| Some(Rc::new(index))).collect();
        let (slots, representatives) = super::distinct_texture_groups(&images, same_handle);
        assert_eq!(slots, (0..8).collect::<Vec<_>>());
        assert_eq!(representatives, (0..8).collect::<Vec<_>>());
    }

    /// Untextured slots share the one white pixel rather than each allocating
    /// their own.
    #[test]
    fn untextured_slots_share_one_group() {
        let images: Vec<Option<std::rc::Rc<u8>>> = vec![None, None, None];
        let (slots, representatives) = super::distinct_texture_groups(&images, same_handle);
        assert_eq!(slots, vec![0, 0, 0]);
        assert_eq!(representatives, vec![0]);
    }

    fn same_handle<T>(left: &Option<std::rc::Rc<T>>, right: &Option<std::rc::Rc<T>>) -> bool {
        match (left, right) {
            (None, None) => true,
            (Some(left), Some(right)) => std::rc::Rc::ptr_eq(left, right),
            _ => false,
        }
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
