//! The native play host: the recovered game slice in a desktop window.
//!
//! Everything gameplay-shaped lives in the shared crates — the engine
//! session, the chrome (menus, narrative, HUD, dialogue), the pose presenter,
//! and the JSR-184 renderer. This module is winit plumbing only: the same
//! `InputCommand` key model as the browser play page (arrows/WASD aim, whose
//! recovered 2/8/10-degree acceleration and paint-frame rate the engine owns
//! so neither host can tie it to a display refresh, Enter/Space/5 fire,
//! Q/Escape and E soft keys, R reload, T first aid, Z PDA, 0/X back through
//! the standing connection, P pause, F/F11 fullscreen, F5 save), an
//! offscreen 176x208 logical canvas, and the letterboxed integer-scale
//! presentation.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{
    DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Fullscreen, Window, WindowId};

use stalker_content::ContentDatabase;
use stalker_desktop::{load_game, NativePlay, PlayHostAction};
use stalker_engine::{AimKey, InputCommand, InspectionCamera, SaveGame};
use stalker_gpu::{
    CameraView, DepthTexture, LevelSceneRenderer, OverlayRenderer, RgbaImage, SceneFrameParams,
};
use stalker_present::driver::ResidentLevel;
use stalker_present::screens::ChromeInput;
use stalker_present::{up_axis_vector, Camera, GameFrame, LogicalCanvas};

const LOGICAL_WIDTH: u32 = stalker_present::FAITHFUL_LOGICAL_WIDTH;
const LOGICAL_HEIGHT: u32 = stalker_present::FAITHFUL_LOGICAL_HEIGHT;
/// The page's pointer-aim scale.
const MOUSE_DEGREES_PER_PIXEL: f32 = 0.15;

/// The settings record beside the save file: three ASCII digits
/// (`sound``vibration``aim assist`, each 0/1).
fn settings_file(save_file: &Path) -> std::path::PathBuf {
    save_file.with_extension("settings")
}

/// The persisted profile record: sound, vibration, and modern aim assist as
/// 0/1 digits followed by the chosen language tag.
///
/// The language is returned only when the record actually names one. Older
/// records are shorter: a two-digit one has aim assist and auto reload off, a
/// three-digit one has auto reload off, and both leave their following
/// language tag intact. Whether the tag names a language this content offers
/// is the content's question, not this file's, and the load answers it.
fn read_settings(path: &Path) -> (bool, bool, bool, bool, bool, bool, Option<String>) {
    match std::fs::read_to_string(path) {
        Ok(text) => {
            let text = text.trim();
            let mut digits = text.chars();
            let sound = digits.next() != Some('0');
            let vibration = digits.next() != Some('0');
            // Each later flag is optional: an older, shorter record simply
            // lacks it. Absent flags read as off, except recoil — recovered
            // behaviour, kept on rather than silently turned off.
            let mut flag = |absent: bool| match digits.clone().next() {
                Some(digit @ ('0' | '1')) => {
                    digits.next();
                    digit == '1'
                }
                _ => absent,
            };
            let aim_assist = flag(false);
            let auto_reload = flag(false);
            let recoil = flag(true);
            let auto_pickup = flag(false);
            let tag = digits.as_str();
            let tag = (!tag.is_empty()).then(|| tag.to_owned());
            (
                sound,
                vibration,
                aim_assist,
                auto_reload,
                recoil,
                auto_pickup,
                tag,
            )
        }
        Err(_) => (true, true, false, false, true, false, None),
    }
}

