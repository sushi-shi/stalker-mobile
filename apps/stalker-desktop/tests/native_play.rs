//! Headless native evidence for the desktop play mode.
//!
//! Drives the exact shared path the `--play` host uses — `load_game`,
//! `NativePlay`, `LevelSceneRenderer` plus the chrome `OverlayRenderer` on
//! the 176x208 logical canvas — with engine `InputCommand`s, and asserts
//! both state and pixels to the same standard as the browser play test:
//! recovered menu -> narrative -> gameplay flow, exact recovered health-bar
//! colors at the recovered coordinates, ammo readout changes after firing,
//! the recovered section transition through the aimed connection, and the
//! recovered dialogue screen on l1 where the composited GPU frame must be
//! byte-identical to the CPU chrome reference. Canary PNGs land in
//! `CARGO_TARGET_TMPDIR`.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use stalker_desktop::{import_content, load_game, NativePlay};
use stalker_engine::{InputCommand, InspectionCamera};
use stalker_gpu::{
    CameraView, DepthTexture, LevelSceneRenderer, OverlayRenderer, RgbaImage, SceneFrameParams,
};
use stalker_present::driver::ResidentLevel;
use stalker_present::screens::ChromeInput;
use stalker_present::{up_axis_vector, Camera, GameFrame};

const WIDTH: u32 = 176;
const HEIGHT: u32 = 208;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

// The llvmpipe Vulkan driver is not safe under several independent wgpu
// devices driven concurrently by this test process. Each GPU-backed test owns
// this guard for its full lifetime, which also permits one test to replace a
// harness without trying to acquire the non-reentrant lock twice.
static GPU_TEST_LOCK: Mutex<()> = Mutex::new(());

fn gpu_test_lock() -> MutexGuard<'static, ()> {
    GPU_TEST_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn jar_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_originals/nokia-n70_ru.jar")
}

struct Offscreen {
    device: wgpu::Device,
    queue: wgpu::Queue,
    depth: DepthTexture,
}

impl Offscreen {
    fn new() -> Self {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))
        .expect("a native wgpu adapter (hardware Vulkan/GL or llvmpipe) is required");
        eprintln!(
            "headless play adapter: {} ({:?})",
            adapter.get_info().name,
            adapter.get_info().backend
        );
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("native play device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: wgpu::MemoryHints::default(),
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            trace: wgpu::Trace::Off,
        }))
        .expect("device");
        let depth = DepthTexture::new(&device, WIDTH, HEIGHT, "native play depth");
        Self {
            device,
            queue,
            depth,
        }
    }

    /// One composited frame — scene pass plus chrome overlay — read back as
    /// tightly packed RGBA, exactly what the play host presents.
    fn capture(
        &self,
        renderer: &LevelSceneRenderer,
        overlay: &OverlayRenderer,
        frame: &SceneFrameParams,
        chrome_rgba: &[u8],
    ) -> Vec<u8> {
        renderer.prepare(&self.queue, frame);
        overlay.update(&self.queue, chrome_rgba);
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("native play color"),
            size: wgpu::Extent3d {
                width: WIDTH,
                height: HEIGHT,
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
        let bytes_per_row = WIDTH * 4;
        let padded = bytes_per_row.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native play readback"),
            size: u64::from(padded) * u64::from(HEIGHT),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("native play encoder"),
            });
        renderer.encode(&mut encoder, &view, &self.depth, frame);
        overlay.encode(&mut encoder, &view);
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d {
                width: WIDTH,
                height: HEIGHT,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));
        let slice = readback.slice(..);
        let (sender, receiver) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        receiver
            .recv()
            .expect("map callback")
            .expect("readback map");
        let mapped = slice.get_mapped_range();
        let mut rgba = Vec::with_capacity((bytes_per_row * HEIGHT) as usize);
        for row in mapped.chunks_exact(padded as usize) {
            rgba.extend_from_slice(&row[..bytes_per_row as usize]);
        }
        drop(mapped);
        readback.unmap();
        rgba
    }
}

fn pixel(rgba: &[u8], x: u32, y: u32) -> u32 {
    let offset = ((y * WIDTH + x) * 4) as usize;
    (u32::from(rgba[offset]) << 16)
        | (u32::from(rgba[offset + 1]) << 8)
        | u32::from(rgba[offset + 2])
}

fn save_png(name: &str, rgba: &[u8]) {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    image::RgbaImage::from_raw(WIDTH, HEIGHT, rgba.to_vec())
        .unwrap()
        .save(&path)
        .unwrap();
    eprintln!("play canary: {}", path.display());
}

/// The shared frame parameters of the play host for one extracted frame.
fn frame_params(
    camera: &Camera,
    frame: Option<&GameFrame>,
    fallback_section: usize,
) -> SceneFrameParams {
    SceneFrameParams {
        view: CameraView {
            view_projection: camera.matrix(WIDTH as f32 / HEIGHT as f32),
            eye_position: camera.position,
            up: camera.up,
        },
        screen_axes: camera.screen_axes(),
        show_back_faces: false,
        active_section: Some(
            frame
                .map(|frame| frame.section_index)
                .unwrap_or(fallback_section),
        ),
        animation_time_ms: frame
            .map(|frame| frame.animation_time_milliseconds)
            .unwrap_or(0.0),
    }
}

struct Harness {
    offscreen: Offscreen,
    renderer: LevelSceneRenderer,
    overlay: OverlayRenderer,
    play: NativePlay,
    camera: Camera,
    now_ms: u64,
    last_frame: Option<GameFrame>,
}

impl Harness {
    fn open(content: &Arc<stalker_content::ContentDatabase>, level: &str) -> Self {
        let loaded = load_game(content, level).expect("game loads");
        let offscreen = Offscreen::new();
        let images = loaded
            .assembled
            .texture_images
            .iter()
            .map(|image| image.as_deref())
            .collect::<Vec<Option<&RgbaImage>>>();
        let scene_bounds = loaded.assembled.scene.bounds;
        let up_axis = loaded.assembled.scene.up_axis;
        let play = NativePlay::new(
            Arc::clone(content),
            level,
            ResidentLevel::of_bundle(&loaded.bundle),
            &loaded.assembled,
            loaded.session,
            None,
        )
        .expect("play driver");
        let renderer = LevelSceneRenderer::new(
            &offscreen.device,
            &offscreen.queue,
            FORMAT,
            loaded.assembled.scene,
            loaded.assembled.live_primitives,
            loaded.assembled.sky_primitives,
            Some(loaded.assembled.partitions),
            &images,
            "native play",
        )
        .expect("renderer");
        let overlay = OverlayRenderer::new(
            &offscreen.device,
            FORMAT,
            WIDTH,
            HEIGHT,
            "native play chrome",
        );
        let camera = Camera::new(scene_bounds, up_axis_vector(up_axis));
        Self {
            offscreen,
            renderer,
            overlay,
            play,
            camera,
            now_ms: 0,
            last_frame: None,
        }
    }

