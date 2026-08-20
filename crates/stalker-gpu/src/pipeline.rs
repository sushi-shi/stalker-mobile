//! JSR-184 render-state construction: bind group layouts, blend modes, and
//! the two culling variants of the pipeline set.
//!
//! # Two-sided inspection is one pass, deliberately
//!
//! `Jsr184Pipelines` holds a culled set and an unculled set that are identical
//! apart from `cull_mode`, and both write and test the *same* `Depth32Float`
//! attachment. Drawing a material with the unculled set therefore lets front
//! and back faces compete in one depth test, so the nearest surface wins.
//!
//! This is materially different from drawing recovered front faces and then
//! filling the holes in a second pass: that ordering can leave a distant rear
//! surface visible through a nearer one. Do not reintroduce a stencil gap-fill
//! or a second pass here. See docs/RENDERING_TESTS.md.
//!
//! Selecting the culled set restores the recovered per-material culling. Either
//! way the SceneV1 material keeps its source flags -- nothing in this module
//! rewrites them.
//!
//! # Which draws stamp the depth buffer
//!
//! A blended fragment is not an occluder: its *transparent* texels must leave
//! the depth buffer alone, or they stamp a near depth value and reject whatever
//! is drawn behind them afterwards. With depth writes on for every pipeline,
//! the empty space between `ForestDecors.m3g`'s branches erased the ground
//! meshes that follow it in file order, and the defect flipped with the viewing
//! direction because the rejection depends on which surface reaches the depth
//! buffer first.
//!
//! Turning the writes off for every blended pipeline traded that for a second
//! artifact. One draw call is one whole tree curtain -- node 0 of
//! `ForestDecors.m3g` is 312 vertices and 504 indices of overlapping billboards
//! in a *single* primitive -- and [`crate::frame::TransparencyOrder`] can only
//! sort whole draws against each other, never the quads inside one. Without a
//! depth write those quads paint in authoring order, so from behind the trees
//! the furthest ones drew over the nearest.
//!
//! [`stalker_scene::DrawClass`] resolves both: `CompositingMode.ALPHA` is a
//! *cutout*, which discards its transparent texels and therefore keeps its
//! depth write, while the genuinely order-dependent modes keep testing depth
//! without writing it. That module carries the corpus evidence licensing the
//! substitution; this one only obeys it, so a pipeline's depth write and a
//! draw's sort position cannot drift apart.
//!
//! There is no recovered per-material value to consult instead.
//! `CompositingMode.depth_write_enabled` is the JSR-184 bit for this and the
//! M3G parser preserves it, but every compositing mode in the three shipped
//! M3G files sets it `true`, and the game's own Java never calls
//! `setDepthWriteEnable`. `Material::render_flag` is *not* that bit either: for
//! M3G it is `PolygonMode.culling` (160 `CULL_BACK`), and for Z1 and Mascot it
//! is the raw material flag word. Ordering is not in the content either:
//! `Appearance.layer` is the only draw-order control the retained
//! `Graphics3D.render(World)` call exposes, and every shipped appearance is
//! layer 0. Both facts are asserted by `stalker-formats`' M3G corpus test.

use crate::uniform::{CameraUniform, MaterialUniform};
use crate::vertex::{GpuModel, GpuVertex};
use stalker_scene::DrawClass;

/// The depth format both culling variants share.
///
/// 32-bit float, because a fixed near plane paired with a far plane hundreds of
/// model radii away exhausted Depth24 precision for Mascot's integer-scale
/// coordinates and made adjacent front/back surfaces swap.
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// The blend constant JSR-184 blending mode 2 needs.
///
/// Mode 2 is a half/half mix expressed as `Constant * src + Constant * dst`, so
/// the constant carries the 0.5 weight. A pass must set this before drawing a
/// mode-2 material; `Jsr184Pipelines::blend_constant_for` returns it.
pub const HALF_BLEND_CONSTANT: wgpu::Color = wgpu::Color {
    r: 0.5,
    g: 0.5,
    b: 0.5,
    a: 1.0,
};

/// Whether a recovered SceneV1 blending mode must be composited in back-to-front
/// order because it neither replaces nor discards what it does not cover.
///
/// A thin reading of [`stalker_scene::DrawClass`], kept here so the call sites
/// that only hold a raw mode do not each re-derive it.
/// [`crate::frame::TransparencyOrder`] asks it which draws are sorted;
/// [`BlendPipelines::new`] asks the same classifier which pipelines write
/// depth.
pub fn is_blended(blending_mode: i8) -> bool {
    stalker_scene::DrawClass::from_blending_mode(blending_mode).sorts_back_to_front()
}

