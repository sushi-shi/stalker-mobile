//! Native Linux/Windows desktop viewer for recovered levels.
//!
//! Thin host only: a winit window, a wgpu surface, and input plumbing. JAR
//! import, session/navigation state, level assembly, the camera controller,
//! and every render rule live in the shared crates; this binary drives the
//! exact same `InspectionSession` + `LevelSceneRenderer` path the headless
//! test proves and the browser museum mirrors.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

use glam::Vec2;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{
    DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowId};

use stalker_desktop::{import_content, initial_camera, level_ids, load_level, LoadedLevel};
mod play;
use stalker_engine::InspectionSession;
use stalker_gpu::{
    CameraView, DepthTexture, LevelSceneRenderer, RenderScope, RgbaImage, SceneFrameParams,
};
use stalker_present::{
    fly_pointer_direction, fly_speed_scale, Camera, CameraMode, FLY_KEYBOARD_RADII_PER_SECOND,
    FLY_POINTER_CLICK_RADII, FLY_POINTER_RADII_PER_SECOND,
};
use stalker_scene::Bounds;

const USAGE: &str = "\
USAGE:
    stalker-desktop (--jar <path> | --content <dir>) [--level <id>]
                    [--list-levels] [--play] [--save-file <path>]
                    [--exit-after-seconds <n>]

OPTIONS:
    --jar <path>     original N70 game archive, for inspection only. A raw
                     archive carries one language and no way to say which, so
                     it is never a playable-game content source.
    --content <dir>  unpacked content tree as `stalker-play-export` writes it
                     (its `content/` directory). This is the only game source
                     and what the website ships, language tree included.
    --level <id>     recovered level to open (default: levels/l0)
    --list-levels    print the archive's recovered level IDs and exit
    --play           play the recovered game slice (176x208 logical canvas,
                     recovered menus/HUD, engine InputCommand key model)
    --save-file <path>
                     play-mode save file (default: stalker-save.json)
    --exit-after-seconds <n>
                     close the window after n seconds (windowed smoke runs)

CONTROLS (inspection):
    A scene opens in fly with the mouse already grabbed -- a native window
    needs no trusted gesture first, unlike the browser museum.
    orbit: drag LMB rotate, drag RMB pan, wheel zoom
    Tab    toggle orbit/fly (fly: WASD + Q/E, Shift boost, mouse look,
           hold LMB/RMB to fly forward/backward)
    [ / ]  previous / next level section (PageUp/PageDown also step)
    V      enter the section's next recovered viewpoint
    L      toggle whole-level scope (every room at once, per-room lighting,
           skies hidden, black background; the camera stays where it is)
    R / F  reset the camera to frame the room (or the whole level in L)
    B      toggle two-sided inspection (show back faces)
    Space  pause/resume animation
    Esc    release the mouse -- still in fly, click to take it back.
           Tab is the way out of fly.

CONTROLS (--play):
    arrows/WASD + mouse   move and aim
    Space/Enter/LMB       centre key / fire
    Q / Esc               left soft key        E  right soft key
    R  reload   C  scope (Enfield)   T  first aid   0/X  walk through   Z  PDA
    S  sort inventory   P  pause   F/F11  fullscreen   F5  quicksave
    number row            phone keypad
";

struct Args {
    source: ContentSource,
    level: String,
    list_levels: bool,
    play: bool,
    save_file: PathBuf,
    exit_after: Option<std::time::Duration>,
}

/// Where the game's content comes from.
enum ContentSource {
    /// An original archive, imported whole.
    Jar(PathBuf),
    /// An unpacked tree of members, read file by file.
    Tree(PathBuf),
}

