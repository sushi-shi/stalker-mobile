//! Headless native evidence for the shared level render path.
//!
//! Imports the real N70 archive through the exact production pipeline the
//! desktop binary uses (`stalker_desktop::load_level`), renders recovered
//! rooms offscreen through the shared `LevelSceneRenderer`, reads the pixels
//! back, and applies the same diversity standard as the browser WebGPU test:
//! full opaque coverage, at least eight distinct colors, and more than a
//! thousand pixels that differ from the modal room background. Canary PNGs are
//! written under `CARGO_TARGET_TMPDIR` for human inspection.
//!
//! The original archives come from the resources repository; the test skips
//! cleanly when the JAR is absent, like every other corpus test.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use stalker_desktop::{import_content, initial_camera, load_level};
use stalker_gpu::{CameraView, DepthTexture, LevelSceneRenderer, RgbaImage, SceneFrameParams};
use stalker_present::{up_axis_vector, Camera, LEVEL_FLY_SPEED_SCALE};

fn jar_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_originals/nokia-n70_ru.jar")
}

struct Offscreen {
    device: wgpu::Device,
    queue: wgpu::Queue,
    depth: DepthTexture,
    width: u32,
    height: u32,
}

// Non-sRGB, like the browser canvas and the windowed host: the shared shader's
// output is already display-encoded, and an sRGB target would encode it twice.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

// llvmpipe can crash inside its Vulkan driver when two tests create and drive
// independent wgpu devices concurrently in one process. Keep the two GPU
// canaries serialized while leaving the data-only tests free to run in
// parallel.
static GPU_TEST_LOCK: Mutex<()> = Mutex::new(());

impl Offscreen {
    fn new(width: u32, height: u32) -> Self {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            // `LowPower` also considers CPU/virtual adapters (llvmpipe), which
            // keeps this test runnable on machines without a physical GPU.
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))
        .expect("a native wgpu adapter (hardware Vulkan/GL or llvmpipe) is required");
        eprintln!(
            "headless adapter: {} ({:?})",
            adapter.get_info().name,
            adapter.get_info().backend
        );
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("native headless device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: wgpu::MemoryHints::default(),
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            trace: wgpu::Trace::Off,
        }))
        .expect("device");
        let depth = DepthTexture::new(&device, width, height, "native headless depth");
        Self {
            device,
            queue,
            depth,
            width,
            height,
        }
    }

    /// Renders one frame through the shared renderer and returns tightly
    /// packed RGBA bytes, mirroring the museum's thumbnail readback.
    fn capture(&self, renderer: &LevelSceneRenderer, frame: &SceneFrameParams) -> Vec<u8> {
        renderer.prepare(&self.queue, frame);
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("native headless color"),
            size: wgpu::Extent3d {
                width: self.width,
                height: self.height,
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
        let bytes_per_row = self.width * 4;
        let padded_bytes_per_row = bytes_per_row.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native headless readback"),
            size: u64::from(padded_bytes_per_row) * u64::from(self.height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("native headless encoder"),
            });
        renderer.encode(&mut encoder, &view, &self.depth, frame);
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bytes_per_row),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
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
            .expect("device poll");
        receiver
            .recv()
            .expect("map callback")
            .expect("readback map");
        let mapped = readback.slice(..).get_mapped_range();
        let mut rgba = Vec::with_capacity((bytes_per_row * self.height) as usize);
        for row in mapped.chunks_exact(padded_bytes_per_row as usize) {
            rgba.extend_from_slice(&row[..bytes_per_row as usize]);
        }
        drop(mapped);
        readback.unmap();
        rgba
    }
}

struct CaptureStats {
    opaque: usize,
    distinct_colors: usize,
    foreground_pixels: usize,
}

