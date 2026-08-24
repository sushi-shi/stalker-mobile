//! One running game session: the archive, the scene, the input state, and the
//! frame the host presents.
//!
//! Everything here is the ported path, and the *game's* path specifically.
//! The archive is read with `stalker-platform`'s JAR reader exactly as
//! `PlatformUtil.openResource` does; the level is loaded by `World.loadLocation`
//! through the transliterated `Z1MeshLoader` and `CharacterModelFactory`, which
//! build a live JSR-184 scene graph; the frame is composited by
//! `frame::render_frame`, which is `GameplayScreen.updateAndRenderFrame`.
//!
//! `scene_bridge` -- the analysis path, which builds nodes from `SceneV1` -- is
//! deliberately *not* used here. Two loaders exist on purpose, and a corpus
//! test asserts they agree on all 63 Z1 meshes.

use stalker_game_xlat::application::{self, Runtime as GameRuntime};
use stalker_game_xlat::game_canvas::DeviceGameAction;
use stalker_game_xlat::gameplay_input;
use stalker_game_xlat::gameplay_screen::FrameFault;
use stalker_game_xlat::input_state::InputState;
use stalker_game_xlat::map_travel;
use stalker_game_xlat::screens::ScreenRef;
use stalker_game_xlat::world_mode::WorldMode;
use stalker_game_xlat::world_runtime::{self, Runtime};
use stalker_game_xlat::world_state::{self, World};
use stalker_game_xlat::{audio_manager, resource_manager, Game};
use stalker_me::lcdui::{ImageId, ImageStore};
use stalker_me::m3g::Transform;
use stalker_me::rms::replace_record_store;
use stalker_platform::{
    AudioBackend, AudioEvent, Clock, FsRecordStorage, JarResourceSource, RecordStorage,
    RecordingVibrator, ResourceSource, Vibrator, WallClock,
};

use crate::audio::{DesktopAudioBackend, TracedAudioBackend};
use crate::frame::{render_frame, FrameOutcome, FrameSurfaces, WorldDraw};
use crate::input::{device_game_action, device_key_code, HostKey};
use crate::replay::{replay, ImageRef, ReplayReport};
use crate::textures::TextureBank;
use crate::world_render::{self, WorldGeometry};

/// Where the device's three record stores live on a desktop.
///
/// The handset's RMS survived power-off, so this has to survive the process.
/// `$XDG_DATA_HOME/stalker/rms`, falling back to `~/.local/share`, and finally
/// to a temporary directory so a session still runs on a system with neither.
pub fn record_store_directory() -> std::path::PathBuf {
    if let Some(data_home) = std::env::var_os("XDG_DATA_HOME") {
        if !data_home.is_empty() {
            return std::path::PathBuf::from(data_home)
                .join("stalker")
                .join("rms");
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        if !home.is_empty() {
            return std::path::PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("stalker")
                .join("rms");
        }
    }
    std::env::temp_dir().join("stalker").join("rms")
}

/// Resolves a recorded image reference against the loaded images.
///
/// Both forms are looked up in one label table, because both are the label the
/// recording `Image` stub gives: `bytes:N:crc` for an image built from a byte
/// array -- a `BitmapFont` atlas or one of the seven `/g2d` HUD sprites -- and
/// the archive path for `Image.createImage(String)`. `Null` is the game
/// reporting it had no image, which is a fact about the game rather than a
/// lookup failure, so it resolves to `None` without being counted as
/// unresolved.
///
/// The byte-array label carries a CRC-32 of the bytes as well as their length,
/// so two images of the same size are two different names. They were not:
/// **both N70 font atlases are 491 bytes** -- font 0 orange, font 1 grey -- and
/// under the old length-only name every font-1 label resolved to font 0's
/// orange image.
///
/// Anything genuinely missing returns `None` and shows up in
/// [`ReplayReport::unresolved_images`] rather than disappearing.
fn resolve_image(labelled: &[(String, ImageId)], image: &ImageRef) -> Option<ImageId> {
    let label = match image {
        ImageRef::Bytes { .. } | ImageRef::Named(_) => image.label(),
        ImageRef::Blank { .. } | ImageRef::Null => return None,
    };
    labelled
        .iter()
        .find(|(candidate, _)| *candidate == label)
        .map(|(_, id)| *id)
}

/// Registers one decoded image under the name a recorded draw call gives it.
///
/// A collision is a naming defect, not a reason to silently pick one image:
/// the N70's two 491-byte font atlases are the historical example.
fn register_labelled_image(
    table: &mut Vec<(String, ImageId)>,
    label: String,
    id: ImageId,
    source_note: &str,
) {
    if table.iter().any(|(name, _)| *name == label) {
        eprintln!(
            "stalker-linux: {source_note} is also recorded as {label}; \
             the first image registered under that name wins"
        );
        return;
    }
    table.push((label, id));
}

/// The clock a session reads `System.currentTimeMillis()` from.
///
/// The shipping game runs on the wall clock, which is what makes the simulation
/// frame-rate dependent in the way the device was. A **capture** cannot: every
/// millisecond-driven behaviour -- the 200 ms input acceleration, the 1000 ms
/// weapon switch, the 300 ms aim snap -- would then depend on how fast this
/// machine rasterised the previous frame. A route capture therefore runs on a
/// virtual clock advanced by the route's own declared durations, so the port
/// follows the same timeline the emulator's wall clock did.
#[derive(Debug, Clone)]
pub enum SessionClock {
    Wall(WallClock),
    Virtual(stalker_platform::VirtualClock),
}

impl Clock for SessionClock {
    fn current_time_millis(&self) -> i64 {
        match self {
            Self::Wall(clock) => clock.current_time_millis(),
            Self::Virtual(clock) => clock.current_time_millis(),
        }
    }
}

impl SessionClock {
    /// Moves a virtual clock forward. A no-op on the wall clock, which moves on
    /// its own.
    pub fn advance(&self, delta_millis: i64) {
        if let Self::Virtual(clock) = self {
            clock.advance(delta_millis);
        }
    }
}

/// The device canvas for the Russian N70 build.
///
/// `java/reconstruction/builds.toml` records this per build; the session is
/// constructed with it rather than reading the constant directly, so a second
/// build profile is a value, not a code change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Canvas {
    pub width: u32,
    pub height: u32,
}

/// A running session.
pub struct Session {
    source: JarResourceSource,
    /// The game's own `World`, including the live JSR-184 scene graph that
    /// `loadLocation` built.
    world: World,
    /// What the load path logged -- `printStackTrace` and the recovered
    /// `System.out.println` calls, in order.
    pub load_log: Vec<String>,
    surfaces: FrameSurfaces,
    /// The application: the router, the canvas, and every screen's state.
    runtime: GameRuntime,
    /// Decoded images the recorded draw calls can name.
    images: ImageStore,
    /// Recorded label -> decoded image: `bytes:N:crc` for the two font atlases
    /// and the seven `/g2d` HUD sprites, an archive path for everything
    /// `Image.createImage(String)` loaded.
    labelled_images: Vec<(String, ImageId)>,
    /// What the last frame's screen replay understood and could not.
    pub last_replay: ReplayReport,
    /// The 2D call list the last frame's active screen recorded.
    ///
    /// Kept because it -- not the pixels -- is the artifact the
    /// retail-vs-candidate oracle compares, so a test that wants to know which
    /// image a piece of the HUD was drawn from can ask the list rather than
    /// guess at a screen rectangle.
    pub last_hud_calls: Vec<String>,
    /// Whether the frame draws the active screen over the world.
    ///
    /// Every screen the router installs is fullscreen -- `MainMenuScreen`
    /// begins with `fillRect(0, 0, 176, 208)` -- so with this on, a captured
    /// frame can only ever show the screen. That made the loaded level
    /// unphotographable, which is exactly how 148 of 162 mesh nodes stayed
    /// empty until someone looked at the museum instead.
    ///
    /// Turning it off is a **diagnostic view, not the game**: the device
    /// always composites both.
    draw_screens: bool,
    /// What the last frame's scene walk found, including what it could not
    /// draw. A non-zero `unresolved_meshes` is a hole in the load path.
    pub last_geometry: WorldGeometry,
    /// Decoded surfaces for every `Texture2D` the level bound.
    ///
    /// Kept beside the world because the loaders' own `Runtime` borrows the
    /// archive and is dropped as soon as `loadLocation` returns -- but every
    /// texture the level bound points into the image arena it filled.
    textures: TextureBank,
    input: InputState,
    /// `PlatformUtil`'s statics, including the frame-rate accounting the HUD's
    /// money notification uses as its frame budget.
    platform: stalker_game_xlat::platform_util::PlatformUtilState,
    /// The six MMAPI `Player` objects constructed by `new GameCanvas()`.
    audio_players: stalker_me::media::Manager,
    /// Deterministic MMAPI trace plus the optional audible Linux endpoint.
    /// Both consume one call stream; neither owns game audio policy.
    audio_backend: TracedAudioBackend,
    audio_vibrator: RecordingVibrator,
    /// `qpset`, `qppla` and `qpmrsp`, persisted between runs.
    storage: FsRecordStorage,
    /// Host-side acknowledgement of the last `ResourceManager.saveSettings`
    /// call written to RMS. This is adapter bookkeeping, not a second copy of
    /// any Java setting value; the bytes remain owned by `ApplicationState`.
    persisted_save_settings_count: i32,
    /// Host acknowledgements for the two synchronous RMS operations used by
    /// the vestigial profile screens. The counters are event sequence numbers;
    /// profile names and the encoded record remain game-owned.
    persisted_save_player_profiles_count: i32,
    persisted_deleted_profile_store_count: i32,
    clock: SessionClock,
    canvas: Canvas,
    /// The name of the blob the session is showing.
    pub showing: String,
    pub last_outcome: Option<FrameOutcome>,
    /// What the last gameplay frame's `handleGameplayInput` decided.
    last_gameplay_effects: Vec<gameplay_input::GameplayInputEffect>,
    /// What the last frame's `World` recorded but did not run.
    last_world_effects: Vec<stalker_game_xlat::world_mode::Effect>,
    /// `Z1MeshLoader`'s and `CharacterModelFactory`'s statics.
    ///
    /// They are ordinary Java class statics and outlive any one
    /// `loadLocation`; the port's loader `Runtime` cannot, because it borrows
    /// the archive. Keeping them here is what lets a second section load at all:
    /// `initializeTextureCache` runs only on the cold start, so a fresh
    /// `Z1MeshLoader` would reach `finishTextureCachePass` with a null cache.
    loader_statics: world_runtime::LoaderStatics,
}

/// Live cross-owner implementation for the one transliterated
/// `World.advanceWorldMode` switch.
///
/// Each method completes before returning to the dispatcher. This is the
/// crucial distinction from the former frame-wide effect queue: a failed load
/// prevents every later Java statement, including the mode publication.
struct LiveAdvanceWorldModeRuntime<'a> {
    source: &'a JarResourceSource,
    runtime: &'a mut GameRuntime,
    platform: &'a mut stalker_game_xlat::platform_util::PlatformUtilState,
    loader_statics: &'a mut world_runtime::LoaderStatics,
    load_log: &'a mut Vec<String>,
    clock: &'a SessionClock,
    loader_changed: bool,
    loaded_location: Option<i32>,
    loaded_sublevel: Option<i8>,
    scene_changed: bool,
}

impl stalker_game_xlat::world_mode::SetWorldModeRuntime for LiveAdvanceWorldModeRuntime<'_> {
    fn release_ui_images(&mut self, _world: &mut World) -> stalker_jvm::JavaResult<()> {
        resource_manager::release_ui_images(&mut self.runtime.resources);
        Ok(())
    }

    fn reset_loading_step_count(&mut self, _world: &mut World) {
        self.runtime.hud.state.loading_step_count = 0;
    }

    fn stop_audio(&mut self, _world: &mut World) -> stalker_jvm::JavaResult<()> {
        stalker_game_xlat::audio_manager::stop(&mut self.runtime.audio);
        Ok(())
    }

    fn load_inventory_ui_images(&mut self, _world: &mut World) -> stalker_jvm::JavaResult<()> {
        resource_manager::load_inventory_ui_images(&mut self.runtime.resources, self.source);
        Ok(())
    }

    fn initialize_opening_narrative(&mut self, _world: &mut World) -> stalker_jvm::JavaResult<()> {
        let lines = stalker_game_xlat::bitmap_font::wrap_text(
            &self.runtime.font,
            i32::from(stalker_game_xlat::hud::TEXT_PERIMETER_IS_LEFT_BEHIND_378),
            115,
            0,
        )?;
        let line_count = lines.len() as i32;
        self.runtime.hud.opening_narrative_lines = lines;
        stalker_game_xlat::hud::initialize_opening_narrative(
            &mut self.runtime.hud.timing,
            line_count,
            self.clock.current_time_millis() as i32,
        );
        Ok(())
    }

    fn configure_third_person_player_equipment(
        &mut self,
        world: &mut World,
    ) -> stalker_jvm::JavaResult<()> {
        let weapon_slot = self.runtime.game_state.fields.current_weapon_slot;
        world_runtime::configure_third_person_player_equipment(world, weapon_slot)
    }
}

impl stalker_game_xlat::world_mode::AdvanceWorldModeRuntime for LiveAdvanceWorldModeRuntime<'_> {
    fn current_health(&self) -> i16 {
        self.runtime.game_state.current_health
    }

    fn interaction_lock_visible(&mut self) -> &mut bool {
        &mut self.runtime.hud.state.interaction_lock_visible
    }

    fn load_location(
        &mut self,
        world: &mut World,
        location_id: i32,
    ) -> stalker_jvm::JavaResult<()> {
        let mut loader = Runtime::resume(self.source, std::mem::take(self.loader_statics));
        let result = world_runtime::load_location(
            &mut loader,
            world,
            self.platform,
            &mut self.runtime.game_state,
            &self.runtime.resources,
            &mut self.runtime.hud,
            location_id,
        );
        let (statics, log) = loader.into_statics();
        *self.loader_statics = statics;
        self.load_log.extend(log);
        self.loader_changed = true;
        result?;
        self.loaded_location = Some(location_id);
        self.scene_changed = true;
        Ok(())
    }

    fn update_sublevel_cleared(&mut self, world: &mut World) -> stalker_jvm::JavaResult<()> {
        stalker_game_xlat::world_updates::update_sublevel_cleared(world);
        Ok(())
    }

    fn update_enemy_visibility(&mut self, world: &mut World) -> stalker_jvm::JavaResult<()> {
        stalker_game_xlat::enemy_runtime::update_enemy_visibility(
            world,
            self.platform,
            &mut self.runtime.game_state,
        )
    }

    fn update_active_enemy_aim_bounds(&mut self, world: &mut World) -> stalker_jvm::JavaResult<()> {
        stalker_game_xlat::world_updates::update_active_enemy_aim_bounds(world);
        Ok(())
    }

    fn update_nearby_connections(&mut self, world: &mut World) -> stalker_jvm::JavaResult<()> {
        stalker_game_xlat::world_updates::update_nearby_connections(
            world,
            &mut self.runtime.hud.state,
        );
        Ok(())
    }

    fn update_nearby_interactives(&mut self, world: &mut World) -> stalker_jvm::JavaResult<()> {
        stalker_game_xlat::world_updates::update_nearby_interactives(world);
        Ok(())
    }

    fn update_radiation_damage(&mut self, world: &mut World) -> stalker_jvm::JavaResult<()> {
        let mut effects = Vec::new();
        stalker_game_xlat::world_updates::update_radiation_damage(
            world,
            &mut self.runtime.game_state,
            &mut self.runtime.hud.state,
            &mut effects,
        )?;
        for effect in effects {
            match effect {
                gameplay_input::GameplayInputEffect::PlaySound(track) => {
                    stalker_game_xlat::audio_manager::play(
                        &mut self.runtime.audio,
                        track,
                        world.third_person_transition_active,
                        world.enemy_damage_window_active,
                    )
                }
                gameplay_input::GameplayInputEffect::Vibrate(millis) => {
                    stalker_game_xlat::audio_manager::vibrate(&mut self.runtime.audio, millis)
                }
                _ => unreachable!("radiation damage emits only audio/haptic effects"),
            }
        }
        Ok(())
    }

    fn update_camera_and_ending_cutscene(
        &mut self,
        world: &mut World,
    ) -> stalker_jvm::JavaResult<()> {
        let mut effects = Vec::new();
        stalker_game_xlat::world_mode::update_camera_and_ending_cutscene(
            world,
            &mut self.runtime.game_state,
            &mut effects,
            &mut self.runtime.hud.state.interaction_lock_visible,
            self.platform.frames_per_second,
        );
        for effect in effects {
            match effect {
                gameplay_input::GameplayInputEffect::BeginDialogueHud => {
                    let ids = self
                        .runtime
                        .game_state
                        .fields
                        .dialogue_text_ids
                        .clone()
                        .unwrap_or_default();
                    let initialized = stalker_game_xlat::hud::initialize_dialogue_text_cache(
                        &self.runtime.font,
                        &mut self.runtime.hud.dialogue,
                        &ids,
                    );
                    if let Err(error) = initialized {
                        // This call is inside World.updateCameraAndEndingCutscene's
                        // try/catch. `beginDialogue` has already switched into
                        // DIALOGUE synchronously (the bytecode's order); the
                        // failing Hud initialization abandons the rest.
                        eprintln!("World.updateCameraAndEndingCutscene: {error}");
                        return Ok(());
                    }
                    stalker_game_xlat::hud::reset_dialogue_title_scroll(
                        &mut self.runtime.hud.dialogue,
                        self.clock,
                    );
                }
                _ => unreachable!("ending camera emits only dialogue HUD initialization"),
            }
        }
        Ok(())
    }

    fn instantiate_sublevel_runtime(
        &mut self,
        world: &mut World,
        sublevel_id: i32,
    ) -> stalker_jvm::JavaResult<()> {
        let mut loader = Runtime::resume(self.source, std::mem::take(self.loader_statics));
        let result = world_runtime::instantiate_sublevel_runtime(
            &mut loader,
            world,
            &mut self.runtime.hud,
            sublevel_id,
        );
        let (statics, log) = loader.into_statics();
        *self.loader_statics = statics;
        self.load_log.extend(log);
        self.loader_changed = true;
        result?;
        self.scene_changed = true;
        Ok(())
    }

    fn finish_texture_cache_pass(&mut self, _world: &mut World) -> stalker_jvm::JavaResult<()> {
        stalker_game_xlat::z1_mesh_loader::finish_texture_cache_pass(&mut self.loader_statics.z1)
    }

    fn load_sublevel_runtime(
        &mut self,
        world: &mut World,
        sublevel_id: i8,
    ) -> stalker_jvm::JavaResult<()> {
        world_runtime::load_sublevel_runtime(
            world,
            &mut self.runtime.hud.state.loading_step_count,
            self.platform,
            &mut self.runtime.game_state,
            &mut self.runtime.hud.timing,
            sublevel_id,
        )?;
        self.loaded_sublevel = Some(sublevel_id);
        self.scene_changed = true;
        Ok(())
    }

    fn begin_ending_cutscene(&mut self, world: &mut World) -> stalker_jvm::JavaResult<()> {
        let mut effects = Vec::new();
        let mut loader = Runtime::resume(self.source, std::mem::take(self.loader_statics));
        let result = world_runtime::begin_ending_cutscene(
            &mut loader,
            world,
            &mut self.runtime.game_state,
            &mut effects,
        );
        let (statics, log) = loader.into_statics();
        *self.loader_statics = statics;
        self.load_log.extend(log);
        self.loader_changed = true;
        result?;
        self.scene_changed = true;
        for effect in effects {
            match effect {
                gameplay_input::GameplayInputEffect::BeginDialogueHud => {
                    let ids = self
                        .runtime
                        .game_state
                        .fields
                        .dialogue_text_ids
                        .clone()
                        .unwrap_or_default();
                    stalker_game_xlat::hud::initialize_dialogue_text_cache(
                        &self.runtime.font,
                        &mut self.runtime.hud.dialogue,
                        &ids,
                    )?;
                    stalker_game_xlat::hud::reset_dialogue_title_scroll(
                        &mut self.runtime.hud.dialogue,
                        self.clock,
                    );
                }
                _ => unreachable!("beginEndingCutscene emits only dialogue HUD initialization"),
            }
        }
        Ok(())
    }
}

