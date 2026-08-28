//! The same recovered scene through the CPU reference renderer **and** the GPU
//! shader, compared pixel by pixel.
//!
//! # The seam this closes
//!
//! The museum shows two kinds of pixels. Encyclopedia previews and exhibit
//! thumbnails are rasterised by [`stalker_render`]; the live interactive view
//! is rasterised by `stalker-gpu` through `jsr184.wgsl`. Until this file
//! existed nothing rendered one scene through both and compared the results,
//! and every rendering divergence a human found by eye lay on exactly that
//! seam -- the sRGB double-encode, the alpha-blend depth policy, the Mascot
//! lighting brightness, the untextured characters. Each was visible in one path
//! before the other.
//!
//! The two implementations stay separate on purpose. One is WGSL running on a
//! device; the other is a deterministic CPU rasteriser that must produce a PNG
//! with no adapter present. They cannot share code, so what holds them together
//! is this comparison -- the same argument `differential_raster.rs` makes for
//! the two *software* rasterisers, one level up.
//!
//! # The tolerance, and why it is this one
//!
//! Two numbers, both of them pixel counts the comparison actually returns.
//!
//! 1. **`unmatched` must stay under [`unmatched_budget`]** -- 0.2% of the
//!    frame, 153 pixels at 320x240. A pixel is *matched* when it equals some
//!    pixel of the other image's 3x3 neighbourhood at the same place, within
//!    [`CHANNEL_TOLERANCE`] on every channel, in **both** directions.
//! 2. **The drawn-pixel counts must agree to within
//!    [`MAX_SILHOUETTE_DELTA`]**, and each must clear the case's recorded
//!    floor. Without this a gate whose two frames are both blank passes.
//!
//! Why a neighbourhood rather than an exact compare: the two rasterisers
//! legitimately own boundary fragments differently, and only there.
//! `CoverageRules::REFERENCE` admits fragments up to `1e-5` of a barycentric
//! weight *outside* an edge -- the seam bias documented in
//! docs/RENDERING_TESTS.md as load-bearing -- while the GPU applies the
//! hardware top-left fill rule with no bias. That can move a silhouette by one
//! pixel. It cannot change a colour: a brightness shift moves the whole
//! neighbourhood with it, so nothing about this rule absorbs one.
//!
//! Why [`CHANNEL_TOLERANCE`] is 2: both paths quantise f32 to u8 independently
//! (`(x * 255 + 0.5).floor()` here, round-to-nearest UNORM there), and evaluate
//! interpolation, sampling and blending in a different order and precision.
//! One 8-bit step is expected from the quantiser alone and a second from the
//! arithmetic. Measured across the whole case set, the largest per-channel
//! delta away from a silhouette is 1.
//!
//! And it is nowhere near loose enough to hide the defects it exists for. An
//! sRGB double-encode -- the live view's own past defect, measured at mean
//! +48/255 in `stalker-gpu/tests/surface_color_space.rs`, 128 stored as 186 --
//! leaves *no* neighbour within two steps, so it fails at essentially the whole
//! drawn frame against a 0.2% budget.
//! `the_comparison_fails_on_a_second_srgb_encode_and_tolerates_a_pixel_of_seam`
//! measures both halves of that claim with no adapter needed, so the budget can
//! never quietly become a number that means nothing.
//!
//! The clean measured maximum is 60 unmatched pixels (0.078%,
//! `forest-decors-m3g` in faithful mode), so the budget carries about 2.6x
//! headroom -- enough for another adapter's interpolation, far too little for a
//! shading change.
//!
//! # The scenes, and what each one is here to discriminate
//!
//! Picked for discrimination rather than coverage: see [`EXHIBITS`] and
//! [`LEVELS`], where every entry states its own job. Both lineages are present
//! (M3G and Mascot, plus the custom Z1 family), single-model exhibits are
//! rendered in **both** faithful and two-sided inspection mode, and two whole
//! levels are rendered in level scope with their partitions, their per-room
//! lights and the one-resident-sky rule.
//!
//! # Where it runs, and what it does not cover
//!
//! Natively, in `cargo test`, against whatever real adapter the machine
//! advertises. It **skips** when there is no adapter at all, which is a hole: a
//! machine without a GPU passes this file without rendering anything. The skip
//! prints in capitals for that reason.
//!
//! It does not cover the browser. `stalker-web` compiles the same crate to
//! WebGPU/WebGL2 and a driver can lower the same WGSL differently; that is what
//! `web/tests/browser/firefox-goldens.mjs` and the Playwright WebGPU suite are
//! for. It does not cover live game state -- placed live primitives are left
//! unposed on both sides -- nor the overlay/chrome pass, nor audio. And a
//! defect present in *both* renderers is invisible here by construction; the
//! checked CPU baselines and the browser goldens are the layers that catch
//! that.
//!
//! One named gap inside its own subject, measured rather than assumed:
//! **the back-to-front sort is not discriminated by this scene set.** Deleting
//! it from the reference renderer entirely leaves every case green. That is a
//! consequence of the cutout reclassification -- `ALPHA` foliage now resolves
//! per pixel in the depth buffer and joins the unsorted head, so only genuinely
//! order-dependent modes reach the tail, and no scene here has two of those
//! overlapping. `stalker-gpu`'s own ordering unit tests hold the rule instead.
//! A scene with two interpenetrating additive surfaces would close this, and
//! none has been found in the corpus yet.