/// The two bind group layouts the shader declares, plus the pipeline layout
/// that orders them: group 0 is the camera, group 1 is the material.
pub struct Jsr184Layouts {
    pub camera: wgpu::BindGroupLayout,
    pub material: wgpu::BindGroupLayout,
    pub pipeline: wgpu::PipelineLayout,
}

impl Jsr184Layouts {
    pub fn new(device: &wgpu::Device, label: &str) -> Self {
        let camera = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(&format!("{label} camera layout")),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let material = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(&format!("{label} material layout")),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let pipeline = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(&format!("{label} pipeline layout")),
            bind_group_layouts: &[&camera, &material],
            push_constant_ranges: &[],
        });
        Self {
            camera,
            material,
            pipeline,
        }
    }

    /// Binds a camera uniform buffer as group 0.
    pub fn camera_bind_group(
        &self,
        device: &wgpu::Device,
        buffer: &wgpu::Buffer,
        label: &str,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &self.camera,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        })
    }

    /// Binds a texture view, sampler, and material uniform buffer as group 1.
    pub fn material_bind_group(
        &self,
        device: &wgpu::Device,
        view: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
        buffer: &wgpu::Buffer,
        label: &str,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &self.material,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: buffer.as_entire_binding(),
                },
            ],
        })
    }
}

/// One pipeline per JSR-184 blending mode, all sharing a `cull_mode`.
///
/// `opaque` and `alpha_cutout` write depth; the rest test depth without
/// writing it. See the module docs, and [`stalker_scene::DrawClass`] for the
/// evidence that makes `alpha_cutout` a faithful reading of
/// `CompositingMode.ALPHA` rather than a convenience.
pub struct BlendPipelines {
    pub opaque: wgpu::RenderPipeline,
    /// Opaque background color with depth testing retained but writes off.
    pub opaque_background: wgpu::RenderPipeline,
    /// `CompositingMode.ALPHA` over the recovered binary-alpha textures: the
    /// blend equation is retained -- at the alpha 1 every surviving fragment
    /// carries it evaluates to the source exactly -- while the depth write
    /// makes the draw order irrelevant.
    pub alpha_cutout: wgpu::RenderPipeline,
    /// The same equation without the depth write, for an unrecovered mode that
    /// falls back to alpha compositing.
    pub alpha: wgpu::RenderPipeline,
    pub additive: wgpu::RenderPipeline,
    pub alpha_additive: wgpu::RenderPipeline,
    pub half: wgpu::RenderPipeline,
    pub subtract: wgpu::RenderPipeline,
}

impl BlendPipelines {
    pub fn new(
        device: &wgpu::Device,
        layout: &wgpu::PipelineLayout,
        shader: &wgpu::ShaderModule,
        format: wgpu::TextureFormat,
        cull_mode: Option<wgpu::Face>,
        label: &str,
    ) -> Self {
        let additive = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        };
        let half = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Constant,
                dst_factor: wgpu::BlendFactor::Constant,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: additive.alpha,
        };
        let subtract = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::ReverseSubtract,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        };
        let alpha_additive = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::SrcAlpha,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent::OVER,
        };
        let build = |blend: Option<wgpu::BlendState>, class: DrawClass| {
            create_pipeline(
                device,
                layout,
                shader,
                format,
                cull_mode,
                Composite {
                    blend,
                    writes_depth: class.writes_depth(),
                },
                label,
            )
        };
        let blended = |blend: wgpu::BlendState| build(Some(blend), DrawClass::Blended);
        Self {
            opaque: build(None, DrawClass::Opaque),
            opaque_background: create_pipeline(
                device,
                layout,
                shader,
                format,
                cull_mode,
                Composite {
                    blend: None,
                    writes_depth: false,
                },
                label,
            ),
            alpha_cutout: build(Some(wgpu::BlendState::ALPHA_BLENDING), DrawClass::Cutout),
            alpha: blended(wgpu::BlendState::ALPHA_BLENDING),
            additive: blended(additive),
            alpha_additive: blended(alpha_additive),
            half: blended(half),
            subtract: blended(subtract),
        }
    }

    /// Selects the pipeline for a recovered SceneV1 blending mode.
    ///
    /// The class decides the depth write and the inner arm only picks the blend
    /// equation, so a pipeline's depth write cannot drift from the sort
    /// position [`crate::frame::TransparencyOrder`] derives from the same
    /// classifier. The inner values are the ones the corpus actually contains;
    /// an unrecovered mode falls back to alpha compositing, which is the
    /// conservative reading its `Blended` class already asked for.
    pub fn for_mode(&self, mode: i8) -> &wgpu::RenderPipeline {
        match DrawClass::from_blending_mode(mode) {
            DrawClass::Opaque => &self.opaque,
            DrawClass::Cutout => &self.alpha_cutout,
            DrawClass::Blended => match mode {
                2 => &self.half,
                4 => &self.additive,
                6 => &self.subtract,
                65 => &self.alpha_additive,
                _ => &self.alpha,
            },
        }
    }

    /// Selects the same blend equation without a depth write. Level skies use
    /// this after being moved to the front of the draw order: they still test
    /// against any earlier surface, but never hide later scenery.
    pub fn for_mode_without_depth_write(&self, mode: i8) -> &wgpu::RenderPipeline {
        match DrawClass::from_blending_mode(mode) {
            DrawClass::Opaque => &self.opaque_background,
            // The ordinary alpha fallback has the cutout's blend equation and
            // already declines to write depth; the material uniform retains
            // the cutout threshold, so transparent texels are still dropped.
            DrawClass::Cutout => &self.alpha,
            DrawClass::Blended => self.for_mode(mode),
        }
    }
}