pub fn run(
    content: Arc<ContentDatabase>,
    level_id: &str,
    save_file: &Path,
    exit_after: Option<std::time::Duration>,
) -> ExitCode {
    let loaded = match load_game(&content, level_id) {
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
        "{level_id}: live game, {} sections, {} resident primitives",
        loaded.assembled.partitions.sections.len(),
        loaded.assembled.scene.primitives.len(),
    );
    let save_slot = match std::fs::read(save_file) {
        Ok(bytes) => match SaveGame::from_bytes(&bytes) {
            Ok(save) => Some(save),
            Err(error) => {
                eprintln!("warning: cannot read {}: {error}", save_file.display());
                None
            }
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => {
            eprintln!("warning: cannot read {}: {error}", save_file.display());
            None
        }
    };
    let mut play = match NativePlay::new(
        Arc::clone(&content),
        level_id,
        ResidentLevel::of_bundle(&loaded.bundle),
        &loaded.assembled,
        loaded.session,
        save_slot,
    ) {
        Ok(play) => play,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::FAILURE;
        }
    };
    // The persisted sound/vibration record (the RMS settings equivalent):
    // two ASCII digits beside the save file. Absent means the recovered
    // defaults (both on), which routes the boot through the ENABLE_SOUND
    // confirmation exactly as the original asks.
    let (sound, vibration, aim_assist, auto_reload, recoil, auto_pickup, locale) =
        read_settings(&settings_file(save_file));
    play.set_settings(
        sound,
        vibration,
        aim_assist,
        auto_reload,
        recoil,
        auto_pickup,
    );
    if let Some(locale) = locale {
        if let Err(error) = play.set_locale(&locale) {
            eprintln!("warning: {error}; staying on {}", play.locale());
        }
    }
    // The audible endpoint: every track is PCM this project decoded, played
    // in-process through the sound card. The five effects come from the
    // shared 3GPP AMR-NB decoder and the menu music from the shared
    // synthesizer. The packaged browser derives compact audio from that code
    // at build time instead. A missing device or a preparation failure
    // degrades to counted-but-silent.
    match stalker_desktop::audio::NativeAudioSink::new(&content) {
        Ok(sink) => play.set_audio_sink(Box::new(sink)),
        Err(error) => eprintln!("warning: audio is silent (counting only): {error}"),
    }
    let event_loop = match EventLoop::new() {
        Ok(event_loop) => event_loop,
        Err(error) => {
            eprintln!(
                "error: cannot reach a display server (Wayland/X11): {error}\n\
                 the game itself imported and assembled successfully; the headless\n\
                 play test (`cargo test -p stalker-desktop --test native_play`)\n\
                 proves the shared play path without a window."
            );
            return ExitCode::FAILURE;
        }
    };
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut host = PlayApp {
        level_name: level_id.to_owned(),
        save_file: save_file.to_owned(),
        pending_boot: Some((loaded.assembled, play)),
        window: None,
        gpu: None,
        started: Instant::now(),
        exit_after,
    };
    match event_loop.run_app(&mut host) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: event loop failed: {error}");
            ExitCode::FAILURE
        }
    }
}

type Assembled = stalker_scene::compose::AssembledLevelScene<stalker_desktop::TextureHandle>;

struct PlayGpu {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    renderer: LevelSceneRenderer,
    depth: DepthTexture,
    /// The fixed 176x208 logical canvas the scene and chrome render into
    /// (the texture is kept alive alongside its view).
    _logical_color: wgpu::Texture,
    logical_view: wgpu::TextureView,
    chrome_overlay: OverlayRenderer,
    presenter: OverlayRenderer,
    logical_bind_group: wgpu::BindGroup,
    play: NativePlay,
    camera: Camera,
    pending: Vec<InputCommand>,
    /// Which physical keys are currently down. The recovered hold timing and
    /// its 200 ms acceleration threshold belong to the engine; this only
    /// stops a repeat or a duplicate binding from re-sending an edge.
    held_aim: std::collections::HashSet<KeyCode>,
    pointer_yaw: f32,
    pointer_pitch: f32,
    cursor_grabbed: bool,
    paused: bool,
    last_frame: Option<GameFrame>,
    started: Instant,
}

struct PlayApp {
    level_name: String,
    save_file: PathBuf,
    pending_boot: Option<(Assembled, NativePlay)>,
    window: Option<Arc<Window>>,
    gpu: Option<PlayGpu>,
    started: Instant,
    exit_after: Option<std::time::Duration>,
}