    /// One host frame: 100 ms of wall/simulation time, the given commands,
    /// pose application, camera update.
    fn step(&mut self, commands: Vec<InputCommand>) {
        self.now_ms += 100;
        let wall = self.now_ms as i64;
        let frame = self
            .play
            .advance(self.now_ms, commands, wall)
            .expect("frame advances");
        if let Some(frame) = frame {
            for pose in self.play.frame_poses(&frame) {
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
            self.last_frame = Some(frame);
        }
    }

    fn chrome_input(&mut self, input: ChromeInput) {
        let mut pending = Vec::new();
        let wall = self.now_ms as i64;
        self.play
            .chrome_input(input, &mut pending, wall)
            .expect("chrome input");
        // Deliver queued engine commands with the next frame.
        self.step(pending);
    }

    /// One chrome key with **no** host frame after it: the winit event batch
    /// that carries two presses before `about_to_wait` asks for a redraw,
    /// and the browser's two `keydown`s inside one animation frame. Queued
    /// engine commands come back for the caller to deliver later.
    fn chrome_input_without_frame(&mut self, input: ChromeInput) -> Vec<InputCommand> {
        let mut pending = Vec::new();
        let wall = self.now_ms as i64;
        self.play
            .chrome_input(input, &mut pending, wall)
            .expect("chrome input");
        pending
    }

    fn capture(&self) -> Vec<u8> {
        let section = self
            .play
            .session
            .gameplay()
            .map(|gameplay| gameplay.current_section)
            .unwrap_or(0);
        self.offscreen.capture(
            &self.renderer,
            &self.overlay,
            &frame_params(&self.camera, self.last_frame.as_ref(), section),
            self.play.chrome_rgba(),
        )
    }

    fn gameplay(&self) -> &stalker_engine::GameplayState {
        self.play.session.gameplay().expect("gameplay state")
    }
}

#[test]
fn opening_searchable_body_uses_its_posed_model_as_the_target() {
    if !jar_path().exists() {
        return;
    }
    let content = import_content(&std::fs::read(jar_path()).unwrap()).unwrap();
    let loaded = load_game(&content, "levels/l0").expect("game loads");
    let gameplay = loaded.session.gameplay().expect("gameplay");
    let section = gameplay.current_section;
    let body_index = gameplay.interactive_trigger_codes[section]
        .iter()
        .position(|code| *code == stalker_engine::items::TriggerCode(101))
        .expect("the opening searchable body");
    let recovered_target = (
        gameplay.interactives.yaw_degrees[body_index],
        gameplay.interactives.yaw_half_width_degrees[body_index],
        gameplay.interactives.min_pitch_degrees[body_index],
        gameplay.interactives.max_pitch_degrees[body_index],
    );
    let visual_bounds = loaded.assembled.interactive_character_bounds();
    assert!(visual_bounds[section][body_index].is_some());

    let play = NativePlay::new(
        Arc::clone(&content),
        "levels/l0",
        ResidentLevel::of_bundle(&loaded.bundle),
        &loaded.assembled,
        loaded.session,
        None,
    )
    .expect("play driver");
    let gameplay = play.session.gameplay().expect("gameplay");
    let model_target = (
        gameplay.interactives.yaw_degrees[body_index],
        gameplay.interactives.yaw_half_width_degrees[body_index],
        gameplay.interactives.min_pitch_degrees[body_index],
        gameplay.interactives.max_pitch_degrees[body_index],
    );
    assert_ne!(model_target, recovered_target);
    assert!(
        model_target.1 < 15.0,
        "the model target remains compact: {model_target:?}"
    );
}

#[test]
fn native_play_mode_drives_the_recovered_slice_with_pixels() {
    let _gpu_test = gpu_test_lock();
    if !jar_path().exists() {
        return; // original archives are intentionally not distributed
    }
    let content = import_content(&std::fs::read(jar_path()).unwrap()).unwrap();

    // --- l0: sound confirm -> menu -> narrative -> gameplay, HUD chrome,
    // section travel. ---
    let mut harness = Harness::open(&content, "levels/l0");
    // The recovered boot asks the first-boot ENABLE_SOUND confirmation while
    // the stored setting is 1; the right soft key answers "yes".
    assert_eq!(harness.play.screen_name(), "sound_confirm");
    harness.step(Vec::new());
    let confirm = harness.capture();
    save_png("native-play-sound-confirm.png", &confirm);
    assert!(
        harness.play.audio.stats().active.is_none(),
        "the confirmation screen is silent"
    );
    harness.chrome_input(ChromeInput::SoftRight);
    assert_eq!(harness.play.screen_name(), "main_menu");
    harness.step(Vec::new());
    // The recovered SHOW_WITH_MUSIC arm: entering the main menu started the
    // menu music on the single channel.
    let audio = harness.play.audio.stats();
    assert_eq!(audio.started.get("menu-music"), Some(&1));
    assert_eq!(audio.active.as_deref(), Some("menu-music"));
    let menu = harness.capture();
    save_png("native-play-menu.png", &menu);
    // The menu is opaque chrome: the composited GPU frame must be
    // byte-identical to the CPU chrome reference.
    let chrome = harness.play.chrome_rgba().to_vec();
    let mismatched = menu
        .chunks_exact(4)
        .zip(chrome.chunks_exact(4))
        .filter(|(gpu, cpu)| gpu[..3] != cpu[..3])
        .count();
    assert_eq!(mismatched, 0, "main menu composites byte-identically");

    // New game -> the bytecode-proven narrative -> skip -> playing.
    harness.chrome_input(ChromeInput::Fire);
    assert_eq!(harness.play.screen_name(), "narrative");
    harness.step(Vec::new());
    // Leaving the menu stops the channel (the recovered LOAD_LOCATION stop
    // of the new-game path).
    let audio = harness.play.audio.stats();
    assert!(audio.stop_commands >= 1);
    assert_eq!(audio.active, None);
    let narrative = harness.capture();
    save_png("native-play-narrative.png", &narrative);
    harness.chrome_input(ChromeInput::SoftRight);
    assert_eq!(harness.play.screen_name(), "playing");
    for _ in 0..3 {
        harness.step(Vec::new());
    }
    let hud = harness.capture();
    save_png("native-play-hud.png", &hud);
    // Exact recovered health-bar pixels (HEALTH_OVERLAY part 1: x 20,
    // rows 13..15; outer #8d2b1e, center #efa383; 55 wide at full health).
    assert_eq!(pixel(&hud, 20, 13), 0x8d2b1e);
    assert_eq!(pixel(&hud, 20, 14), 0xefa383);
    assert_eq!(pixel(&hud, 74, 13), 0x8d2b1e);
    assert_ne!(pixel(&hud, 75, 13), 0x8d2b1e);
    // The 3D world shows through the chrome: genuine color variety.
    let distinct = hud
        .chunks_exact(4)
        .map(|pixel| (u32::from(pixel[0]) << 16) | (u32::from(pixel[1]) << 8) | u32::from(pixel[2]))
        .collect::<std::collections::HashSet<_>>();
    assert!(distinct.len() >= 8, "composited colors: {}", distinct.len());

    // Firing consumes pistol ammo and redraws the ammo readout. Wait out
    // the recovered initial weapon-switch animation (fire is faithfully
    // refused while it runs), and aim well away from every recovered
    // connection/interactive window so the fire key reaches `fireWeapon`
    // rather than an interaction.
    for _ in 0..20 {
        if !harness.gameplay().player.switch_animation_active {
            break;
        }
        harness.step(Vec::new());
    }
    harness.step(vec![InputCommand::Aim {
        yaw_delta: 0.0,
        pitch_delta: 25.0,
    }]);
    let ammo_before = harness.gameplay().player.weapon_ammo_by_slot[0];
    let readout_before: Vec<u8> = harness.capture();
    harness.step(vec![InputCommand::Fire]);
    harness.step(Vec::new());
    let ammo_after = harness.gameplay().player.weapon_ammo_by_slot[0];
    assert_eq!(ammo_after, ammo_before - 1, "one shot consumed one round");
    // The recovered trigger table, engine-to-host: waiting out the initial
    // weapon-switch animation played its midpoint cue, and the Fort-12 shot
    // played the pistol track. Nothing unmapped reached the director.
    // (The footstep walk cue and the location-load stops are not asserted:
    // the engine does not emit them yet — see the missing-emission audit.)
    let audio = harness.play.audio.stats();
    assert!(audio.started.get("weapon-switch").copied().unwrap_or(0) >= 1);
    assert_eq!(audio.started.get("pistol-fire"), Some(&1));
    assert_eq!(
        audio.active, None,
        "a shipped effect overlays; it never claims the channel"
    );
    assert!(audio.unknown_assets.is_empty());
    assert!(audio.suppressed_plays == 0 && audio.suppressed_vibrations == 0);
    let hud_after = harness.capture();
    save_png("native-play-hud-fired.png", &hud_after);
    let bottom = 208 - 26; // BOTTOM_HUD composite height
    let mut readout_changed = 0;
    for y in bottom..208u32 {
        for x in 59..120u32 {
            if pixel(&readout_before, x, y) != pixel(&hud_after, x, y) {
                readout_changed += 1;
            }
        }
    }
    assert!(
        readout_changed > 4,
        "the ammo readout redrew ({readout_changed} pixels changed)"
    );

    // Travel: aim into the recovered connection window toward section 1 and
    // enter it with fire, waiting out the transition modes. (Reset the aim
    // pitch from the ammo canary first.)
    harness.step(vec![InputCommand::Aim {
        yaw_delta: 0.0,
        pitch_delta: -25.0,
    }]);
    for _ in 0..300 {
        let gameplay = harness.gameplay();
        if gameplay.current_section == 1 && gameplay.mode == stalker_engine::PlayMode::Playing {
            break;
        }
        let mut commands = Vec::new();
        if gameplay.mode == stalker_engine::PlayMode::Playing && gameplay.current_section == 0 {
            if gameplay
                .connections
                .inside_aim
                .get(1)
                .copied()
                .unwrap_or(false)
            {
                commands.push(InputCommand::Fire);
            } else {
                let yaw = gameplay.connections.yaw_degrees[1] - gameplay.aim.yaw_degrees;
                let pitch = (gameplay.connections.min_pitch_degrees[1]
                    + gameplay.connections.max_pitch_degrees[1])
                    / 2.0
                    - gameplay.aim.pitch_degrees;
                commands.push(InputCommand::Aim {
                    yaw_delta: yaw,
                    pitch_delta: pitch,
                });
            }
        }
        harness.step(commands);
    }
    assert_eq!(
        harness.gameplay().current_section,
        1,
        "the fire key entered the recovered connection"
    );
    let bandits = harness.capture();
    save_png("native-play-bandits.png", &bandits);

    // --- l1: the recovered dialogue screen. ---
    let mut harness = Harness::open(&content, "levels/l1");
    harness.step(Vec::new());
    // Yes on the sound confirm, new game, then the narrative skip.
    harness.chrome_input(ChromeInput::SoftRight);
    harness.chrome_input(ChromeInput::Fire);
    harness.chrome_input(ChromeInput::SoftRight);
    assert_eq!(harness.play.screen_name(), "playing");
    let codes =
        harness.gameplay().interactive_trigger_codes[harness.gameplay().current_section].clone();
    let speaker_index = codes
        .iter()
        .position(|&code| code == stalker_engine::items::TriggerCode(4))
        .expect("the camp section carries the Wonk speaker");
    for _ in 0..300 {
        let gameplay = harness.gameplay();
        if gameplay.mode == stalker_engine::PlayMode::Dialogue {
            break;
        }
        let mut commands = Vec::new();
        if gameplay.mode == stalker_engine::PlayMode::Playing {
            if gameplay
                .interactives
                .inside_aim
                .get(speaker_index)
                .copied()
                .unwrap_or(false)
            {
                commands.push(InputCommand::Fire);
            } else {
                let yaw =
                    gameplay.interactives.yaw_degrees[speaker_index] - gameplay.aim.yaw_degrees;
                let pitch = (gameplay.interactives.min_pitch_degrees[speaker_index]
                    + gameplay.interactives.max_pitch_degrees[speaker_index])
                    / 2.0
                    - gameplay.aim.pitch_degrees;
                commands.push(InputCommand::Aim {
                    yaw_delta: yaw,
                    pitch_delta: pitch,
                });
            }
        }
        harness.step(commands);
    }
    let snapshot = harness.play.session.snapshot();
    let dialogue = snapshot.active_dialogue.as_ref().expect("dialogue opened");
    assert_eq!(
        stalker_present::text::key_slot(dialogue.speech.last().unwrap().text.as_str()),
        Some(144),
        "Wonk's recovered opening line is ledger slot 144"
    );
    harness.step(Vec::new());
    let dialogue_frame = harness.capture();
    save_png("native-play-dialogue.png", &dialogue_frame);
    // The dialogue screen is opaque chrome: the composited GPU frame must be
    // byte-identical to the CPU chrome reference (the differential check the
    // 2D screens support).
    let chrome = harness.play.chrome_rgba().to_vec();
    let mismatched = dialogue_frame
        .chunks_exact(4)
        .zip(chrome.chunks_exact(4))
        .filter(|(gpu, cpu)| gpu[..3] != cpu[..3])
        .count();
    assert_eq!(
        mismatched, 0,
        "the dialogue screen composites byte-identically"
    );
    // The recovered title glyphs draw inside the 10/27/150/65 clip.
    let mut title_ink = 0;
    for y in 27..92u32 {
        for x in 10..160u32 {
            if pixel(&dialogue_frame, x, y) != 0 {
                title_ink += 1;
            }
        }
    }
    // Wonk's recovered opening line is short ("-Тише!"), so the band holds
    // modest but genuine glyph ink.
    assert!(title_ink > 50, "dialogue title ink: {title_ink}");

    // Fire confirms the selected option: n0-p0 -> n1-p1 (slot 146).
    harness.chrome_input(ChromeInput::Fire);
    harness.step(Vec::new());
    let snapshot = harness.play.session.snapshot();
    let dialogue = snapshot
        .active_dialogue
        .as_ref()
        .expect("dialogue advanced");
    assert_eq!(
        stalker_present::text::key_slot(dialogue.speech.last().unwrap().text.as_str()),
        Some(146),
        "the recovered graph advanced to slot 146"
    );
}

/// Picking up loot must not freeze the game.
///
/// `dispatchWorldEntityInteraction` opens `ItemTransferScreen` for every
/// pickup trigger, and the engine's update then stops simulating until that
/// screen closes. Before the exchange chrome existed the screen was open in
/// the engine, invisible on screen, and unreachable by input — the five
/// `InputCommand::Shop*` commands the engine consumes had no producer
/// anywhere — so the game appeared to hang on the very first interactive of
/// the campaign: `levels/l0` section 0 interactive 2 carries trigger code
/// 101, the field first-aid kit.
///
/// This drives that exact interaction and asserts the whole round trip:
/// the screen opens and paints, the world is frozen while it is up, the
/// recovered confirm takes the item, and play resumes by itself once the
/// one-item list is exhausted.
#[test]
fn native_play_loot_pickup_opens_and_closes_the_recovered_transfer_screen() {
    let _gpu_test = gpu_test_lock();
    if !jar_path().exists() {
        return; // original archives are intentionally not distributed
    }
    let content = import_content(&std::fs::read(jar_path()).unwrap()).unwrap();
    let mut harness = Harness::open(&content, "levels/l0");
    harness.step(Vec::new());
    // Yes on the sound confirm, new game, then the narrative skip.
    harness.chrome_input(ChromeInput::SoftRight);
    harness.chrome_input(ChromeInput::Fire);
    harness.chrome_input(ChromeInput::SoftRight);
    assert_eq!(harness.play.screen_name(), "playing");

    // The recovered pickup interactive of the opening room.
    let codes =
        harness.gameplay().interactive_trigger_codes[harness.gameplay().current_section].clone();
    let pickup = codes
        .iter()
        .position(|&code| code == stalker_engine::items::TriggerCode(101))
        .expect("l0's opening section carries the field first-aid-kit pickup");
    let carried_before = harness
        .play
        .session
        .snapshot()
        .inventory
        .iter()
        .filter(|held| **held == stalker_engine::items::item_id::FIELD_FIRST_AID_KIT)
        .count();

    // Wait out the opening weapon-switch animation, then aim at the pickup
    // and use the recovered fire key on it.
    for _ in 0..20 {
        if !harness.gameplay().player.switch_animation_active {
            break;
        }
        harness.step(Vec::new());
    }
    for _ in 0..300 {
        if harness.gameplay().shop.is_some() {
            break;
        }
        let gameplay = harness.gameplay();
        let mut commands = Vec::new();
        if gameplay.mode == stalker_engine::PlayMode::Playing {
            if gameplay
                .interactives
                .inside_aim
                .get(pickup)
                .copied()
                .unwrap_or(false)
            {
                commands.push(InputCommand::Fire);
            } else {
                let yaw = gameplay.interactives.yaw_degrees[pickup] - gameplay.aim.yaw_degrees;
                let pitch = (gameplay.interactives.min_pitch_degrees[pickup]
                    + gameplay.interactives.max_pitch_degrees[pickup])
                    / 2.0
                    - gameplay.aim.pitch_degrees;
                commands.push(InputCommand::Aim {
                    yaw_delta: yaw,
                    pitch_delta: pitch,
                });
            }
        }
        harness.step(commands);
    }
    let shop = harness
        .gameplay()
        .shop
        .clone()
        .expect("the pickup opened the recovered transfer screen");
    assert_eq!(
        shop.counterparty_items,
        vec![stalker_engine::items::ItemId(101)]
    );
    assert!(
        !shop.player_panel_active,
        "the unified exchange sequence opens on the counterparty item"
    );
    assert_eq!(
        harness.play.screen_name(),
        "exchange",
        "the chrome follows the engine into the screen the world opened"
    );

    // It paints: the transfer screen is opaque chrome, so the composited GPU
    // frame must be byte-identical to the CPU chrome reference.
    let transfer = harness.capture();
    save_png("native-play-transfer.png", &transfer);
    let chrome = harness.play.chrome_rgba().to_vec();
    let mismatched = transfer
        .chunks_exact(4)
        .zip(chrome.chunks_exact(4))
        .filter(|(gpu, cpu)| gpu[..3] != cpu[..3])
        .count();
    assert_eq!(
        mismatched, 0,
        "the transfer screen composites byte-identically"
    );
    let distinct = transfer
        .chunks_exact(4)
        .map(|pixel| (u32::from(pixel[0]) << 16) | (u32::from(pixel[1]) << 8) | u32::from(pixel[2]))
        .collect::<std::collections::HashSet<_>>();
    assert!(
        distinct.len() >= 8,
        "the transfer screen drew its panels, strips and readouts: {} colors",
        distinct.len()
    );

    // While it is up the world is frozen — the recovered screen switch stops
    // `updateAndRenderFrame` entirely. This is the half the playtest saw.
    let frozen_at = harness.gameplay().simulation_time_millis;
    for _ in 0..5 {
        harness.step(Vec::new());
    }
    assert_eq!(
        harness.gameplay().simulation_time_millis,
        frozen_at,
        "the recovered screen freezes the simulation while it is open"
    );
    assert!(harness.gameplay().shop.is_some(), "and it stays open");

    // One Down crosses the end of the one-item counterparty sequence onto the
    // player's first item.
    harness.chrome_input(ChromeInput::Down);
    assert!(
        harness
            .gameplay()
            .shop
            .as_ref()
            .expect("still open")
            .player_panel_active,
        "down crosses from counterparty stock into player inventory"
    );
    // The crossing is visible: the description panel changes and the amber
    // outline moves to the other strip.
    let player = harness.capture();
    save_png("native-play-transfer-player.png", &player);
    assert_ne!(
        transfer, player,
        "focusing the player strip redraws the screen"
    );
    // The outline is `drawSelectionOutline`'s amber (15637809 = 0xee9d31) and
    // it sits on whichever strip has focus. The strips are the recovered
    // `initializeSharedWidgets` bounds: INVENTORY_PANEL parts 14/15 for the
    // player's (two pixels down) and parts 0/1 for the counterparty's.
    let pack = stalker_present::pack::ChromePack::from_content(&content).unwrap();
    let panel = stalker_present::sprites::composite_id::INVENTORY_PANEL;
    let strip_rows = |part: i32, pad: u32| -> (u32, u32) {
        let top = stalker_present::sprites::composite_part_y(&pack, panel, part).max(0) as u32;
        (top + pad, top + pad + 12)
    };
    let amber_in = |rgba: &[u8], rows: (u32, u32)| -> usize {
        let mut found = 0;
        for y in rows.0..rows.1.min(HEIGHT) {
            for x in 0..WIDTH {
                if pixel(rgba, x, y) == 0x00ee_9d31 {
                    found += 1;
                }
            }
        }
        found
    };
    let player_rows = strip_rows(14, 2);
    let counterparty_rows = strip_rows(0, 0);
    assert!(
        amber_in(&player, player_rows) > 0,
        "the player strip is outlined while it has focus"
    );
    assert!(
        amber_in(&transfer, counterparty_rows) > 0,
        "the counterparty strip is outlined when the screen opens"
    );
    harness.chrome_input(ChromeInput::Up);
    assert!(
        !harness
            .gameplay()
            .shop
            .as_ref()
            .expect("still open")
            .player_panel_active,
        "up crosses back to the counterparty item"
    );
    harness.chrome_input(ChromeInput::Fire);
    harness.step(Vec::new());

    // The one-item list is now exhausted, so the engine closed the screen
    // itself and the chrome followed it back to the HUD.
    assert!(
        harness.gameplay().shop.is_none(),
        "the exhausted transfer list closed the screen"
    );
    assert_eq!(harness.play.screen_name(), "playing");
    let carried_after = harness
        .play
        .session
        .snapshot()
        .inventory
        .iter()
        .filter(|held| **held == stalker_engine::items::item_id::FIELD_FIRST_AID_KIT)
        .count();
    assert_eq!(
        carried_after,
        carried_before + 1,
        "the recovered confirm moved the item into the inventory"
    );

    // And the world runs again: this is the regression the freeze was.
    let resumed_at = harness.gameplay().simulation_time_millis;
    for _ in 0..5 {
        harness.step(Vec::new());
    }
    assert!(
        harness.gameplay().simulation_time_millis > resumed_at,
        "the simulation resumed once the screen closed"
    );
    let resumed = harness.capture();
    save_png("native-play-after-transfer.png", &resumed);
}

/// The pause menu's Inventory and Character rows, driven for real.
///
/// Both screens are recovered `InventoryController` children: after the
/// modern Save Game row, Inventory opens `EquipmentScreen`
/// (context 3) and Character opens `CharacterScreen` (context 5). This
/// opens each through the recovered key model and performs one real
/// state-changing flow on each -- equipping an item and spending an upgrade
/// point -- asserting the engine state and the pixels together.
#[test]
fn native_play_pause_menu_opens_the_recovered_inventory_and_character_screens() {
    let _gpu_test = gpu_test_lock();
    if !jar_path().exists() {
        return; // original archives are intentionally not distributed
    }
    let content = import_content(&std::fs::read(jar_path()).unwrap()).unwrap();
    let mut harness = Harness::open(&content, "levels/l0");
    harness.step(Vec::new());
    harness.chrome_input(ChromeInput::SoftRight);
    harness.chrome_input(ChromeInput::Fire);
    harness.chrome_input(ChromeInput::SoftRight);
    assert_eq!(harness.play.screen_name(), "playing");

    // Something equippable and something consumable, through the recovered
    // grant path.
    harness
        .play
        .session
        .give_item(stalker_engine::items::ItemId(110))
        .expect("leather jacket");
    harness
        .play
        .session
        .give_item(stalker_engine::items::ItemId(101))
        .expect("first-aid kit");
    harness.step(Vec::new());
    assert_eq!(
        harness.play.session.campaign().inventory,
        vec![
            stalker_engine::items::ItemId(116),
            stalker_engine::items::ItemId(110),
            stalker_engine::items::ItemId(101)
        ],
        "the pistol, then the two grants, in recovered slot order"
    );

    // Pause, then walk through Resume and Save Game to Inventory. Load Game
    // is absent because this harness has no host slot.
    harness.chrome_input(ChromeInput::SoftLeft);
    assert_eq!(harness.play.screen_name(), "list");
    for _ in 0..2 {
        harness.chrome_input(ChromeInput::Down);
    }
    harness.chrome_input(ChromeInput::Fire);
    assert_eq!(harness.play.screen_name(), "inventory");
    let inventory_frame = harness.capture();
    let selected = |harness: &Harness| -> stalker_engine::items::ItemId {
        let stalker_present::screens::ChromeScreen::Inventory(equipment) =
            &harness.play.flow.screen
        else {
            panic!("the equipment screen is up");
        };
        equipment.selected_item(&harness.play.session.campaign().inventory)
    };
    save_png("native-play-inventory.png", &inventory_frame);
    let chrome = harness.play.chrome_rgba().to_vec();
    let mismatched = inventory_frame
        .chunks_exact(4)
        .zip(chrome.chunks_exact(4))
        .filter(|(gpu, cpu)| gpu[..3] != cpu[..3])
        .count();
    assert_eq!(
        mismatched, 0,
        "the equipment screen composites byte-identically"
    );
    let pack = stalker_present::pack::ChromePack::from_content(&content).unwrap();
    let panel = stalker_present::sprites::composite_id::INVENTORY_PANEL;
    let strip_left = stalker_present::sprites::composite_part_x(&pack, panel, 14).max(0) as u32;
    let strip_right = stalker_present::sprites::composite_part_x(&pack, panel, 15).max(0) as u32;
    let strip_top =
        (stalker_present::sprites::composite_part_y(&pack, panel, 14) + 2).max(0) as u32;
    let pistol_tile = (strip_left..strip_right)
        .filter(|&x| pixel(&inventory_frame, x, strip_top) == 0x00ee_9d31)
        .collect::<Vec<_>>();
    assert_eq!(
        pistol_tile.len(),
        24,
        "the pistol selection covers its complete three-cell grid span"
    );
    assert_eq!(
        (pistol_tile[0] as i32 - strip_left as i32).rem_euclid(8),
        0,
        "the selection tile starts on the authored grid"
    );

    // Walk the strip to the jacket with the recovered right arrow.
    for _ in 0..8 {
        if selected(&harness) == stalker_engine::items::ItemId(110) {
            break;
        }
        harness.chrome_input(ChromeInput::Right);
    }
    assert_eq!(
        selected(&harness),
        stalker_engine::items::ItemId(110),
        "the carousel reached the jacket"
    );
    let jacket_id = harness
        .play
        .session
        .campaign()
        .inventory
        .iter()
        .find(|item| item.item_type == stalker_engine::items::ItemId(110))
        .expect("jacket is carried")
        .id;
    assert!(
        !harness
            .gameplay()
            .player
            .equipped_item_instance_ids_by_slot
            .contains(&Some(jacket_id)),
        "not equipped yet"
    );
    let before_equip = harness.capture();
    let jacket_tile = (strip_left..strip_right)
        .filter(|&x| pixel(&before_equip, x, strip_top) == 0x0010_e0c8)
        .collect::<Vec<_>>();
    assert_eq!(
        jacket_tile.len(),
        24,
        "the quarter-turned jacket selection covers its complete three-cell grid span"
    );

    // Fire is the recovered equip toggle.
    harness.chrome_input(ChromeInput::Fire);
    harness.step(Vec::new());
    assert!(
        harness
            .gameplay()
            .player
            .equipped_item_instance_ids_by_slot
            .contains(&Some(jacket_id)),
        "the recovered toggle equipped the jacket"
    );
    let equipped_frame = harness.capture();
    save_png("native-play-inventory-equipped.png", &equipped_frame);
    assert_ne!(
        before_equip, equipped_frame,
        "equipping redraws: the amber equipped outline and the slot box appear"
    );
    // drawSelectionOutline switches to the equipped amber and
    // drawEquippedItemOutline boxes the slot holding it.
    let amber = equipped_frame
        .chunks_exact(4)
        .filter(|pixel| {
            (u32::from(pixel[0]) << 16) | (u32::from(pixel[1]) << 8) | u32::from(pixel[2])
                == 0x00ee_9d31
        })
        .count();
    let amber_before = before_equip
        .chunks_exact(4)
        .filter(|pixel| {
            (u32::from(pixel[0]) << 16) | (u32::from(pixel[1]) << 8) | u32::from(pixel[2])
                == 0x00ee_9d31
        })
        .count();
    assert!(
        amber > amber_before,
        "the equipped item draws more of the recovered amber ({amber_before} -> {amber})"
    );
    let equipment_panel = stalker_present::sprites::composite_id::EQUIPMENT_SLOT_PANEL;
    let armor_left = stalker_present::sprites::composite_part_x(&pack, equipment_panel, 4) as u32;
    let armor_top = stalker_present::sprites::composite_part_y(&pack, equipment_panel, 4) as u32;
    let armor_right = stalker_present::sprites::composite_part_x(&pack, equipment_panel, 5) as u32;
    let armor_bottom = stalker_present::sprites::composite_part_y(&pack, equipment_panel, 5) as u32;
    assert_eq!(pixel(&equipped_frame, armor_left, armor_top), 0x00ee_9d31);
    assert_eq!(
        pixel(&equipped_frame, armor_right - 1, armor_bottom - 1),
        0x00ee_9d31
    );
    assert_ne!(
        pixel(&equipped_frame, armor_right, armor_top),
        0x00ee_9d31,
        "the inclusive drawRect endpoint must stop before the next grid line"
    );
    assert_ne!(
        pixel(&equipped_frame, armor_left, armor_bottom),
        0x00ee_9d31,
        "the equipped outline must stay inside the authored slot height"
    );

    // Consuming an item changes the weight the screen draws.
    let weight_before = stalker_present::inventory::carried_weight_tenths(
        &harness.play.session.campaign().inventory,
    );
    for _ in 0..8 {
        if selected(&harness) == stalker_engine::items::ItemId(101) {
            break;
        }
        harness.chrome_input(ChromeInput::Right);
    }
    assert_eq!(
        selected(&harness),
        stalker_engine::items::ItemId(101),
        "the carousel reached the first aid"
    );
    harness.chrome_input(ChromeInput::Fire);
    harness.step(Vec::new());
    let weight_after = stalker_present::inventory::carried_weight_tenths(
        &harness.play.session.campaign().inventory,
    );
    assert_eq!(
        harness.play.session.campaign().inventory,
        vec![
            stalker_engine::items::ItemId(116),
            stalker_engine::items::ItemId(110)
        ],
        "the recovered activate consumed the kit"
    );
    assert_eq!(
        weight_after,
        weight_before - 5,
        "the carried weight lost the kit's recovered 0.5 kg"
    );
    save_png("native-play-inventory-consumed.png", &harness.capture());

    // A short strip starts on the panel grid even with a bad right-edge
    // extent. Fill and reopen it so reaching the tail exercises scrolling:
    // the selected item's left edge must retain the same eight-pixel phase
    // as the authored tiles instead of inheriting the terminal grid line's
    // one-pixel remainder.
    for _ in 0..12 {
        harness
            .play
            .session
            .give_item(stalker_engine::items::item_id::FIELD_FIRST_AID_KIT)
            .expect("scrolling inventory item");
    }
    harness.step(Vec::new());
    harness.chrome_input(ChromeInput::SoftRight);
    assert_eq!(harness.play.screen_name(), "list");
    harness.chrome_input(ChromeInput::Fire);
    assert_eq!(harness.play.screen_name(), "inventory");
    for _ in 0..13 {
        harness.chrome_input(ChromeInput::Right);
    }
    let scrolled_inventory = harness.capture();
    save_png("native-play-inventory-scrolled.png", &scrolled_inventory);
    let strip_left = strip_left as i32;
    let selector_left = (strip_left.max(0) as u32..WIDTH)
        .find(|&x| pixel(&scrolled_inventory, x, strip_top) == 0x0010_e0c8)
        .expect("the cyan tail selector is visible");
    assert_eq!(
        (selector_left as i32 - strip_left).rem_euclid(8),
        0,
        "scrolling retained the inventory panel's eight-pixel grid phase"
    );

    // Right soft restores the exact pause-menu window that opened Inventory,
    // including its Inventory cursor. Character is the next row.
    harness.chrome_input(ChromeInput::SoftRight);
    assert_eq!(harness.play.screen_name(), "list");
    harness.chrome_input(ChromeInput::Down);
    harness.chrome_input(ChromeInput::Fire);
    assert_eq!(harness.play.screen_name(), "character");
    let character_frame = harness.capture();
    save_png("native-play-character.png", &character_frame);
    let chrome = harness.play.chrome_rgba().to_vec();
    let mismatched = character_frame
        .chunks_exact(4)
        .zip(chrome.chunks_exact(4))
        .filter(|(gpu, cpu)| gpu[..3] != cpu[..3])
        .count();
    assert_eq!(
        mismatched, 0,
        "the character screen composites byte-identically"
    );

    // The left soft key spends a point on the selected attribute. A fresh
    // campaign is level 1 with nothing spent, so exactly one is available
    // and the shipped balance derives the same ten-percent step from the
    // equipped weapon's base — the point is real, not a display the next
    // shot overwrites.
    let accuracy_before = harness.gameplay().displayed_weapon_accuracy();
    assert_eq!(
        harness.gameplay().player.attribute_upgrade_counts,
        [0, 0, 0]
    );
    harness.chrome_input(ChromeInput::SoftLeft);
    harness.step(Vec::new());
    assert_eq!(
        harness.gameplay().player.attribute_upgrade_counts,
        [1, 0, 0],
        "the upgrade landed on the selected attribute"
    );
    assert_eq!(
        harness.gameplay().displayed_weapon_accuracy(),
        accuracy_before + accuracy_before * 10 / 100,
        "the accuracy point derives the ten-percent step from the weapon"
    );
    let upgraded_frame = harness.capture();
    save_png("native-play-character-upgraded.png", &upgraded_frame);
    assert_ne!(
        character_frame, upgraded_frame,
        "the upgraded counts redraw"
    );

    // The second press is refused: level 1 grants exactly one point.
    harness.chrome_input(ChromeInput::SoftLeft);
    harness.step(Vec::new());
    assert_eq!(
        harness.gameplay().player.attribute_upgrade_counts,
        [1, 0, 0],
        "the recovered budget refuses a second point at level 1"
    );
}

/// The menu track still starts for a menu that never saw a host frame.
///
/// `MainMenuScreen.activate` calls `AudioManager.play(SoundId.MENU_MUSIC)`
/// inside the key handler that opened the screen -- an activation effect,
/// not a paint or a poll. A host that samples the active screen once per
/// frame silently loses the cue whenever the menu is entered and left
/// between two frames, which is what a loaded machine produces: the boot
/// confirmation answers straight into the menu and the very next key starts
/// a new game.
#[test]
fn native_play_starts_the_menu_track_for_a_menu_that_never_saw_a_frame() {
    let _gpu_test = gpu_test_lock();
    if !jar_path().exists() {
        return; // original archives are intentionally not distributed
    }
    let content = import_content(&std::fs::read(jar_path()).unwrap()).unwrap();
    let mut harness = Harness::open(&content, "levels/l0");
    assert_eq!(harness.play.screen_name(), "sound_confirm");
    // One event batch: no frame runs between any of these.
    harness.chrome_input_without_frame(ChromeInput::SoftRight);
    assert_eq!(harness.play.screen_name(), "main_menu");
    let queued = harness.chrome_input_without_frame(ChromeInput::Fire);
    assert_eq!(harness.play.screen_name(), "narrative");
    assert!(
        harness
            .play
            .audio
            .stats()
            .started
            .get("menu-music")
            .copied()
            .unwrap_or(0)
            >= 1,
        "the menu the player passed through still started its recovered track"
    );
    harness.step(queued);
}

/// A key that reaches a screen before that screen's first paint.
///
/// `EquipmentScreen.render` is what assigns `ItemCarousel.context`, and
/// `EquipmentScreen.keyPressed` -- unlike `ItemTransferScreen.keyPressed`
/// and `TradeScreen.keyPressed`, which re-establish the static themselves
/// before delegating -- never sets it. On the device that is safe:
/// `Application.showScreen` posts `canvas.repaint()` at activation, and MIDP
/// delivers `Canvas.paint` and `Canvas.keyPressed` through one serialized
/// event queue, so the activation's paint always precedes the next key.
///
/// A host that routes input straight from the OS event has no such queue --
/// winit hands over a whole event batch before `about_to_wait` asks for a
/// redraw -- so it services the owed repaint itself. Without that the arrow
/// finds the boot context 0, takes the no-context arm, writes nothing back,
/// and the strip silently refuses to move.
#[test]
fn native_play_honors_a_carousel_key_that_beats_the_first_equipment_paint() {
    let _gpu_test = gpu_test_lock();
    if !jar_path().exists() {
        return; // original archives are intentionally not distributed
    }
    let content = import_content(&std::fs::read(jar_path()).unwrap()).unwrap();
    let mut harness = Harness::open(&content, "levels/l0");
    harness.step(Vec::new());
    harness.chrome_input(ChromeInput::SoftRight);
    harness.chrome_input(ChromeInput::Fire);
    harness.chrome_input(ChromeInput::SoftRight);
    assert_eq!(harness.play.screen_name(), "playing");
    harness
        .play
        .session
        .give_item(stalker_engine::items::ItemId(110))
        .expect("leather jacket");
    harness.step(Vec::new());

    let selected = |harness: &Harness| -> stalker_engine::items::ItemId {
        let stalker_present::screens::ChromeScreen::Inventory(equipment) =
            &harness.play.flow.screen
        else {
            panic!("the equipment screen is up");
        };
        equipment.selected_item(&harness.play.session.campaign().inventory)
    };

    // Pause and step to the Inventory row, then open it and press the
    // recovered right arrow in the same event batch: no frame runs between
    // the activation and the key, exactly as it does under host load.
    harness.chrome_input(ChromeInput::SoftLeft);
    for _ in 0..2 {
        harness.chrome_input(ChromeInput::Down);
    }
    let queued = harness.chrome_input_without_frame(ChromeInput::Fire);
    assert_eq!(harness.play.screen_name(), "inventory");
    assert_eq!(
        selected(&harness),
        stalker_engine::items::ItemId(116),
        "the strip opens on slot 0, the unremovable pistol"
    );
    harness.chrome_input_without_frame(ChromeInput::Right);
    assert_eq!(
        selected(&harness),
        stalker_engine::items::ItemId(110),
        "the arrow that beat the first equipment paint still moved the strip"
    );
    harness.step(queued);

    // And the frame that follows shows the moved cursor: the paint the host
    // serviced for the key is the same paint the screen would have had.
    let moved = harness.capture();
    let chrome = harness.play.chrome_rgba().to_vec();
    let mismatched = moved
        .chunks_exact(4)
        .zip(chrome.chunks_exact(4))
        .filter(|(gpu, cpu)| gpu[..3] != cpu[..3])
        .count();
    assert_eq!(
        mismatched, 0,
        "the equipment screen composites byte-identically after the early key"
    );
}

/// The archive's members with the shipped definitions member on top: our own
/// packaging, for tests that assert the shipped game. A plain JAR import is
/// the recovered game.
fn import_shipped_content(jar_bytes: &[u8]) -> Arc<stalker_content::ContentDatabase> {
    let mut members =
        stalker_content::ContentDatabase::jar_members(jar_bytes).expect("archive unpacks");
    members.insert(
        stalker_content::DEFINITIONS_MEMBER.to_owned(),
        stalker_content::SHIPPED_DEFINITIONS_SOURCE
            .as_bytes()
            .to_vec(),
    );
    Arc::new(stalker_content::ContentDatabase::import_members(members).expect("the members import"))
}

/// The trade half of the exchange chrome, on the recovered merchant.
///
/// `levels/l1` section 0 interactive 3 carries merchant tier 1, so the camp
/// trader opens `TradeScreen` (controller context 7) rather than the
/// transfer screen. Both screens share one carousel pair and one description
/// panel; what differs is the panel composites, the soft-key prompts, and
/// the price readout, whose shown value is halved while the player's own
/// strip has focus -- the only place the recovered sell margin is visible.
#[test]
fn native_play_merchant_opens_the_recovered_trade_screen() {
    let _gpu_test = gpu_test_lock();
    if !jar_path().exists() {
        return; // original archives are intentionally not distributed
    }
    // This flow asserts the shipped stock and prices, so it plays our own
    // packaging rather than the archive.
    let content = import_shipped_content(&std::fs::read(jar_path()).unwrap());
    let mut harness = Harness::open(&content, "levels/l1");
    harness.step(Vec::new());
    harness.chrome_input(ChromeInput::SoftRight);
    harness.chrome_input(ChromeInput::Fire);
    harness.chrome_input(ChromeInput::SoftRight);
    assert_eq!(harness.play.screen_name(), "playing");

    // A money record self-activates into the balance on pickup.
    harness
        .play
        .session
        .give_item(stalker_engine::items::ItemId(140))
        .expect("money record");
    // The equipped pistol is correctly withheld from the sell strip. Carry a
    // separate item so this regression exercises the player's selector too,
    // rather than asking the engine to focus an empty panel.
    harness
        .play
        .session
        .give_item(stalker_engine::items::item_id::FIELD_FIRST_AID_KIT)
        .expect("sellable player item");
    harness.step(Vec::new());
    let money_before = harness.play.session.snapshot().money;
    assert_eq!(money_before, 100, "the recovered MONEY_100 record");

    let codes =
        harness.gameplay().interactive_trigger_codes[harness.gameplay().current_section].clone();
    let merchant = codes
        .iter()
        .position(|&code| code == stalker_engine::items::TriggerCode(1))
        .expect("the camp carries the tier-1 merchant");
    for _ in 0..300 {
        if harness.gameplay().shop.is_some() {
            break;
        }
        let gameplay = harness.gameplay();
        let mut commands = Vec::new();
        if gameplay.mode == stalker_engine::PlayMode::Playing {
            if gameplay
                .interactives
                .inside_aim
                .get(merchant)
                .copied()
                .unwrap_or(false)
            {
                commands.push(InputCommand::Fire);
            } else {
                let yaw = gameplay.interactives.yaw_degrees[merchant] - gameplay.aim.yaw_degrees;
                let pitch = (gameplay.interactives.min_pitch_degrees[merchant]
                    + gameplay.interactives.max_pitch_degrees[merchant])
                    / 2.0
                    - gameplay.aim.pitch_degrees;
                commands.push(InputCommand::Aim {
                    yaw_delta: yaw,
                    pitch_delta: pitch,
                });
            }
        }
        harness.step(commands);
    }
    let shop = harness
        .gameplay()
        .shop
        .clone()
        .expect("the merchant opened the recovered trade screen");
    assert_eq!(shop.screen, stalker_engine::ShopScreen::Trade);
    assert_eq!(
        shop.counterparty_items,
        stalker_engine::data::GameData::shipped()
            .merchant_stock(stalker_engine::items::MerchantTier::Basic),
        "the shipped tier-1 stock list"
    );
    assert_eq!(harness.play.screen_name(), "exchange");
    let trade = harness.capture();
    save_png("native-play-trade.png", &trade);
    let chrome = harness.play.chrome_rgba().to_vec();
    let mismatched = trade
        .chunks_exact(4)
        .zip(chrome.chunks_exact(4))
        .filter(|(gpu, cpu)| gpu[..3] != cpu[..3])
        .count();
    assert_eq!(
        mismatched, 0,
        "the trade screen composites byte-identically"
    );

    // Modern wheel browsing opens on the top merchant strip and advances
    // that strip before it ever crosses into the player's inventory.
    assert!(!shop.player_panel_active);
    harness.chrome_input(ChromeInput::ScrollNext);
    let merchant_focused = harness.capture();
    save_png("native-play-trade-merchant.png", &merchant_focused);
    assert_eq!(
        harness
            .gameplay()
            .shop
            .as_ref()
            .expect("still open")
            .counterparty_selected,
        1
    );
    assert_ne!(
        trade, merchant_focused,
        "the next merchant item redraws the information and outline"
    );
    harness.chrome_input(ChromeInput::ScrollPrevious);

    // Up and down retain the recovered linked-carousel switch. Horizontal
    // input then moves only within whichever side owns focus.
    harness.chrome_input(ChromeInput::Down);
    assert!(
        harness
            .gameplay()
            .shop
            .as_ref()
            .expect("still open")
            .player_panel_active
    );
    let player_focused = harness.capture();
    save_png("native-play-trade-player.png", &player_focused);
    let pack = stalker_present::pack::ChromePack::from_content(&content).unwrap();
    let panel = stalker_present::sprites::composite_id::INVENTORY_PANEL;
    let strip_left = stalker_present::sprites::composite_part_x(&pack, panel, 14).max(0) as u32;
    let strip_right = stalker_present::sprites::composite_part_x(&pack, panel, 15).max(0) as u32;
    let strip_bottom = stalker_present::sprites::composite_part_y(&pack, panel, 15)
        .saturating_sub(1)
        .max(0) as u32;
    assert!(
        (strip_left..strip_right).any(|x| pixel(&player_focused, x, strip_bottom) == 0x00ee_9d31),
        "the player's yellow selector closes on the final in-grid row"
    );
    harness.chrome_input(ChromeInput::Up);
    assert!(
        !harness
            .gameplay()
            .shop
            .as_ref()
            .expect("still open")
            .player_panel_active
    );

    // Buy the magazine: whichever slot of the shipped list holds it, at 60
    // against the recovered 100.
    let magazine_slot = stalker_engine::data::GameData::shipped()
        .merchant_stock(stalker_engine::items::MerchantTier::Basic)
        .iter()
        .position(|item| *item == stalker_engine::items::item_id::AKS_74U_MAGAZINE)
        .expect("the tier-1 merchant stocks the magazine");
    for _ in 0..magazine_slot {
        harness.chrome_input(ChromeInput::Right);
    }
    assert_eq!(
        harness
            .gameplay()
            .shop
            .as_ref()
            .expect("still open")
            .counterparty_selected,
        magazine_slot as i32,
        "the right arrow walked the merchant strip"
    );
    let selected_stock = harness.capture();
    harness.chrome_input(ChromeInput::Fire);
    harness.step(Vec::new());
    let snapshot = harness.play.session.snapshot();
    assert_eq!(
        snapshot.money,
        money_before - 60,
        "the recovered buy debited the full price"
    );
    assert_eq!(
        snapshot
            .inventory
            .iter()
            .filter(|held| **held == stalker_engine::items::item_id::AKS_74U_MAGAZINE)
            .count(),
        1,
        "the bought magazine reached the inventory"
    );
    // Merchant stock never shrinks, so the screen stays open.
    assert!(
        harness.gameplay().shop.is_some(),
        "the recovered merchant list does not empty"
    );
    assert_eq!(
        harness
            .gameplay()
            .shop
            .as_ref()
            .expect("still open")
            .counterparty_selected,
        magazine_slot as i32,
        "the shipped cursor stays on the bought stock item"
    );
    let bought = harness.capture();
    let pack = stalker_present::pack::ChromePack::from_content(&content).unwrap();
    let panel = stalker_present::sprites::composite_id::INVENTORY_PANEL;
    let strip_left = stalker_present::sprites::composite_part_x(&pack, panel, 0).max(0) as u32;
    let strip_right = stalker_present::sprites::composite_part_x(&pack, panel, 1).max(0) as u32;
    let strip_top = stalker_present::sprites::composite_part_y(&pack, panel, 0).max(0) as u32;
    let strip_bottom = stalker_present::sprites::composite_part_y(&pack, panel, 1).max(0) as u32;
    for y in strip_top..strip_bottom.min(HEIGHT) {
        for x in strip_left..strip_right.min(WIDTH) {
            assert_eq!(
                pixel(&selected_stock, x, y),
                pixel(&bought, x, y),
                "the merchant carousel moved visually at ({x}, {y}) while its selection stayed put"
            );
        }
    }

    // The right soft key leaves, and the world resumes.
    harness.chrome_input(ChromeInput::SoftRight);
    harness.step(Vec::new());
    assert!(harness.gameplay().shop.is_none());
    assert_eq!(harness.play.screen_name(), "playing");
}