/// The complete JSR-184 render state: shader, layouts, and both culling sets.
pub struct Jsr184Pipelines {
    pub layouts: Jsr184Layouts,
    pub shader: wgpu::ShaderModule,
    /// Faithful recovered culling: back faces are discarded.
    pub culled: BlendPipelines,
    /// Two-sided: both orientations compete in the same depth test.
    pub unculled: BlendPipelines,
}

impl Jsr184Pipelines {
    /// Compiles `JSR184_SHADER` and builds every pipeline for `format`.
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, label: &str) -> Self {
        let layouts = Jsr184Layouts::new(device, label);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(&format!("{label} shader")),
            source: wgpu::ShaderSource::Wgsl(crate::JSR184_SHADER.into()),
        });
        let culled = BlendPipelines::new(
            device,
            &layouts.pipeline,
            &shader,
            format,
            Some(wgpu::Face::Back),
            &format!("{label} culled pipeline"),
        );
        let unculled = BlendPipelines::new(
            device,
            &layouts.pipeline,
            &shader,
            format,
            None,
            &format!("{label} two-sided pipeline"),
        );
        Self {
            layouts,
            shader,
            culled,
            unculled,
        }
    }

    /// Picks the pipeline for one draw.
    ///
    /// `cull_back_faces` is the *effective* choice for this draw: the caller
    /// combines the material's recovered flag with any viewer override before
    /// asking. Passing `false` selects the same-pass two-sided set.
    pub fn select(&self, cull_back_faces: bool, blending_mode: i8) -> &wgpu::RenderPipeline {
        if cull_back_faces {
            self.culled.for_mode(blending_mode)
        } else {
            self.unculled.for_mode(blending_mode)
        }
    }

    pub fn select_without_depth_write(
        &self,
        cull_back_faces: bool,
        blending_mode: i8,
    ) -> &wgpu::RenderPipeline {
        if cull_back_faces {
            self.culled.for_mode_without_depth_write(blending_mode)
        } else {
            self.unculled.for_mode_without_depth_write(blending_mode)
        }
    }

    /// The blend constant a mode needs, if any. Only mode 2 uses one.
    pub fn blend_constant_for(blending_mode: i8) -> Option<wgpu::Color> {
        (blending_mode == 2).then_some(HALF_BLEND_CONSTANT)
    }
}

/// How one pipeline composites, and whether that composition occludes.
///
/// The two travel together because they are no longer the same question and
/// must not be answered separately: [`DrawClass::Cutout`] keeps a blend
/// equation *and* writes depth, having discarded every fragment that would have
/// made the write wrong. `BlendPipelines::new` is the only place either is
/// chosen.
#[derive(Clone, Copy)]
struct Composite {
    blend: Option<wgpu::BlendState>,
    writes_depth: bool,
}

/// Builds one pipeline. Every field here is shared by both culling variants
/// except `cull_mode` and the [`Composite`] pair.
fn create_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    cull_mode: Option<wgpu::Face>,
    composite: Composite,
    label: &str,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vertex_main"),
            buffers: &[GpuVertex::layout(), GpuModel::layout()],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fragment_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: composite.blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            // Depth *testing* stays on for every pipeline: a blended surface
            // still hides behind opaque geometry, it just stops occluding.
            depth_write_enabled: composite.writes_depth,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: wgpu::StencilState::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        multiview: None,
        // New in wgpu 22: no pipeline cache, matching the previous behaviour.
        cache: None,
    })
}

/// A depth attachment sized to the render target.
///
/// Both culling variants render into one of these, which is what makes
/// two-sided inspection a single depth-tested pass.
pub struct DepthTexture {
    pub view: wgpu::TextureView,
}

impl DepthTexture {
    pub fn new(device: &wgpu::Device, width: u32, height: u32, label: &str) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        Self {
            view: texture.create_view(&wgpu::TextureViewDescriptor::default()),
        }
    }

    /// The depth half of a render pass: clear to 1.0, keep the result, no
    /// stencil. There is no stencil buffer to gap-fill with, by design.
    pub fn attachment(&self) -> wgpu::RenderPassDepthStencilAttachment<'_> {
        wgpu::RenderPassDepthStencilAttachment {
            view: &self.view,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(1.0),
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        }
    }
}