use stalker_gpu::{
    CameraView, DepthTexture, LevelSceneRenderer, RenderScope, RgbaImage, SceneFrameParams,
};
use stalker_render::{
    camera_pose, load_catalog_level_scene, load_catalog_scene, render_level, LevelFrame,
    SnapshotOptions, Texture,
};
use stalker_scene::compose::{
    assemble_level_scene, AssembledLevelScene, LevelModelAsset, LevelPartitions,
    LevelPlacementInstance, LevelPlacementManifest, LevelPlacementResource, LevelPlacementSection,
};
use stalker_scene::{LevelRuntimeProfile, Scene, ScreenAxes};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

/// Non-sRGB, exactly as every native surface and headless target in this
/// workspace is. Rendering the differential into an `*-srgb` target would
/// re-encode the shader's already display-encoded output, which is the first
/// defect this gate was injected with.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// The per-channel slack a matched pixel may carry. See the module docs.
const CHANNEL_TOLERANCE: u8 = 2;

/// How far the two silhouettes may differ in drawn-pixel count. The measured
/// maximum across the whole case set is 1, from a single boundary fragment.
const MAX_SILHOUETTE_DELTA: usize = 4;

/// The reference renderer's clear colour, which is also what
/// `stalker_gpu::level_background_color(None)` quantises to. Both frames are
/// therefore cleared to the same bytes, and a pixel of this colour counts as
/// "not drawn" in either.
const BACKGROUND: [u8; 4] = [2, 3, 2, 255];

/// The unmatched-pixel ceiling for a frame of `total_pixels`: 0.2%.
///
/// Expressed against the same quantity [`unmatched`] returns -- a count of
/// pixels -- because a budget compared against something that is not a pixel
/// count has meant nothing in this repository before.
fn unmatched_budget(total_pixels: usize) -> usize {
    total_pixels / 500
}

fn database() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_reference/resources.sqlite3")
}

/// One single-model exhibit, and the reason it is in the set.
struct Exhibit {
    label: &'static str,
    model_sha256: &'static str,
    archive: &'static str,
    /// What this case would notice that the others would not.
    #[allow(dead_code)]
    discriminates: &'static str,
    /// Fewest drawn pixels either renderer may produce, in either mode.
    /// Recorded from a measured run and rounded down; a case that stops drawing
    /// must fail rather than agree about an empty frame.
    minimum_drawn: usize,
}