/// Performs the exact MMAPI call list emitted by `AudioManager`.
///
/// Kept as a free adapter so construction can run `new GameCanvas()`'s audio
/// initialization before a complete `Session` exists. The game decides every
/// player index, volume and call order; this function only resolves the device
/// objects and backend capabilities those calls target.
fn apply_audio_commands_to_runtime(
    state: &mut audio_manager::AudioManagerState,
    players: &mut stalker_me::media::Manager,
    backend: &mut dyn AudioBackend,
    vibrator: &mut dyn Vibrator,
) -> stalker_jvm::JavaResult<()> {
    let mut in_caught_region = false;
    let mut skip_caught_region = false;
    for command in std::mem::take(&mut state.commands) {
        use audio_manager::AudioCommand as Command;
        match command {
            Command::BeginCaughtRegion => {
                debug_assert!(!in_caught_region, "AudioManager catch regions do not nest");
                in_caught_region = true;
                skip_caught_region = false;
                continue;
            }
            Command::EndCaughtRegion => {
                in_caught_region = false;
                skip_caught_region = false;
                continue;
            }
            _ if skip_caught_region => continue,
            _ => {}
        }
        let result = match command {
            Command::BeginCaughtRegion | Command::EndCaughtRegion => unreachable!(),
            Command::CreatePlayer {
                index,
                resource_path,
                mime_type,
            } => {
                let created = players.create_player(backend, &resource_path, &mime_type);
                assert_eq!(
                    created, index,
                    "AudioManager Player[] and MMAPI arena lost their shared index"
                );
                Ok(())
            }
            Command::Realize(index) => players.realize(index),
            Command::Prefetch(index) => players.prefetch(index),
            Command::SetVolume { index, level } => players.set_volume(backend, index, level),
            Command::Start(index) => players.start(backend, index),
            Command::Stop(index) => players.stop(backend, index),
            Command::Rewind(index) => players.set_media_time(backend, index, 0),
            Command::Vibrate(millis) => {
                vibrator.vibrate(millis);
                Ok(())
            }
        };
        if let Err(error) = result {
            if in_caught_region {
                // Java jumps directly to the catch and therefore skips every
                // remaining operation in this same try block.
                skip_caught_region = true;
                eprintln!("stalker-linux: AudioManager: {error}");
            } else {
                return Err(error);
            }
        }
    }
    Ok(())
}

impl Session {
    /// Opens the player's archive and prepares the first frame.
    pub fn open(archive: &std::path::Path, canvas: Canvas) -> Result<Self, String> {
        Self::open_with_storage(archive, canvas, &record_store_directory())
    }

    /// Opens a windowed session with audible MIDI/AMR output behind the same
    /// deterministic MMAPI trace used by tests.
    pub fn open_audible(archive: &std::path::Path, canvas: Canvas) -> Result<Self, String> {
        Self::open_with_storage_mode(archive, canvas, &record_store_directory(), true)
    }

    /// The same, with the record-store directory chosen by the caller.
    ///
    /// Tests use this so they neither read nor write the player's real saves.
    pub fn open_with_storage(
        archive: &std::path::Path,
        canvas: Canvas,
        storage_directory: &std::path::Path,
    ) -> Result<Self, String> {
        Self::open_with_storage_mode(archive, canvas, storage_directory, false)
    }

    fn open_with_storage_mode(
        archive: &std::path::Path,
        canvas: Canvas,
        storage_directory: &std::path::Path,
        audible: bool,
    ) -> Result<Self, String> {
        let source = JarResourceSource::open(archive)
            .map_err(|error| format!("{}: {error}", archive.display()))?;
        let storage = FsRecordStorage::open_directory(storage_directory)
            .map_err(|error| format!("{}: {error}", storage_directory.display()))?;

        let game = Game::new();
        // These are host capabilities, not game operations. Their first game
        // calls occur inside construct_runtime's GameCanvas callback below.
        let mut audio_players = stalker_me::media::Manager::new();
        let mut audio_backend = if audible {
            TracedAudioBackend::with_output(Box::new(DesktopAudioBackend::new(&source)?))
        } else {
            TracedAudioBackend::silent()
        };
        let mut audio_vibrator = RecordingVibrator::default();
        let mut constructed_world = None;
        let mut runtime = application::construct_runtime(game, &source, |audio| {
            // `new GameCanvas()`: setFullScreen/instance are represented by the
            // unique native canvas, then World.graphics3D is acquired before
            // AudioManager.initializePlayers.
            let mut world = World::default();
            world_state::attach_graphics3d(&mut world);
            constructed_world = Some(world);
            audio_manager::initialize_players(audio, &source)?;
            apply_audio_commands_to_runtime(
                audio,
                &mut audio_players,
                &mut audio_backend,
                &mut audio_vibrator,
            )?;
            Ok(())
        })
        .map_err(|error| format!("Application.<init>: {error}"))?;
        let world = constructed_world.expect("GameCanvas callback constructs World");
        let mut images = ImageStore::new();
        let mut labelled_images: Vec<(String, ImageId)> = Vec::new();

        // At construction only the splash is resident. LoadingScreen's second
        // paint consumes `/d` and loads the other UI images; that live effect
        // calls `materialize_bootstrap_images` below.
        for slot in runtime.resources.images.clone() {
            let Some(name) = slot else { continue };
            let Some(bytes) = source.open(&name) else {
                continue;
            };
            match images.create_from_png(&name, bytes) {
                Ok(id) => {
                    let note = name.clone();
                    register_labelled_image(&mut labelled_images, name, id, &note)
                }
                Err(error) => eprintln!("stalker-linux: {name}: {error}"),
            }
        }

        // Application construction initializes World but does not load a
        // location. The first `/l0` load remains NEW GAME's responsibility.
        let clock = SessionClock::Wall(WallClock);
        let platform = stalker_game_xlat::platform_util::PlatformUtilState::new(&clock);
        let loader_statics = world_runtime::LoaderStatics::default();
        let textures = TextureBank::from_loader_images(ImageStore::new());
        let load_log = Vec::new();
        let showing = "boot".to_string();

        // The remaining screen graph is deliberately not initialized here:
        // LoadingScreen's second paint owns initializeScreens.
        // The constructor installs LoadingScreen context 0. Its second paint
        // performs bootstrap; after the recovered 3000 ms timer, the retained
        // splash is released and the game routes to the fresh-run sound
        // confirmation (or directly to MainMenu for persisted sound-off
        // settings). Installing MainMenu here used to make both observable
        // startup screens unreachable from the executable.
        application::finish_construction(&mut runtime, &clock)
            .map_err(|error| format!("Application.<init>.showScreen: {error}"))?;

        Ok(Self {
            source,
            surfaces: FrameSurfaces::new(canvas.width as i32, canvas.height as i32),
            world,
            load_log,
            images,
            labelled_images,
            runtime,
            last_replay: ReplayReport::default(),
            last_hud_calls: Vec::new(),
            draw_screens: true,
            last_geometry: WorldGeometry::default(),
            textures,
            input: InputState::new(),
            platform,
            audio_players,
            audio_backend,
            audio_vibrator,
            storage,
            persisted_save_settings_count: 0,
            persisted_save_player_profiles_count: 0,
            persisted_deleted_profile_store_count: 0,
            clock,
            canvas,
            showing,
            last_outcome: None,
            last_gameplay_effects: Vec::new(),
            last_world_effects: Vec::new(),
            loader_statics,
        })
    }

    /// Switches the session onto a virtual clock starting at `start_millis`.
    ///
    /// For captures and tests. `World.lastWallClockMillis` is seeded to the same
    /// reading so the first frame's delta is zero rather than the whole epoch
    /// clamped to 250 ms.
    pub fn use_virtual_clock(&mut self, start_millis: i64) {
        self.clock = SessionClock::Virtual(stalker_platform::VirtualClock::new(start_millis));
        self.world.last_wall_clock_millis = start_millis;
        self.platform = stalker_game_xlat::platform_util::PlatformUtilState::new(&self.clock);
    }

    /// Moves a virtual clock forward; a no-op on the wall clock.
    pub fn advance_clock(&mut self, delta_millis: i64) {
        self.clock.advance(delta_millis);
    }

    /// The simulation clock the world is running on, for a capture to report.
    pub fn simulation_time_millis(&self) -> i64 {
        self.world.simulation_time_millis
    }

    /// The retail-compatible RNG's internal state for paired trace diagnostics.
    pub fn game_random_state(&self) -> i64 {
        self.platform.random.state()
    }

    pub fn canvas(&self) -> Canvas {
        self.canvas
    }

    /// The finished ARGB surface, for the presenter.
    pub fn pixels(&self) -> &[u32] {
        &self.surfaces.color.pixels
    }

    /// `Application.pauseApp()` -- the MIDlet suspension callback.
    ///
    /// The desktop host calls this only for Bevy's application-lifecycle
    /// suspension event. Window visibility is the separate Canvas
    /// `hideNotify`/`showNotify` contract below, just as it is on MIDP.
    pub fn pause_application(&mut self) {
        application::pause_app(
            &mut self.runtime,
            &mut self.input,
            &mut self.world.simulation_paused,
        );
        self.perform_audio_commands();
    }

    /// `Application.startApp()` -- resume after a MIDlet suspension.
    pub fn resume_application(&mut self) {
        application::start_app(&mut self.runtime, &mut self.world.simulation_paused);
    }

    /// `GameCanvas.hideNotify()` -- the canvas is no longer visible.
    pub fn hide_canvas(&mut self) {
        stalker_game_xlat::game_canvas::hide_notify(
            &mut self.runtime.canvas,
            &mut self.runtime.audio,
            &mut self.input,
            &mut self.world.simulation_paused,
        );
        self.perform_audio_commands();
    }

    /// `GameCanvas.showNotify()` -- the canvas became visible again.
    pub fn show_canvas(&mut self) {
        stalker_game_xlat::game_canvas::show_notify(
            &mut self.runtime.canvas,
            &mut self.world.simulation_paused,
        );
    }

    /// `Application.destroyApp(boolean)` followed by the host half of
    /// `ResourceManager.replaceRecordStore`.
    ///
    /// The Java call writes the three-byte settings record synchronously before
    /// `notifyDestroyed`. `saveSettings` owns the bytes; this adapter merely
    /// flushes the recorded RMS operation before Bevy tears the world down.
    pub fn destroy_application(&mut self) {
        application::destroy_app(&mut self.runtime);
        self.persist_settings_if_requested();
    }

    /// Returns from the host-owned `MIDlet.platformRequest` at its exact Java
    /// continuation point inside `MainMenuScreen.activate`.
    pub(crate) fn complete_platform_request(&mut self, succeeded: bool) {
        application::complete_platform_request(&mut self.runtime, succeeded);
        if succeeded {
            self.persist_settings_if_requested();
        }
    }

    /// Routes a host key through the device key mapping, exactly as
    /// `GameCanvas.keyPressed` and `keyReleased` do.
    ///
    /// **The press edge is not symmetric with the release edge, and the press
    /// edge is not unconditional.** `keyPressed` has three arms:
    ///
    /// ```java
    /// if (activeScreen instanceof GameplayScreen) InputState.setRawKeyPressed(i, true);
    /// else if (MainMenu|PlayerName|Debug)          activeScreen.keyPressed(i);
    /// else                                         activeScreen.keyPressed(normalizeKeyCode(i));
    /// ```
    ///
    /// so the polled gameplay flags are only ever *set* while `GameplayScreen`
    /// is installed. `keyReleased` clears them whatever the screen. Setting
    /// them on every press instead -- which this host used to do -- leaves
    /// `downKeyPressed` true while a menu is up, and the next gameplay frame
    /// pitches the world camera for a keystroke that was meant for the settings
    /// list.
    pub fn set_key(&mut self, key: HostKey, pressed: bool) {
        let Some(code) = device_key_code(key) else {
            return;
        };
        if !pressed {
            // `keyReleased(int)`: the gameplay arm computes `normalizeKeyCode`
            // and discards it, so only the unconditional clear is observable.
            let _ = stalker_game_xlat::game_canvas::key_released(
                self.runtime.canvas.active_screen,
                code,
                &device_game_action,
            );
            self.input.set_raw_key_pressed(code, false, &self.clock);
            return;
        }
        // `Canvas.getGameAction` is the device's, not the game's. The compile
        // harness supplies a constant zero, so the host supplies the real MIDP
        // mapping here and `GameCanvas`'s three overrides sit on top of it.
        let action: DeviceGameAction<'_> = &device_game_action;
        if self.runtime.canvas.active_screen == Some(ScreenRef::Gameplay) {
            self.input.set_raw_key_pressed(code, true, &self.clock);
            return;
        }
        let mut effects = Vec::new();
        if let Err(error) = application::canvas_key_pressed(
            &mut self.runtime,
            code,
            action,
            &self.source,
            &mut self.world,
            &mut effects,
            &self.clock,
        ) {
            // Host calls completed before the Java exception remain visible.
            // In particular PlayerNameScreen deletes `qpmrsp` before profile
            // compaction/save; a later failure must not roll that deletion
            // back merely because the native adapter flushes RMS out-of-line.
            self.persist_profile_requests_if_requested();
            // `GameCanvas.keyPressed` has no catch. Preserve that unguarded
            // boundary: a broken screen route must not be converted into a
            // harmless lost keypress by the desktop adapter.
            panic!("GameCanvas.keyPressed({code}): {error}");
        }
        if let Err(error) = self.apply_gameplay_effects(&effects) {
            // These effects are direct calls made inside the unguarded
            // Screen.keyPressed chain. Preserve Java's exception boundary.
            panic!("GameCanvas.keyPressed({code}): {error}");
        }
        if let Err(error) = self.apply_router_requests() {
            // These requests are still part of the unguarded Screen.keyPressed
            // call chain even though the native adapter performs them after
            // the transliterated dispatcher releases its borrows.
            panic!("GameCanvas.keyPressed({code}): {error}");
        }
    }

    /// Carries out the host-owned things the screen router latched.
    ///
    /// LoadingScreen's game-start actions use an ephemeral continuation because
    /// Java must finish them before it routes away from the loading screen.
    /// Pause-menu world teardown and menu-image loading now run synchronously
    /// inside the screen call instead of being replayed here out of order.
    fn apply_router_requests(&mut self) -> stalker_jvm::JavaResult<()> {
        self.persist_profile_requests_if_requested();
        self.persist_settings_if_requested();
        if std::mem::take(&mut self.runtime.record_store_wipe_requested) {
            self.wipe_all_record_stores()?;
            application::complete_debug_record_store_wipe(&mut self.runtime);
        }
        self.perform_audio_commands();
        Ok(())
    }

    /// `DebugScreen`'s `RecordStore.listRecordStores()` deletion loop.
    ///
    /// The names are snapshotted first because the Java method receives an
    /// array before it starts deleting. Each name has its own outer
    /// `catch (RecordStoreException)`, so a failure skips that name and the
    /// next snapshot entry is still attempted.
    fn wipe_all_record_stores(&mut self) -> stalker_jvm::JavaResult<()> {
        stalker_game_xlat::debug_screen::delete_all_record_stores(&mut self.storage)
    }

    /// Flushes `PlayerNameScreen`/`ResourceManager.savePlayerProfiles` RMS work.
    ///
    /// Profile-capacity activation performs these synchronously and in this
    /// order: delete `qpmrsp`, compact the names, write `qppla`. Keeping the two
    /// acknowledgements separate preserves that order without copying profile
    /// state into the host.
    fn persist_profile_requests_if_requested(&mut self) {
        while self.persisted_deleted_profile_store_count
            != self.runtime.app.deleted_profile_store_count
        {
            if let Err(error) = self.storage.delete_store("qpmrsp") {
                // `PlayerNameScreen.activate` prints this exception and keeps
                // going. The settings sentinel uses the same operation.
                eprintln!("stalker-linux: deleteRecordStore(qpmrsp): {error:?}");
            }
            self.persisted_deleted_profile_store_count =
                self.persisted_deleted_profile_store_count.wrapping_add(1);
        }
        if self.persisted_save_player_profiles_count == self.runtime.app.save_player_profiles_count
        {
            return;
        }
        if let Some(record) = self.runtime.app.player_profiles_record.clone() {
            let bytes: Vec<u8> = record.into_iter().map(|value| value as u8).collect();
            replace_record_store(&mut self.storage, "qppla", &bytes);
        }
        self.persisted_save_player_profiles_count = self.runtime.app.save_player_profiles_count;
    }

    /// Flushes a game-owned `ResourceManager.saveSettings()` request to RMS.
    fn persist_settings_if_requested(&mut self) {
        if self.persisted_save_settings_count == self.runtime.app.save_settings_count {
            return;
        }
        if let Some(record) = self.runtime.app.settings_record.clone() {
            let bytes: Vec<u8> = record.into_iter().map(|value| value as u8).collect();
            replace_record_store(&mut self.storage, "qpset", &bytes);
        }
        self.persisted_save_settings_count = self.runtime.app.save_settings_count;
    }

    /// `LoadingScreen.performSynchronousResourceAction`'s `START_NEW_GAME` arm.
    ///
    /// ```java
    /// World.setWorldMode(WorldModeCode.UNINITIALIZED);
    /// World.resetForNewGame();
    /// ```
    ///
    /// `UNINITIALIZED` is -2, which resolves to `WorldMode.LOAD_REQUESTED`, so
    /// the world is left *asking to load* rather than playing. Nothing is loaded
    /// here: the next gameplay frame's `updateWorld` walks
    /// `LOAD_REQUESTED -> LOAD_LOCATION -> loadLocation(currentLocationId)` and
    /// then, because `resetForNewGame` set `openingNarrativePending`, into
    /// `OPENING_NARRATIVE`.
    ///
    /// The mode is set **before** the reset, as in the original. It matters:
    /// `setWorldMode`'s `LOAD_LOCATION` arm reads `openingNarrativePending`, and
    /// running the reset first would be a different program if the code ever
    /// changed to `LOAD_LOCATION` here.
    fn start_new_game(&mut self) -> stalker_jvm::JavaResult<()> {
        stalker_game_xlat::world_mode::set_world_mode(&mut self.world, WorldMode::LoadRequested);
        stalker_game_xlat::world_mode::reset_for_new_game(
            &mut self.world,
            &mut self.runtime.game_state,
            &mut self.runtime.hud.timing,
        )?;
        self.drain_world_effects();
        self.showing = format!("location {}", self.world.current_location_id);
        Ok(())
    }

    /// Executes the one host call returned from the middle of
    /// `LoadingScreen.performSynchronousResourceAction`.
    fn perform_loading_host_action(
        &mut self,
        action: application::LoadingHostAction,
    ) -> stalker_jvm::JavaResult<()> {
        match action {
            application::LoadingHostAction::PersistSettings => {
                self.persist_settings_if_requested();
                Ok(())
            }
            application::LoadingHostAction::PersistPlayerProfiles => {
                self.persist_profile_requests_if_requested();
                Ok(())
            }
            application::LoadingHostAction::StartNewGame => self.start_new_game(),
            application::LoadingHostAction::LoadSavedGame => self.load_saved_game(),
        }
    }

    /// `LoadingScreen.performSynchronousResourceAction`'s `LOAD_SAVED_GAME` arm.
    ///
    /// ```java
    /// ResourceManager.loadGame();
    /// Hud.initializeMapLocationPositions();
    /// GameState.enterMapTravelScreen();
    /// ```
    ///
    /// A load therefore does **not** enter the world: it opens the world map at
    /// the saved location, and travelling from there is what loads the level.
    /// A missing `qpmrsp` store is swallowed by `loadGame`'s outer catch, so the
    /// map still opens -- on whatever state the game already had.
    fn load_saved_game(&mut self) -> stalker_jvm::JavaResult<()> {
        self.load_game_record()?;
        stalker_game_xlat::hud::initialize_map_location_positions(
            &self.runtime.resources,
            &mut self.runtime.hud.state,
        )?;
        let mut label_lines = std::mem::take(&mut self.runtime.hud.map_location_label_lines);
        let result = stalker_game_xlat::map_travel::enter_map_travel_screen(
            &self.runtime.font,
            &mut self.runtime.game_state,
            &mut self.world,
            &mut label_lines,
        );
        self.runtime.hud.map_location_label_lines = label_lines;
        result?;
        self.drain_world_effects();
        self.showing = format!("map at location {}", self.world.current_location_id);
        Ok(())
    }