fn parse_args() -> Result<Args, String> {
    let mut source = None;
    let mut level = "levels/l0".to_owned();
    let mut list_levels = false;
    let mut play = false;
    let mut save_file = PathBuf::from("stalker-save.json");
    let mut exit_after = None;
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--jar" => {
                source = Some(ContentSource::Jar(PathBuf::from(
                    arguments.next().ok_or("--jar needs a path")?,
                )));
            }
            "--content" => {
                source = Some(ContentSource::Tree(PathBuf::from(
                    arguments.next().ok_or("--content needs a directory")?,
                )));
            }
            "--level" => {
                level = arguments.next().ok_or("--level needs a level id")?;
            }
            "--list-levels" => list_levels = true,
            "--play" => play = true,
            "--save-file" => {
                save_file = PathBuf::from(arguments.next().ok_or("--save-file needs a path")?);
            }
            "--exit-after-seconds" => {
                let seconds = arguments
                    .next()
                    .ok_or("--exit-after-seconds needs a number")?
                    .parse::<f64>()
                    .map_err(|error| format!("invalid --exit-after-seconds: {error}"))?;
                if !seconds.is_finite() || seconds < 0.0 {
                    return Err("--exit-after-seconds must be non-negative".into());
                }
                exit_after = Some(std::time::Duration::from_secs_f64(seconds));
            }
            "--help" | "-h" => return Err(String::new()),
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    Ok(Args {
        source: source.ok_or("--jar <path> or --content <dir> is required")?,
        level,
        list_levels,
        play,
        save_file,
        exit_after,
    })
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(args) => args,
        Err(message) => {
            if !message.is_empty() {
                eprintln!("error: {message}\n");
            }
            eprint!("{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    if args.play && matches!(&args.source, ContentSource::Jar(_)) {
        eprintln!(
            "error: --play requires --content; original JARs are inspection evidence, not game content"
        );
        return ExitCode::FAILURE;
    }
    let content = match &args.source {
        ContentSource::Jar(path) => match std::fs::read(path) {
            Ok(bytes) => import_content(&bytes),
            Err(error) => {
                eprintln!("error: cannot read {}: {error}", path.display());
                return ExitCode::FAILURE;
            }
        },
        ContentSource::Tree(path) => stalker_desktop::import_content_tree(path),
    };
    let content = match content {
        Ok(content) => content,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::FAILURE;
        }
    };
    if args.list_levels {
        for id in level_ids(&content) {
            println!("{id}");
        }
        return ExitCode::SUCCESS;
    }
    if args.play {
        return play::run(content, &args.level, &args.save_file, args.exit_after);
    }
    let loaded = match load_level(&content, &args.level) {
        Ok(loaded) => loaded,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::FAILURE;
        }
    };
    for warning in &loaded.texture_warnings {
        eprintln!("warning: {warning}");
    }
    println!(
        "{}: {} sections, {} resident primitives, {} materials, {} lights{}",
        args.level,
        loaded.assembled.partitions.sections.len(),
        loaded.assembled.scene.primitives.len(),
        loaded.assembled.scene.materials.len(),
        loaded.assembled.scene.lights.len(),
        loaded
            .assembled
            .scene
            .animation_duration_ms
            .map(|duration| format!(", {duration:.0} ms animation loop"))
            .unwrap_or_default(),
    );
    print!("{USAGE}");

    let event_loop = match EventLoop::new() {
        Ok(event_loop) => event_loop,
        Err(error) => {
            eprintln!(
                "error: cannot reach a display server (Wayland/X11): {error}\n\
                 the level itself imported and assembled successfully; the headless\n\
                 render test (`cargo test -p stalker-desktop`) proves the shared\n\
                 render path without a window."
            );
            return ExitCode::FAILURE;
        }
    };
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut host = HostApp {
        level_name: args.level,
        pending: Some(loaded),
        window: None,
        gpu: None,
        started: Instant::now(),
        exit_after: args.exit_after,
    };
    match event_loop.run_app(&mut host) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: event loop failed: {error}");
            ExitCode::FAILURE
        }
    }
}

struct GpuHost {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    renderer: LevelSceneRenderer,
    depth: DepthTexture,
    session: InspectionSession,
    camera: Camera,
    bounds: Bounds,
    animation_duration_ms: Option<f32>,
    /// Recovered per-primitive clocks of the archival room, shared with the
    /// museum through `stalker-present`.
    level_exhibit: stalker_present::driver::GamePresenter,
    animation_playing: bool,
    show_back_faces: bool,
    pressed: std::collections::HashSet<KeyCode>,
    drag_button: Option<MouseButton>,
    fly_pointer_buttons: u16,
    last_cursor: Option<Vec2>,
    last_frame: Option<Instant>,
    viewpoint_cursor: Option<usize>,
}