const EXHIBITS: &[Exhibit] = &[
    Exhibit {
        label: "industry-z1",
        // IndustryBuild2_00.z1, three distinct external textures.
        model_sha256: "7ce450c1579113705a458658309757e33550536baeea2a598fc4f3fb3cb96de4",
        archive: "nokia-6630_en.jar",
        discriminates: "multi-texture binding and nearest sampling on lit, curved geometry -- \
                        the case that exposed the reference renderer re-normalising the \
                        interpolated normal, worth up to 25/255",
        minimum_drawn: 10_000,
    },
    Exhibit {
        label: "green-acid-z1",
        // GreenAcid1_00.z1, a blended material over its own background.
        model_sha256: "f7fd1669aa982b7df07cb49e69dfc08ede014edd1d2ef8b83f914b33aaad0dda",
        archive: "nokia-6630_en.jar",
        discriminates: "a recovered blend equation: the blend table here and the wgpu BlendState \
                        there must agree on the same code",
        minimum_drawn: 6_000,
    },
    Exhibit {
        label: "barrel-z1",
        // Barrel1_00.z1: Z1 flag 1, so CULL_NONE plus two-sided lighting.
        model_sha256: "e5298305bf96301e845b64f63f626acced3f3d546e600215f983ddef950f81d4",
        archive: "nokia-6630_en.jar",
        discriminates: "CULL_NONE with two-sided lighting -- the screen-area facing test here \
                        against @builtin(front_facing) there, including the normal flip",
        minimum_drawn: 18_000,
    },
    Exhibit {
        label: "forest-decors-m3g",
        // ForestDecors.m3g: mode-64 tree billboards at alpha threshold zero,
        // interleaved ahead of two opaque ground meshes in file order.
        model_sha256: "69e03807ddb703512aa188a12ec2aadadcb9e577b6cbdfac4cd23f9937c1a901",
        archive: "nokia-6630_en.jar",
        discriminates: "the alpha-blend depth policy and the back-to-front sort, on the corpus \
                        mesh that produced the defect: blended geometry must test depth without \
                        writing it, and must be drawn after the opaque head",
        minimum_drawn: 6_000,
    },
    Exhibit {
        label: "pers-m3g",
        // pers.m3g: skinned M3G character.
        model_sha256: "642315ad490375c0db7cce99069e75b66cc2b016185296eed14f15cac3940c06",
        archive: "nokia-6630_en.jar",
        discriminates: "M3G skinning: the deformed vertex stream must be identical, and it is \
                        evaluated on the CPU on both sides rather than in a vertex program",
        minimum_drawn: 2_000,
    },
    Exhibit {
        label: "lamp3-mascot",
        model_sha256: "d81060af7522cfcfa60a9091e0337d8b1c8493b1b75383f7b39806c905f55feb",
        archive: "sony-ericsson-k500_en.jar",
        discriminates: "the Mascot lineage at its simplest: Z-up presentation rotation, reversed \
                        winding, and the colour-keyed atlas -- a checked encyclopedia canary",
        minimum_drawn: 4_000,
    },
    Exhibit {
        label: "woodreel1-mascot",
        model_sha256: "1175ae798b6fe8de2c96bce1e2f348ff20491d9930f6c140bebf0c9dc00be854",
        archive: "sony-ericsson-k750_en.jar",
        discriminates: "Mascot axis, UV and depth on a dense closed shell, from a second build's \
                        payload of the same model name",
        minimum_drawn: 17_000,
    },
    Exhibit {
        label: "fire1-mascot",
        model_sha256: "e29d46ba73e76f0856cb81304beba599296f35b13319da498ee7b1d0ee7a319c",
        archive: "sony-ericsson-k500_en.jar",
        discriminates: "a Mascot alpha-tested cutout against the t3 colour key: the half-UNORM \
                        cutoff tolerance must be the same on both sides or this model stipples",
        minimum_drawn: 16_000,
    },
    Exhibit {
        label: "pers-killer-mascot",
        model_sha256: "4894ffd0292f6931070413692a6e54b58e6d2539fb8796ccb05311700056772b",
        archive: "sony-ericsson-k500_en.jar",
        discriminates: "Mascot skinning driven by a recovered MTRA action table, and the \
                        handedness canary that must show a face from the front",
        minimum_drawn: 3_000,
    },
    Exhibit {
        label: "industry-buildb1-mascot",
        model_sha256: "d598de3eda2f0c2536e0be4968e70c21a14117b5e726201306fab82ec31a79db",
        archive: "sony-ericsson-k500_en.jar",
        discriminates: "an open Mascot shell whose interior is only reachable in inspection mode, \
                        so the two culling pipelines are exercised against the same depth buffer",
        minimum_drawn: 1_000,
    },
];

/// One whole level in level scope, and the reason it is in the set.
struct Level {
    label: &'static str,
    archive: &'static str,
    level: &'static str,
    profile: LevelRuntimeProfile,
    #[allow(dead_code)]
    discriminates: &'static str,
    minimum_drawn: usize,
}