fn chrome_input_for(code: KeyCode) -> Option<ChromeInput> {
    Some(match code {
        KeyCode::ArrowLeft | KeyCode::KeyA | KeyCode::Digit4 => ChromeInput::Left,
        KeyCode::ArrowRight | KeyCode::KeyD | KeyCode::Digit6 => ChromeInput::Right,
        KeyCode::ArrowUp | KeyCode::KeyW | KeyCode::Digit2 => ChromeInput::Up,
        KeyCode::ArrowDown | KeyCode::Digit8 => ChromeInput::Down,
        KeyCode::KeyS => ChromeInput::Sort,
        KeyCode::KeyZ => ChromeInput::OpenPda,
        KeyCode::Enter | KeyCode::Space | KeyCode::NumpadEnter | KeyCode::Digit5 => {
            ChromeInput::Fire
        }
        KeyCode::Escape | KeyCode::KeyQ | KeyCode::F1 => ChromeInput::SoftLeft,
        KeyCode::KeyE | KeyCode::F2 => ChromeInput::SoftRight,
        _ => return None,
    })
}

/// The recovered directional key a physical key binds to, if any.
fn aim_key_for(code: KeyCode) -> Option<AimKey> {
    Some(match code {
        KeyCode::ArrowLeft | KeyCode::KeyA | KeyCode::Digit4 => AimKey::Left,
        KeyCode::ArrowRight | KeyCode::KeyD | KeyCode::Digit6 => AimKey::Right,
        KeyCode::ArrowUp | KeyCode::KeyW | KeyCode::Digit2 => AimKey::Up,
        KeyCode::ArrowDown | KeyCode::KeyS | KeyCode::Digit8 => AimKey::Down,
        _ => return None,
    })
}

fn is_direction(input: ChromeInput) -> bool {
    matches!(
        input,
        ChromeInput::Left
            | ChromeInput::Right
            | ChromeInput::Up
            | ChromeInput::Down
            | ChromeInput::Sort
    )
}

impl PlayGpu {
    fn wall_now(&self) -> i64 {
        self.started.elapsed().as_millis() as i64
    }

    /// Releases every held direction key, as the recovered `hideNotify`
    /// arm does when the canvas loses the screen.
    fn release_held_aim(&mut self) {
        for code in std::mem::take(&mut self.held_aim) {
            if let Some(key) = aim_key_for(code) {
                self.pending.push(InputCommand::AimKey {
                    key,
                    pressed: false,
                });
            }
        }
    }

    fn apply_frame(&mut self, frame: &GameFrame) {
        for pose in self.play.frame_poses(frame) {
            self.renderer
                .set_primitive_hidden(pose.primitive_index, pose.hidden);
            self.renderer
                .set_live_phase_offset_ms(pose.primitive_index, pose.phase_offset_ms);
            if let Some(translation) = pose.translation {
                self.renderer
                    .set_live_translation(pose.primitive_index, translation);
            }
            if let Some(orientation) = pose.orientation {
                self.renderer
                    .set_live_orientation(pose.primitive_index, orientation);
            }
        }
        let bounds = self
            .renderer
            .partitions()
            .and_then(|partitions| partitions.section(frame.section_index))
            .map(|partition| partition.bounds)
            .unwrap_or(self.renderer.scene().bounds);
        self.camera.apply_inspection_pose(
            bounds,
            InspectionCamera {
                position: frame.camera.position,
                yaw_degrees: frame.camera.yaw_degrees,
                pitch_degrees: frame.camera.pitch_degrees,
                free_flight: false,
            },
        );
        self.camera.vertical_fov_degrees = frame.camera.vertical_fov_degrees;
        self.last_frame = Some(frame.clone());
    }