struct HostApp {
    level_name: String,
    pending: Option<LoadedLevel>,
    window: Option<Arc<Window>>,
    gpu: Option<GpuHost>,
    started: Instant,
    exit_after: Option<std::time::Duration>,
}

impl HostApp {
    fn window_title(&self) -> String {
        match &self.gpu {
            Some(gpu) => format!(
                "Stalker {} - section {} ({})",
                self.level_name,
                gpu.session.section_index(),
                match gpu.camera.mode {
                    CameraMode::Orbit => "orbit",
                    CameraMode::Fly => "fly",
                }
            ),
            None => format!("Stalker {}", self.level_name),
        }
    }

    fn refresh_title(&self) {
        if let Some(window) = &self.window {
            window.set_title(&self.window_title());
        }
    }

    fn initialize_gpu(&mut self, window: Arc<Window>) -> Result<GpuHost, String> {
        let loaded = self
            .pending
            .take()
            .ok_or("level was already consumed by an earlier window")?;
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let surface = instance
            .create_surface(Arc::clone(&window))
            .map_err(|error| error.to_string())?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            // Same rationale as the museum: `LowPower` also considers
            // CPU/virtual adapters (llvmpipe), which real desktops never
            // prefer over an integrated or discrete GPU.
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .map_err(|error| format!("no compatible GPU adapter: {error}"))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("stalker-desktop device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: wgpu::MemoryHints::default(),
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            trace: wgpu::Trace::Off,
        }))
        .map_err(|error| error.to_string())?;
        let capabilities = surface.get_capabilities(&adapter);
        // The surface must be a NON-sRGB format. The shared JSR-184 shader
        // samples material textures as raw sRGB-encoded bytes (Rgba8Unorm)
        // and its output is therefore already display-encoded; browsers only
        // offer non-sRGB canvas formats, so the museum stores those bytes
        // verbatim and the checked goldens depend on it. An sRGB swapchain
        // here would encode a second time and wash the whole level out
        // (observed live: "ultrabright" against the l0 golden).
        let format = stalker_gpu::display_surface_format(&capabilities.formats);
        let present_mode = capabilities
            .present_modes
            .iter()
            .copied()
            .find(|mode| *mode == wgpu::PresentMode::Fifo)
            .unwrap_or(capabilities.present_modes[0]);
        let size = window.inner_size();
        let (width, height) = stalker_scene::fit_render_target(
            size.width,
            size.height,
            device.limits().max_texture_dimension_2d,
        );
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width,
            height,
            present_mode,
            alpha_mode: capabilities.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);
        println!(
            "renderer: {} ({:?})",
            adapter.get_info().name,
            adapter.get_info().backend
        );

        let LoadedLevel {
            session, assembled, ..
        } = loaded;
        let images = assembled
            .texture_images
            .iter()
            .map(|image| image.as_deref())
            .collect::<Vec<Option<&RgbaImage>>>();
        // The archival inspection host plays a room on the same recovered
        // clocks the museum does, through the same `GamePresenter` owner: the
        // authored clip length is not a rate.
        let base_phase_offsets_ms = assembled
            .live_primitives
            .iter()
            .map(|live| live.as_ref().map_or(0.0, |live| live.phase_offset_ms))
            .collect();
        let level_exhibit = stalker_present::driver::GamePresenter::new(
            stalker_present::driver::PrimitiveRoles::from(&assembled),
            base_phase_offsets_ms,
            &assembled.partitions,
            assembled.scene.primitives.len(),
            Vec::new(),
        );
        let animation_duration_ms = Some(stalker_engine::ENEMY_MOVEMENT_CYCLE_MILLIS as f32);
        let renderer = LevelSceneRenderer::new(
            &device,
            &queue,
            format,
            assembled.scene,
            assembled.live_primitives,
            assembled.sky_primitives,
            Some(assembled.partitions),
            &images,
            "stalker-desktop",
        )
        .map_err(|error| error.to_string())?;
        let (camera, bounds) = initial_camera(renderer.scene(), renderer.partitions(), &session);
        let depth = DepthTexture::new(&device, width, height, "stalker-desktop depth");
        Ok(GpuHost {
            surface,
            device,
            queue,
            config,
            renderer,
            depth,
            session,
            camera,
            bounds,
            animation_duration_ms,
            animation_playing: animation_duration_ms.is_some(),
            level_exhibit,
            show_back_faces: true,
            pressed: std::collections::HashSet::new(),
            drag_button: None,
            fly_pointer_buttons: 0,
            last_cursor: None,
            last_frame: None,
            viewpoint_cursor: None,
        })
    }

    /// The visitor's fly *intent*. Entering fly also grabs the cursor, which
    /// this host may do the moment a scene opens: a native window has no
    /// trusted-gesture rule to wait for, unlike the browser museum.
    fn set_fly_mode(&mut self, fly: bool) {
        if self.gpu.is_none() {
            return;
        }
        if fly {
            if let Some(gpu) = self.gpu.as_mut() {
                gpu.camera.mode = CameraMode::Fly;
            }
            self.capture_cursor();
        } else {
            if let Some(gpu) = self.gpu.as_mut() {
                gpu.camera.leave_fly();
            }
            self.release_cursor();
        }
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.sync_camera();
        }
        self.refresh_title();
    }

    /// Takes the mouse for fly input. Mirrors the browser's pointer lock, and
    /// like it records only what the platform actually granted.
    fn capture_cursor(&mut self) {
        let Some(window) = self.window.clone() else {
            return;
        };
        let grabbed = window
            .set_cursor_grab(CursorGrabMode::Locked)
            .or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined));
        if grabbed.is_ok() {
            window.set_cursor_visible(false);
        }
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.camera.set_pointer_captured(grabbed.is_ok());
        }
    }

    /// Hands the mouse back without touching the fly intent, so Esc and a
    /// lost focus behave exactly like the browser's pointer-lock release: the
    /// camera stops following the mouse, and the next click resumes flight.
    fn release_cursor(&mut self) {
        if let Some(window) = &self.window {
            let _ = window.set_cursor_grab(CursorGrabMode::None);
            window.set_cursor_visible(true);
        }
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.camera.set_pointer_captured(false);
            gpu.fly_pointer_buttons = 0;
            gpu.pressed.clear();
        }
    }

    /// Mirrors the museum viewer's section navigation: geometry and textures
    /// stay resident, the shared session records the move, and the camera
    /// reframes the destination room.
    fn step_section(&mut self, step: isize) {
        let Some(gpu) = self.gpu.as_mut() else {
            return;
        };
        let Some(partitions) = gpu.renderer.partitions() else {
            return;
        };
        let sections = &partitions.sections;
        if sections.is_empty() {
            return;
        }
        let current = gpu.session.section_index();
        let position = sections
            .iter()
            .position(|section| section.index == current)
            .unwrap_or(0);
        let next = (position as isize + step).rem_euclid(sections.len() as isize) as usize;
        let destination = sections[next].index;
        let bounds = sections[next].bounds;
        if let Err(error) = gpu.session.select_section(destination, true) {
            eprintln!("warning: {error}");
            return;
        }
        let mode = gpu.camera.mode;
        gpu.camera.reset(bounds);
        gpu.camera.mode = mode;
        gpu.bounds = bounds;
        gpu.viewpoint_cursor = None;
        gpu.sync_camera();
        println!("section {destination}");
        self.refresh_title();
    }

    /// Enters the current section's next recovered viewpoint at its exact
    /// recovered position and initial yaw, exactly like the museum.
    fn cycle_viewpoint(&mut self) {
        let Some(gpu) = self.gpu.as_mut() else {
            return;
        };
        let section = gpu.session.section_index();
        let count = gpu
            .session
            .level_map()
            .sections
            .get(section)
            .map_or(0, |section| section.viewpoints.len());
        if count == 0 {
            println!("section {section} has no recovered viewpoints");
            return;
        }
        let viewpoint = gpu
            .viewpoint_cursor
            .map_or(0, |current| (current + 1) % count);
        let bounds = gpu
            .renderer
            .partitions()
            .and_then(|partitions| partitions.section(section))
            .map(|partition| partition.bounds)
            .unwrap_or(gpu.bounds);
        if let Err(error) = gpu.session.enter_viewpoint(section, viewpoint) {
            eprintln!("warning: {error}");
            return;
        }
        let pose = gpu.session.camera();
        gpu.camera.apply_inspection_pose(bounds, pose);
        gpu.bounds = bounds;
        gpu.viewpoint_cursor = Some(viewpoint);
        gpu.sync_camera();
        println!("section {section} viewpoint {viewpoint}");
    }
}