fn stats(rgba: &[u8]) -> CaptureStats {
    let mut histogram = HashMap::<u32, usize>::new();
    let mut opaque = 0;
    for pixel in rgba.chunks_exact(4) {
        let color = (u32::from(pixel[0]) << 16) | (u32::from(pixel[1]) << 8) | u32::from(pixel[2]);
        *histogram.entry(color).or_default() += 1;
        if pixel[3] == 255 {
            opaque += 1;
        }
    }
    let background = histogram.values().copied().max().unwrap_or(0);
    CaptureStats {
        opaque,
        distinct_colors: histogram.len(),
        foreground_pixels: rgba.len() / 4 - background,
    }
}

fn save_canary(name: &str, width: u32, height: u32, rgba: &[u8]) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    image::RgbaImage::from_raw(width, height, rgba.to_vec())
        .expect("canary dimensions")
        .save(&path)
        .expect("canary write");
    eprintln!("canary: {}", path.display());
    path
}

/// The same standard the browser WebGPU smoke test applies to the editor's
/// GPU readback: full coverage, opaque, color variety, and foreground pixels
/// that differ from the modal room background.
fn assert_diverse(label: &str, width: u32, height: u32, rgba: &[u8]) {
    assert_eq!(
        rgba.len(),
        (width * height * 4) as usize,
        "{label}: readback must cover the full target"
    );
    let stats = stats(rgba);
    assert_eq!(
        stats.opaque,
        (width * height) as usize,
        "{label}: every pixel must be opaque"
    );
    assert!(
        stats.distinct_colors >= 8,
        "{label}: expected at least 8 distinct colors, got {}",
        stats.distinct_colors
    );
    assert!(
        stats.foreground_pixels > 1_000,
        "{label}: expected more than 1000 foreground pixels, got {}",
        stats.foreground_pixels
    );
}