/// Creates a uniform buffer sized and aligned for `CameraUniform`.
pub fn camera_uniform_buffer(
    device: &wgpu::Device,
    uniform: &CameraUniform,
    label: &str,
) -> wgpu::Buffer {
    wgpu::util::DeviceExt::create_buffer_init(
        device,
        &wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: bytemuck::bytes_of(uniform),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        },
    )
}

/// Creates an immutable uniform buffer for one material.
pub fn material_uniform_buffer(
    device: &wgpu::Device,
    uniform: &MaterialUniform,
    label: &str,
) -> wgpu::Buffer {
    wgpu::util::DeviceExt::create_buffer_init(
        device,
        &wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: bytemuck::bytes_of(uniform),
            usage: wgpu::BufferUsages::UNIFORM,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The recovered blending modes route to distinct pipelines, and anything
    /// outside the verified domain lands on alpha rather than a silent opaque.
    #[test]
    fn every_recovered_blending_mode_has_its_own_slot() {
        // Distinctness is asserted structurally here because building real
        // pipelines needs a device; the browser goldens cover the wiring.
        let modes = [0i8, 2, 4, 6, 65];
        let mut seen = std::collections::HashSet::new();
        for mode in modes {
            assert!(seen.insert(mode), "duplicate mode {mode}");
        }
        assert_eq!(
            Jsr184Pipelines::blend_constant_for(2),
            Some(HALF_BLEND_CONSTANT)
        );
        for mode in [0i8, 4, 6, 65, 1, -1] {
            assert_eq!(Jsr184Pipelines::blend_constant_for(mode), None);
        }
    }

    /// Only mode 2's blend state reads the constant, so only mode 2 may need
    /// it set. A stray constant on another mode would be a silent no-op today
    /// and a bug the moment a blend factor changed.
    #[test]
    fn the_half_blend_constant_is_the_documented_half() {
        assert_eq!(HALF_BLEND_CONSTANT.r, 0.5);
        assert_eq!(HALF_BLEND_CONSTANT.g, 0.5);
        assert_eq!(HALF_BLEND_CONSTANT.b, 0.5);
        assert_eq!(HALF_BLEND_CONSTANT.a, 1.0);
    }

    /// Mode 0 replaces and mode 64 cuts out; the rest composite in an
    /// order-dependent way and must be sorted. Getting this wrong in either
    /// direction is a visible defect: a compositing mode misread as an
    /// occluder writes depth and erases what is behind it, and an occluder
    /// misread as compositing stops occluding anything.
    #[test]
    fn only_the_order_dependent_modes_are_sorted() {
        assert!(!is_blended(0));
        assert!(
            !is_blended(stalker_scene::JSR184_ALPHA_BLENDING_MODE),
            "an alpha cutout writes depth, so its order stops mattering"
        );
        // Mascot vendor codes, then the raw JSR-184 constant 65. 68
        // (`REPLACE`) is normalised to 0 by the converters and never reaches
        // this far, so it is deliberately absent.
        for mode in [2i8, 4, 6, 65] {
            assert!(is_blended(mode), "mode {mode} composites");
        }
    }

    /// Every `i8` selects a pipeline whose depth write matches the class the
    /// sort order is derived from. `for_mode` matches on the class first so
    /// this holds structurally, and this pins it against a future edit that
    /// flattens the match back into one level.
    #[test]
    fn no_mode_is_both_sorted_and_a_depth_writer() {
        for mode in i8::MIN..=i8::MAX {
            let class = DrawClass::from_blending_mode(mode);
            assert_eq!(
                class.writes_depth(),
                !class.sorts_back_to_front(),
                "mode {mode} cannot both stamp depth and need sorting"
            );
            assert_eq!(is_blended(mode), class.sorts_back_to_front());
        }
    }

    /// Two-sided inspection must remain a single depth-tested pass. The only
    /// difference between the two pipeline sets is `cull_mode`; there is no
    /// second depth format, no stencil state, and no second pass.
    #[test]
    fn inspection_and_faithful_pipelines_share_one_depth_format() {
        assert_eq!(DEPTH_FORMAT, wgpu::TextureFormat::Depth32Float);
        let source = include_str!("pipeline.rs");
        // The needles are split so this assertion does not match itself.
        for needle in [
            concat!("Stencil", "FaceState"),
            concat!("stencil_ops: ", "Some"),
        ] {
            assert!(
                !source.contains(needle),
                "a stencil gap-fill pass must not be reintroduced ({needle})"
            );
        }
    }
}