impl GpuHost {
    fn sync_camera(&mut self) {
        self.session.update_camera(self.camera.inspection_pose());
    }

    fn resize(&mut self, width: u32, height: u32) {
        let (width, height) = stalker_scene::fit_render_target(
            width,
            height,
            self.device.limits().max_texture_dimension_2d,
        );
        if width != self.config.width || height != self.config.height {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.device, &self.config);
            self.depth = DepthTexture::new(&self.device, width, height, "stalker-desktop depth");
        }
    }

    /// The museum's per-frame update: animation clock, fly locomotion, and the
    /// canonical camera write-back into the shared session.
    fn update(&mut self) {
        let now = Instant::now();
        let delta = self
            .last_frame
            .map(|last| (now - last).as_secs_f32().min(0.1))
            .unwrap_or(0.0);
        self.last_frame = Some(now);
        if self.animation_playing && delta > 0.0 {
            let mut animation_time_ms =
                self.session.animation_time_milliseconds() + delta * 1_000.0;
            if let Some(duration) = self
                .animation_duration_ms
                .filter(|duration| *duration > 0.0)
            {
                animation_time_ms = animation_time_ms.rem_euclid(duration);
            }
            self.session.set_animation_time(animation_time_ms);
        }
        for pose in self.level_exhibit.archival_poses(
            self.session.animation_time_milliseconds(),
            stalker_engine::ENEMY_MOVEMENT_CYCLE_MILLIS,
        ) {
            self.renderer
                .set_primitive_hidden(pose.primitive_index, pose.hidden);
            self.renderer
                .set_live_phase_offset_ms(pose.primitive_index, pose.phase_offset_ms);
        }
        // Locomotion follows the cursor grab, not the mode alone: after Esc
        // hands the mouse back the visitor is still in fly, but the scene has
        // no claim on their keyboard until they click to take it again.
        if self.camera.fly_input_active() && delta > 0.0 {
            let forward = self.camera.forward();
            let right = forward.cross(self.camera.up).normalize_or_zero();
            let mut movement = glam::Vec3::ZERO;
            if self.pressed.contains(&KeyCode::KeyW) {
                movement += forward;
            }
            if self.pressed.contains(&KeyCode::KeyS) {
                movement -= forward;
            }
            if self.pressed.contains(&KeyCode::KeyD) {
                movement += right;
            }
            if self.pressed.contains(&KeyCode::KeyA) {
                movement -= right;
            }
            if self.pressed.contains(&KeyCode::KeyE) {
                movement += self.camera.up;
            }
            if self.pressed.contains(&KeyCode::KeyQ) {
                movement -= self.camera.up;
            }
            let boost = if self.pressed.contains(&KeyCode::ShiftLeft)
                || self.pressed.contains(&KeyCode::ShiftRight)
            {
                4.0
            } else {
                1.0
            };
            let speed_scale =
                fly_speed_scale(Some(self.renderer.scene().up_axis), self.camera.radius);
            self.camera.position += movement.normalize_or_zero()
                * speed_scale
                * FLY_KEYBOARD_RADII_PER_SECOND
                * boost
                * delta;
            let pointer_direction = fly_pointer_direction(self.fly_pointer_buttons);
            self.camera.position +=
                forward * speed_scale * FLY_POINTER_RADII_PER_SECOND * pointer_direction * delta;
        }
        self.sync_camera();
    }

    fn frame_params(&self) -> SceneFrameParams {
        let aspect = self.config.width as f32 / self.config.height.max(1) as f32;
        SceneFrameParams {
            view: CameraView {
                view_projection: self
                    .camera
                    .scoped_matrix(aspect, self.renderer.far_clip_radius()),
                eye_position: self.camera.position,
                up: self.camera.up,
            },
            screen_axes: self.camera.screen_axes(),
            show_back_faces: self.show_back_faces,
            active_section: Some(self.session.section_index()),
            animation_time_ms: self.session.animation_time_milliseconds(),
        }
    }

    fn render(&mut self) {
        self.update();
        let frame_params = self.frame_params();
        self.renderer.prepare(&self.queue, &frame_params);
        let frame = match self.surface.get_current_texture() {
            Ok(frame) => frame,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(&self.device, &self.config);
                return;
            }
            Err(_) => return,
        };
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("stalker-desktop frame"),
            });
        self.renderer
            .encode(&mut encoder, &view, &self.depth, &frame_params);
        self.queue.submit(Some(encoder.finish()));
        frame.present();
    }
}