#[test]
fn real_n70_level_renders_natively_with_room_switching_and_animation() {
    let _gpu_test = GPU_TEST_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let path = jar_path();
    if !path.exists() {
        eprintln!("resources not fetched (see `just bootstrap`); skipping");
        return;
    }
    let content = import_content(&std::fs::read(path).expect("read JAR")).expect("import");
    let loaded = load_level(&content, "levels/l0").expect("load levels/l0");
    assert!(
        loaded.texture_warnings.is_empty(),
        "every archive texture must decode natively: {:?}",
        loaded.texture_warnings
    );
    assert!(
        loaded.assembled.partitions.sections.len() >= 2,
        "l0 must recover at least two resident sections"
    );

    let width = 352;
    let height = 416;
    let offscreen = Offscreen::new(width, height);
    let mut session = loaded.session;
    let assembled = loaded.assembled;
    let images = assembled
        .texture_images
        .iter()
        .map(|image| image.as_deref())
        .collect::<Vec<Option<&RgbaImage>>>();
    let muzzle_flash_primitives = assembled.muzzle_flash_primitives.clone();
    let mut renderer = LevelSceneRenderer::new(
        &offscreen.device,
        &offscreen.queue,
        FORMAT,
        assembled.scene,
        assembled.live_primitives,
        assembled.sky_primitives,
        Some(assembled.partitions),
        &images,
        "native headless",
    )
    .expect("renderer");

    // The resident muzzle-flash billboard is a gameplay-driven effect sprite:
    // the live game keeps it hidden and only positions/reveals it during an
    // enemy's firing window (frame_poses -> set_primitive_hidden). Its additive
    // `wm.png` splash renders visibly even at the origin, so this raw
    // renderer-scoping test — which drives no combat — must hide it exactly as
    // the game does, or the whole-level and room-scoped frames diverge.
    for (index, &is_muzzle_flash) in muzzle_flash_primitives.iter().enumerate() {
        if is_muzzle_flash {
            renderer.set_primitive_hidden(index, true);
        }
    }

    // Real corpus evidence that material slots share their uploads. The
    // handles come from `assemble_bundle`'s decode cache, so every placement
    // of one model hands the renderer the same `Rc<RgbaImage>`; a level that
    // uploaded one texture per slot would report as many distinct textures as
    // it has materials. Both halves are asserted, because "distinct <=
    // materials" is true of a broken renderer too.
    let (texture_bytes, distinct_textures) = renderer.material_texture_residency();
    let material_count = renderer.scene().materials.len();
    assert!(
        material_count > distinct_textures * 2,
        "l0 must place enough repeated models to prove sharing: \
         {material_count} material slots resolved to {distinct_textures} textures"
    );
    let per_slot_bytes: u64 = images
        .iter()
        .map(|image| {
            image.map_or(4, |image| {
                u64::from(image.width()) * u64::from(image.height()) * 4
            })
        })
        .sum();
    assert!(
        texture_bytes * 2 < per_slot_bytes,
        "deduplication must more than halve l0's texture memory: \
         {texture_bytes} resident bytes against {per_slot_bytes} per-slot bytes"
    );
    eprintln!(
        "l0 native texture residency: {distinct_textures} distinct textures \
         ({texture_bytes} bytes) behind {material_count} material slots \
         ({per_slot_bytes} bytes unshared)"
    );

    // The recovered player-start pose: the session opened the level at its
    // initial section/viewpoint, exactly like the museum and the game.
    let (mut camera, _) = initial_camera(renderer.scene(), renderer.partitions(), &session);
    let aspect = width as f32 / height as f32;
    let frame = |camera: &Camera, session: &stalker_engine::InspectionSession| SceneFrameParams {
        view: CameraView {
            view_projection: camera.matrix(aspect),
            eye_position: camera.position,
            up: camera.up,
        },
        screen_axes: camera.screen_axes(),
        show_back_faces: true,
        active_section: Some(session.section_index()),
        animation_time_ms: session.animation_time_milliseconds(),
    };

    let start_section = session.section_index();
    let start = offscreen.capture(&renderer, &frame(&camera, &session));
    save_canary("native-l0-player-start.png", width, height, &start);
    assert_diverse("player start", width, height, &start);

    // Animation: the shared clock lives in the session; advancing it must
    // change the frame when the active room contains animated content.
    let partitions = renderer.partitions().expect("level partitions");
    let start_range = partitions
        .section(start_section)
        .expect("start partition")
        .primitive_range
        .clone();
    let animated_in_room = renderer.scene().primitives[start_range.clone()]
        .iter()
        .any(|primitive| primitive.sprite.is_some());
    if animated_in_room {
        session.set_animation_time(500.0);
        let later = offscreen.capture(&renderer, &frame(&camera, &session));
        assert_diverse("player start at 500 ms", width, height, &later);
        assert_ne!(
            start, later,
            "advancing the shared animation clock must change the frame"
        );
        session.set_animation_time(0.0);
    } else {
        eprintln!("note: start room has no sprite animation; skip clock comparison");
    }

    // Room switching stays resident: select another recovered section through
    // the shared session, reframe with the shared camera, and require a
    // genuinely different diverse image.
    let destination = partitions
        .sections
        .iter()
        .find(|section| section.index != start_section && !section.primitive_range.is_empty())
        .expect("a second non-empty section")
        .clone();
    session
        .select_section(destination.index, true)
        .expect("select section");
    camera.reset(destination.bounds);
    session.update_camera(camera.inspection_pose());
    let other_room = offscreen.capture(&renderer, &frame(&camera, &session));
    save_canary(
        &format!("native-l0-section-{}.png", destination.index),
        width,
        height,
        &other_room,
    );
    assert_diverse("second room", width, height, &other_room);
    assert_ne!(
        start, other_room,
        "switching rooms must change the rendered frame"
    );

    // Viewpoint entry: the session's recovered pose for the start section.
    session
        .select_section(start_section, true)
        .expect("return to start");
    let viewpoints = session
        .level_map()
        .sections
        .get(start_section)
        .map_or(0, |section| section.viewpoints.len());
    assert!(viewpoints > 0, "l0 start section has recovered viewpoints");
    session
        .enter_viewpoint(start_section, 0)
        .expect("enter viewpoint");
    let bounds = partitions
        .section(start_section)
        .expect("start partition")
        .bounds;
    camera.apply_inspection_pose(bounds, session.camera());
    let viewpoint_view = offscreen.capture(&renderer, &frame(&camera, &session));
    save_canary("native-l0-viewpoint-0.png", width, height, &viewpoint_view);
    assert_diverse("viewpoint entry", width, height, &viewpoint_view);

    // Whole-level scope through the shared renderer, exactly the museum's
    // semantics: every resident room at once against the recovered background,
    // the far plane widened to the level, and the camera left where it was.
    let scoped_frame =
        |camera: &Camera, session: &stalker_engine::InspectionSession, far_radius: Option<f32>| {
            let mut params = frame(camera, session);
            params.view.view_projection = camera.scoped_matrix(aspect, far_radius);
            params
        };
    let mut renderer = renderer;
    renderer
        .set_render_scope(stalker_gpu::RenderScope::Level)
        .expect("a level scene accepts level scope");
    assert!(
        renderer.sky_visible(),
        "level scope shows the recovered sky, as the game does"
    );
    // The resident sky is the room holding the camera. The camera is standing
    // at the recovered player start, so that is the start room -- one sky, as
    // the game has, rather than every room's enclosing box at once.
    let partitions = renderer.partitions().expect("level partitions");
    let start_slot = partitions
        .sections
        .iter()
        .position(|section| section.index == start_section)
        .expect("the start section is a partition");
    assert_eq!(
        stalker_gpu::sky_section_slot(partitions, 0, camera.position),
        Some(start_slot),
        "the recovered player start stands inside its own room"
    );
    // Far outside the level no room holds the camera, so no room-enclosing box
    // is drawn over the arrangement.
    let outside = renderer.scene().bounds.center;
    let far_away = glam::Vec3::new(
        outside[0] + renderer.scene().bounds.radius * 10.0,
        outside[1] + renderer.scene().bounds.radius * 10.0,
        outside[2] + renderer.scene().bounds.radius * 10.0,
    );
    assert_eq!(
        stalker_gpu::sky_section_slot(partitions, 0, far_away),
        None,
        "a vantage outside every room resides in none of their skies"
    );
    let level_scope_view = offscreen.capture(
        &renderer,
        &scoped_frame(&camera, &session, renderer.far_clip_radius()),
    );
    save_canary(
        "native-l0-level-scope.png",
        width,
        height,
        &level_scope_view,
    );
    assert_diverse("level scope", width, height, &level_scope_view);
    // Standing at the recovered player start, level scope and section scope
    // are the same frame -- and that is the recovered answer, not a defect.
    // The neighbouring room is not in this view at all: with the sky hidden in
    // both scopes the two captures differ by zero pixels, so nothing beyond
    // room 0 reaches this frustum. The assertion that used to live here
    // claimed level scope "must draw the neighbouring rooms the section frame
    // culls", but the only thing it ever measured was that section scope drew
    // a sky and level scope did not.
    assert_eq!(
        viewpoint_view, level_scope_view,
        "inside its own room the whole-level frame is the room frame; the game \
         sees exactly this"
    );

    // What the whole-level scope is actually for is the arrangement, and that
    // is seen from outside the rooms -- where the neighbouring room really
    // does appear and no room-enclosing sky is resident to hide it.
    let mut outside_camera = Camera::new(
        renderer.scene().bounds,
        up_axis_vector(renderer.scene().up_axis),
    );
    outside_camera.mode = camera.mode;
    assert_eq!(
        stalker_gpu::sky_section_slot(
            renderer.partitions().expect("partitions"),
            0,
            outside_camera.position
        ),
        None,
        "the whole-level framing stands outside every room"
    );
    let arrangement = offscreen.capture(
        &renderer,
        &scoped_frame(&outside_camera, &session, renderer.far_clip_radius()),
    );
    save_canary(
        "native-l0-level-arrangement.png",
        width,
        height,
        &arrangement,
    );
    assert_diverse("level arrangement", width, height, &arrangement);
    renderer
        .set_render_scope(stalker_gpu::RenderScope::Section)
        .expect("section scope is always available");
    let one_room_from_outside = offscreen.capture(
        &renderer,
        &scoped_frame(&outside_camera, &session, renderer.far_clip_radius()),
    );
    let differing = arrangement
        .iter()
        .zip(&one_room_from_outside)
        .filter(|(left, right)| left != right)
        .count();
    assert!(
        differing > 10_000,
        "from outside, level scope must draw the rooms section scope culls; \
         only {differing} bytes differ"
    );
    renderer
        .set_render_scope(stalker_gpu::RenderScope::Level)
        .expect("a level scene accepts level scope");

    // Per-owning-room lighting: with level scope active, changing the *active*
    // room must not relight a single pixel, because every draw is bound to
    // its owning room's light slice rather than the active room's.
    session
        .select_section(destination.index, false)
        .expect("switch active room in level scope");
    let other_active = offscreen.capture(
        &renderer,
        &scoped_frame(&camera, &session, renderer.far_clip_radius()),
    );
    assert_eq!(
        level_scope_view, other_active,
        "level scope must light each room by its owner, not the active room"
    );
    session
        .select_section(start_section, false)
        .expect("restore active room");

    // Leaving level scope restores the historical section frame bit-exactly.
    renderer
        .set_render_scope(stalker_gpu::RenderScope::Section)
        .expect("section scope is always available");
    assert!(
        renderer.sky_visible(),
        "section scope shows skies by default"
    );
    let back_to_section = offscreen.capture(
        &renderer,
        &scoped_frame(&camera, &session, renderer.far_clip_radius()),
    );
    assert_eq!(
        viewpoint_view, back_to_section,
        "section scope must render exactly as before the scope round-trip"
    );
}