    /// The exact `ResourceManager.loadGame()` RMS/decode boundary, before the
    /// caller's separate HUD and map-transition operations.
    fn load_game_record(&mut self) -> stalker_jvm::JavaResult<()> {
        // `openRecordStore("qpmrsp", false)` then `getRecord(1)`. Both throws
        // are caught **silently** by the original -- no `printStackTrace` -- so
        // a first run with no save is not an error path at all.
        if self.storage.open("qpmrsp", false).is_err() {
            return Ok(());
        }
        let Ok(record) = self.storage.get_record("qpmrsp", 1) else {
            // The outer RecordStoreException catch skips close, so the opened
            // handle remains live in this exceptional state.
            return Ok(());
        };
        let decoded = stalker_game_xlat::save::load_game(
            &record,
            &mut self.world,
            &mut self.runtime.game_state,
            &mut self.runtime.hud.timing,
        );
        match decoded {
            Ok(()) => {}
            Err(error @ stalker_jvm::JavaError::Io(_)) => {
                // The inner IOException catch reports and keeps every field
                // already read, then execution reaches closeRecordStore.
                eprintln!("stalker-linux: ResourceManager.loadGame: {error:?}");
            }
            // Array/null/class failures escape before closeRecordStore.
            Err(other) => return Err(other),
        }
        // A close failure is a RecordStoreException caught by the outer catch.
        let _ = self.storage.close("qpmrsp");
        Ok(())
    }

    /// `ResourceManager.loadSettings()`'s caught RMS prefix. Bootstrap and the
    /// direct-location diagnostic both consume this one result.
    fn read_settings_record(&mut self) -> Option<Vec<u8>> {
        self.storage
            .open("qpset", false)
            .and_then(|()| self.storage.get_record("qpset", 1))
            .ok()
    }

    /// Successful tail of `ResourceManager.loadSettings()`.
    ///
    /// The encompassing Java RecordStoreException catch swallows a close
    /// failure. Array/null failures during the three assignments skip this
    /// call and intentionally leave the RMS handle open.
    fn close_settings_record(&mut self) {
        let _ = self.storage.close("qpset");
    }

    /// `ResourceManager.saveGame()` against the player's record store.
    ///
    /// `Application.instance.playerCount = 1` is the method's first statement
    /// and belongs to the MIDlet rather than the record.
    fn save_game(&mut self) {
        self.runtime.app.player_count = 1;
        let record = stalker_game_xlat::save::save_game(
            &self.world,
            &self.runtime.game_state,
            &self.runtime.hud.timing,
        );
        replace_record_store(&mut self.storage, "qpmrsp", &record);
    }

    /// Drains `World`'s recorded side effects.
    ///
    /// Used only by two synchronous screen routes whose world-mode operations
    /// emit no live work. Normal frames call `perform_world_effects`, which now
    /// executes every emitted variant; retaining this list makes an unexpected
    /// effect on either synchronous route visible to tests.
    fn drain_world_effects(&mut self) {
        self.last_world_effects = std::mem::take(&mut self.world.effects);
    }

    /// Any world effect the last route did not run. Normally empty.
    pub fn last_world_effects(&self) -> &[stalker_game_xlat::world_mode::Effect] {
        &self.last_world_effects
    }

    /// Drains `AudioManager`'s synchronous MMAPI calls into the one player
    /// arena owned by this session.
    fn perform_audio_commands(&mut self) {
        if let Err(error) = apply_audio_commands_to_runtime(
            &mut self.runtime.audio,
            &mut self.audio_players,
            &mut self.audio_backend,
            &mut self.audio_vibrator,
        ) {
            // Only initialization commands are unguarded in Java, and those
            // are drained during Session construction. A later unguarded
            // failure is therefore a broken translation boundary.
            eprintln!("stalker-linux: unexpected unguarded AudioManager failure: {error}");
        }
    }

    /// Deterministic backend trace, used by production-path behavioural tests.
    pub fn audio_events(&self) -> &[AudioEvent] {
        self.audio_backend.events()
    }

    /// MMAPI state for the six Java `Player` objects.
    pub fn audio_players(&self) -> &stalker_me::media::Manager {
        &self.audio_players
    }

    pub fn vibration_requests(&self) -> &[i32] {
        &self.audio_vibrator.requests
    }

    /// Pins `PlatformUtil.random` without replacing any production call path.
    ///
    /// Enemy decisions and hostile-hit rolls share Java's one global
    /// `java.util.Random`. Live behavioral tests seed it at the frame boundary
    /// immediately before the call they are proving, rather than excluding the
    /// RNG-driven half of `GameState.update` from coverage.
    #[doc(hidden)]
    pub fn seed_game_random(&mut self, seed: i64) {
        self.platform.random.set_seed(seed);
    }

    /// Enters gameplay through the recovered `Application.resumeGameplay`.
    ///
    /// **Not `showScreen`.** `resumeGameplay` is the only route the device
    /// has into gameplay: it is called from exactly one place,
    /// `MainMenuScreen`'s CONTINUE row, and nothing ever passes
    /// `gameplayScreen` to `showScreen`. Its body is a bare assignment with no
    /// `activate` and no repaint, which is a recovered fact about the
    /// transition rather than a shortcut -- routing through `showScreen`
    /// instead would add an activation and a repaint the original never
    /// performs.
    ///
    /// With gameplay installed the frame composites the world and then asks
    /// the active screen to draw over it. `GameplayScreen` records no 2D calls
    /// of its own -- on the device its overlay is `Hud.render()`, which
    /// [`crate::screen_render::render_active`] drives from `Hud`'s statics on
    /// the application `Runtime`.
    pub fn enter_gameplay(&mut self) {
        application::resume_gameplay(&mut self.runtime);
    }

    /// Starts gameplay at a chosen location instead of `/l0`.
    ///
    /// A debugging affordance, not a game route: the recovered code reaches
    /// any location but the first only through map travel, which needs the
    /// unlock item, so reproducing anything that lives on a later level --
    /// the camp's speakers, a merchant, a radiation section -- otherwise means
    /// replaying the campaign to get there.
    pub fn enter_gameplay_at(&mut self, location_id: i32) {
        // Unlike the retail route this helper can be invoked immediately after
        // `Session::open`, before the splash has parsed `/d`. Complete that
        // recovered bootstrap explicitly so the diagnostic cannot depend on a
        // constructor-preloaded world or crash in HUD/composite lookup.
        if self.runtime.font.text_offsets.is_none() {
            let settings_record = self.read_settings_record();
            let bootstrap = application::bootstrap_resources_and_screens(
                &mut self.runtime,
                &self.source,
                settings_record.as_deref(),
                &self.clock,
            );
            if bootstrap.is_ok() && settings_record.is_some() {
                // `ResourceManager.loadSettings` closes only after all three
                // assignments and `syncFromAudioSettings` complete.
                self.close_settings_record();
            }
            if let Err(error) = bootstrap {
                eprintln!("stalker-linux: diagnostic bootstrap: {error}");
            }
            self.materialize_bootstrap_images();
        }

        // Seed the same valid player/world state as NEW GAME, then suppress
        // only the narrative because this API's documented purpose is direct
        // inspection of a chosen location.
        stalker_game_xlat::world_mode::reset_for_new_game(
            &mut self.world,
            &mut self.runtime.game_state,
            &mut self.runtime.hud.timing,
        )
        .expect("diagnostic new-game state must initialize");
        self.world.opening_narrative_pending = false;
        self.world.current_location_id = location_id;
        self.world.selected_map_location_id = location_id;
        application::resume_gameplay(&mut self.runtime);
        if let Err(error) = self.load_location(location_id) {
            eprintln!("stalker-linux: diagnostic loadLocation({location_id}): {error}");
            return;
        }
        stalker_game_xlat::world_mode::set_world_mode(&mut self.world, WorldMode::Playing);
        self.drain_world_effects();
        self.world.simulation_paused = false;
    }

    /// Moves an already loaded diagnostic location to one authored sublevel.
    ///
    /// This does not call the loaders directly. It enters at the exact tail of
    /// `animateSublevelConnection`: publish `nextSublevelId`, execute
    /// `finishSublevelConnection`, then leave the normal `Session::frame` call
    /// to observe `FINALIZE_SUBLEVEL_CONNECTION`, invoke `updateWorld`, and
    /// draw the newly loaded destination in the same outer frame. This detail
    /// is observable at the ending: `updateWorld` enters `DIALOGUE`, but Java's
    /// already-taken FINALIZE branch still calls `drawWorld` once before later
    /// dialogue frames retain those pixels. Only the preceding camera animation
    /// is bypassed, so this remains evidence for the complete section-swap
    /// transaction rather than a second diagnostic implementation of it.
    pub fn enter_sublevel_for_diagnostic(
        &mut self,
        sublevel_id: i8,
    ) -> stalker_jvm::JavaResult<()> {
        self.world.next_sublevel_id = sublevel_id;
        stalker_game_xlat::world_mode::finish_sublevel_connection(
            &mut self.world,
            &mut self.runtime.hud.state.interaction_lock_visible,
        )
    }

    /// Loads an authored section at one of its exact arrival viewpoints.
    ///
    /// The ordinary section diagnostic uses the location's current viewpoint,
    /// which is sufficient for checking every section's assets but not for
    /// replaying a connection from both directions.  Set the Java owner before
    /// `finishSublevelConnection`: the following ordinary frame then reaches
    /// `loadSublevelRuntime`, whose final stage constructs the camera from this
    /// same `currentConnectionIndex`.
    pub fn enter_sublevel_viewpoint_for_diagnostic(
        &mut self,
        sublevel_id: i8,
        viewpoint_index: i8,
    ) -> stalker_jvm::JavaResult<()> {
        let sublevel_count = self.world.sublevel_count as i32;
        if sublevel_id < 0 || sublevel_id as i32 >= sublevel_count {
            return Err(stalker_jvm::JavaError::ArrayIndexOutOfBounds {
                index: sublevel_id as i32,
                length: sublevel_count,
            });
        }
        let viewpoint_count = self.world.viewpoint_count_by_sublevel[sublevel_id as usize] as i32;
        if viewpoint_index < 0 || viewpoint_index as i32 >= viewpoint_count {
            return Err(stalker_jvm::JavaError::ArrayIndexOutOfBounds {
                index: viewpoint_index as i32,
                length: viewpoint_count,
            });
        }
        self.world.current_connection_index = viewpoint_index;
        self.enter_sublevel_for_diagnostic(sublevel_id)
    }

    /// Orients the reticle toward one loaded interactive for the next ordinary
    /// FIRE frame.
    ///
    /// This writes only the two aim angles a player normally changes with the
    /// direction keys. An ordinary no-input frame then recomputes connection
    /// and interactive bounds through the translated `updateWorld` path. The
    /// following key still runs `handleGameplayInput ->
    /// findNearbyDialogueTrigger -> dispatchWorldEntityInteraction`, including
    /// every synchronous host effect at that seam. This is the interaction
    /// counterpart of positioning a section at an authored viewpoint for a
    /// deterministic diagnostic.
    pub fn aim_at_interactive_for_diagnostic(
        &mut self,
        interactive_index: i8,
    ) -> stalker_jvm::JavaResult<()> {
        let section = self.world.current_sublevel_id;
        if section < 0 || section as i32 >= self.world.sublevel_count as i32 {
            return Err(stalker_jvm::JavaError::ArrayIndexOutOfBounds {
                index: section as i32,
                length: self.world.sublevel_count as i32,
            });
        }
        let count = self.world.interactive_count_by_sublevel[section as usize] as i32;
        if interactive_index < 0 || interactive_index as i32 >= count {
            return Err(stalker_jvm::JavaError::ArrayIndexOutOfBounds {
                index: interactive_index as i32,
                length: count,
            });
        }
        let index = interactive_index as usize;
        self.world.aim_yaw_degrees = self.world.interactive_yaw_degrees[index];
        self.world.aim_pitch_degrees = (self.world.interactive_min_pitch_degrees[index]
            + self.world.interactive_max_pitch_degrees[index])
            / 2.0;
        self.frame();
        Ok(())
    }

    /// Traverses one authored connection through the live camera/state machine.
    ///
    /// This bypasses only the eligibility preceding `tryEnterAdjacentLevel`:
    /// an isolated diagnostic has not defeated the section's enemies.  The
    /// translated connection method, `setWorldMode(SUBLEVEL_CONNECTION)`, both
    /// animation legs, `finishSublevelConnection`, the FINALIZE loader and the
    /// final draw are the production implementations.  The session must use a
    /// virtual clock. The 250 ms diagnostic cadence samples the opening turn
    /// and both path legs without spending hundreds of redundant CPU raster
    /// frames on a single long corridor.
    pub fn traverse_connection_for_diagnostic(
        &mut self,
        connection_index: i8,
    ) -> stalker_jvm::JavaResult<FrameOutcome> {
        let source_sublevel = self.world.current_sublevel_id;
        let source = source_sublevel as i32;
        if source_sublevel < 0 || source >= self.world.sublevel_count as i32 {
            return Err(stalker_jvm::JavaError::ArrayIndexOutOfBounds {
                index: source,
                length: self.world.sublevel_count as i32,
            });
        }
        let connection_count = self.world.viewpoint_count_by_sublevel[source as usize] as i32;
        if connection_index < 0 || connection_index as i32 >= connection_count {
            return Err(stalker_jvm::JavaError::ArrayIndexOutOfBounds {
                index: connection_index as i32,
                length: connection_count,
            });
        }

        // The connection itself is unmodified. Only satisfy its two live-play
        // guards, which otherwise require winning the local fight first.
        let location = self.world.current_location_id as usize;
        self.world.sublevel_cleared_by_location[location][source as usize] = true;
        self.world.visible_undefeated_enemy_count = 0;
        self.world.dying_enemy_index = -1;
        stalker_game_xlat::gameplay_input::try_enter_adjacent_level(
            &mut self.world,
            connection_index,
            self.runtime.game_state.fields.current_weapon_slot,
        );
        if self.world.world_mode != WorldMode::SublevelConnection {
            return Err(stalker_jvm::JavaError::IllegalArgument(format!(
                "location {} section {source_sublevel} connection {connection_index} has no destination",
                self.world.current_location_id
            )));
        }
        let destination_sublevel = self.world.next_sublevel_id;

        for _ in 0..80 {
            self.advance_clock(250);
            let outcome = self.frame().clone();
            if self.world.current_sublevel_id == destination_sublevel
                && !matches!(
                    self.world.world_mode,
                    WorldMode::SublevelConnection | WorldMode::FinalizeSublevelConnection
                )
            {
                return Ok(outcome);
            }
        }
        Err(stalker_jvm::JavaError::IllegalArgument(format!(
            "location {} section {source_sublevel} connection {connection_index} did not settle within 20000 ms",
            self.world.current_location_id
        )))
    }

    /// Suppresses the 2D overlay so a captured frame shows the world.
    ///
    /// For comparison against a reference runtime and for diagnosing the load
    /// path. The device composites the world and then the screen on top; this
    /// stops after the first half.
    pub fn set_draw_screens(&mut self, draw_screens: bool) {
        self.draw_screens = draw_screens;
    }

    /// What the last frame's scene walk found.
    pub fn geometry_report(&self) -> &WorldGeometry {
        &self.last_geometry
    }

    /// The screen the router currently has installed.
    pub fn active_screen(&self) -> Option<ScreenRef> {
        self.runtime.canvas.active_screen
    }

    /// Whether the host should resume the non-blocking continuation of the
    /// second startup-splash paint.
    ///
    /// This is separate from LCDUI's repaint queue: Java has not returned from
    /// that paint while it yields on the three-second timer. The desktop host
    /// returned only to keep the window responsive and must re-enter once the
    /// timer's sole owner says its strict deadline has passed.
    pub(crate) fn startup_continuation_due(&self) -> bool {
        self.active_screen() == Some(ScreenRef::Loading)
            && self.runtime.loading.startup_continuation_due(&self.clock)
    }

    /// The application state, for tests and for the frame loop.
    /// The same, mutable, for a test that has to seed a progression state the
    /// port cannot yet reach through the game -- the map unlock, which is
    /// picked up from a level `/l0` does not place.
    pub fn runtime_mut(&mut self) -> &mut GameRuntime {
        &mut self.runtime
    }

    pub fn runtime(&self) -> &GameRuntime {
        &self.runtime
    }

    /// Advances and renders one frame.
    ///
    /// **`GameCanvas.paint` is one line**: `activeScreen.render(graphics)`. Only
    /// `GameplayScreen`'s implementation reaches `GameState.update`,
    /// `World.updateWorld` and `World.drawWorld`; every other screen draws its
    /// 2D calls onto the retained LCDUI surface and nothing else happens at all.
    /// A host that simulates and composites the world under whichever screen is
    /// installed is a different program: the settings, help and about screens
    /// are partial redraws that rely on the previous paint still being there,
    /// so under a world they read as a bar of black over the clip rectangle.
    ///
    /// The step is a variable clock delta, as the original's was; determinism
    /// comes from substituting the clock, not from fixing the step.
    pub fn frame(&mut self) -> &FrameOutcome {
        if self.runtime.canvas.active_screen != Some(ScreenRef::Gameplay) {
            return self.paint_screen_frame();
        }
        self.gameplay_frame();
        // GameplayScreen.render() requests its successor after
        // updateAndRenderFrame returns, including when that inner method caught
        // an exception. The desktop host consumes this counter as LCDUI's
        // coalesced repaint queue; without this edge it either stops after one
        // gameplay frame or has to invent an unconditional frame loop.
        self.runtime
            .gameplay
            .request_successor_frame(&mut self.runtime.canvas);
        self.last_outcome.as_ref().expect("gameplay_frame assigned")
    }

    /// Materialises the images whose game-owned labels were created by
    /// `LoadingScreen.bootstrapResourcesAndScreens`.
    ///
    /// This is presentation bookkeeping for the image labels the game already
    /// owns. `Hud.loadResources` is intentionally absent: Java does not call it
    /// at boot; it belongs to [`Self::load_location`].
    fn materialize_bootstrap_images(&mut self) {
        for (index, atlas) in self
            .runtime
            .font
            .font_atlas_png
            .clone()
            .into_iter()
            .enumerate()
        {
            let Some(bytes) = atlas else { continue };
            let label = stalker_me::lcdui::byte_array_label(&bytes);
            if self
                .labelled_images
                .iter()
                .any(|(candidate, _)| *candidate == label)
            {
                continue;
            }
            match self.images.create_from_byte_array(&bytes) {
                Ok(id) => register_labelled_image(
                    &mut self.labelled_images,
                    label,
                    id,
                    &format!("font atlas {index}"),
                ),
                Err(error) => eprintln!("stalker-linux: font{index}: {error}"),
            }
        }

        for name in self.runtime.resources.images.clone().into_iter().flatten() {
            if self
                .labelled_images
                .iter()
                .any(|(candidate, _)| *candidate == name)
            {
                continue;
            }
            let Some(bytes) = self.source.open(&name) else {
                continue;
            };
            match self.images.create_from_png(&name, bytes) {
                Ok(id) => {
                    let note = name.clone();
                    register_labelled_image(&mut self.labelled_images, name, id, &note);
                }
                Err(error) => eprintln!("stalker-linux: {name}: {error}"),
            }
        }
    }

    /// Copies the already-created canonical HUD images from Java's one loader
    /// arena into the framebuffer replay arena.
    ///
    /// This is host presentation bookkeeping only: `Hud.loadResources` has
    /// already run at its exact point inside `World.loadLocation`, and this
    /// method neither reopens `/g2d` nor owns another resources-loaded flag.
    fn sync_hud_images_from_loader(&mut self) {
        let mut labels = Vec::new();
        labels.extend(
            self.runtime
                .hud
                .sprites
                .weapon
                .iter()
                .flatten()
                .map(|image| image.label.clone()),
        );
        labels.extend(
            self.runtime
                .hud
                .sprites
                .reticle
                .iter()
                .flatten()
                .map(|image| image.label.clone()),
        );
        for image in [
            self.runtime.hud.state.hud_frame_image.as_ref(),
            self.runtime.hud.state.interaction_lock_image.as_ref(),
            self.runtime.hud.state.damage_overlay_image.as_ref(),
            self.runtime.hud.sprites.muzzle_flash.as_ref(),
            self.runtime.hud.state.radiation_icon_image.as_ref(),
        ]
        .into_iter()
        .flatten()
        {
            labels.push(image.label.clone());
        }
        for label in labels {
            if self
                .labelled_images
                .iter()
                .any(|(candidate, _)| *candidate == label)
            {
                continue;
            }
            let Some(loader_id) = self.loader_statics.images.find_by_label(&label) else {
                continue;
            };
            let Some(image) = self.loader_statics.images.get(loader_id).cloned() else {
                continue;
            };
            let id = self.images.insert(image);
            let note = format!("a HUD image recorded as {label}");
            register_labelled_image(&mut self.labelled_images, label, id, &note);
        }
    }