const LEVELS: &[Level] = &[
    Level {
        label: "l0-mascot-level",
        archive: "sony-ericsson-k500_en.jar",
        level: "l0",
        profile: LevelRuntimeProfile::Mascot,
        discriminates: "whole-level Mascot scope: every room resident at once, camera-aligned \
                        sprites placed on the screen plane, sprite-sheet UVs walked by the same \
                        clock, and the one-resident-sky rule resolved from the same eye",
        minimum_drawn: 2_000,
    },
    Level {
        label: "l3-m3g-level",
        archive: "nokia-n70_ru.jar",
        level: "l3",
        profile: LevelRuntimeProfile::M3g,
        discriminates: "the placed-light case: l3 section 0 places two Lights.m3g omnis on top of \
                        its header ambient, so this is the scene where recovered JSR-184 lighting \
                        -- attenuation, per-room light ranges, and the clamp before texture \
                        modulation -- has to agree",
        minimum_drawn: 3_000,
    },
];

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
}

impl Gpu {
    fn new() -> Option<Self> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))
        .ok()?;
        eprintln!("differential adapter: {:?}", adapter.get_info());
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("cpu/gpu differential"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: wgpu::MemoryHints::default(),
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            trace: wgpu::Trace::Off,
        }))
        .ok()?;
        Some(Self { device, queue })
    }

    /// Renders through the production `LevelSceneRenderer` with the reference
    /// renderer's own camera, so the only thing under comparison is the
    /// rasterisation and shading.
    fn render(
        &self,
        scene: &Scene,
        textures: &[Option<Texture>],
        options: SnapshotOptions,
        level: Option<(&LevelPartitions, &[bool])>,
    ) -> Vec<u8> {
        // The same decoded bytes the CPU renderer samples, uploaded rather than
        // decoded a second time: a second decode is exactly where the Mascot
        // colour key hid once already.
        let images = textures
            .iter()
            .map(|texture| {
                texture.as_ref().map(|texture| {
                    RgbaImage::new(texture.width(), texture.height(), texture.rgba().to_vec())
                        .expect("decoded texture")
                })
            })
            .collect::<Vec<_>>();
        let image_refs = images.iter().map(Option::as_ref).collect::<Vec<_>>();
        let mut renderer = LevelSceneRenderer::new(
            &self.device,
            &self.queue,
            FORMAT,
            scene.clone(),
            Vec::new(),
            level.map(|(_, sky)| sky.to_vec()).unwrap_or_default(),
            level.map(|(partitions, _)| partitions.clone()),
            &image_refs,
            "differential",
        )
        .expect("renderer");
        if level.is_some() {
            renderer
                .set_render_scope(RenderScope::Level)
                .expect("level scope");
        }
        let pose = camera_pose(scene, options);
        let frame = SceneFrameParams {
            view: CameraView {
                view_projection: pose.view_projection,
                eye_position: pose.position,
                up: pose.up,
            },
            screen_axes: ScreenAxes::from_view(pose.target - pose.position, pose.up),
            show_back_faces: options.show_back_faces,
            // No active room: level scope draws every resident section and
            // clears to the same museum background the reference renderer uses.
            active_section: None,
            animation_time_ms: options.animation_time_ms,
        };
        renderer.prepare(&self.queue, &frame);
        let (width, height) = (options.width, options.height);
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("differential color"),
            size: wgpu::Extent3d {
                width,
                height,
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
        let depth = DepthTexture::new(&self.device, width, height, "differential depth");
        let bytes_per_row = (width * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("differential readback"),
            size: u64::from(bytes_per_row) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("differential encoder"),
            });
        renderer.encode(&mut encoder, &view, &depth, &frame);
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
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));
        let slice = readback.slice(..);
        let (sender, receiver) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("poll");
        receiver.recv().expect("map callback").expect("map");
        let mapped = slice.get_mapped_range();
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for row in mapped.chunks_exact(bytes_per_row as usize) {
            pixels.extend_from_slice(&row[..(width * 4) as usize]);
        }
        drop(mapped);
        readback.unmap();
        pixels
    }
}

// --------------------------------------------------------------------------
// The comparison
// --------------------------------------------------------------------------