impl ApplicationHandler for HostApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attributes = Window::default_attributes()
            .with_title(self.window_title())
            .with_inner_size(LogicalSize::new(880.0, 1040.0));
        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(error) => {
                eprintln!("error: cannot create a window: {error}");
                event_loop.exit();
                return;
            }
        };
        match self.initialize_gpu(Arc::clone(&window)) {
            Ok(gpu) => {
                self.window = Some(window);
                self.gpu = Some(gpu);
                // A native window has no trusted-gesture rule, so this host
                // can do what the browser museum cannot: hand the visitor the
                // scene's controls the instant it opens, in the same fly mode
                // a museum level exhibit opens in. Esc gives the mouse back.
                self.set_fly_mode(true);
            }
            Err(error) => {
                eprintln!("error: {error}");
                event_loop.exit();
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(gpu) = self.gpu.as_mut() {
                    gpu.resize(size.width, size.height);
                }
            }
            WindowEvent::Focused(false) => {
                // Losing focus loses the grab; drop the capture with it so a
                // returning visitor is not looked around by a stray motion
                // event. The fly intent survives, as it does across Esc.
                self.release_cursor();
                if let Some(gpu) = self.gpu.as_mut() {
                    gpu.drag_button = None;
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(code) = event.physical_key else {
                    return;
                };
                let Some(gpu) = self.gpu.as_mut() else {
                    return;
                };
                match event.state {
                    ElementState::Pressed => {
                        let fresh = gpu.pressed.insert(code);
                        if !fresh {
                            return;
                        }
                        match code {
                            // Esc hands the mouse back, exactly like the
                            // browser's pointer-lock release. It does not
                            // leave fly: the next click resumes flight, and
                            // Tab is the deliberate way out.
                            KeyCode::Escape => self.release_cursor(),
                            KeyCode::Tab => {
                                let fly = self
                                    .gpu
                                    .as_ref()
                                    .is_some_and(|gpu| gpu.camera.mode == CameraMode::Orbit);
                                self.set_fly_mode(fly);
                            }
                            KeyCode::KeyR | KeyCode::KeyF => {
                                let bounds = gpu.renderer.framing_bounds(gpu.bounds);
                                gpu.camera.reset(bounds);
                                gpu.sync_camera();
                            }
                            KeyCode::KeyL => {
                                // Museum semantics: switching scope applies its
                                // default sky visibility and leaves the camera
                                // exactly where it is, so flight is seamless.
                                let scope = match gpu.renderer.render_scope() {
                                    RenderScope::Section => RenderScope::Level,
                                    RenderScope::Level => RenderScope::Section,
                                };
                                match gpu.renderer.set_render_scope(scope) {
                                    Ok(()) => println!(
                                        "render scope: {}",
                                        match scope {
                                            RenderScope::Section => "section",
                                            RenderScope::Level => "level",
                                        }
                                    ),
                                    Err(error) => eprintln!("warning: {error}"),
                                }
                            }
                            KeyCode::KeyB => gpu.show_back_faces = !gpu.show_back_faces,
                            KeyCode::Space => gpu.animation_playing = !gpu.animation_playing,
                            KeyCode::BracketRight | KeyCode::PageDown => self.step_section(1),
                            KeyCode::BracketLeft | KeyCode::PageUp => self.step_section(-1),
                            KeyCode::KeyV => self.cycle_viewpoint(),
                            _ => {}
                        }
                    }
                    ElementState::Released => {
                        gpu.pressed.remove(&code);
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                // The click that takes the mouse back after Esc only takes it
                // back -- the museum's rule, so the two hosts read the same
                // way and neither charges a step for starting to look.
                if state == ElementState::Pressed
                    && self.gpu.as_ref().is_some_and(|gpu| {
                        gpu.camera.mode == CameraMode::Fly && !gpu.camera.pointer_captured
                    })
                {
                    if let Some(gpu) = self.gpu.as_mut() {
                        gpu.drag_button = Some(button);
                    }
                    self.capture_cursor();
                    return;
                }
                let Some(gpu) = self.gpu.as_mut() else {
                    return;
                };
                let bit = match button {
                    MouseButton::Left => 1,
                    MouseButton::Right => 2,
                    _ => 0,
                };
                match state {
                    ElementState::Pressed => {
                        gpu.drag_button = Some(button);
                        gpu.fly_pointer_buttons |= bit;
                        if gpu.camera.fly_input_active() {
                            // A short click can begin and end between frames;
                            // give it the museum's small deterministic step.
                            let direction = match button {
                                MouseButton::Left => 1.0,
                                MouseButton::Right => -1.0,
                                _ => 0.0,
                            };
                            let forward = gpu.camera.forward();
                            let distance = fly_speed_scale(
                                Some(gpu.renderer.scene().up_axis),
                                gpu.camera.radius,
                            ) * FLY_POINTER_CLICK_RADII
                                * direction;
                            gpu.camera.position += forward * distance;
                            gpu.camera.target = gpu.camera.position + forward * gpu.camera.distance;
                        }
                    }
                    ElementState::Released => {
                        gpu.drag_button = None;
                        gpu.fly_pointer_buttons &= !bit;
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let Some(gpu) = self.gpu.as_mut() else {
                    return;
                };
                let current = Vec2::new(position.x as f32, position.y as f32);
                let delta = gpu
                    .last_cursor
                    .map(|last| current - last)
                    .unwrap_or(Vec2::ZERO);
                gpu.last_cursor = Some(current);
                if gpu.camera.mode == CameraMode::Fly {
                    return;
                }
                match gpu.drag_button {
                    Some(MouseButton::Left) => {
                        gpu.camera.orbit_drag(delta.x, delta.y);
                    }
                    Some(MouseButton::Right) => {
                        // Pan in the scene's own screen plane, like the museum.
                        let axes = gpu.camera.screen_axes();
                        let scale = gpu.camera.distance * 0.0018;
                        gpu.camera.target += (-axes.right * delta.x + axes.up * delta.y) * scale;
                        gpu.camera.update_orbit_position();
                    }
                    _ => {}
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let Some(gpu) = self.gpu.as_mut() else {
                    return;
                };
                if gpu.camera.mode != CameraMode::Orbit {
                    return;
                }
                // Match the museum's exponential zoom; a browser wheel notch
                // reports ~100 DOM units, winit reports 1 line.
                let scroll = match delta {
                    MouseScrollDelta::LineDelta(_, y) => -y * 100.0,
                    MouseScrollDelta::PixelDelta(position) => -position.y as f32,
                };
                gpu.camera.distance = (gpu.camera.distance * (scroll * 0.001).exp())
                    .clamp(gpu.camera.radius * 0.05, gpu.camera.radius * 100.0);
                gpu.camera.update_orbit_position();
            }
            WindowEvent::RedrawRequested => {
                if let Some(gpu) = self.gpu.as_mut() {
                    gpu.render();
                }
            }
            _ => {}
        }
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: DeviceId,
        event: DeviceEvent,
    ) {
        if let DeviceEvent::MouseMotion { delta } = event {
            if let Some(gpu) = self.gpu.as_mut() {
                // `fly_look` ignores a mouse this host does not hold, so raw
                // motion after Esc cannot turn the view.
                gpu.camera.fly_look(delta.0 as f32, delta.1 as f32);
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self
            .exit_after
            .is_some_and(|limit| self.started.elapsed() >= limit)
        {
            event_loop.exit();
            return;
        }
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    /// Drops every wgpu object while the display connection is still alive.
    ///
    /// `run_app` consumes the event loop, so without this the Wayland display
    /// is destroyed before the GPU state: wgpu's GL/EGL backend then calls
    /// `eglTerminate` against a dead `wl_display`, which the NVIDIA
    /// EGL-Wayland platform answers with a segfault during process exit.
    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        self.gpu = None;
        self.window = None;
    }
}