    /// Re-assembles and re-uploads the level the live session moved to, then
    /// hands the new composition to the driver. The session is untouched:
    /// this replaces geometry, not the campaign.
    fn reload_level(&mut self) -> Result<(), String> {
        let content = Arc::clone(self.play.content());
        let (bundle, assembled, warnings) = stalker_desktop::assemble_live_level_with_letov(
            &content,
            &self.play.session,
            self.play.letov_presentation_active(),
        )
        .map_err(|error| error.to_string())?;
        for warning in warnings {
            eprintln!("warning: {warning}");
        }
        let interactive_bounds = assembled.interactive_character_bounds();
        let presenter = self.play.presenter_for(&assembled);
        let resident = ResidentLevel::of_bundle(&bundle);
        println!(
            "{}: live game, {} sections, {} resident primitives",
            bundle.level.as_str(),
            assembled.partitions.sections.len(),
            assembled.scene.primitives.len(),
        );
        let images = assembled
            .texture_images
            .iter()
            .map(|image| image.as_deref())
            .collect::<Vec<Option<&RgbaImage>>>();
        let scene_bounds = assembled.scene.bounds;
        let up_axis = assembled.scene.up_axis;
        let renderer = LevelSceneRenderer::new(
            &self.device,
            &self.queue,
            wgpu::TextureFormat::Rgba8Unorm,
            assembled.scene,
            assembled.live_primitives,
            assembled.sky_primitives,
            Some(assembled.partitions),
            &images,
            "stalker-play",
        )
        .map_err(|error| error.to_string())?;
        self.renderer = renderer;
        self.camera = Camera::new(scene_bounds, up_axis_vector(up_axis));
        self.last_frame = None;
        self.play
            .adopt_level(resident, presenter, interactive_bounds);
        Ok(())
    }

    fn render(&mut self, window: &Window) {
        // Input -> engine commands.
        // The pointer path stays host-side: its delta is already an amount
        // of movement rather than a rate, so it does not belong to the
        // recovered paint-frame cadence the key model runs on.
        if self.play.gameplay_active() && !self.play.captures_input() {
            let yaw = self.pointer_yaw;
            let pitch = self.pointer_pitch;
            self.pointer_yaw = 0.0;
            self.pointer_pitch = 0.0;
            if yaw != 0.0 || pitch != 0.0 {
                self.pending.push(InputCommand::Aim {
                    yaw_delta: yaw,
                    pitch_delta: pitch,
                });
            }
        } else {
            self.pointer_yaw = 0.0;
            self.pointer_pitch = 0.0;
            self.pending.clear();
            self.held_aim.clear();
            self.play.session.release_aim_keys();
        }
        let wall_now = self.wall_now();
        let commands: Vec<InputCommand> = self.pending.drain(..).collect();
        match self
            .play
            .advance(wall_now.max(0) as u64, commands, wall_now)
        {
            Ok(Some(frame)) => self.apply_frame(&frame),
            Ok(None) => {}
            Err(error) => eprintln!("warning: game frame failed: {error}"),
        }
        // The campaign crossed into a level this host has not uploaded (map
        // travel, the kobold jump, or a new game started from another
        // level). Re-assemble and re-upload before anything draws again.
        if let Some(arrived) = self.play.take_level_reload() {
            if let Err(error) = self.reload_level() {
                eprintln!("error: arriving in {} failed: {error}", arrived.as_str());
            }
        }
        window.set_title(&format!(
            "Stalker play ({}) — {}",
            self.play.screen_name(),
            self.play
                .session
                .gameplay()
                .map(|gameplay| format!("section {}", gameplay.current_section))
                .unwrap_or_default(),
        ));

        // Scene + chrome into the logical canvas, then the letterboxed
        // integer-scale presentation.
        let frame_params = SceneFrameParams {
            view: CameraView {
                view_projection: self
                    .camera
                    .matrix(LOGICAL_WIDTH as f32 / LOGICAL_HEIGHT as f32),
                eye_position: self.camera.position,
                up: self.camera.up,
            },
            screen_axes: self.camera.screen_axes(),
            // `configureThirdPersonPlayerMaterials` installs no PolygonMode;
            // JSR-184 therefore keeps its default CULL_BACK. Material-level
            // recovered CULL_NONE exceptions still remain two-sided.
            show_back_faces: false,
            active_section: self
                .last_frame
                .as_ref()
                .map(|frame| frame.section_index)
                .or_else(|| {
                    self.play
                        .session
                        .gameplay()
                        .map(|gameplay| gameplay.current_section)
                }),
            animation_time_ms: self
                .last_frame
                .as_ref()
                .map(|frame| frame.animation_time_milliseconds)
                .unwrap_or(0.0),
        };
        self.renderer.prepare(&self.queue, &frame_params);
        self.chrome_overlay
            .update(&self.queue, self.play.chrome_rgba());
        let surface_frame = match self.surface.get_current_texture() {
            Ok(frame) => frame,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(&self.device, &self.config);
                return;
            }
            Err(_) => return,
        };
        let swap_view = surface_frame.texture.create_view(&Default::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("play frame"),
            });
        self.renderer
            .encode(&mut encoder, &self.logical_view, &self.depth, &frame_params);
        self.chrome_overlay.encode(&mut encoder, &self.logical_view);
        let placement =
            LogicalCanvas::FAITHFUL_N70.fit_integer(self.config.width, self.config.height);
        self.presenter.encode_texture(
            &mut encoder,
            &swap_view,
            &self.logical_bind_group,
            Some([
                placement.x as f32,
                placement.y as f32,
                placement.width as f32,
                placement.height as f32,
            ]),
            Some(wgpu::Color::BLACK),
        );
        self.queue.submit(Some(encoder.finish()));
        surface_frame.present();
    }
}