/// Whether `pixel` equals some pixel of `other`'s 3x3 neighbourhood at
/// `(x, y)`, within [`CHANNEL_TOLERANCE`] on every channel.
fn matches_neighbourhood(
    pixel: &[u8],
    other: &[u8],
    width: u32,
    height: u32,
    x: u32,
    y: u32,
) -> bool {
    for dy in -1i32..=1 {
        for dx in -1i32..=1 {
            let nx = x as i32 + dx;
            let ny = y as i32 + dy;
            if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 {
                continue;
            }
            let offset = (ny as usize * width as usize + nx as usize) * 4;
            let candidate = &other[offset..offset + 4];
            if (0..4).all(|channel| {
                (i32::from(pixel[channel]) - i32::from(candidate[channel])).abs()
                    <= i32::from(CHANNEL_TOLERANCE)
            }) {
                return true;
            }
        }
    }
    false
}

/// How many pixels one image holds that the other does not hold within a pixel
/// of the same place. Symmetric, so a surface that appears on one side only is
/// counted whichever side it is on.
fn unmatched(left: &[u8], right: &[u8], width: u32, height: u32) -> usize {
    let mut count = 0;
    for y in 0..height {
        for x in 0..width {
            let offset = (y as usize * width as usize + x as usize) * 4;
            if !matches_neighbourhood(&left[offset..offset + 4], right, width, height, x, y)
                || !matches_neighbourhood(&right[offset..offset + 4], left, width, height, x, y)
            {
                count += 1;
            }
        }
    }
    count
}

fn drawn_pixels(image: &[u8]) -> usize {
    image
        .chunks_exact(4)
        .filter(|pixel| *pixel != BACKGROUND)
        .count()
}

/// The largest per-channel delta anywhere, and where it is. Reported on failure
/// so a red run names a pixel rather than a percentage.
fn worst_pixel(left: &[u8], right: &[u8]) -> (i32, usize, [u8; 4], [u8; 4]) {
    let mut worst = (0, 0, [0u8; 4], [0u8; 4]);
    for (index, (a, b)) in left.chunks_exact(4).zip(right.chunks_exact(4)).enumerate() {
        let delta = (0..4)
            .map(|channel| (i32::from(a[channel]) - i32::from(b[channel])).abs())
            .max()
            .unwrap_or(0);
        if delta > worst.0 {
            worst = (
                delta,
                index,
                a.try_into().expect("four-byte pixel"),
                b.try_into().expect("four-byte pixel"),
            );
        }
    }
    worst
}

/// Holds one rendered pair to the budget, returning what went wrong rather than
/// panicking.
///
/// Every case is measured before anything fails, because the first divergence a
/// change causes is rarely the most informative one: a differential's value is
/// in showing *which* scenes moved and by how much, and an `assert!` inside the
/// loop would stop at whichever case happens to come first.
fn check_agrees(
    label: &str,
    cpu: &[u8],
    gpu: &[u8],
    options: SnapshotOptions,
    minimum_drawn: usize,
) -> Option<String> {
    let total = (options.width * options.height) as usize;
    let cpu_drawn = drawn_pixels(cpu);
    let gpu_drawn = drawn_pixels(gpu);
    let unmatched = unmatched(cpu, gpu, options.width, options.height);
    let budget = unmatched_budget(total);
    let (worst, index, left, right) = worst_pixel(cpu, gpu);
    eprintln!(
        "{label}: {unmatched}/{budget} unmatched of {total} pixels ({:.4}%), \
         drawn {cpu_drawn}/{gpu_drawn}, worst channel delta {worst}",
        unmatched as f64 * 100.0 / total as f64,
    );
    if cpu_drawn < minimum_drawn || gpu_drawn < minimum_drawn {
        return Some(format!(
            "{label}: the comparison is vacuous -- the reference drew {cpu_drawn} and the shader \
             drew {gpu_drawn} pixels, below the recorded floor of {minimum_drawn}"
        ));
    }
    if cpu_drawn.abs_diff(gpu_drawn) > MAX_SILHOUETTE_DELTA {
        return Some(format!(
            "{label}: silhouettes disagree -- the reference drew {cpu_drawn} pixels and the \
             shader drew {gpu_drawn}"
        ));
    }
    if unmatched > budget {
        return Some(format!(
            "{label}: {unmatched} pixels differ beyond one pixel of seam and \
             {CHANNEL_TOLERANCE}/255 of channel, over a budget of {budget}. Worst pixel {index} \
             at ({}, {}): reference {left:?} versus shader {right:?}",
            index as u32 % options.width,
            index as u32 / options.width,
        ));
    }
    None
}