    /// `GameCanvas.paint` for every screen that is not `GameplayScreen`.
    fn paint_screen_frame(&mut self) -> &FrameOutcome {
        let mut hud_calls = Vec::new();
        let loading_action = match crate::screen_render::render_active(
            &mut self.runtime,
            &mut self.world,
            self.platform.frames_per_second,
            0, // no portable equivalent of CLDC Runtime.freeMemory()
            &self.clock,
            &mut hud_calls,
        ) {
            Ok(rendered) => rendered,
            Err(error) => {
                // `GameCanvas.paint` and ordinary Screen.render methods have no
                // catch. Do not turn a broken render path into a stale frame.
                panic!("GameCanvas.paint: {error}");
            }
        };
        // `LoadingScreen.render` transitions *during* the paint, so the frame
        // that draws the interstitial is also the one that installs the
        // destination.
        let bootstrapped_this_frame = loading_action
            == stalker_game_xlat::loading_screen::LoadingAction::BootstrapResourcesAndScreens;
        // `ResourceManager.loadSettings` is called only by the bootstrap arm.
        // Reading RMS on every unrelated paint creates Java calls that do not
        // exist and, with real open-handle semantics, leaks handles.
        let settings_record = if bootstrapped_this_frame {
            self.read_settings_record()
        } else {
            None
        };
        let applied = application::apply_loading_action(
            &mut self.runtime,
            loading_action,
            &self.source,
            settings_record.as_deref(),
            &self.clock,
        );
        if applied.is_ok() && settings_record.is_some() {
            self.close_settings_record();
        }
        let host_action = match applied {
            // LoadingScreen.render and its synchronous resource actions have
            // no encompassing catch. Logging and continuing here used to
            // manufacture a frozen, partially transitioned screen.
            Ok(action) => action,
            Err(error) => panic!("GameCanvas.paint/LoadingScreen.render: {error}"),
        };
        if let Some(action) = host_action {
            if let Err(error) = self.perform_loading_host_action(action) {
                panic!("GameCanvas.paint/LoadingScreen.render: {error}");
            }
            if let Err(error) =
                application::complete_loading_host_action(&mut self.runtime, &self.clock)
            {
                panic!("GameCanvas.paint/LoadingScreen.render: {error}");
            }
        }
        if bootstrapped_this_frame {
            self.materialize_bootstrap_images();
        }
        if let Err(error) = self.apply_router_requests() {
            panic!("GameCanvas.paint/LoadingScreen.render: {error}");
        }

        let images = &self.images;
        let labelled = &self.labelled_images;
        let mut replay_report = ReplayReport::default();
        let outcome = crate::frame::render_screen_frame(&mut self.surfaces, |graphics| {
            replay_report = replay(
                graphics,
                images,
                &|image| resolve_image(labelled, image),
                &hud_calls,
            );
        });
        self.last_replay = replay_report;
        self.last_hud_calls = hud_calls;
        self.last_outcome = Some(outcome);
        self.last_outcome.as_ref().expect("just assigned")
    }

    /// Carries out what `handleGameplayInput` decided.
    ///
    /// Performs a list of gameplay effects, for a driver that produced them
    /// by calling into the game layer directly rather than through a key.
    pub fn apply_effects(&mut self, effects: &[gameplay_input::GameplayInputEffect]) {
        if let Err(error) = self.apply_gameplay_effects(effects) {
            panic!("gameplay effect: {error}");
        }
    }

    fn apply_gameplay_effects(
        &mut self,
        effects: &[gameplay_input::GameplayInputEffect],
    ) -> stalker_jvm::JavaResult<()> {
        use gameplay_input::GameplayInputEffect as Effect;
        let mut result = Ok(());
        for effect in effects {
            match effect {
                Effect::PlaySound(track) => stalker_game_xlat::audio_manager::play(
                    &mut self.runtime.audio,
                    *track,
                    self.world.third_person_transition_active,
                    self.world.enemy_damage_window_active,
                ),
                Effect::Vibrate(millis) => {
                    stalker_game_xlat::audio_manager::vibrate(&mut self.runtime.audio, *millis)
                }
                Effect::LoadInventoryUiImages => {
                    resource_manager::load_inventory_ui_images(
                        &mut self.runtime.resources,
                        &self.source,
                    );
                }
                Effect::RebuildAvailableMapLocations => {
                    if let Err(error) = map_travel::rebuild_available_map_locations(
                        &mut self.runtime.game_state,
                        &self.world,
                    ) {
                        result = Err(error);
                        break;
                    }
                }
                Effect::ShowPauseMenu => {
                    // `UiLayout.inventoryController = new InventoryController()`
                    // is inside `handleGameplayInput`'s pause arm, not merely
                    // the one constructed during Application bootstrap. A new
                    // pause therefore discards any child/carousel state left by
                    // the preceding inventory visit before showing ListMenu.
                    self.runtime.inventory =
                        match stalker_game_xlat::inventory_screens::InventoryScreens::new(
                            &self.runtime.font,
                            &self.runtime.resources,
                        ) {
                            Ok(inventory) => inventory,
                            Err(error) => {
                                result = Err(error);
                                break;
                            }
                        };
                    self.runtime.layout.inventory_controller = Some(ScreenRef::InventoryController);
                    if let Err(error) = application::show_screen(
                        &mut self.runtime,
                        ScreenRef::ListMenu,
                        stalker_game_xlat::screen_state::list_menu_context::PAUSE_MENU,
                        &self.clock,
                    ) {
                        result = Err(error);
                        break;
                    }
                    // The recovered method calls requestRepaint even though
                    // accepted showScreen also marks the canvas dirty. Preserve
                    // the call edge instead of simplifying an observable host
                    // boundary away.
                    application::request_repaint(&mut self.runtime);
                    self.world.simulation_paused = true;
                }
                Effect::ReleaseUiImages => {
                    resource_manager::release_ui_images(&mut self.runtime.resources)
                }
                Effect::SaveGame => self.save_game(),
                Effect::EnterMapTravelScreen => {
                    // `GameState.enterMapTravelScreen()`: the mode switch and
                    // `commitMapTravelSelection`, which pays the arrival reward
                    // for wherever the last journey ended.
                    let mut label_lines =
                        std::mem::take(&mut self.runtime.hud.map_location_label_lines);
                    let call_result = stalker_game_xlat::map_travel::enter_map_travel_screen(
                        &self.runtime.font,
                        &mut self.runtime.game_state,
                        &mut self.world,
                        &mut label_lines,
                    );
                    self.runtime.hud.map_location_label_lines = label_lines;
                    if let Err(error) = call_result {
                        result = Err(error);
                        break;
                    }
                }
                // `openPickupScreen()` / `openMerchantScreen()`: the inventory
                // controller in the transfer or trade context, then a repaint.
                Effect::OpenPickupScreen | Effect::OpenMerchantScreen => {
                    let context = if matches!(effect, Effect::OpenPickupScreen) {
                        stalker_game_xlat::inventory_screens::inventory_context::ITEM_TRANSFER
                    } else {
                        stalker_game_xlat::inventory_screens::inventory_context::TRADE
                    };
                    if let Err(error) = application::show_screen(
                        &mut self.runtime,
                        ScreenRef::InventoryController,
                        context,
                        &self.clock,
                    ) {
                        result = Err(error);
                        break;
                    }
                    application::request_repaint(&mut self.runtime);
                }
                // `Hud.initializeDialogueTextCache()` +
                // `Hud.resetDialogueTitleScroll()`.
                Effect::BeginDialogueHud | Effect::InitializeDialogueHud => {
                    let ids = self
                        .runtime
                        .game_state
                        .fields
                        .dialogue_text_ids
                        .clone()
                        .unwrap_or_default();
                    let font = self.runtime.font.clone();
                    if let Err(error) = stalker_game_xlat::hud::initialize_dialogue_text_cache(
                        &font,
                        &mut self.runtime.hud.dialogue,
                        &ids,
                    ) {
                        result = Err(error);
                        break;
                    }
                    stalker_game_xlat::hud::reset_dialogue_title_scroll(
                        &mut self.runtime.hud.dialogue,
                        &self.clock,
                    );
                    // `setWorldMode(DIALOGUE)` already ran synchronously
                    // inside `beginDialogue`, exactly as the bytecode orders
                    // it before `GameState.update`'s tail.
                }
                // `Application.instance.playerCount = 0`.
                Effect::ResetPlayerCount => self.runtime.app.player_count = 0,
            }
        }
        self.last_gameplay_effects = effects.to_vec();
        self.perform_audio_commands();
        result
    }

    /// What the last gameplay frame's input handler decided.
    pub fn last_gameplay_effects(&self) -> &[gameplay_input::GameplayInputEffect] {
        &self.last_gameplay_effects
    }

    /// `World.updateWorld()`.
    ///
    /// The three loading modes return **before** `updateClocks`, so a frame
    /// spent loading advances neither the simulation clock nor any animation --
    /// which is what keeps a long load from being replayed as elapsed game
    /// time. Every other mode clocks first and then dispatches.
    ///
    /// The mode guard, clock/animation calls, dispatcher and timed-mode tail
    /// all live in the one transliterated body. This adapter supplies only the
    /// clock and cross-owner capabilities; it does not repeat the Java switch.
    fn update_world(&mut self) -> stalker_jvm::JavaResult<()> {
        use stalker_game_xlat::world_mode as mode;
        let (result, loader_changed, loaded_location, loaded_sublevel, scene_changed) = {
            let mut runtime = LiveAdvanceWorldModeRuntime {
                source: &self.source,
                runtime: &mut self.runtime,
                platform: &mut self.platform,
                loader_statics: &mut self.loader_statics,
                load_log: &mut self.load_log,
                clock: &self.clock,
                loader_changed: false,
                loaded_location: None,
                loaded_sublevel: None,
                scene_changed: false,
            };
            let result = mode::update_world(&mut self.world, &mut runtime, &self.clock);
            (
                result,
                runtime.loader_changed,
                runtime.loaded_location,
                runtime.loaded_sublevel,
                runtime.scene_changed,
            )
        };

        // Loader arenas are Java statics and keep partial writes even when the
        // current Java call throws. Host texture/presentation bookkeeping only
        // follows a successfully completed load, as before.
        if loader_changed {
            self.textures
                .absorb_loader_images(&self.loader_statics.images);
        }
        result?;
        if loaded_location.is_some() {
            self.sync_hud_images_from_loader();
        }
        if scene_changed {
            self.resolve_scene_textures();
        }
        if let Some(location_id) = loaded_location {
            self.showing = format!("location {location_id}");
        }
        if let Some(sublevel_id) = loaded_sublevel {
            self.showing = format!(
                "location {} section {sublevel_id}",
                self.world.current_location_id
            );
        }

        // A few deeper callees still use explicit host events. Drain them only
        // after the one translated updateWorld body has returned; direct
        // advanceWorldMode/setWorldMode calls above already ran synchronously.
        self.perform_world_effects()?;
        Ok(())
    }

    /// `updateRadiationDamage()` through the canonical World/GameState/Hud
    /// owners.
    ///
    /// `applyRadiationDamageTick` raises `radiationDamageActive` *before* the
    /// damage lands, which is what suppresses the hit sound -- `applyDamage`
    /// only plays it outside radiation damage. The vibration is not guarded.
    fn update_radiation_damage(&mut self) -> stalker_jvm::JavaResult<()> {
        let mut effects = Vec::new();
        stalker_game_xlat::world_updates::update_radiation_damage(
            &mut self.world,
            &mut self.runtime.game_state,
            &mut self.runtime.hud.state,
            &mut effects,
        )?;
        for effect in effects {
            match effect {
                gameplay_input::GameplayInputEffect::PlaySound(track) => {
                    stalker_game_xlat::audio_manager::play(
                        &mut self.runtime.audio,
                        track,
                        self.world.third_person_transition_active,
                        self.world.enemy_damage_window_active,
                    )
                }
                gameplay_input::GameplayInputEffect::Vibrate(millis) => {
                    stalker_game_xlat::audio_manager::vibrate(&mut self.runtime.audio, millis)
                }
                _ => unreachable!("radiation damage emits only audio/haptic effects"),
            }
        }
        Ok(())
    }

    /// Carries out what `setWorldMode`/`advanceWorldMode` recorded.
    ///
    /// The world layer records callees that need the archive, images, screen
    /// router, GameState, Hud or platform rather than pretending those owners
    /// are World fields. The match is exhaustive, so adding an effect without a
    /// production implementation is a compile error rather than a silently
    /// dropped call.
    fn perform_world_effects(&mut self) -> stalker_jvm::JavaResult<crate::world_camera::Proximity> {
        use stalker_game_xlat::world_mode::Effect;
        let mut effects = std::collections::VecDeque::from(std::mem::take(&mut self.world.effects));
        let mut proximity = crate::world_camera::Proximity::default();
        while let Some(effect) = effects.pop_front() {
            match effect {
                Effect::LoadLocation(location_id) => self.load_location(location_id)?,
                Effect::ReleaseUiImages => {
                    resource_manager::release_ui_images(&mut self.runtime.resources)
                }
                Effect::LoadInventoryUiImages => {
                    resource_manager::load_inventory_ui_images(
                        &mut self.runtime.resources,
                        &self.source,
                    );
                }
                Effect::LoadInitialUiImages => {
                    resource_manager::load_initial_ui_images(
                        &mut self.runtime.resources,
                        &self.source,
                    );
                }
                Effect::AudioStop => {
                    stalker_game_xlat::audio_manager::stop(&mut self.runtime.audio)
                }
                Effect::ResetLoadingStepCount => {
                    self.runtime.hud.state.loading_step_count = 0;
                }
                Effect::InitializeOpeningNarrative => {
                    // `Hud.initializeOpeningNarrative()`: wrap text 378 to 115
                    // pixels, derive the scroll duration from the line count,
                    // and backdate the start by three seconds.
                    let lines = stalker_game_xlat::bitmap_font::wrap_text(
                        &self.runtime.font,
                        i32::from(stalker_game_xlat::hud::TEXT_PERIMETER_IS_LEFT_BEHIND_378),
                        115,
                        0,
                    )?;
                    let line_count = lines.len() as i32;
                    self.runtime.hud.opening_narrative_lines = lines;
                    stalker_game_xlat::hud::initialize_opening_narrative(
                        &mut self.runtime.hud.timing,
                        line_count,
                        self.clock.current_time_millis() as i32,
                    );
                }
                Effect::InstantiateSublevelRuntime(sublevel) => {
                    let mut runtime =
                        Runtime::resume(&self.source, std::mem::take(&mut self.loader_statics));
                    let result = world_runtime::instantiate_sublevel_runtime(
                        &mut runtime,
                        &mut self.world,
                        &mut self.runtime.hud,
                        sublevel,
                    );
                    let (statics, log) = runtime.into_statics();
                    self.loader_statics = statics;
                    self.load_log.extend(log);
                    self.textures
                        .absorb_loader_images(&self.loader_statics.images);
                    result?;
                }
                // `Z1MeshLoader.finishTextureCachePass()`, between the two
                // halves of the section swap.
                Effect::FinishTextureCachePass => {
                    stalker_game_xlat::z1_mesh_loader::finish_texture_cache_pass(
                        &mut self.loader_statics.z1,
                    )?;
                }
                Effect::LoadSublevelRuntime(sublevel) => {
                    world_runtime::load_sublevel_runtime(
                        &mut self.world,
                        &mut self.runtime.hud.state.loading_step_count,
                        &mut self.platform,
                        &mut self.runtime.game_state,
                        &mut self.runtime.hud.timing,
                        sublevel as i8,
                    )?;
                    self.resolve_scene_textures();
                    self.showing = format!(
                        "location {} section {}",
                        self.world.current_location_id, sublevel
                    );
                }
                Effect::ShowMainMenuWithMusic => {
                    self.showing = "menu".to_string();
                    application::show_screen(
                        &mut self.runtime,
                        ScreenRef::MainMenu,
                        stalker_game_xlat::main_menu::main_menu_context::SHOW_WITH_MUSIC,
                        &self.clock,
                    )?;
                }
                Effect::RequestRepaint => application::request_repaint(&mut self.runtime),
                Effect::PlayFootstep => stalker_game_xlat::audio_manager::play(
                    &mut self.runtime.audio,
                    stalker_game_xlat::audio_manager::sound_id::FOOTSTEP,
                    self.world.third_person_transition_active,
                    self.world.enemy_damage_window_active,
                ),
                Effect::ConfigureThirdPersonPlayerEquipment(weapon_slot) => {
                    world_runtime::configure_third_person_player_equipment(
                        &mut self.world,
                        weapon_slot,
                    )?;
                }
                Effect::BeginEndingCutscene => {
                    let mut gameplay_effects = Vec::new();
                    let (statics, log, result) = {
                        let mut runtime =
                            Runtime::resume(&self.source, std::mem::take(&mut self.loader_statics));
                        let result = world_runtime::begin_ending_cutscene(
                            &mut runtime,
                            &mut self.world,
                            &mut self.runtime.game_state,
                            &mut gameplay_effects,
                        );
                        let (statics, log) = runtime.into_statics();
                        (statics, log, result)
                    };
                    self.loader_statics = statics;
                    self.load_log.extend(log);
                    self.textures
                        .absorb_loader_images(&self.loader_statics.images);
                    self.apply_gameplay_effects(&gameplay_effects)?;
                    result?;
                    self.resolve_scene_textures();
                }
                // The first five calls in `advanceWorldMode(PLAYING)` share a
                // cross-owner adapter: the World arrays, Hud's lock flag and
                // PlatformUtil's RNG must be borrowed together. Consume the
                // exact remaining four markers before running that ordered
                // transliteration. Any future reorder fails here rather than
                // silently running a host-authored approximation.
                Effect::UpdateSublevelCleared => {
                    for expected in [
                        Effect::UpdateEnemyVisibility,
                        Effect::UpdateActiveEnemyAimBounds,
                        Effect::UpdateNearbyConnections,
                        Effect::UpdateNearbyInteractives,
                    ] {
                        let actual = effects.pop_front();
                        assert_eq!(
                            actual,
                            Some(expected),
                            "advanceWorldMode PLAYING effect order changed"
                        );
                    }
                    proximity = crate::world_camera::update_proximity(
                        &mut self.world,
                        &mut self.runtime.hud,
                        &mut self.platform,
                        &mut self.runtime.game_state,
                    )?;
                }
                Effect::UpdateRadiationDamage => {
                    self.update_radiation_damage()?;
                    // `advanceWorldMode` reads this GameState-owned field after
                    // radiation. Its initial scalar argument can catch health
                    // that was already zero; this second check is what catches
                    // a radiation tick that kills during the same effect chain.
                    if self.runtime.game_state.current_health <= 0
                        && self.world.world_mode == WorldMode::Playing
                    {
                        stalker_game_xlat::world_mode::set_timed_world_mode(
                            &mut self.world,
                            WorldMode::Death,
                            3_000,
                        );
                    }
                }
                Effect::UpdateCameraAndEndingCutscene => {
                    let mut camera_effects = Vec::new();
                    stalker_game_xlat::world_mode::update_camera_and_ending_cutscene(
                        &mut self.world,
                        &mut self.runtime.game_state,
                        &mut camera_effects,
                        &mut self.runtime.hud.state.interaction_lock_visible,
                        self.platform.frames_per_second,
                    );
                    if !camera_effects.is_empty() {
                        self.apply_gameplay_effects(&camera_effects)?;
                    }
                }
                Effect::UpdateEnemyVisibility
                | Effect::UpdateActiveEnemyAimBounds
                | Effect::UpdateNearbyConnections
                | Effect::UpdateNearbyInteractives => {
                    // These are consumed as the checked tail of
                    // `UpdateSublevelCleared` above. Seeing one independently
                    // means the original call sequence and adapter disagree.
                    panic!("orphaned PLAYING world effect: {effect:?}");
                }
            }
            // Java calls nested effects synchronously. An adapter may enqueue
            // one while it runs (beginDialogue enters DIALOGUE and loads the
            // inventory UI), so consume that tail before returning rather than
            // delaying it until another frame.
            effects.extend(std::mem::take(&mut self.world.effects));
        }
        // The match above is deliberately exhaustive. A new World effect does
        // not compile until the native runtime chooses how to perform it;
        // silently storing an unknown variant recreated the orphaned-call bug.
        self.last_world_effects.clear();
        self.perform_audio_commands();
        Ok(proximity)
    }