impl PlayApp {
    fn initialize_gpu(&mut self, window: Arc<Window>) -> Result<PlayGpu, String> {
        let (assembled, play) = self
            .pending_boot
            .take()
            .ok_or("game was already consumed by an earlier window")?;
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let surface = instance
            .create_surface(Arc::clone(&window))
            .map_err(|error| error.to_string())?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .map_err(|error| format!("no compatible GPU adapter: {error}"))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("stalker-play device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: wgpu::MemoryHints::default(),
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            trace: wgpu::Trace::Off,
        }))
        .map_err(|error| error.to_string())?;
        let capabilities = surface.get_capabilities(&adapter);
        // Non-sRGB, like the browser canvas: the shared shader's output is
        // already display-encoded.
        let format = stalker_gpu::display_surface_format(&capabilities.formats);
        let size = window.inner_size();
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: capabilities
                .present_modes
                .iter()
                .copied()
                .find(|mode| *mode == wgpu::PresentMode::Fifo)
                .unwrap_or(capabilities.present_modes[0]),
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
        let images = assembled
            .texture_images
            .iter()
            .map(|image| image.as_deref())
            .collect::<Vec<Option<&RgbaImage>>>();
        let scene_bounds = assembled.scene.bounds;
        let up_axis = assembled.scene.up_axis;
        let renderer = LevelSceneRenderer::new(
            &device,
            &queue,
            wgpu::TextureFormat::Rgba8Unorm,
            assembled.scene,
            assembled.live_primitives,
            assembled.sky_primitives,
            Some(assembled.partitions),
            &images,
            "stalker-play",
        )
        .map_err(|error| error.to_string())?;
        let logical_color = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("play logical canvas"),
            size: wgpu::Extent3d {
                width: LOGICAL_WIDTH,
                height: LOGICAL_HEIGHT,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let logical_view = logical_color.create_view(&wgpu::TextureViewDescriptor::default());
        let chrome_overlay = OverlayRenderer::new(
            &device,
            wgpu::TextureFormat::Rgba8Unorm,
            LOGICAL_WIDTH,
            LOGICAL_HEIGHT,
            "play chrome",
        );
        let presenter = OverlayRenderer::new(
            &device,
            format,
            LOGICAL_WIDTH,
            LOGICAL_HEIGHT,
            "play present",
        );
        let logical_bind_group =
            presenter.texture_bind_group(&device, &logical_view, "play logical");
        let depth = DepthTexture::new(&device, LOGICAL_WIDTH, LOGICAL_HEIGHT, "play depth");
        let camera = Camera::new(scene_bounds, up_axis_vector(up_axis));
        Ok(PlayGpu {
            surface,
            device,
            queue,
            config,
            renderer,
            depth,
            _logical_color: logical_color,
            logical_view,
            chrome_overlay,
            presenter,
            logical_bind_group,
            play,
            camera,
            pending: Vec::new(),
            held_aim: std::collections::HashSet::new(),
            pointer_yaw: 0.0,
            pointer_pitch: 0.0,
            cursor_grabbed: false,
            paused: false,
            last_frame: None,
            started: Instant::now(),
        })
    }

    fn handle_host_actions(&mut self, actions: Vec<PlayHostAction>) {
        for action in actions {
            match action {
                PlayHostAction::RestoreSave => {
                    let Some(gpu) = self.gpu.as_mut() else {
                        continue;
                    };
                    match gpu.play.restore_slot() {
                        Ok(()) => println!("restored {}", self.save_file.display()),
                        Err(error) => eprintln!("warning: restore failed: {error}"),
                    }
                }
                PlayHostAction::PersistSave => {
                    let Some(gpu) = self.gpu.as_mut() else {
                        continue;
                    };
                    match gpu.play.save_slot_bytes().and_then(|bytes| {
                        std::fs::write(&self.save_file, bytes)
                            .map_err(|error| stalker_desktop::DesktopError::new(error.to_string()))
                    }) {
                        Ok(()) => {
                            println!("saved {}", self.save_file.display());
                        }
                        Err(error) => eprintln!("warning: save failed: {error}"),
                    }
                }
                PlayHostAction::SetFullscreen { fullscreen } => {
                    if let Some(window) = &self.window {
                        window.set_fullscreen(fullscreen.then(|| Fullscreen::Borderless(None)));
                    }
                    if let Some(gpu) = self.gpu.as_mut() {
                        gpu.play.flow.set_fullscreen(fullscreen);
                    }
                }
                // The recovered ending clears the player profile, so the
                // stored save goes with it and the menu stops offering
                // Continue on the next boot too.
                PlayHostAction::DiscardSave => {
                    let discarded = match std::fs::remove_file(&self.save_file) {
                        Ok(()) => {
                            println!("erased {}", self.save_file.display());
                            true
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
                        Err(error) => {
                            eprintln!("warning: save erase failed: {error}");
                            false
                        }
                    };
                    if discarded {
                        if let Some(gpu) = self.gpu.as_mut() {
                            gpu.play.discard_slot();
                        }
                    }
                }
                PlayHostAction::PersistSettings {
                    sound,
                    vibration,
                    aim_assist,
                    auto_reload,
                    recoil,
                    auto_pickup,
                    locale,
                } => {
                    let path = settings_file(&self.save_file);
                    let record = format!(
                        "{}{}{}{}{}{}{locale}",
                        i8::from(sound),
                        i8::from(vibration),
                        i8::from(aim_assist),
                        i8::from(auto_reload),
                        i8::from(recoil),
                        i8::from(auto_pickup)
                    );
                    match std::fs::write(&path, record) {
                        Ok(()) => println!("saved settings {}", path.display()),
                        Err(error) => eprintln!("warning: settings save failed: {error}"),
                    }
                }
            }
        }
    }

    fn set_cursor_grab(&mut self, grab: bool) {
        let Some(window) = &self.window else {
            return;
        };
        let Some(gpu) = self.gpu.as_mut() else {
            return;
        };
        if grab {
            let grabbed = window
                .set_cursor_grab(CursorGrabMode::Locked)
                .or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined));
            if grabbed.is_ok() {
                window.set_cursor_visible(false);
                gpu.cursor_grabbed = true;
            }
        } else {
            let _ = window.set_cursor_grab(CursorGrabMode::None);
            window.set_cursor_visible(true);
            gpu.cursor_grabbed = false;
        }
    }
}