/// `l5` has no section-header ambient. Its local placed lights remain correct
/// inside their rooms, but from the museum-only vantage outside every room the
/// arrangement needs a neutral work light so the next box is navigable;
/// entering a room restores the recovered slice.
#[test]
fn l5_arrangement_is_lit_while_the_camera_is_outside_every_room() {
    let _gpu_test = GPU_TEST_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let path = jar_path();
    if !path.exists() {
        eprintln!("resources not fetched (see `just bootstrap`); skipping");
        return;
    }
    let content = import_content(&std::fs::read(path).expect("read JAR")).expect("import");
    let loaded = load_level(&content, "levels/l5").expect("load levels/l5");
    assert!(
        loaded.assembled.partitions.sections.iter().all(|section| {
            loaded.assembled.scene.lights[section.light_range.clone()]
                .iter()
                .all(|light| light.mode != 128 || light.intensity == 0.0)
        }),
        "l5 must retain its recovered zero-ambient lighting"
    );
    let width = 352;
    let height = 416;
    let offscreen = Offscreen::new(width, height);
    let images = loaded
        .assembled
        .texture_images
        .iter()
        .map(|image| image.as_deref())
        .collect::<Vec<Option<&RgbaImage>>>();
    let mut renderer = LevelSceneRenderer::new(
        &offscreen.device,
        &offscreen.queue,
        FORMAT,
        loaded.assembled.scene,
        loaded.assembled.live_primitives,
        loaded.assembled.sky_primitives,
        Some(loaded.assembled.partitions),
        &images,
        "native l5 outside-light canary",
    )
    .expect("renderer");
    renderer
        .set_render_scope(stalker_gpu::RenderScope::Level)
        .expect("level scope");
    let camera = Camera::new(
        renderer.scene().bounds,
        up_axis_vector(renderer.scene().up_axis),
    );
    assert_eq!(
        stalker_gpu::sky_section_slot(
            renderer.partitions().expect("partitions"),
            0,
            camera.position,
        ),
        None,
        "whole-level framing must stand outside l5's rooms"
    );
    let frame = SceneFrameParams {
        view: CameraView {
            view_projection: camera
                .scoped_matrix(width as f32 / height as f32, renderer.far_clip_radius()),
            eye_position: camera.position,
            up: camera.up,
        },
        screen_axes: camera.screen_axes(),
        show_back_faces: true,
        active_section: Some(loaded.session.section_index()),
        animation_time_ms: 0.0,
    };
    let rgba = offscreen.capture(&renderer, &frame);
    save_canary("native-l5-level-arrangement.png", width, height, &rgba);
    assert_diverse("lit l5 arrangement", width, height, &rgba);
    let clearly_lit = rgba
        .chunks_exact(4)
        .filter(|pixel| u32::from(pixel[0]) + u32::from(pixel[1]) + u32::from(pixel[2]) >= 96)
        .count();
    assert!(
        clearly_lit > 1_000,
        "outside inspection ambient lit only {clearly_lit} l5 pixels"
    );
}