/// Fails with every divergence at once.
fn assert_no_divergences(failures: Vec<String>) {
    assert!(
        failures.is_empty(),
        "the reference renderer and the shader disagree on {} of the compared frames:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

// --------------------------------------------------------------------------
// Corpus loading
// --------------------------------------------------------------------------

fn catalog_blob(sha256: &str) -> Option<Vec<u8>> {
    rusqlite::Connection::open(database())
        .ok()?
        .query_row(
            "SELECT data FROM resources WHERE sha256=?1",
            [sha256],
            |row| row.get(0),
        )
        .ok()
}

/// Every resource one build packages, keyed by its normalised archive path.
fn build_resources(archive: &str) -> Option<HashMap<String, (String, String)>> {
    let connection = rusqlite::Connection::open(database()).ok()?;
    let build_id: i64 = connection
        .query_row("SELECT id FROM builds WHERE archive=?1", [archive], |row| {
            row.get(0)
        })
        .ok()?;
    let mut statement = connection
        .prepare(
            "SELECT o.path, r.sha256, r.kind FROM occurrences o \
             JOIN resources r ON r.id = o.resource_id WHERE o.build_id = ?1",
        )
        .ok()?;
    let rows = statement
        .query_map([build_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .ok()?
        .filter_map(Result::ok)
        .map(|(path, sha256, kind)| (path.trim_start_matches('/').to_lowercase(), (sha256, kind)))
        .collect();
    Some(rows)
}

/// Assembles one build's level through the production composer, with the
/// textures each model resolves in that build.
///
/// Both renderers are handed this one assembled scene, so the assembly route is
/// deliberately not what is under test here -- `stalker-scene`'s own corpus
/// tests own that. What is under test is that two renderers draw it the same.
fn assemble_level(level: &Level) -> Option<AssembledLevelScene<Texture>> {
    let resources = build_resources(level.archive)?;
    let lookup = |name: &str| {
        resources
            .get(&name.trim_start_matches('/').to_lowercase())
            .cloned()
    };
    let map = stalker_scene::from_level_with_objects(
        &catalog_blob(&lookup(level.level)?.0)?,
        &catalog_blob(&lookup("objects")?.0)?,
    )
    .ok()?;
    let graph = map.placement_graph(level.profile).ok()?;

    let mut assets: HashMap<(String, String), LevelModelAsset<Texture>> = HashMap::new();
    let mut sprite_textures = HashMap::new();
    let mut sections = Vec::new();
    for section in &graph.sections {
        let source = &map.sections[section.index];
        let mut instances = Vec::new();
        for instance in &section.instances {
            let model_key = lookup(&instance.model).map(|(sha256, _)| sha256);
            let texture_key = lookup(&instance.texture).map(|(sha256, _)| sha256);
            if instance.sprite.is_some() {
                if let Some(key) = texture_key.clone() {
                    if let std::collections::hash_map::Entry::Vacant(slot) =
                        sprite_textures.entry(key.clone())
                    {
                        if let Some(texture) = catalog_blob(&key)
                            .and_then(|bytes| Texture::decode_catalog(&bytes).ok())
                        {
                            slot.insert(texture);
                        }
                    }
                }
            } else if let Some(model_key) = model_key.clone() {
                let key = (model_key.clone(), texture_key.clone().unwrap_or_default());
                if let std::collections::hash_map::Entry::Vacant(slot) = assets.entry(key) {
                    if let Ok(loaded) =
                        load_catalog_level_scene(&database(), &model_key, level.archive)
                    {
                        let texture_override_image = texture_key
                            .clone()
                            .filter(|key| !key.is_empty())
                            .and_then(|key| catalog_blob(&key))
                            .and_then(|bytes| Texture::decode_catalog(&bytes).ok());
                        slot.insert(LevelModelAsset {
                            scene: Rc::new(loaded.scene),
                            texture_override_image,
                            material_texture_images: loaded.textures,
                        });
                    }
                }
            }
            instances.push(LevelPlacementInstance {
                interactive_index: None,
                object_type: instance.object_type,
                render_mode: instance.render_mode,
                flags: instance.flags,
                model: LevelPlacementResource {
                    name: instance.model.clone(),
                    sha256: model_key,
                    asset_key: None,
                },
                texture: LevelPlacementResource {
                    name: instance.texture.clone(),
                    sha256: texture_key,
                    asset_key: None,
                },
                source_user_ids: if level.profile == LevelRuntimeProfile::M3g
                    && instance.object_type == 3
                {
                    vec![u32::try_from(instance.flags).unwrap_or_default()]
                } else {
                    Vec::new()
                },
                texture_override_user_ids: Vec::new(),
                sprite: instance.sprite,
                animation_time_ms: 0.0,
                character_components: Vec::new(),
                transform: instance.transform.clone(),
            });
        }
        sections.push(LevelPlacementSection {
            index: section.index,
            ambient_light_color: source.ambient_light_color,
            ambient_light_intensity: source.ambient_light_intensity,
            background_color: source.background_color,
            viewpoints: Vec::new(),
            instances,
            enemies: Vec::new(),
            player: None,
            target_marker: None,
            muzzle_flash: None,
        });
    }
    assemble_level_scene(
        &LevelPlacementManifest {
            runtime_profile: level.profile,
            initial_section_index: None,
            initial_viewpoint_index: None,
            sections,
        },
        &assets,
        &sprite_textures,
    )
    .ok()
}

// --------------------------------------------------------------------------
// The gate
// --------------------------------------------------------------------------

/// Every single-model exhibit, in both the faithful and the two-sided
/// inspection mode the museum ships.
#[test]
fn the_reference_renderer_and_the_shader_agree_on_every_exhibit() {
    let Some(gpu) = Gpu::new() else {
        eprintln!(
            "SKIPPED: no native wgpu adapter, so the CPU/GPU differential rendered nothing at all"
        );
        return;
    };
    let mut failures = Vec::new();
    for exhibit in EXHIBITS {
        let loaded = load_catalog_scene(&database(), exhibit.model_sha256, exhibit.archive)
            .unwrap_or_else(|error| panic!("{}: {error}", exhibit.label));
        for (mode, options) in [
            ("faithful", SnapshotOptions::default()),
            ("inspection", SnapshotOptions::museum_preview()),
        ] {
            let cpu = render_level(&loaded.scene, &loaded.textures, options, None)
                .unwrap_or_else(|error| panic!("{}: {error}", exhibit.label));
            let gpu_pixels = gpu.render(&loaded.scene, &loaded.textures, options, None);
            failures.extend(check_agrees(
                &format!("{}/{mode}", exhibit.label),
                &cpu.rgba,
                &gpu_pixels,
                options,
                exhibit.minimum_drawn,
            ));
        }
    }
    assert_no_divergences(failures);
}

/// Whole levels in level scope: every room resident, each lit by its own
/// recovered lights, one resident sky.
#[test]
fn the_reference_renderer_and_the_shader_agree_on_a_whole_level() {
    let Some(gpu) = Gpu::new() else {
        eprintln!(
            "SKIPPED: no native wgpu adapter, so the CPU/GPU differential rendered nothing at all"
        );
        return;
    };
    let mut failures = Vec::new();
    for level in LEVELS {
        let assembled =
            assemble_level(level).unwrap_or_else(|| panic!("{}: could not assemble", level.label));
        let options = SnapshotOptions::museum_preview();
        let cpu = render_level(
            &assembled.scene,
            &assembled.texture_images,
            options,
            Some(LevelFrame {
                partitions: &assembled.partitions,
                sky_primitives: &assembled.sky_primitives,
                sky_visible: true,
                force_outside_inspection_light: false,
                build_slot: 0,
            }),
        )
        .unwrap_or_else(|error| panic!("{}: {error}", level.label));
        let gpu_pixels = gpu.render(
            &assembled.scene,
            &assembled.texture_images,
            options,
            Some((&assembled.partitions, &assembled.sky_primitives)),
        );
        failures.extend(check_agrees(
            level.label,
            &cpu.rgba,
            &gpu_pixels,
            options,
            level.minimum_drawn,
        ));
    }
    assert_no_divergences(failures);
}

/// The level cases really are what their `discriminates` claims: `l3` places
/// non-ambient lights on top of its header ambient, rooms own more than one
/// light each, and the level contains a sky mesh.
///
/// Without this the placed-light claim could quietly become false -- an
/// assembly change that dropped the omnis would leave both renderers agreeing
/// about an unlit level, and the gate above would stay green.
#[test]
fn the_level_cases_carry_the_lighting_they_claim_to() {
    let Some(assembled) = assemble_level(&LEVELS[1]) else {
        eprintln!("SKIPPED: corpus absent");
        return;
    };
    let placed = assembled
        .scene
        .lights
        .iter()
        .filter(|light| light.mode != 128)
        .count();
    assert!(
        placed >= 2,
        "l3 must place non-ambient lights for the differential to be a lighting test, found \
         {placed}"
    );
    assert!(
        assembled
            .partitions
            .sections
            .iter()
            .any(|section| section.light_range.len() > 1),
        "at least one room must own more than its own ambient, or the per-room light ranges are \
         not being exercised"
    );
    assert!(
        assembled.sky_primitives.iter().any(|is_sky| *is_sky),
        "the level must contain a sky mesh, or the one-resident-sky rule is not exercised"
    );
}

// --------------------------------------------------------------------------
// Proving the comparison can fail
// --------------------------------------------------------------------------

/// sRGB encode of an already display-encoded byte -- the second encode an
/// `*-srgb` render target applies.
fn second_srgb_encode(byte: u8) -> u8 {
    let value = f32::from(byte) / 255.0;
    let encoded = if value <= 0.0031308 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    };
    (encoded.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// The comparison is sensitive to the colour defect and blind to the boundary
/// one, measured on a real recovered frame rather than argued.
///
/// This runs with no adapter, so the budget can never become a number that
/// means nothing: it is checked here against a defect that must break it and
/// against a difference that must not.
#[test]
fn the_comparison_fails_on_a_second_srgb_encode_and_tolerates_a_pixel_of_seam() {
    let exhibit = &EXHIBITS[0];
    let Ok(loaded) = load_catalog_scene(&database(), exhibit.model_sha256, exhibit.archive) else {
        eprintln!("SKIPPED: corpus absent");
        return;
    };
    let options = SnapshotOptions::default();
    let frame = render_level(&loaded.scene, &loaded.textures, options, None).expect("renders");
    let (width, height) = (options.width, options.height);
    let total = (width * height) as usize;
    let budget = unmatched_budget(total);

    // A frame against itself is exactly zero.
    assert_eq!(unmatched(&frame.rgba, &frame.rgba, width, height), 0);

    // The sRGB double-encode: every pixel loses its match, by a mile.
    let re_encoded = frame
        .rgba
        .chunks_exact(4)
        .flat_map(|pixel| {
            [
                second_srgb_encode(pixel[0]),
                second_srgb_encode(pixel[1]),
                second_srgb_encode(pixel[2]),
                pixel[3],
            ]
        })
        .collect::<Vec<_>>();
    let srgb_unmatched = unmatched(&frame.rgba, &re_encoded, width, height);
    eprintln!("second sRGB encode: {srgb_unmatched} unmatched of {total}, budget {budget}");
    assert!(
        srgb_unmatched > budget * 100,
        "an sRGB double-encode must fail the budget by orders of magnitude, not squeak past it: \
         {srgb_unmatched} against a budget of {budget}"
    );

    // A whole-image one-pixel shift is the *most* a fill-rule difference can
    // ever do, and even that must stay inside the budget -- otherwise the
    // budget is measuring seams rather than shading.
    let mut shifted = vec![0u8; frame.rgba.len()];
    for y in 0..height as usize {
        for x in 0..width as usize {
            let source = (y * width as usize + x.saturating_sub(1)) * 4;
            let target = (y * width as usize + x) * 4;
            shifted[target..target + 4].copy_from_slice(&frame.rgba[source..source + 4]);
        }
    }
    let shift_unmatched = unmatched(&frame.rgba, &shifted, width, height);
    eprintln!("one-pixel shift: {shift_unmatched} unmatched of {total}, budget {budget}");
    assert!(
        shift_unmatched <= budget,
        "a one-pixel boundary difference must not spend the budget: {shift_unmatched} against \
         {budget}"
    );
}