impl ApplicationHandler for PlayApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attributes = Window::default_attributes()
            .with_title(format!("Stalker play {}", self.level_name))
            .with_inner_size(LogicalSize::new(
                (LOGICAL_WIDTH * 3) as f64,
                (LOGICAL_HEIGHT * 3) as f64,
            ));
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
                    gpu.config.width = size.width.max(1);
                    gpu.config.height = size.height.max(1);
                    gpu.surface.configure(&gpu.device, &gpu.config);
                }
            }
            WindowEvent::Focused(false) => {
                if let Some(gpu) = self.gpu.as_mut() {
                    gpu.release_held_aim();
                    // The recovered hideNotify behavior: losing the canvas
                    // stops whatever is sounding.
                    gpu.play.host_focus_lost();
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
                        if event.repeat {
                            return;
                        }
                        if event
                            .text
                            .as_deref()
                            .is_some_and(|text| gpu.play.menu_text_input(text))
                        {
                            return;
                        }
                        let wall_now = gpu.wall_now();
                        if let Some(input) = chrome_input_for(code) {
                            // The chrome flow first; in free play the
                            // directional keys stay with the recovered aim
                            // model.
                            if gpu.play.captures_input() || !is_direction(input) {
                                let mut pending = std::mem::take(&mut gpu.pending);
                                let actions = gpu.play.chrome_input(input, &mut pending, wall_now);
                                gpu.pending = pending;
                                match actions {
                                    Ok(actions) => self.handle_host_actions(actions),
                                    Err(error) => eprintln!("warning: {error}"),
                                }
                                return;
                            }
                            // Only the edge: the engine stamps the hold and
                            // owns the recovered acceleration threshold.
                            if let Some(key) = aim_key_for(code) {
                                if gpu.held_aim.insert(code) {
                                    gpu.pending
                                        .push(InputCommand::AimKey { key, pressed: true });
                                }
                            }
                            return;
                        }
                        match code {
                            KeyCode::KeyR => gpu.pending.push(InputCommand::Reload),
                            KeyCode::KeyC => gpu.pending.push(InputCommand::ToggleZoom),
                            KeyCode::KeyT => gpu.pending.push(InputCommand::UseFirstAid),
                            // The recovered digit-0 arm: back through the
                            // connection the player stands on (its own aim
                            // window is degenerate, so FIRE can never
                            // re-enter it).
                            KeyCode::Digit0 | KeyCode::KeyX => {
                                gpu.pending.push(InputCommand::EnterCurrentConnection);
                            }
                            KeyCode::KeyP => {
                                gpu.paused = !gpu.paused;
                                let paused = gpu.paused;
                                gpu.pending.push(InputCommand::Pause { paused });
                            }
                            KeyCode::KeyF | KeyCode::F11 => {
                                // The fullscreen binding Help lists; the key
                                // and the settings row share one outcome, and
                                // the chrome learns it either way.
                                if let Some(window) = &self.window {
                                    let fullscreen = window.fullscreen().is_none();
                                    window.set_fullscreen(
                                        fullscreen.then(|| Fullscreen::Borderless(None)),
                                    );
                                    gpu.play.flow.set_fullscreen(fullscreen);
                                }
                            }
                            KeyCode::F5 => {
                                let bytes = gpu.play.session.save().to_bytes();
                                match bytes.and_then(|bytes| {
                                    std::fs::write(&self.save_file, bytes).map_err(|error| {
                                        stalker_engine::EngineError::Save(error.to_string())
                                    })
                                }) {
                                    Ok(()) => println!("saved {}", self.save_file.display()),
                                    Err(error) => eprintln!("warning: save failed: {error}"),
                                }
                            }
                            _ => {}
                        }
                    }
                    ElementState::Released => {
                        if gpu.held_aim.remove(&code) {
                            if let Some(key) = aim_key_for(code) {
                                gpu.pending.push(InputCommand::AimKey {
                                    key,
                                    pressed: false,
                                });
                            }
                        }
                    }
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                let Some(gpu) = self.gpu.as_mut() else {
                    return;
                };
                let playing = gpu.play.screen_name() == "playing";
                let grabbed = gpu.cursor_grabbed;
                if playing && !grabbed {
                    self.set_cursor_grab(true);
                    return;
                }
                if playing {
                    gpu.pending.push(InputCommand::Fire);
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Right,
                ..
            } => {
                let Some(gpu) = self.gpu.as_mut() else {
                    return;
                };
                let wall_now = gpu.wall_now();
                let mut pending = std::mem::take(&mut gpu.pending);
                let actions = gpu
                    .play
                    .chrome_input(ChromeInput::SoftRight, &mut pending, wall_now);
                gpu.pending = pending;
                match actions {
                    Ok(actions) => self.handle_host_actions(actions),
                    Err(error) => eprintln!("warning: {error}"),
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Middle,
                ..
            } => {
                let Some(gpu) = self.gpu.as_mut() else {
                    return;
                };
                let wall_now = gpu.wall_now();
                let mut pending = std::mem::take(&mut gpu.pending);
                let actions = gpu
                    .play
                    .chrome_input(ChromeInput::SoftLeft, &mut pending, wall_now);
                gpu.pending = pending;
                match actions {
                    Ok(actions) => self.handle_host_actions(actions),
                    Err(error) => eprintln!("warning: {error}"),
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let Some(gpu) = self.gpu.as_mut() else {
                    return;
                };
                if !gpu.play.captures_input() {
                    return;
                }
                let vertical = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(position) => position.y as f32,
                };
                let input = if vertical > 0.0 {
                    ChromeInput::ScrollPrevious
                } else if vertical < 0.0 {
                    ChromeInput::ScrollNext
                } else {
                    return;
                };
                let wall_now = gpu.wall_now();
                let mut pending = std::mem::take(&mut gpu.pending);
                let actions = gpu.play.chrome_input(input, &mut pending, wall_now);
                gpu.pending = pending;
                match actions {
                    Ok(actions) => self.handle_host_actions(actions),
                    Err(error) => eprintln!("warning: {error}"),
                }
            }
            WindowEvent::RedrawRequested => {
                let window = self.window.clone();
                if let (Some(gpu), Some(window)) = (self.gpu.as_mut(), window) {
                    gpu.render(&window);
                }
                // Host actions the frame produced rather than a key: the
                // recovered ending's profile erase.
                let actions = self
                    .gpu
                    .as_mut()
                    .map(|gpu| gpu.play.take_host_actions())
                    .unwrap_or_default();
                if !actions.is_empty() {
                    self.handle_host_actions(actions);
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
                if gpu.cursor_grabbed {
                    // Mouse left looks left (positive recovered yaw), mouse
                    // up aims up (positive recovered pitch) — the page's
                    // exact mapping.
                    gpu.pointer_yaw -= delta.0 as f32 * MOUSE_DEGREES_PER_PIXEL;
                    gpu.pointer_pitch -= delta.1 as f32 * MOUSE_DEGREES_PER_PIXEL;
                }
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

    /// Report what became of the recovered vibration requests, then drop
    /// wgpu state before the display connection dies (see the inspection
    /// host's exiting note).
    ///
    /// The session's last word on haptics, because a request that never
    /// reached hardware must leave a trace somewhere a player can see. The
    /// counts stay honest on a machine with no vibrator: they say refused,
    /// and they say why.
    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(gpu) = self.gpu.as_ref() {
            if let Some(report) = gpu.play.vibration_report() {
                if report.requested > 0 || report.refusal.is_some() {
                    println!("{}", report.summary());
                }
            }
        }
        self.gpu = None;
        self.window = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_s_is_inventory_sort_and_remains_a_free_play_direction() {
        let input = chrome_input_for(KeyCode::KeyS).expect("S has a chrome binding");
        assert_eq!(input, ChromeInput::Sort);
        assert!(
            is_direction(input),
            "free play still routes S to backward aim"
        );
    }
}