/// The camera the desktop host starts with must be the session's recovered
/// entry pose, not an arbitrary orbit default -- the same contract the
/// browser's build-preserved camera golden locks.
#[test]
fn the_initial_camera_is_the_recovered_entry_pose() {
    let path = jar_path();
    if !path.exists() {
        eprintln!("resources not fetched (see `just bootstrap`); skipping");
        return;
    }
    let content = import_content(&std::fs::read(path).expect("read JAR")).expect("import");
    let loaded = load_level(&content, "levels/l0").expect("load levels/l0");
    let (camera, _) = initial_camera(
        &loaded.assembled.scene,
        Some(&loaded.assembled.partitions),
        &loaded.session,
    );
    let pose = loaded.session.camera();
    assert_eq!(camera.position.to_array(), pose.position);
    assert!((camera.yaw.to_degrees() - pose.yaw_degrees).abs() < 1e-3);
    assert_eq!(camera.up, up_axis_vector(loaded.assembled.scene.up_axis));
}

/// The fixed level-flight scale was chosen between the two reported real-map
/// speeds, not as an arbitrary new extreme. This reconstructs the previous
/// locality blend at each recovered entry camera and locks that calibration.
#[test]
fn constant_fly_speed_is_between_the_previous_l0_and_l5_speeds() {
    let path = jar_path();
    if !path.exists() {
        eprintln!("resources not fetched (see `just bootstrap`); skipping");
        return;
    }
    let content = import_content(&std::fs::read(path).expect("read JAR")).expect("import");
    let previous_scale = |level_id: &str| {
        let loaded = load_level(&content, level_id).expect("load level");
        let (camera, _) = initial_camera(
            &loaded.assembled.scene,
            Some(&loaded.assembled.partitions),
            &loaded.session,
        );
        let mut weighted = 0.0;
        let mut total = 0.0;
        for room in &loaded.assembled.partitions.sections {
            let radius = room.bounds.radius;
            let center = glam::Vec3::from_array(room.bounds.center);
            let weight = (radius / (camera.position.distance(center) + radius)).powi(2);
            weighted += weight * radius;
            total += weight;
        }
        weighted / total
    };
    let l0 = previous_scale("levels/l0");
    let l5 = previous_scale("levels/l5");
    let lower = l0.min(l5);
    let upper = l0.max(l5);
    eprintln!(
        "historical entry fly scales: l0={l0:.3}, l5={l5:.3}; constant={LEVEL_FLY_SPEED_SCALE:.3}"
    );
    assert!(
        (lower..upper).contains(&LEVEL_FLY_SPEED_SCALE),
        "constant {LEVEL_FLY_SPEED_SCALE} must remain between l0 {l0} and l5 {l5}"
    );
}

/// `--list-levels` is read as a list of maps, so it must run `l0` through
/// `l16` rather than in the stable-ID spelling order the content database
/// keys by.
#[test]
fn the_level_listing_runs_in_map_order() {
    let path = jar_path();
    if !path.exists() {
        eprintln!("resources not fetched (see `just bootstrap`); skipping");
        return;
    }
    let content = import_content(&std::fs::read(path).expect("read JAR")).expect("import");
    let ids = stalker_desktop::level_ids(&content);
    assert_eq!(
        ids,
        (0..17)
            .map(|level| format!("levels/l{level}"))
            .collect::<Vec<_>>()
    );
}