    /// `World.loadLocation(int)` against the player's archive, plus the camera
    /// `loadSublevelRuntime` installs at its end.
    fn load_location(&mut self, location_id: i32) -> stalker_jvm::JavaResult<()> {
        let (statics, log, result) = {
            let mut runtime =
                Runtime::resume(&self.source, std::mem::take(&mut self.loader_statics));
            let game_runtime = &mut self.runtime;
            let result = world_runtime::load_location(
                &mut runtime,
                &mut self.world,
                &mut self.platform,
                &mut game_runtime.game_state,
                &game_runtime.resources,
                &mut game_runtime.hud,
                location_id,
            );
            let (statics, log) = runtime.into_statics();
            (statics, log, result)
        };
        self.loader_statics = statics;
        self.load_log.extend(log);
        self.textures
            .absorb_loader_images(&self.loader_statics.images);
        result?;
        self.sync_hud_images_from_loader();
        self.resolve_scene_textures();
        self.showing = format!("location {location_id}");
        Ok(())
    }

    /// Re-resolves every `Texture2D` the newly loaded section bound.
    fn resolve_scene_textures(&mut self) {
        if let Some(root) = self.world.scene_world {
            self.textures
                .resolve_scene(&self.source, &self.world.scene, root);
        }
    }

    /// `GameplayScreen.render` -> `updateAndRenderFrame()`.
    fn gameplay_frame(&mut self) -> &FrameOutcome {
        // This is the first branch of `GameplayScreen.updateAndRenderFrame`,
        // before `GameState.update`: a MIDlet/Canvas suspension abandons the
        // whole frame, not merely its final paint. Passing the flag only to the
        // compositor used to retain the pixels while still advancing gameplay
        // invisibly underneath them.
        if self.runtime.canvas.resume_repaint_pending {
            let outcome = render_frame(&mut self.surfaces, &self.world, true, &[], |_| {});
            self.last_outcome = Some(outcome);
            return self.last_outcome.as_ref().expect("just assigned");
        }

        // `GameState.update()`. `handleGameplayInput` is the only reader of the
        // polled key flags, and it is what turns the aim, fires the weapon,
        // reloads and opens the pause menu -- one step per rendered frame per
        // held key, which is why a held direction key turns faster on a faster
        // device.
        let mut effects = Vec::new();
        let update_result = gameplay_input::update(
            &mut self.runtime.game_state,
            &mut self.world,
            &mut self.input,
            &mut self.runtime.hud.timing,
            &mut self.runtime.hud.state,
            &mut self.platform,
            &self.runtime.font,
            &mut self.runtime.hud.map_location_label_lines,
            &self.clock,
            &self.loader_statics.characters,
            &mut effects,
        );
        // These effects are Java calls made synchronously inside
        // `GameState.update`. They therefore share updateAndRenderFrame's
        // catch boundary. A host adapter failure must abandon the rest of this
        // frame, not unwind the native process. Effects completed before the
        // failure remain visible, just as Java leaves prior static writes and
        // drawing operations intact.
        let effect_result = self.apply_gameplay_effects(&effects);
        if let Err(error) = effect_result.and(update_result) {
            eprintln!("stalker-linux: GameState.update: {error}");
            let outcome = crate::frame::render_frame_with_fault(
                &mut self.surfaces,
                self.world.world_mode,
                &self.world,
                false,
                FrameFault::InGameStateUpdate,
                &[],
                |_| {},
            );
            self.last_outcome = Some(outcome);
            return self.last_outcome.as_ref().expect("just assigned");
        }

        // `handleGameplayInput` can call `World.setWorldMode` synchronously.
        // In Java, that setter performs its resource side effects before
        // returning to `GameState.update`: entering DIALOGUE loads the three
        // inventory/UI atlases immediately.  Waiting until `update_world`
        // strands those effects, because DIALOGUE is deliberately excluded
        // from the world-update modes below.  Drain at the call boundary, while
        // preserving the original order: input -> setWorldMode effects -> the
        // new mode's frame dispatch.
        if let Err(error) = self.perform_world_effects() {
            eprintln!("stalker-linux: GameState.update: {error}");
            let outcome = crate::frame::render_frame_with_fault(
                &mut self.surfaces,
                self.world.world_mode,
                &self.world,
                false,
                FrameFault::InGameStateUpdate,
                &[],
                |_| {},
            );
            self.last_outcome = Some(outcome);
            return self.last_outcome.as_ref().expect("just assigned");
        }

        // ```java
        // if (worldMode == PLAYING || SUBLEVEL_CONNECTION || LOAD_LOCATION
        //         || LOAD_REQUESTED || FINALIZE_SUBLEVEL_CONNECTION
        //         || ENDING || DEATH) {
        //     World.updateWorld();
        //     World.drawWorld(GameCanvas.currentGraphics);
        // }
        // ```
        //
        // `WORLD_MAP`, `DIALOGUE` and `OPENING_NARRATIVE` are **absent from that
        // list**, so those three freeze the simulation clock entirely: no
        // `updateClocks`, no animation, and no `recordFrame` either, because
        // that is `drawWorld`'s first line.
        // The outer GameplayScreen branch is evaluated before `updateWorld`.
        // Keep that exact value: the update may publish a different mode, but
        // Java still proceeds to the already-selected `drawWorld` call.
        let frame_world_mode = self.world.world_mode;
        let world_updates = matches!(
            frame_world_mode,
            WorldMode::Playing
                | WorldMode::SublevelConnection
                | WorldMode::LoadLocation
                | WorldMode::LoadRequested
                | WorldMode::FinalizeSublevelConnection
                | WorldMode::Ending
                | WorldMode::Death
        );
        if world_updates {
            match self.update_world() {
                Ok(_) => {}
                Err(error) => {
                    eprintln!("stalker-linux: World.updateWorld: {error}");
                    let outcome = crate::frame::render_frame_with_fault(
                        &mut self.surfaces,
                        frame_world_mode,
                        &self.world,
                        false,
                        FrameFault::InUpdateWorld,
                        &[],
                        |_| {},
                    );
                    self.last_outcome = Some(outcome);
                    return self.last_outcome.as_ref().expect("just assigned");
                }
            }
            // `PlatformUtil.recordFrame()` -- `drawWorld`'s first statement,
            // before that method's own mode guard.
            stalker_game_xlat::platform_util::record_frame(&mut self.platform, &self.clock);
        }
        // `GameplayScreen.updateAndRenderFrame` and `drawWorld` both switch on
        // the *current* mode, which `handleGameplayInput` may have changed this
        // frame -- FIRE over a usable connection sets `SUBLEVEL_CONNECTION`.
        // `drawWorld` returns before binding the target in these four modes, so
        // nothing 3D is drawn and the previous frame's world is left on screen.
        let draws_world = world_updates
            && !matches!(
                self.world.world_mode,
                WorldMode::LoadRequested
                    | WorldMode::LoadLocation
                    | WorldMode::FinalizeSublevelConnection
                    | WorldMode::OpeningNarrative
            );

        self.last_geometry = if draws_world {
            self.geometry()
        } else {
            WorldGeometry::default()
        };

        // The 2D overlay. Every screen records what it draws as an ordered
        // call list -- the same list the retail-vs-candidate oracle compares
        // field for field. Replaying it means the pixels come from calls that
        // were checked, not from a second drawing path written beside them.
        let mut hud_calls = Vec::new();
        // `Hud.render()` reaches the canonical `World` and `GameState`
        // owners directly, just as the Java statics do. In particular its two
        // proximity methods run here again in their original short-circuit
        // order instead of reusing `updateWorld`'s earlier answers.
        let hud_fault = match if self.draw_screens {
            crate::screen_render::render_active(
                &mut self.runtime,
                &mut self.world,
                self.platform.frames_per_second,
                0, // no portable equivalent of CLDC Runtime.freeMemory()
                &self.clock,
                &mut hud_calls,
            )
        } else {
            Ok(stalker_game_xlat::loading_screen::LoadingAction::None)
        } {
            Ok(_) => FrameFault::None,
            Err(error) => {
                // `Hud.render` is inside GameplayScreen.updateAndRenderFrame's
                // catch, so a gameplay HUD failure abandons the remainder of
                // this frame only. Calls issued before the exception remain
                // observable on Java's Graphics and must still be replayed.
                eprintln!("stalker-linux: render: {error}");
                FrameFault::InHudRender
            }
        };
        let images = &self.images;
        let labelled = &self.labelled_images;
        let mut replay_report = ReplayReport::default();

        // One draw per submesh, each under its own recovered state and its own
        // texture. Both are per-material facts; one section mixes opaque
        // scenery, `CULL_NONE` foliage and threshold-cut sprites.
        let scene = &self.world.scene;
        let textures = &self.textures;
        let draws: Vec<WorldDraw<'_>> = self
            .last_geometry
            .batches
            .iter()
            .map(|batch| WorldDraw {
                raster: batch.raster,
                texture: batch
                    .texture
                    .and_then(|texture| textures.unit(scene, texture)),
                triangles: &batch.triangles,
            })
            .collect();

        let outcome = crate::frame::render_frame_with_fault(
            &mut self.surfaces,
            frame_world_mode,
            &self.world,
            self.runtime.canvas.resume_repaint_pending,
            hud_fault,
            &draws,
            |graphics| {
                replay_report = replay(
                    graphics,
                    images,
                    &|image| resolve_image(labelled, image),
                    &hud_calls,
                );
            },
        );
        self.last_replay = replay_report;
        self.last_hud_calls = hud_calls;
        self.last_outcome = Some(outcome);
        self.last_outcome.as_ref().expect("just assigned")
    }

    /// Projects the loaded scene through the level's own camera.
    ///
    /// The matrix is `Graphics3D.render(World)`'s: the active camera's
    /// projection times the inverse of its world transform. The camera is the
    /// one `configureCameraAndAimBounds` installed at the player's viewpoint,
    /// so this is the game's pose rather than a fit to the level's bounds.
    ///
    /// A level with no camera -- an empty or failed load -- falls back to the
    /// bounding-sphere orbit fit, which is a **diagnostic** view: it shows that
    /// geometry exists rather than claiming to be the game's frame.
    fn geometry(&self) -> WorldGeometry {
        let Some(root) = self.world.scene_world else {
            return WorldGeometry::default();
        };
        if let Some(matrix) = crate::world_camera::view_projection(&self.world) {
            // The camera-to-world transform is what the sprite quads face.
            let active_camera = self.world.active_camera;
            let camera_world =
                active_camera.and_then(|camera| self.world.scene.transform_to(camera, root).ok());
            let camera_scope = active_camera
                .map(|camera| self.world.scene.get(camera).scope)
                .unwrap_or(u32::MAX);
            return world_render::collect_with_camera_scope(
                &self.world.scene,
                root,
                &matrix,
                camera_world.as_ref(),
                camera_scope,
            );
        }
        world_render::collect(&self.world.scene, root, &self.orbit_fit(), None)
    }

    /// A bounding-sphere orbit fit, for a level with no installed camera.
    fn orbit_fit(&self) -> Transform {
        let (center, radius) = self.scene_bounds();
        let scale = 0.9 / radius;
        let mut rotation = Transform::identity();
        rotation.post_rotate(55.0, 1.0, 0.0, 0.0);
        Transform::scaling(scale, scale, scale)
            .multiply(&rotation)
            .multiply(&Transform::translation(-center[0], -center[1], -center[2]))
    }

    /// Where the recovered camera ended up, for a run to report.
    ///
    /// The pose is the whole point of `configureCameraAndAimBounds`, and a
    /// wrong one looks like a plausible picture of the same level. Printing it
    /// makes the comparison against a reference runtime a comparison of
    /// numbers rather than of impressions.
    pub fn camera_report(&self) -> String {
        format!(
            "section {} viewpoint {} at [{:.2}, {:.2}, {:.2}], base yaw {} deg, \
             aim {:+.1}/{:+.1} within -{:.0}..+{:.0}",
            self.world.current_sublevel_id,
            self.world.current_connection_index,
            self.world.camera_position[0],
            self.world.camera_position[1],
            self.world.camera_position[2],
            self.world.base_camera_yaw_degrees,
            self.world.aim_yaw_degrees,
            self.world.aim_pitch_degrees,
            crate::world_camera::aim_bounds(
                &self.world,
                self.world.current_sublevel_id,
                self.world.current_connection_index,
            )
            .map(|bounds| bounds.1)
            .unwrap_or(0.0),
            crate::world_camera::aim_bounds(
                &self.world,
                self.world.current_sublevel_id,
                self.world.current_connection_index,
            )
            .map(|bounds| bounds.0)
            .unwrap_or(0.0),
        )
    }

    /// How many textures the level bound, and how many did not resolve.
    pub fn texture_report(&self) -> (usize, &[String]) {
        (self.textures.len(), &self.textures.unresolved)
    }

    /// A bounding sphere over everything the scene draws.
    ///
    /// Derived rather than read from a header: the level is assembled from many
    /// placed objects and has no single recovered bound.
    fn scene_bounds(&self) -> ([f32; 3], f32) {
        let Some(root) = self.world.scene_world else {
            return ([0.0; 3], 1.0);
        };
        let geometry = world_render::collect(&self.world.scene, root, &Transform::identity(), None);
        let mut minimum = [f32::MAX; 3];
        let mut maximum = [f32::MIN; 3];
        let mut seen = false;
        for batch in &geometry.batches {
            for triangle in &batch.triangles {
                for corner in triangle {
                    seen = true;
                    for axis in 0..3 {
                        minimum[axis] = minimum[axis].min(corner.position[axis]);
                        maximum[axis] = maximum[axis].max(corner.position[axis]);
                    }
                }
            }
        }
        if !seen {
            return ([0.0; 3], 1.0);
        }
        let center = [
            (minimum[0] + maximum[0]) * 0.5,
            (minimum[1] + maximum[1]) * 0.5,
            (minimum[2] + maximum[2]) * 0.5,
        ];
        let radius = (0..3)
            .map(|axis| (maximum[axis] - minimum[axis]) * 0.5)
            .fold(0.0f32, f32::max)
            .max(0.001);
        (center, radius)
    }

    /// The game's `World`, including the scene graph `loadLocation` built.
    pub fn world(&self) -> &World {
        &self.world
    }

    /// `PlatformUtil.framesPerSecond`, the measured paint rate the recovered
    /// recoil and money-notification rules branch on. Exposed so the
    /// differential oracle can hold the candidate to the same measurement
    /// rather than assuming both sides sampled the same frames.
    pub fn frames_per_second(&self) -> i32 {
        self.platform.frames_per_second
    }

    /// The same, mutable, for a test seeding a state the port cannot yet reach
    /// through the game.
    /// The three borrows `dispatchWorldEntityInteraction` needs, taken
    /// together so a caller can drive it exactly as `handleGameplayInput`
    /// does.
    pub fn interaction_parts(
        &mut self,
    ) -> (
        &mut stalker_game_xlat::game_state::GameState,
        &mut World,
        &mut stalker_game_xlat::hud::HudTimingState,
    ) {
        (
            &mut self.runtime.game_state,
            &mut self.world,
            &mut self.runtime.hud.timing,
        )
    }

    pub fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }

    /// `ResourceManager.saveGame()`, for a test that needs a save on disk
    /// without walking the world map to earn one.
    pub fn save_game_for_test(&mut self) {
        self.save_game();
    }

    /// The player's archive.
    ///
    /// `ResourceManager` and the level loaders open resources from it by the
    /// same paths the device used -- `/d`, `/i0.png`, `/l0` -- so nothing is
    /// converted or unpacked ahead of time.
    pub fn source(&self) -> &JarResourceSource {
        &self.source
    }

    /// The device's record stores.
    ///
    /// `ResourceManager` reaches RMS through this: `qpset` for sound/vibration
    /// settings, `qppla` for profile names, `qpmrsp` for the save.
    pub fn storage(&mut self) -> &mut FsRecordStorage {
        &mut self.storage
    }

    /// Whether a save is present, without opening it.
    ///
    /// `ResourceManager` distinguishes "no store" from "empty store", so this
    /// answers the first question without provoking the exception the second
    /// would raise.
    pub fn has_save(&self) -> bool {
        self.storage.contains("qpmrsp")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stalker_game_xlat::bitmap_font;
    use std::path::Path;

    fn archive() -> Option<std::path::PathBuf> {
        let path = Path::new("../../../_originals/nokia-n70_ru.jar");
        path.exists().then(|| path.to_path_buf())
    }

    const N70: Canvas = Canvas {
        width: crate::framebuffer::LOGICAL_WIDTH,
        height: crate::framebuffer::LOGICAL_HEIGHT,
    };

    /// A private record-store directory per test.
    ///
    /// The default is the player's real save directory, so no test may use
    /// `Session::open`: a test run must not be able to overwrite a save.
    fn scratch(label: &str) -> std::path::PathBuf {
        let base = std::env::temp_dir().join(format!(
            "stalker-session-{label}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        base
    }

    fn session(label: &str) -> Option<(Session, std::path::PathBuf)> {
        let path = archive()?;
        let directory = scratch(label);
        let mut session =
            Session::open_with_storage(&path, N70, &directory).expect("the archive opens");
        // The constructor now follows the real LoadingScreen route. Most tests
        // below exercise post-boot behavior, so accept the fresh-run sound
        // question through the same soft-key path a player uses.
        session.use_virtual_clock(0);
        session.frame();
        session.frame();
        session.advance_clock(stalker_game_xlat::loading_screen::MINIMUM_SPLASH_MILLIS + 1);
        session.frame();
        assert_eq!(session.active_screen(), Some(ScreenRef::ConfirmationDialog));
        session.set_key(HostKey::Backspace, true);
        session.set_key(HostKey::Backspace, false);
        assert_eq!(session.active_screen(), Some(ScreenRef::MainMenu));
        Some((session, directory))
    }

    /// Drives the real fresh-profile route to a drawable `/l0` world.
    ///
    /// Unit tests used to inherit a constructor-preloaded level and then call
    /// `resumeGameplay` directly. That fixture could not distinguish the cold
    /// first load from a warm reload. Keep the convenience in one place, but
    /// make it use the same menu, LoadingScreen, world-mode and narrative path
    /// as a player.
    fn start_new_game_into_world(session: &mut Session) {
        assert_eq!(session.active_screen(), Some(ScreenRef::MainMenu));
        session.set_key(HostKey::Enter, true);
        session.set_key(HostKey::Enter, false);
        assert_eq!(session.active_screen(), Some(ScreenRef::Loading));

        // Text interstitial -> START_NEW_GAME -> MainMenu RESUME_GAMEPLAY.
        session.frame();
        assert_eq!(session.active_screen(), Some(ScreenRef::Gameplay));
        assert_eq!(session.world.world_mode, WorldMode::LoadRequested);

        // The three loading modes return early, one transition per frame.
        session.frame();
        assert_eq!(session.world.world_mode, WorldMode::LoadLocation);
        session.frame();
        assert_eq!(session.world.world_mode, WorldMode::OpeningNarrative);
        assert!(session.world.scene.len() > 1, "the cold /l0 load ran");

        // Right soft key skips the narrative and releases its UI atlases.
        session.set_key(HostKey::Escape, true);
        session.frame();
        session.set_key(HostKey::Escape, false);
        assert_eq!(session.world.world_mode, WorldMode::Playing);
    }

    /// Dialogue titles do not have manual scrolling. Retail holds a long title
    /// for four seconds and then advances it every 200 ms using
    /// `System.currentTimeMillis`. The native adapter used to seed that timer
    /// from `World.simulationTimeMillis` while drawing against wall time. Once
    /// the low 32 bits of wall time were negative, the elapsed value stayed
    /// negative and a speech could remain forever on its first page.
    #[test]
    fn a_long_live_dialogue_scrolls_after_the_retail_wall_clock_hold() {
        let Some((mut session, directory)) = session("dialogue-title-scroll") else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let _cleanup = scopeguard(directory);
        start_new_game_into_world(&mut session);

        // This positive i64 has negative low i32 bits, reproducing the phase
        // relationship of the reported desktop freeze. Simulation time stays
        // small and therefore cannot accidentally equal the wall clock.
        const WALL_START: i64 = 3_000_000_000;
        session.use_virtual_clock(WALL_START);
        assert_ne!(
            session.world.simulation_time_millis as i32,
            WALL_START as i32
        );

        let mut effects = Vec::new();
        stalker_game_xlat::dialogue::begin_dialogue(
            &mut session.runtime.game_state,
            &mut session.world,
            &mut effects,
            stalker_game_xlat::dialogue::speaker::RUSTY,
            0,
        );
        // Rusty's phase-zero title at pair five is Russian text ID 88:
        // “Видишь ли, в чем дело, зеленый…”. It is substantially taller than
        // the 65-pixel title viewport and ends with “Понимаешь меня?”, not
        // “дарить”.
        session.runtime.game_state.fields.dialogue_text_pair_index = 5;
        session.apply_effects(&effects);
        assert_eq!(
            session.runtime.hud.dialogue.title_scroll_started_at, WALL_START as i32,
            "resetDialogueTitleScroll uses System.currentTimeMillis"
        );

        session.frame();
        assert_eq!(session.runtime.hud.dialogue.title_scroll_offset, 0);
        assert!(
            session
                .last_hud_calls
                .iter()
                .any(|call| call.starts_with("setClip 10 ")),
            "the live Gameplay -> Hud dialogue draw ran"
        );

        session.advance_clock(3_999);
        session.frame();
        assert_eq!(
            session.runtime.hud.dialogue.title_scroll_offset, 0,
            "the complete four-second hold has not elapsed"
        );

        session.advance_clock(1);
        session.frame();
        assert!(
            session.runtime.hud.dialogue.title_scroll_offset > 0,
            "the first automatic scroll step ran at four seconds"
        );
    }

    /// `GameplayScreen.render` always schedules its successor after the inner
    /// update/draw call returns. This edge is what makes the original a
    /// repaint-driven continuous game instead of requiring a host-authored
    /// unconditional loop.
    #[test]
    fn a_gameplay_paint_requests_exactly_one_successor() {
        let Some((mut session, directory)) = session("gameplay-repaint") else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let _cleanup = scopeguard(directory);
        session.enter_gameplay_at(0);

        let before = session.runtime.canvas.repaint_count;
        session.frame();
        assert_eq!(session.runtime.canvas.repaint_count, before.wrapping_add(1));
    }

    /// `new Application()` constructs `GameCanvas`, whose constructor is the
    /// sole retail caller of `AudioManager.initializePlayers`.
    #[test]
    fn game_canvas_construction_builds_the_six_mmapi_players() {
        let Some(path) = archive() else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let directory = scratch("audio-init");
        let _cleanup = scopeguard(directory.clone());
        let session =
            Session::open_with_storage(&path, N70, &directory).expect("the archive opens");

        assert_eq!(session.audio_players().len(), 6);
        assert_eq!(
            session.audio_players().get(0).unwrap().state,
            stalker_me::media::PlayerState::Realized,
            "MIDI is realized but not prefetched"
        );
        for index in 1..6 {
            assert_eq!(
                session.audio_players().get(index).unwrap().state,
                stalker_me::media::PlayerState::Prefetched,
                "AMR player {index}"
            );
        }
        let created = session
            .audio_events()
            .iter()
            .filter_map(|event| match event {
                AudioEvent::Created { path, mime, .. } => Some((path.as_str(), mime.as_str())),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            created,
            vec![
                ("/0.mid", "audio/midi"),
                ("/1.amr", "audio/amr"),
                ("/2.amr", "audio/amr"),
                ("/3.amr", "audio/amr"),
                ("/4.amr", "audio/amr"),
                ("/5.amr", "audio/amr"),
            ]
        );
        assert!(session.runtime.audio.commands.is_empty());
    }

    /// Construction does not load a world; NEW GAME reaches the cold
    /// `World.loadLocation` path and builds a real scene graph from the archive.
    #[test]
    fn a_session_loads_a_location_through_the_game_path() {
        let Some((mut session, directory)) = session("loads") else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let _cleanup = scopeguard(directory);

        assert_eq!(session.world().scene.len(), 1, "boot loaded a level early");
        assert!(session.world().active_camera.is_none());
        assert!(session.load_log.is_empty());
        assert_eq!(session.textures.len(), 0);

        start_new_game_into_world(&mut session);
        assert!(session.world().scene.len() > 1, "loadLocation did not run");
        assert!(session.world().scene_world.is_some());

        // Only `GameplayScreen` draws the world; every other screen paints 2D.
        session.frame();
        let geometry = &session.last_geometry;
        assert!(
            geometry.triangles() > 0,
            "the loaded scene produced no triangles ({} batches, {} unresolved)",
            geometry.batches.len(),
            geometry.unresolved_meshes
        );
        assert_eq!(
            geometry.unresolved_meshes, 0,
            "a mesh with geometry that the walk failed to read"
        );
        // Every mesh the level places now carries geometry. This used to be a
        // recorded gap: `stalker-me`'s M3G loader framed the vertex-buffer and
        // submesh references without materialising them, so 70 of these --
        // every human figure in the game, built from `pers.m3g`, plus the
        // `ForestDecors.m3g` scenery -- were correctly positioned nodes that
        // drew nothing.
        assert_eq!(
            geometry.meshes_without_geometry, 0,
            "meshes without geometry are back; the M3G loader regressed"
        );
        eprintln!(
            "{} nodes, {} batches, {} triangles, {} sprites, {} hidden, \
             {} without geometry (M3G loader gap)",
            session.world().scene.len(),
            geometry.batches.len(),
            geometry.triangles(),
            geometry.sprites,
            geometry.hidden_meshes,
            geometry.meshes_without_geometry
        );
    }

    /// The lights constructed by the real `/l0` load must reach the gameplay
    /// vertices consumed by the CPU rasterizer.
    ///
    /// Scene-state oracles already prove that Java and Rust create the same
    /// ambient/placed light nodes. This canary closes the next seam: if the
    /// native collector drops those nodes, disabling them cannot change a
    /// single submitted colour and this test fails. Geometry is held fixed so
    /// the difference cannot be attributed to a camera or simulation step.
    #[test]
    fn the_live_level_lights_change_gameplay_vertex_colors() {
        let Some((mut session, directory)) = session("live-lighting") else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let _cleanup = scopeguard(directory);
        start_new_game_into_world(&mut session);

        let lit_frame_digest = session.frame().digest;
        let lit = session.geometry();
        assert!(
            lit.triangles() > 0,
            "the loaded level has drawable geometry"
        );
        let lit_colors = lit
            .batches
            .iter()
            .flat_map(|batch| batch.triangles.iter())
            .flat_map(|triangle| triangle.iter().map(|vertex| vertex.argb))
            .collect::<Vec<_>>();

        let light_nodes = (0..session.world.scene.len())
            .map(|index| stalker_me::m3g::NodeId(index as u32))
            .filter(|id| session.world.scene.get(*id).kind == stalker_me::m3g::NodeKind::Light)
            .collect::<Vec<_>>();
        assert!(
            !light_nodes.is_empty(),
            "the real load constructed no lights"
        );
        assert!(
            session.world.ambient_light.is_some(),
            "section zero's recovered ambient header produced no light"
        );
        for light in &light_nodes {
            session.world.scene.set_rendering_enable(*light, false);
        }

        let unlit = session.geometry();
        let unlit_colors = unlit
            .batches
            .iter()
            .flat_map(|batch| batch.triangles.iter())
            .flat_map(|triangle| triangle.iter().map(|vertex| vertex.argb))
            .collect::<Vec<_>>();
        assert_eq!(
            unlit.triangles(),
            lit.triangles(),
            "disabling lights changed geometry rather than only shading"
        );
        assert_eq!(unlit_colors.len(), lit_colors.len());
        assert_ne!(
            unlit_colors, lit_colors,
            "retained lights were present in state but did not reach gameplay vertices"
        );
        assert!(
            lit_colors
                .iter()
                .zip(&unlit_colors)
                .any(|(lit, unlit)| lit != unlit),
            "no submitted vertex observed a recovered light"
        );
        let unlit_frame_digest = session.frame().digest;
        assert_ne!(
            unlit_frame_digest, lit_frame_digest,
            "lighting changed vertices but not the final gameplay framebuffer"
        );
    }

    /// The explicit `--location` affordance may run before the first splash
    /// paint. It must bootstrap its own prerequisites rather than relying on a
    /// retail constructor side effect that does not exist.
    #[test]
    fn a_direct_location_diagnostic_bootstraps_before_loading() {
        let Some(path) = archive() else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let directory = scratch("direct-location");
        let _cleanup = scopeguard(directory.clone());
        let mut session =
            Session::open_with_storage(&path, N70, &directory).expect("the archive opens");
        session.use_virtual_clock(0);

        assert!(session.runtime.font.text_offsets.is_none());
        assert_eq!(session.world.scene.len(), 1);
        session.enter_gameplay_at(1);

        assert_eq!(session.active_screen(), Some(ScreenRef::Gameplay));
        assert_eq!(session.world.current_location_id, 1);
        assert_eq!(session.world.selected_map_location_id, 1);
        assert_eq!(session.world.world_mode, WorldMode::Playing);
        assert!(!session.world.opening_narrative_pending);
        assert!(session.runtime.font.text_offsets.is_some());
        assert!(session.runtime.hud.state.resources_loaded);
        assert!(session.world.active_camera.is_some());
        assert!(session.world.scene.len() > 1);
        assert_eq!(session.runtime.game_state.fields.weapon_ammo_by_slot[0], 12);
        assert!(session.frame().triangles_drawn > 0);
        assert!(session.last_replay.unresolved_images.is_empty());
    }

    /// The desktop lifecycle adapters must reach the already-transliterated
    /// MIDlet and Canvas callbacks, including the first-frame guard that lives
    /// before `GameState.update`.
    #[test]
    fn the_host_lifecycle_pauses_before_simulation_and_resumes_with_a_repaint() {
        let Some((mut session, directory)) = session("host-lifecycle") else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let _cleanup = scopeguard(directory);
        start_new_game_into_world(&mut session);
        session.frame();

        let retained = session.pixels().to_vec();
        let simulation_time = session.world.simulation_time_millis;
        session.set_key(HostKey::Up, true);
        assert!(session.input.up_key_pressed);
        let repaint_count = session.runtime.canvas.repaint_count;

        session.pause_application();
        assert!(session.runtime.canvas.hidden);
        assert!(session.runtime.canvas.resume_repaint_pending);
        assert!(session.world.simulation_paused);
        assert!(!session.input.up_key_pressed, "pauseApp clears mapped keys");

        // Bevy gives `WillSuspend` one final Update. The retail guard precedes
        // GameState.update, so neither the simulation nor the retained LCDUI
        // surface may change in that last host frame.
        session.advance_clock(250);
        let outcome = session.frame().clone();
        assert!(outcome.steps.is_empty());
        assert_eq!(session.world.simulation_time_millis, simulation_time);
        assert_eq!(session.pixels(), retained);
        assert_eq!(
            session.runtime.canvas.repaint_count,
            repaint_count.wrapping_add(1),
            "GameplayScreen.render requests its successor even when the inner update is guarded"
        );
        let repaint_after_guarded_paint = session.runtime.canvas.repaint_count;

        session.resume_application();
        assert!(!session.runtime.canvas.hidden);
        assert!(!session.runtime.canvas.resume_repaint_pending);
        assert!(!session.world.simulation_paused);
        assert_eq!(
            session.runtime.canvas.repaint_count,
            repaint_after_guarded_paint.wrapping_add(1)
        );
        assert!(!session.frame().steps.is_empty(), "the resumed frame runs");

        // Occlusion is the distinct Canvas visibility callback, not a second
        // spelling of the MIDlet lifecycle. It has the same single-owner World
        // pause flag and clears the same mapped input state.
        session.set_key(HostKey::Right, true);
        assert!(session.input.right_key_pressed);
        let repaint_count = session.runtime.canvas.repaint_count;
        session.hide_canvas();
        assert!(session.runtime.canvas.hidden);
        assert!(session.runtime.canvas.resume_repaint_pending);
        assert!(session.world.simulation_paused);
        assert!(!session.input.right_key_pressed);
        session.show_canvas();
        assert!(!session.runtime.canvas.hidden);
        assert!(!session.runtime.canvas.resume_repaint_pending);
        assert!(!session.world.simulation_paused);
        assert_eq!(session.runtime.canvas.repaint_count, repaint_count + 1);
    }

    /// Closing the native window must run `destroyApp` while RMS is still
    /// available; otherwise changing a setting and closing the title-bar button
    /// loses the setting even though the Java method is correct.
    #[test]
    fn destroying_the_application_persists_the_exact_settings_record() {
        let Some((mut session, directory)) = session("destroy-settings") else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let _cleanup = scopeguard(directory);

        session.runtime.audio.sound_setting = 0;
        session.runtime.audio.vibration_setting = 1;
        session.runtime.app.player_count = 3;
        let save_count = session.runtime.app.save_settings_count;
        let notify_count = session.runtime.app.notify_destroyed_count;
        session.destroy_application();

        assert_eq!(session.runtime.app.notify_destroyed_count, notify_count + 1);
        assert_eq!(session.runtime.app.save_settings_count, save_count + 1);
        session.storage.open("qpset", false).expect("qpset exists");
        assert_eq!(
            session.storage.get_record("qpset", 1).expect("record 1"),
            vec![0, 1, 3]
        );
        session.storage.close("qpset").unwrap();
    }

    /// MIDP's empty RMS inventory is `null`, so DebugScreen's raw digit-zero
    /// branch throws before the two profile-reset assignments after its loop.
    #[test]
    fn an_empty_debug_rms_wipe_throws_before_resetting_profiles() {
        let Some(path) = archive() else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let directory = scratch("debug-empty-rms");
        let mut session =
            Session::open_with_storage(&path, N70, &directory).expect("the archive opens");
        let _cleanup = scopeguard(directory);
        let clock = session.clock.clone();
        application::force_show_screen(&mut session.runtime, ScreenRef::Debug, 0, &clock)
            .expect("the existing debug screen activates");
        session.runtime.app.player_count = 2;
        session.runtime.app.selected_player_profile_index = 1;

        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            session.set_key(HostKey::Digit(0), true);
        }));
        assert!(result.is_err(), "the Java NullPointerException must escape");
        assert!(session.storage.list_stores().is_none());
        assert_eq!(session.runtime.app.player_count, 2);
        assert_eq!(session.runtime.app.selected_player_profile_index, 1);
    }

    /// The two profile screens are constructed but absent from N70's retail
    /// destination tables. When explicitly installed, their existing Java
    /// virtual path must still reach raw key delivery, LoadingScreen and the
    /// exact `qppla` RMS record; capacity activation must delete `qpmrsp`
    /// before rewriting the surviving names.
    #[test]
    fn the_forced_profile_screen_chain_persists_exact_rms_bytes() {
        let Some((mut session, directory)) = session("profiles") else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let _cleanup = scopeguard(directory);
        let first_glyph = bitmap_font::text_glyph_at(&session.runtime.font, 60, 0).unwrap() as u8;

        let clock = session.clock.clone();
        application::force_show_screen(&mut session.runtime, ScreenRef::PlayerName, 1, &clock)
            .expect("the forced private screen activates");

        // Prove the virtual render path reaches the retained LCDUI surface,
        // not merely that the editor state and later RMS write work. The last
        // draw is PlayerNameScreen's grey selection rectangle at the first
        // alphabet cell.
        let pixels_before_player_name = session.pixels().to_vec();
        session.frame();
        assert_eq!(session.active_screen(), Some(ScreenRef::PlayerName));
        assert!(session.last_replay.fully_understood());
        assert!(session.last_replay.unresolved_images.is_empty());
        assert_ne!(session.pixels(), pixels_before_player_name.as_slice());
        let selection_call = format!(
            "drawRect {} {} {} {}",
            session.runtime.framed.content_x,
            session.runtime.framed.content_y,
            session.runtime.layout.font1_glyph10_width + 6,
            session.runtime.layout.font1_height + 6,
        );
        assert_eq!(
            session.last_hud_calls.last(),
            Some(&selection_call),
            "the PlayerNameScreen override did not finish its render"
        );
        let selection_pixel = session.runtime.framed.content_y as usize
            * crate::framebuffer::LOGICAL_WIDTH as usize
            + session.runtime.framed.content_x as usize;
        assert_eq!(session.pixels()[selection_pixel], 0xFF80_8080);

        session.set_key(HostKey::Enter, true);
        session.set_key(HostKey::Enter, false);
        session.set_key(HostKey::Escape, true);
        session.set_key(HostKey::Escape, false);
        assert_eq!(session.active_screen(), Some(ScreenRef::Loading));
        assert_eq!(
            session.runtime.app.pending_context,
            stalker_game_xlat::loading_screen::loading_context::SAVE_PROFILES_TO_GAMEPLAY
        );

        // The loading interstitial saves before MainMenu context 14 resumes.
        session.frame();
        assert_eq!(session.active_screen(), Some(ScreenRef::Gameplay));
        session.storage.open("qppla", false).expect("qppla exists");
        assert_eq!(
            session.storage.get_record("qppla", 1).expect("record 1"),
            vec![1, 1, first_glyph]
        );
        session.storage.close("qppla").unwrap();

        application::append_player_name_record(&mut session.runtime, Some(&[11]), 1).unwrap();
        application::append_player_name_record(&mut session.runtime, Some(&[12, 13]), 2).unwrap();
        session.storage.open("qpmrsp", true).unwrap();
        session.storage.add_record("qpmrsp", b"old-save").unwrap();
        session.storage.close("qpmrsp").unwrap();
        assert!(session.has_save());

        let clock = session.clock.clone();
        application::force_show_screen(&mut session.runtime, ScreenRef::PlayerName, 1, &clock)
            .expect("capacity activation compacts and saves");
        // A normal paint reaches the host adapter just as a display repaint
        // after showScreen does on the handset.
        session.frame();
        assert!(!session.has_save(), "capacity activation deleted qpmrsp");
        session
            .storage
            .open("qppla", false)
            .expect("qppla survives");
        assert_eq!(
            session.storage.get_record("qppla", 1).expect("record 1"),
            vec![2, 1, 11, 2, 12, 13]
        );
        session.storage.close("qppla").unwrap();
    }

    #[test]
    fn the_ending_effect_builds_the_player_and_starts_kobolds_phase_two_dialogue() {
        let Some((mut session, directory)) = session("ending-cutscene") else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let _cleanup = scopeguard(directory);
        start_new_game_into_world(&mut session);

        session.runtime.game_state.fields.current_weapon_slot = 3;
        session.world.simulation_time_millis = 1_234;
        session
            .world
            .effects
            .push(stalker_game_xlat::world_mode::Effect::BeginEndingCutscene);
        session.perform_world_effects().unwrap();

        assert_eq!(session.runtime.game_state.fields.kobold_dialogue_phase, 2);
        assert_eq!(
            session.runtime.game_state.fields.dialogue_speaker_id,
            stalker_game_xlat::dialogue::speaker::KOBOLD
        );
        assert_eq!(
            session
                .runtime
                .game_state
                .fields
                .dialogue_world_entity_index,
            0
        );
        assert_eq!(session.world.world_mode, WorldMode::Dialogue);
        assert_eq!(session.world.enemy_movement_cycle_millis, 500);
        assert_eq!(session.world.ending_cutscene_started_at_millis, 1_234);
        let player = session
            .world
            .third_person_player_group
            .expect("ending player model");
        assert!(session.world.scene.get(player).rendering_enabled);
        assert!(
            session
                .world
                .scene
                .find(
                    player,
                    stalker_game_xlat::character_model_factory::character_node_id::ENEMY_WEAPON_LAST
                        as u32,
                )
                .is_some(),
            "weapon slot 3 duplicates user ID 24 into the player group"
        );
        assert!(session
            .runtime
            .game_state
            .fields
            .dialogue_text_ids
            .is_some());
        assert!(session.last_world_effects().is_empty());
        assert!(session
            .last_gameplay_effects()
            .contains(&gameplay_input::GameplayInputEffect::BeginDialogueHud));
    }

    /// A frame writes pixels, and the surface is the canvas size.
    #[test]
    fn a_frame_writes_pixels_at_the_canvas_size() {
        let Some((mut session, directory)) = session("pixels") else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let _cleanup = scopeguard(directory);
        start_new_game_into_world(&mut session);
        let outcome = session.frame().clone();
        assert_eq!(
            session.pixels().len(),
            (N70.width * N70.height) as usize,
            "one ARGB word per canvas pixel"
        );
        assert!(outcome.pixels_written > 0, "the 3D half drew something");
    }

    /// Held navigation keys turn the camera, and the turn is in the direction
    /// the key names.
    ///
    /// Measured **on the screen**, not on the yaw number: `rotateAimRight`
    /// *decreases* `aimYawDegrees`, because the recovered yaw is measured
    /// counter-clockwise. Asserting the sign of the field would therefore
    /// enshrine a convention rather than a behaviour; asserting that a fixed
    /// world point moves leftward across the frame cannot be satisfied by a
    /// reversed camera. This is the class of defect the museum's pointer-lock
    /// canary exists to catch.
    #[test]
    fn holding_right_turns_right() {
        let Some((mut session, directory)) = session("turn") else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let _cleanup = scopeguard(directory);
        // `handleGameplayInput` is the only reader of the polled key flags, and
        // it only runs while `GameplayScreen` is the active screen.
        start_new_game_into_world(&mut session);

        // A point ten units ahead of the camera along its resting facing.
        let ahead = {
            let yaw = (session.world.base_camera_yaw_degrees as f32).to_radians();
            let position = &session.world.camera_position;
            [
                position[0] - 10.0 * yaw.sin(),
                position[1],
                position[2] - 10.0 * yaw.cos(),
                1.0,
            ]
        };
        let screen_x = |session: &Session| {
            let matrix = crate::world_camera::view_projection(&session.world)
                .expect("the level camera is installed");
            let clip = matrix.transform_point(ahead);
            clip[0] / clip[3]
        };

        let before = screen_x(&session);
        assert!(
            before.abs() < 0.05,
            "the probe must start near the middle of the frame, not at {before}"
        );

        session.set_key(HostKey::Right, true);
        session.frame();
        let turned_right = screen_x(&session);
        assert!(
            turned_right < before,
            "turning right moves the world left: {before} -> {turned_right}"
        );
        assert!(
            session.world.aim_yaw_degrees < 0.0,
            "rotateAimRight decreases the recovered aim yaw"
        );

        session.set_key(HostKey::Right, false);
        session.set_key(HostKey::Left, true);
        session.frame();
        session.frame();
        let turned_back = screen_x(&session);
        assert!(
            turned_back > turned_right,
            "turning left moves it back right: {turned_right} -> {turned_back}"
        );
    }

    /// The camera is the level's own, at the viewpoint the level header names.
    ///
    /// `parseLevel` reads a one-based section and viewpoint pair and
    /// decrements both; `configureCameraAndAimBounds` then puts the camera on
    /// that viewpoint's recorded position with a 50-degree perspective. A
    /// bounding-sphere fit would produce a plausible picture of the same
    /// geometry from a place the game never puts you, which no triangle count
    /// can distinguish.
    #[test]
    fn the_level_camera_sits_on_the_recorded_viewpoint() {
        let Some((mut session, directory)) = session("camera") else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let _cleanup = scopeguard(directory);
        start_new_game_into_world(&mut session);
        let world = session.world();

        let camera = world.active_camera.expect("the level installed a camera");
        assert_eq!(
            world.scene.get(world.scene_world.unwrap()).active_camera,
            Some(camera),
            "and made it the World's active camera"
        );

        let record = &world.viewpoint_records[world.current_sublevel_id.max(0) as usize]
            [world.current_connection_index.max(0) as usize];
        assert_eq!(
            world.scene.get(camera).translation,
            [record[0], record[1], record[2]],
            "the camera is on the viewpoint"
        );
        assert_eq!(
            world.camera_position,
            vec![record[0], record[1], record[2]],
            "and World.cameraPosition agrees"
        );

        let projection = world.scene.get(camera).projection.expect("a projection");
        assert_eq!(projection.field_of_view, 50.0);
        assert!((projection.aspect_ratio - 176.0 / 208.0).abs() < 1e-6);
    }

    /// The frame samples the level's textures before lighting modulation.
    ///
    /// Lit pixels are generally *not* byte-identical to source texels: the
    /// recovered Material/Light stage multiplies their RGB. Hold the camera,
    /// clock, geometry and lighting fixed, detach only the bound texture units,
    /// and require the final framebuffer to change. This still catches a
    /// constant/untextured sampler without encoding the obsolete assumption
    /// that native gameplay is unlit.
    #[test]
    fn the_world_is_drawn_from_the_levels_own_texels() {
        let Some((mut session, directory)) = session("textures") else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let _cleanup = scopeguard(directory);
        start_new_game_into_world(&mut session);
        session.set_draw_screens(false);
        let textured_digest = session.frame().digest;

        let background = session.world().background_color as u32 | 0xFF00_0000;
        let drawn: std::collections::BTreeSet<u32> = session
            .pixels()
            .iter()
            .copied()
            .filter(|pixel| *pixel != background)
            .collect();
        assert!(
            drawn.len() > 40,
            "only {} distinct colours were drawn; the world is flat",
            drawn.len()
        );

        // And every texture the level bound resolved to real pixels.
        let (resolved, unresolved) = session.texture_report();
        assert!(resolved > 0, "no textures resolved at all");
        assert!(unresolved.is_empty(), "unresolved textures: {unresolved:?}");

        let mut appearances = Vec::new();
        for batch in &session.last_geometry.batches {
            let appearance = match session.world.scene.get(batch.node).kind {
                stalker_me::m3g::NodeKind::Mesh => session
                    .world
                    .scene
                    .mesh_appearance(batch.node, batch.submesh),
                stalker_me::m3g::NodeKind::Sprite3D => {
                    session.world.scene.get(batch.node).sprite_appearance
                }
                _ => None,
            };
            if let Some(appearance) = appearance {
                if session.world.scene.appearance(appearance).textures[0].is_some()
                    && !appearances.contains(&appearance)
                {
                    appearances.push(appearance);
                }
            }
        }
        assert!(
            !appearances.is_empty(),
            "no drawn appearance bound a texture"
        );
        for appearance in appearances {
            session.world.scene.appearance_mut(appearance).textures[0] = None;
        }

        let untextured_digest = session.frame().digest;
        assert_ne!(
            untextured_digest, textured_digest,
            "detaching every drawn texture did not change the final framebuffer"
        );
    }

    /// Every pixel of the finished frame is opaque.
    ///
    /// The device composites into one LCDUI surface; there is nothing behind
    /// it, so a translucent pixel is not a translucent surface but a fragment
    /// that should never have been written. The foliage textures carry
    /// alpha-zero texels, and the only thing that stops them reaching the
    /// framebuffer is `CompositingMode`'s `ALPHA` blending -- collapsing that
    /// onto `REPLACE` writes the transparent texel's white straight into the
    /// surface, alpha and all.
    #[test]
    fn the_finished_surface_is_opaque() {
        let Some((mut session, directory)) = session("opaque") else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let _cleanup = scopeguard(directory);
        session.set_draw_screens(false);
        session.frame();

        let translucent = session
            .pixels()
            .iter()
            .filter(|pixel| (*pixel >> 24) != 0xFF)
            .count();
        assert_eq!(
            translucent, 0,
            "{translucent} pixels are not opaque; a transparent texel was blended as if \
             it were a colour"
        );
    }

    /// The ground reaches the bottom of the frame.
    ///
    /// A level's floor is a few very large triangles reaching back past the
    /// player's feet. The rasteriser rejects a triangle with any vertex behind
    /// the eye, so without the near-plane clip a background-coloured wedge
    /// opens across the bottom of the screen -- a hole in the world that no
    /// triangle count reports, because the triangles are all still there.
    #[test]
    fn the_near_plane_clip_keeps_the_floor_under_the_player() {
        let Some((mut session, directory)) = session("clip") else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let _cleanup = scopeguard(directory);
        session.set_draw_screens(false);
        session.frame();

        let background = session.world().background_color as u32 | 0xFF00_0000;
        let width = N70.width as usize;
        let bottom = (N70.height as usize) * 3 / 4;
        let pixels = session.pixels();
        let uncovered = pixels[bottom * width..]
            .iter()
            .filter(|pixel| **pixel == background)
            .count();
        let total = pixels.len() - bottom * width;
        assert!(
            uncovered * 100 < total,
            "{uncovered} of {total} pixels in the bottom quarter are background; \
             the floor was clipped away rather than clipped"
        );
    }

    /// `Application.resumeGameplay` installs `GameplayScreen`, and the frame
    /// then shows the world rather than a fullscreen menu.
    ///
    /// The real return-to-menu route loads the menu atlas before showing the
    /// screen, but also unloads the world. This focused resume check keeps the
    /// already-loaded world and supplies that same image precondition before
    /// exercising `Application.resumeGameplay`.
    #[test]
    fn resuming_gameplay_puts_the_world_on_screen() {
        let Some((mut session, directory)) = session("gameplay") else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let _cleanup = scopeguard(directory);

        start_new_game_into_world(&mut session);
        resource_manager::load_image(
            &mut session.runtime.resources,
            &session.source,
            resource_manager::image_slot::MENU_ONLY,
        );
        application::show_screen(
            &mut session.runtime,
            ScreenRef::MainMenu,
            stalker_game_xlat::main_menu::main_menu_context::SHOW_WITH_MUSIC,
            &session.clock,
        )
        .expect("the menu accepts its ordinary display context");
        assert_eq!(session.active_screen(), Some(ScreenRef::MainMenu));
        let menu = session.frame().clone();

        session.enter_gameplay();
        assert_eq!(session.active_screen(), Some(ScreenRef::Gameplay));
        let gameplay = session.frame().clone();
        assert_ne!(
            menu.digest, gameplay.digest,
            "the menu was still covering the world"
        );

        // The world half drew, and `GameplayScreen`'s overlay -- `Hud.render()`
        // -- drew over it. Every call it recorded reached the rasteriser and
        // every image it named resolved.
        assert!(gameplay.triangles_drawn > 0);
        assert!(session.last_replay.executed > 0, "the HUD drew nothing");
        assert!(session.last_replay.fully_understood());
        assert!(
            session.last_replay.unresolved_images.is_empty(),
            "the HUD named images the host could not supply: {:?}",
            session.last_replay.unresolved_images
        );
        assert_eq!(
            session.runtime().hud.last_render_branch,
            Some(stalker_game_xlat::hud::RenderBranch::Gameplay)
        );
    }

    /// `Hud.loadResources` reads the real archive: seven sprites out of the
    /// `/g2d` stream in weapon-then-reticle order, five images by name, and the
    /// seventeen-entry map marker table.
    ///
    /// The extents are asserted because they are what every weapon and reticle
    /// coordinate is computed from -- the `hud-render` oracle has to inject
    /// them, since the recording `Image` stub reports 1x1, so this is the only
    /// place the real sheet's geometry is checked.
    #[test]
    fn the_hud_loads_its_sprites_from_the_archive() {
        let Some((mut session, directory)) = session("hud-load") else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let _cleanup = scopeguard(directory);
        start_new_game_into_world(&mut session);
        let hud = &session.runtime().hud;

        assert!(hud.state.resources_loaded, "the whole set loaded");
        let hud_frame = hud.state.hud_frame_image.as_ref().unwrap();
        assert_eq!(hud_frame.label, "/fr_game.png");
        assert_eq!(
            hud.state.radiation_icon_image.as_ref().unwrap().label,
            "/antirad.png"
        );
        assert_eq!(
            hud.state.damage_overlay_image.as_ref().unwrap().label,
            "/dmgL.png"
        );
        assert_eq!(
            hud.state.interaction_lock_image.as_ref().unwrap().label,
            "/lock.png"
        );
        assert_eq!(hud.sprites.muzzle_flash.as_ref().unwrap().label, "/wm.png");

        // Four weapons, then three reticles: the pistol, AK-47, Groza and
        // L85, then the interaction ring, the combat crosshair and the
        // full-screen zoom overlay.
        assert_eq!(
            hud.sprites.weapon.each_ref().map(|image| {
                let image = image.as_ref().unwrap();
                (image.width, image.height)
            }),
            [(44, 66), (83, 80), (66, 90), (69, 88)]
        );
        assert_eq!(
            hud.sprites.reticle.each_ref().map(|image| {
                let image = image.as_ref().unwrap();
                (image.width, image.height)
            }),
            [(33, 33), (33, 33), (176, 208)]
        );
        let muzzle = hud.sprites.muzzle_flash.as_ref().unwrap();
        assert_eq!((muzzle.width, muzzle.height), (64, 64));
        let lock = hud.state.interaction_lock_image.as_ref().unwrap();
        assert_eq!((lock.width, lock.height), (13, 16));
        let positions = hud.state.map_location_positions.as_ref().unwrap();
        assert_eq!(positions.len(), 17);
        assert_eq!(
            positions[15], positions[16],
            "locations 15 and 16 both read composite part 19"
        );
    }

    /// The pistol starts loaded, which is what puts `12 / 12` on the bar.
    ///
    /// `GameState.resetForNewGame` is the source: `weaponAmmoBySlot[0] = 12`
    /// and `activateInventoryItem(FORT_12_PISTOL)`. The capacity beside it is
    /// `drawBottomHud`'s own literal table, not an inventory fact.
    #[test]
    fn a_new_game_arms_the_pistol_for_the_ammo_readout() {
        let Some((mut session, directory)) = session("ammo") else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let _cleanup = scopeguard(directory);
        start_new_game_into_world(&mut session);
        let game = &session.runtime().game_state;
        assert_eq!(game.fields.current_weapon_slot, 0, "the pistol");
        assert_eq!(game.fields.weapon_ammo_by_slot[0], 12);
        assert_eq!(game.current_health, 100);
        assert_eq!(game.fields.maximum_health, 100);
        assert!(!game.fields.radio_available);
    }

    /// A missing archive is an error, not a panic.
    #[test]
    fn a_missing_archive_is_reported() {
        let directory = scratch("missing");
        let error =
            Session::open_with_storage(Path::new("/nonexistent/Stalker.jar"), N70, &directory);
        assert!(error.is_err());
        let _ = std::fs::remove_dir_all(&directory);
    }

    /// A record written by one session is there for the next one, which is what
    /// makes saving mean anything on a desktop.
    #[test]
    fn record_stores_persist_between_sessions() {
        let Some(path) = archive() else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let directory = scratch("rms");
        {
            let mut first =
                Session::open_with_storage(&path, N70, &directory).expect("the archive opens");
            assert!(!first.has_save(), "a fresh profile has no save");
            first.storage().open("qpmrsp", true).unwrap();
            first.storage().add_record("qpmrsp", b"saved").unwrap();
            first.storage().close("qpmrsp").unwrap();
        }
        let mut second =
            Session::open_with_storage(&path, N70, &directory).expect("the archive opens");
        assert!(second.has_save());
        assert_eq!(
            second.storage().get_record("qpmrsp", 1).unwrap(),
            b"saved".to_vec()
        );
        let _ = std::fs::remove_dir_all(&directory);
    }

    /// The frame's 2D half runs the ported HUD, and every call it records is
    /// understood by the host.
    ///
    /// A recorded call the host does not recognise is silently absent from the
    /// screen, which no pixel assertion can catch — so it is asserted directly.
    #[test]
    fn the_hud_replays_completely_onto_the_frame() {
        let Some((mut session, directory)) = session("hud") else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let _cleanup = scopeguard(directory);
        session.frame();

        assert!(
            session.last_replay.fully_understood(),
            "unrecognised {:?}, malformed {:?}",
            session.last_replay.unrecognised,
            session.last_replay.malformed
        );
        assert!(
            session.last_replay.executed > 0,
            "the HUD drew nothing at all"
        );
        assert!(
            session.last_replay.unresolved_images.is_empty(),
            "the font atlases did not resolve: {:?}",
            session.last_replay.unresolved_images
        );
    }

    /// The menu atlas is decoded from the archive and reaches the frame, so
    /// the window shows the real menu art rather than text on black.
    #[test]
    fn the_menu_atlas_loads_and_draws() {
        let Some((mut session, directory)) = session("atlas") else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let _cleanup = scopeguard(directory);

        let menu_image = session.runtime().resources.images
            [stalker_game_xlat::resource_manager::image_slot::MENU_ONLY]
            .clone();
        assert_eq!(
            menu_image,
            Some("/i2.png".to_string()),
            "the boot path loaded the menu-only slot"
        );
        assert!(
            session
                .labelled_images
                .iter()
                .any(|(name, _)| name == "/i2.png"),
            "and it decoded"
        );

        session.frame();
        assert!(
            session.last_replay.unresolved_images.is_empty(),
            "the menu drew images the host could not supply: {:?}",
            session.last_replay.unresolved_images
        );
        assert!(session.last_replay.fully_understood());
    }

    /// Left and right move the carousel, and the entry count comes from the
    /// no-profile table on a fresh install.
    #[test]
    fn the_arrow_keys_move_the_menu_selection() {
        let Some((mut session, directory)) = session("menu-keys") else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let _cleanup = scopeguard(directory);

        assert_eq!(
            session.runtime().main_menu.menu_item_count,
            7,
            "a fresh profile store selects the seven-entry table"
        );
        let start = session.runtime().main_menu.selected_index;

        session.set_key(HostKey::Right, true);
        assert_eq!(session.runtime().main_menu.selected_index, start + 1);

        // A release must not move it again: the device delivers `keyPressed`
        // on the press edge only.
        session.set_key(HostKey::Right, false);
        assert_eq!(session.runtime().main_menu.selected_index, start + 1);

        // And the scroll it started refuses a second forward move until the
        // animation settles, which is what stops a held key skipping entries.
        session.set_key(HostKey::Right, true);
        assert_eq!(session.runtime().main_menu.selected_index, start + 1);
    }

    /// Pressing fire routes through `Application.showScreen` and installs the
    /// destination the menu's table names, rather than merely recording it.
    #[test]
    fn fire_routes_through_the_screen_router() {
        let Some((mut session, directory)) = session("menu-fire") else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let _cleanup = scopeguard(directory);

        assert_eq!(session.active_screen(), Some(ScreenRef::MainMenu));
        session.set_key(HostKey::Enter, true);
        // Entry 1 on the no-profile table is NEW GAME, whose destination is
        // the loading screen. That is the router's table talking, not this
        // test's expectation, so a wrong table shows up here.
        assert_eq!(
            session.active_screen(),
            Some(ScreenRef::Loading),
            "fire on entry 1 did not reach the loading screen"
        );
    }

    /// Both fonts load from the archive's `/d` pack during boot and each gets
    /// its **own** recorded name, so a glyph draw resolves to the atlas it
    /// meant.
    ///
    /// The two atlases are 491 bytes each -- font 0 orange, font 1 grey, same
    /// glyph table, different palette -- so while the recorded name was
    /// `bytes:length` they collided and every font-1 label was drawn from font
    /// 0's orange image. The name now carries a CRC-32 of the bytes as well.
    ///
    /// The check is deliberately made **on the pixels the frame draws**: the
    /// font-1 calls in the real HUD's recorded list are replayed on their own
    /// and every pixel they paint has to be grey. Comparing labels alone would
    /// pass on a resolver that still handed back the wrong image.
    #[test]
    fn the_two_font_atlases_resolve_separately_and_font_1_draws_grey() {
        let Some((mut session, directory)) = session("fonts") else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let _cleanup = scopeguard(directory);
        start_new_game_into_world(&mut session);

        let lengths = [0usize, 1].map(|index| {
            session.runtime().font.font_atlas_png[index]
                .as_ref()
                .expect("both atlases loaded")
                .len()
        });
        assert_eq!(
            lengths[0], lengths[1],
            "the two atlases are the same length; that is what used to collide"
        );
        assert_ne!(
            session.runtime().font.font_atlas_png[0],
            session.runtime().font.font_atlas_png[1],
            "and their bytes differ, so a length-only name loses a real distinction"
        );

        let labels = [0i32, 1].map(|index| {
            bitmap_font::font_atlas_label(&session.runtime().font, index)
                .expect("the two fixed atlas slots are in range")
        });
        assert_ne!(labels[0], labels[1], "the recorded names are distinct");

        // Through the real chain: parse the recorded name back into an
        // `ImageRef` and resolve it the way a replayed frame does.
        let reference = |label: &str| -> ImageRef {
            let call = format!("drawRegion {label} 0 0 1 1 0 0 0 20");
            let Ok(crate::replay::DrawCall::DrawRegion { image, .. }) = crate::replay::parse(&call)
            else {
                panic!("{label} is not a recorded image name");
            };
            image
        };
        let ids = labels.clone().map(|label| {
            resolve_image(&session.labelled_images, &reference(&label))
                .unwrap_or_else(|| panic!("{label} did not resolve"))
        });
        assert_ne!(ids[0], ids[1], "and they resolve to different images");

        // Font 1's palette is grey and font 0's is not. Read off the decoded
        // atlases rather than assumed, so a rebuilt `/d` that swapped them
        // fails here instead of two assertions later.
        let opaque_texels = |id: ImageId| -> Vec<u32> {
            session
                .images
                .get(id)
                .expect("decoded")
                .pixels
                .iter()
                .copied()
                .filter(|pixel| (*pixel >> 24) == 0xFF)
                .collect()
        };
        let is_grey = |pixel: u32| {
            let [red, green, blue] = [16u32, 8, 0].map(|shift| (pixel >> shift) & 0xFF);
            red == green && green == blue
        };
        assert!(
            opaque_texels(ids[1]).iter().copied().all(is_grey),
            "font 1's atlas is the grey one"
        );
        assert!(
            !opaque_texels(ids[0]).iter().copied().all(is_grey),
            "font 0's atlas is the orange one"
        );

        assert_eq!(
            session
                .labelled_images
                .iter()
                .filter(|(label, _)| label.starts_with("bytes:"))
                .count(),
            // Both font atlases and the seven `/g2d` HUD sprites.
            9,
            "both atlases and the seven packed HUD sprites are nameable"
        );
        assert!(
            bitmap_font::text_record_count(&session.runtime().font) > 0,
            "the text table loaded"
        );

        // And on the frame: `drawBottomHud` draws the ammo readout and the
        // weapon label with font 1. Replay only the calls that name font 1's
        // atlas; every pixel they paint must be grey.
        session.frame();
        for (index, label) in labels.iter().enumerate() {
            let calls: Vec<String> = session
                .last_hud_calls
                .iter()
                .filter(|call| call.split_whitespace().nth(1) == Some(label))
                .cloned()
                .collect();
            assert!(
                !calls.is_empty(),
                "the HUD frame drew nothing with font {index}"
            );
            let mut surface = stalker_me::lcdui::Framebuffer::new(
                session.canvas.width as i32,
                session.canvas.height as i32,
            );
            {
                let mut graphics = stalker_me::lcdui::Graphics::new(&mut surface);
                let report = crate::replay::replay(
                    &mut graphics,
                    &session.images,
                    &|image| resolve_image(&session.labelled_images, image),
                    &calls,
                );
                assert!(report.unresolved_images.is_empty(), "font {index} resolved");
            }
            let painted: Vec<u32> = surface
                .pixels
                .iter()
                .copied()
                .filter(|pixel| *pixel != 0xFF00_0000)
                .collect();
            assert!(!painted.is_empty(), "font {index} reached the surface");
            let grey = painted.iter().copied().all(is_grey);
            if index == 1 {
                assert!(
                    grey,
                    "font 1's glyphs are drawn from the wrong atlas: {:08X?}",
                    &painted[..painted.len().min(6)]
                );
            } else {
                assert!(!grey, "font 0's glyphs are the orange ones");
            }
        }
    }

    /// The boot pose draws the **interaction ring**, and it does so because
    /// the recovered proximity scan found a connection -- not because a flag
    /// was pinned.
    ///
    /// `Hud.render`'s three reticle states are `[0]` when
    /// `findNearbyDialogueTrigger() || findNearbyUsableSublevelConnection()`,
    /// the lock icon when `interactionLockVisible`, and `[1]` otherwise. With
    /// neither scan driven the dispatcher fell through to `[1]`, the combat
    /// crosshair, where FreeJ2ME-Plus draws the ring.
    ///
    /// The assertion is on the **recorded call**, so it names the image that
    /// reached the frame rather than an intermediate boolean, and it is paired
    /// with a turn: aiming away from the connection has to fall back to `[1]`.
    /// A scan that answered `true` unconditionally would pass the first half
    /// and fail the second.
    #[test]
    fn the_boot_pose_draws_the_interaction_ring_because_a_connection_is_ahead() {
        let Some((mut session, directory)) = session("reticle") else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let _cleanup = scopeguard(directory);
        start_new_game_into_world(&mut session);
        session.frame();

        // The three reticle frames are three different images, and frame 2 is
        // the full-screen zoom overlay rather than a third crosshair.
        let sprites = session.runtime().hud.sprites.clone();
        assert_eq!(
            sprites.reticle.each_ref().map(|image| {
                let image = image.as_ref().unwrap();
                (image.width, image.height)
            }),
            [(33, 33), (33, 33), (176, 208)]
        );
        assert_ne!(
            sprites.reticle[0].as_ref().unwrap().label,
            sprites.reticle[1].as_ref().unwrap().label
        );
        assert_ne!(
            sprites.reticle[1].as_ref().unwrap().label,
            sprites.reticle[2].as_ref().unwrap().label
        );

        let drawn_reticle = |session: &Session| -> Option<usize> {
            session.last_hud_calls.iter().find_map(|call| {
                let mut fields = call.split_whitespace();
                if fields.next() != Some("drawImage") {
                    return None;
                }
                let image = fields.next()?;
                sprites.reticle.iter().position(|candidate| {
                    candidate
                        .as_ref()
                        .is_some_and(|candidate| candidate.label == image)
                })
            })
        };
        assert_eq!(
            drawn_reticle(&session),
            Some(0),
            "the boot pose draws the interaction ring"
        );

        // And it is the connection scan that answered, at the viewpoint the
        // level's own records point down the path. Viewpoint 0 is the one the
        // player stands on and its destination section decrements below zero,
        // so `computeConnectionAimBounds` gave it the degenerate sentinel;
        // viewpoint 1 is the usable one.
        let world = session.world();
        assert_eq!(world.viewpoint_count_by_sublevel[0], 2);
        assert_eq!(
            world.connection_yaw_degrees[0],
            stalker_game_xlat::world_updates::DEGENERATE_ANGLE,
            "the viewpoint underfoot goes nowhere"
        );
        assert!(
            world.connection_inside_aim_bounds[1],
            "and 1 is in the window"
        );
        assert_eq!(world.nearby_sublevel_connection_index, 1);
        assert!(
            !session.runtime().hud.state.interaction_lock_visible,
            "the connection is unlocked, so no lock icon"
        );

        // Turn away from it. The window is +/-10 degrees of a yaw of about
        // -0.8, so a full-left hold walks out of it within a few frames and the
        // dispatcher falls back to the combat crosshair.
        session.set_key(HostKey::Left, true);
        for _ in 0..20 {
            session.frame();
        }
        assert!(
            session.world().aim_yaw_degrees > 10.0,
            "the hold turned far enough to leave the window: {}",
            session.world().aim_yaw_degrees
        );
        assert!(
            !session.world().connection_inside_aim_bounds[1],
            "the connection left the aim window"
        );
        assert_eq!(
            drawn_reticle(&session),
            Some(1),
            "and the HUD falls back to the combat crosshair"
        );
    }

    /// A keypress reaches the **installed screen**, and the world camera does
    /// not move.
    ///
    /// `GameCanvas.keyPressed` only reaches `InputState.setRawKeyPressed` while
    /// `GameplayScreen` is installed; every other screen is handed the key
    /// directly. This host used to set the polled flags on every press whatever
    /// the screen, so a DOWN meant for the settings list stayed latched and the
    /// next gameplay frame pitched the world camera by it. The route showed it
    /// as an aim of `-2.0/-12.0` after walking the menus.
    #[test]
    fn a_keypress_reaches_the_screen_and_not_the_world_camera() {
        let Some((mut session, directory)) = session("routing") else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let _cleanup = scopeguard(directory);
        session.use_virtual_clock(0);

        // Open SETTINGS: one row right of NEW GAME, then fire.
        session.set_key(HostKey::Right, true);
        session.set_key(HostKey::Right, false);
        session.set_key(HostKey::Enter, true);
        session.set_key(HostKey::Enter, false);
        assert_eq!(session.active_screen(), Some(ScreenRef::Settings));

        let pitch_before = session.world().aim_pitch_degrees;
        let row_before = session.runtime().settings.list.selected_item_index;
        session.set_key(HostKey::Down, true);
        assert_eq!(
            session.runtime().settings.list.selected_item_index,
            row_before + 1,
            "the settings list moved to the vibration row"
        );
        assert!(
            !session.input.down_key_pressed,
            "the polled gameplay flag must not be set while a screen is up"
        );
        session.set_key(HostKey::Down, false);

        // Twenty frames of the settings screen with DOWN still held: the world
        // camera must not have moved at all.
        session.set_key(HostKey::Down, true);
        for _ in 0..20 {
            session.advance_clock(50);
            session.frame();
        }
        assert_eq!(
            session.world().aim_pitch_degrees,
            pitch_before,
            "a menu keystroke pitched the world camera"
        );

        // And the release path still clears the flag, whatever the screen.
        session.set_key(HostKey::Down, false);
        assert!(!session.input.down_key_pressed);
    }

    /// A screen that partially redraws still shows a whole screen.
    ///
    /// `GameCanvas.paint` calls `activeScreen.render(graphics)` and nothing
    /// else; the LCDUI surface is retained between paints, which is what makes
    /// `ListMenuScreen`'s rows-only mode legal -- it clips to the cursor gutter
    /// and repaints only that. Compositing the 3D world under it, or clearing
    /// the surface first, leaves a bar of black over the clip rectangle and
    /// nothing else. That is what the frame suite caught on seven labels.
    #[test]
    fn a_partially_redrawn_screen_keeps_the_rest_of_the_screen() {
        let Some((mut session, directory)) = session("retained") else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let _cleanup = scopeguard(directory);
        session.use_virtual_clock(0);

        session.set_key(HostKey::Right, true);
        session.set_key(HostKey::Right, false);
        session.set_key(HostKey::Enter, true);
        session.set_key(HostKey::Enter, false);
        assert_eq!(session.active_screen(), Some(ScreenRef::Settings));

        // The activation frame is the full redraw.
        session.frame();
        let full: Vec<u32> = session.pixels().to_vec();
        let distinct = |pixels: &[u32]| -> usize {
            pixels
                .iter()
                .copied()
                .collect::<std::collections::BTreeSet<u32>>()
                .len()
        };
        assert!(
            distinct(&full) > 20,
            "the settings screen drew {} colours; a black bar draws two",
            distinct(&full)
        );

        // Every later frame is the rows-only partial redraw. The screen must
        // still be there.
        for _ in 0..5 {
            session.advance_clock(40);
            session.frame();
        }
        let partial: Vec<u32> = session.pixels().to_vec();
        assert!(
            distinct(&partial) > 20,
            "the partial redraw left {} colours; the chrome was dropped",
            distinct(&partial)
        );
        let changed = full
            .iter()
            .zip(&partial)
            .filter(|(before, after)| before != after)
            .count();
        assert!(
            changed * 20 < full.len(),
            "{changed} pixels changed between the full and the partial redraw; \
             the partial redraw is repainting the whole canvas"
        );

        // And no world was composited under it: the frame drew no triangles.
        assert_eq!(session.geometry_report().triangles(), 0);
        assert_eq!(
            session.last_outcome.as_ref().unwrap().triangles_drawn,
            0,
            "the world half ran under a menu screen"
        );
    }

    /// The left soft key opens the in-game menu during gameplay.
    ///
    /// `handleGameplayInput`'s `leftSoftKeyPressed` arm: pause the simulation,
    /// rebuild the journal, load the inventory image set, build a fresh
    /// `InventoryController` and show `listMenuScreen` in `PAUSE_MENU`.
    #[test]
    fn the_left_soft_key_opens_the_in_game_menu() {
        let Some((mut session, directory)) = session("pause") else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let _cleanup = scopeguard(directory);
        session.use_virtual_clock(0);
        start_new_game_into_world(&mut session);
        session.frame();
        assert_eq!(session.active_screen(), Some(ScreenRef::Gameplay));

        // A prior inventory visit may leave any child and carousel position in
        // the shared controller. Java replaces the controller in this exact
        // key arm, so none of that state may survive the next pause.
        session.runtime.inventory.controller.active_child =
            Some(stalker_game_xlat::inventory_screens::InventoryChild::Trade);
        session.runtime.inventory.carousel.player_selected_index = 6;

        session.set_key(HostKey::Backspace, true);
        session.advance_clock(30);
        session.frame();

        assert_eq!(
            session.active_screen(),
            Some(ScreenRef::ListMenu),
            "SOFT1 did not open the pause menu"
        );
        assert_eq!(
            session.runtime().list_menu.framed.selected_context,
            stalker_game_xlat::screen_state::list_menu_context::PAUSE_MENU
        );
        assert!(session.world().simulation_paused, "the world stopped");
        assert_eq!(
            session.runtime().list_menu.list.item_count,
            7,
            "the seven-row pause table"
        );
        // The row the cursor starts on is RETURN, and row 2 is the blank the
        // navigation skips.
        assert_eq!(session.runtime().list_menu.list.selected_item_index, 0);
        assert_eq!(session.runtime().inventory.controller.active_child, None);
        assert_eq!(
            session.runtime().inventory.carousel.player_selected_index,
            0,
            "the pause arm reused a stale InventoryController"
        );
        assert!(session
            .last_gameplay_effects()
            .contains(&gameplay_input::GameplayInputEffect::ShowPauseMenu));
    }

    /// A gameplay session settled past `resetForNewGame`'s weapon switch.
    ///
    /// The device spends the opening narrative and several seconds of world
    /// before the player can press anything; the switch animation is a second
    /// long and `fireWeapon` refuses while it runs.
    fn settled_gameplay(label: &str) -> Option<(Session, std::path::PathBuf)> {
        let (mut session, directory) = session(label)?;
        session.use_virtual_clock(0);
        start_new_game_into_world(&mut session);
        for _ in 0..30 {
            session.advance_clock(100);
            session.frame();
        }
        Some((session, directory))
    }

    /// The magazine slot the bottom bar reads.
    fn pistol_ammo(session: &Session) -> i16 {
        session.runtime().game_state.fields.weapon_ammo_by_slot[0]
    }

    /// At the `/l0` player start FIRE takes the **connection**, not the gun.
    ///
    /// `handleGameplayInput` gives FIRE three meanings in priority order:
    /// enter an adjacent level, start a dialogue, otherwise shoot. The
    /// interaction ring is on screen at the boot pose, so the magazine must be
    /// untouched -- a port that simply fired on FIRE would pass the next test
    /// and fail this one.
    #[test]
    fn fire_over_a_connection_travels_rather_than_shooting() {
        let Some((mut session, directory)) = settled_gameplay("fire-connection") else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let _cleanup = scopeguard(directory);
        assert_eq!(pistol_ammo(&session), 12);
        assert!(session.world().connection_inside_aim_bounds[1]);

        session.set_key(HostKey::Enter, true);
        session.advance_clock(50);
        session.frame();
        session.set_key(HostKey::Enter, false);

        assert_eq!(
            pistol_ammo(&session),
            12,
            "FIRE over a usable connection must not shoot"
        );
        assert_eq!(
            session.world().world_mode,
            WorldMode::SublevelConnection,
            "it started the transition instead"
        );
    }

    /// Firing is wired: FIRE aimed away from the connection spends a round.
    ///
    /// Turning until the connection leaves the aim window is what puts FIRE on
    /// the weapon, and the pistol then counts 12, 11, 10, 9 -- the same
    /// sequence the emulator's bottom bar shows.
    #[test]
    fn firing_spends_a_round_once_the_reticle_leaves_the_connection() {
        let Some((mut session, directory)) = settled_gameplay("fire") else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let _cleanup = scopeguard(directory);

        session.set_key(HostKey::Left, true);
        for _ in 0..40 {
            session.advance_clock(20);
            session.frame();
        }
        session.set_key(HostKey::Left, false);
        assert!(
            !session.world().connection_inside_aim_bounds[1],
            "the hold turned off the connection"
        );
        assert_eq!(pistol_ammo(&session), 12);

        for expected in [11i16, 10, 9] {
            session.set_key(HostKey::Enter, true);
            session.advance_clock(50);
            session.frame();
            session.set_key(HostKey::Enter, false);
            session.advance_clock(50);
            session.frame();
            assert_eq!(
                pistol_ammo(&session),
                expected,
                "the bottom bar counts down"
            );
            assert_eq!(
                session.world().world_mode,
                WorldMode::Playing,
                "and nothing was entered"
            );
        }

        // NUM1 is `reloadWeapon(currentWeaponSlot)`, and the pistol has no
        // reload: slot 0 returns immediately.
        session.set_key(HostKey::Digit(1), true);
        session.advance_clock(50);
        session.frame();
        session.set_key(HostKey::Digit(1), false);
        assert_eq!(pistol_ammo(&session), 9, "the pistol cannot be reloaded");
        assert!(
            !session
                .runtime()
                .game_state
                .fields
                .weapon_reload_animation_active
        );
    }

    /// The recoil ends, which is what stops the muzzle flash.
    ///
    /// `Hud.drawWeaponAndMuzzleFlash` draws the flash whenever recoil is active
    /// *or* a flash is pending, and only `updateWeaponRecoilCamera` clears the
    /// recoil -- past 200 ms. Without it every frame after the first shot
    /// carries a muzzle flash.
    #[test]
    fn the_weapon_recoil_expires_after_two_hundred_milliseconds() {
        let Some((mut session, directory)) = settled_gameplay("recoil") else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let _cleanup = scopeguard(directory);
        // Turn off the connection so FIRE reaches the weapon.
        session.set_key(HostKey::Left, true);
        for _ in 0..40 {
            session.advance_clock(20);
            session.frame();
        }
        session.set_key(HostKey::Left, false);

        session.set_key(HostKey::Enter, true);
        session.advance_clock(20);
        session.frame();
        session.set_key(HostKey::Enter, false);
        assert!(session.world().weapon_recoil_active, "the shot kicked");

        session.advance_clock(100);
        session.frame();
        assert!(session.world().weapon_recoil_active, "still inside 200 ms");

        session.advance_clock(200);
        session.frame();
        assert!(
            !session.world().weapon_recoil_active,
            "the recoil never ended, so the muzzle flash draws forever"
        );
    }

    /// The aim snap is wired, and `/l0` section 0 cannot use it.
    ///
    /// `GameState.update` assigns `hostileTargetInCrosshair` from
    /// `World.acquireEnemyAim()`, which is also what sets `aimSnapActive` and
    /// makes all four `rotateAim*` return early. The section the player starts
    /// in has **no enemy records at all** -- `enemyCountBySublevel[0]` is zero,
    /// which the level blob confirms -- so no hold of any direction key can
    /// acquire anything there, and the aim runs to the viewpoint's clamps. The
    /// mechanism is exercised on its own in `stalker_game_xlat::enemy_runtime`.
    #[test]
    fn the_boot_section_has_no_enemy_to_acquire() {
        let Some((mut session, directory)) = session("aim-snap") else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let _cleanup = scopeguard(directory);
        session.use_virtual_clock(0);
        start_new_game_into_world(&mut session);

        assert_eq!(
            session.world().enemy_count_by_sublevel[0],
            0,
            "/l0 section 0 ships no enemy records"
        );
        assert_eq!(session.world().active_enemy_index, -1);
        assert_eq!(session.world().visible_undefeated_enemy_count, 0);

        session.set_key(HostKey::Left, true);
        for _ in 0..60 {
            session.advance_clock(20);
            session.frame();
        }
        assert!(
            !session.world().aim_snap_active,
            "there is nothing here to lock onto"
        );
        assert_eq!(
            session.world().aim_yaw_degrees,
            54.0,
            "so the hold runs to the viewpoint's own clamp"
        );
        assert!(
            !session
                .runtime()
                .game_state
                .fields
                .hostile_target_in_crosshair
        );
    }

    /// The default store directory is under the user's data home, not the
    /// working directory or the archive's.
    #[test]
    fn the_default_store_directory_is_a_data_home() {
        let directory = record_store_directory();
        assert!(
            directory.ends_with("stalker/rms"),
            "{}",
            directory.display()
        );
        assert!(directory.is_absolute());
    }

    /// Removes a scratch directory when the test ends, however it ends.
    fn scopeguard(directory: std::path::PathBuf) -> impl Drop {
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        Cleanup(directory)
    }

    /// The frame is reproducible for a fixed camera: two renders of the same
    /// pose digest identically.
    #[test]
    fn a_fixed_pose_renders_reproducibly() {
        let Some((mut session, directory)) = session("repeat") else {
            eprintln!("skipping: _originals/ not present");
            return;
        };
        let _cleanup = scopeguard(directory);
        let first = session.frame().clone();
        // No keys held, so the pose is unchanged whatever the elapsed time.
        let second = session.frame().clone();
        assert_eq!(first.digest, second.digest);
    }
}
