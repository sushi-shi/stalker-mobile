//! Native desktop loading pipeline for the shared level inspection path.
//!
//! This library is deliberately thin: JAR import, session opening, render
//! bundle extraction, and level assembly are all shared crate calls
//! (`stalker-content`, `stalker-engine`, `stalker-present`,
//! `stalker-scene::compose`). What is native-specific is only the host
//! capability the platform boundary assigns to it -- decoding the named
//! texture bytes -- exactly as the browser museum decodes the same names into
//! `ImageBitmap`s. The binary and the headless render test both load through
//! [`load_level`], so the test exercises the live production path.

pub mod audio;
pub mod haptics;

use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

use stalker_content::{ContentDatabase, LevelId};
use stalker_engine::InspectionSession;
use stalker_gpu::RgbaImage;
use stalker_present::driver::ResidentLevel;
use stalker_present::{level_render_bundle, up_axis_vector, Camera, LevelRenderBundle};
use stalker_scene::compose::{AssembledLevelScene, LevelModelAsset, LevelPartitions};
use stalker_scene::{Bounds, LevelRuntimeProfile, Scene};

/// Decoded textures are shared between the override slot and every material
/// slot that references the same archive name.
pub type TextureHandle = Rc<RgbaImage>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopError(String);

impl DesktopError {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for DesktopError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for DesktopError {}

/// One imported level ready for the GPU host: the open session (the single
/// navigation owner), the shared render bundle it was assembled from, and the
/// assembled resident scene with decoded texture handles in material order.
pub struct LoadedLevel {
    pub session: InspectionSession,
    pub bundle: LevelRenderBundle,
    pub assembled: AssembledLevelScene<TextureHandle>,
    /// Texture names that failed to decode and will render as untextured
    /// white, matching the browser's decode-failure behavior.
    pub texture_warnings: Vec<String>,
}

/// Imports an original JAR into the shared content database -- the
/// inspection-evidence path (`--jar`), never a playable-game content source.
/// No manual unpacking is exposed anywhere in this path.
pub fn import_content(jar_bytes: &[u8]) -> Result<Arc<ContentDatabase>, DesktopError> {
    ContentDatabase::import_jar(jar_bytes)
        .map(Arc::new)
        .map_err(|error| DesktopError(format!("cannot import JAR: {error}")))
}

/// Imports an unpacked content tree — the directory the play exporter writes.
///
/// The members are the paths under the tree root, so the language tree inside
/// it arrives as members too and the engine discovers the languages from it
/// exactly as the browser does.
pub fn import_content_tree(root: &std::path::Path) -> Result<Arc<ContentDatabase>, DesktopError> {
    let mut members = std::collections::BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(directory) = stack.pop() {
        let entries = std::fs::read_dir(&directory)
            .map_err(|error| DesktopError(format!("{}: {error}", directory.display())))?;
        for entry in entries {
            let entry =
                entry.map_err(|error| DesktopError(format!("{}: {error}", directory.display())))?;
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let name = path
                .strip_prefix(root)
                .map_err(|_| DesktopError(format!("{} is outside the tree", path.display())))?
                .to_string_lossy()
                .replace('\\', "/");
            let bytes = std::fs::read(&path)
                .map_err(|error| DesktopError(format!("{}: {error}", path.display())))?;
            members.insert(name, bytes);
        }
    }
    ContentDatabase::import_members(members)
        .map(Arc::new)
        .map_err(|error| DesktopError(format!("cannot import the content tree: {error}")))
}

/// The recovered level IDs of an imported archive, in play order.
///
/// `ContentDatabase` keys levels by their stable string ID, so iterating it
/// yields `levels/l1, levels/l10, … levels/l2`. A listing is read as a list of
/// maps, so order it by the location each ID plays instead of by its spelling.
pub fn level_ids(content: &ContentDatabase) -> Vec<String> {
    let mut ids = content.level_ids().cloned().collect::<Vec<_>>();
    ids.sort_by_key(stalker_engine::locations::location_of_level);
    ids.into_iter().map(|id| id.as_str().to_owned()).collect()
}

fn decode_texture(
    content: &ContentDatabase,
    cache: &mut HashMap<String, Option<TextureHandle>>,
    warnings: &mut Vec<String>,
    name: &str,
) -> Option<TextureHandle> {
    if let Some(cached) = cache.get(name) {
        return cached.clone();
    }
    let decoded =
        content
            .asset(name)
            .and_then(|record| match image::load_from_memory(record.bytes()) {
                Ok(decoded) => {
                    let rgba = decoded.to_rgba8();
                    let (width, height) = rgba.dimensions();
                    match RgbaImage::new(width, height, rgba.into_raw()) {
                        Ok(image) => Some(Rc::new(image)),
                        Err(error) => {
                            warnings.push(format!("texture {name}: {error}"));
                            None
                        }
                    }
                }
                Err(error) => {
                    warnings.push(format!("texture {name} did not decode: {error}"));
                    None
                }
            });
    cache.insert(name.to_owned(), decoded.clone());
    decoded
}

/// One imported level ready for the native play host: the live game session
/// (the single gameplay owner), the shared render bundle from its own
/// `LevelWorld`, and the assembled resident scene — the same path the
/// browser play page drives.
pub struct LoadedGame {
    pub session: stalker_engine::GameSession,
    pub bundle: LevelRenderBundle,
    pub assembled: AssembledLevelScene<TextureHandle>,
    pub texture_warnings: Vec<String>,
}

/// Opens one recovered level as a live game through the recovered new-game
/// path and assembles its resident scene through the shared composition.
pub fn load_game(
    content: &Arc<ContentDatabase>,
    level_id: &str,
) -> Result<LoadedGame, DesktopError> {
    load_game_with(content, level_id, stalker_engine::GameConfig::default())
}

/// [`load_game`] under a named configuration, for a caller that needs one of
/// the shipped rules off — a gate about travel, say, that a random encounter
/// would legitimately interrupt.
pub fn load_game_with(
    content: &Arc<ContentDatabase>,
    level_id: &str,
    config: stalker_engine::GameConfig,
) -> Result<LoadedGame, DesktopError> {
    let level = LevelId::new(level_id.to_owned())
        .map_err(|error| DesktopError(format!("invalid level id {level_id:?}: {error}")))?;
    let mut session = stalker_engine::GameSession::new(Arc::clone(content), config)
        .map_err(|error| DesktopError(error.to_string()))?;
    session
        .load_level(&level)
        .map_err(|error| DesktopError(error.to_string()))?;
    let (bundle, assembled, texture_warnings) = assemble_live_level(content, &session)?;
    Ok(LoadedGame {
        session,
        bundle,
        assembled,
        texture_warnings,
    })
}

/// The resident scene for whatever level a live session is playing *now*,
/// without touching the campaign.
///
/// The recovered `LOAD_LOCATION` arm changes the session's level in the
/// middle of a frame, so a host that uploaded l0 has to re-assemble for l1
/// while the same `GameSession` keeps running. This is the re-entry point for
/// that; [`load_game`] is the boot-time path and both share `assemble_bundle`,
/// so a level arrived at mid-campaign is assembled exactly as one booted into.
pub fn assemble_live_level(
    content: &Arc<ContentDatabase>,
    session: &stalker_engine::GameSession,
) -> Result<
    (
        LevelRenderBundle,
        AssembledLevelScene<TextureHandle>,
        Vec<String>,
    ),
    DesktopError,
> {
    assemble_live_level_with_letov(content, session, false)
}

/// Assembles the resident live level, optionally applying the hidden Letov
/// camp scene variant before any geometry or interactive bounds are built.
pub fn assemble_live_level_with_letov(
    content: &Arc<ContentDatabase>,
    session: &stalker_engine::GameSession,
    letov_easter_egg: bool,
) -> Result<
    (
        LevelRenderBundle,
        AssembledLevelScene<TextureHandle>,
        Vec<String>,
    ),
    DesktopError,
> {
    let bundle = stalker_present::session_render_bundle(session, letov_easter_egg)
        .map_err(|error| DesktopError(error.to_string()))?;
    let (assembled, warnings) = assemble_bundle(content, &bundle)?;
    Ok((bundle, assembled, warnings))
}

/// Decodes a bundle's models and textures and assembles the resident scene:
/// the shared tail of [`load_level`] and [`load_game`].
fn assemble_bundle(
    content: &Arc<ContentDatabase>,
    bundle: &LevelRenderBundle,
) -> Result<(AssembledLevelScene<TextureHandle>, Vec<String>), DesktopError> {
    let mut warnings = Vec::new();
    let mut cache = HashMap::new();
    let mut assets = HashMap::new();
    for asset in &bundle.assets {
        let bytes = content
            .asset(&asset.model)
            .ok_or_else(|| DesktopError(format!("archive model {} is absent", asset.model)))?
            .bytes();
        let scene = match asset.format.as_str() {
            "z1" => stalker_scene::from_z1(bytes),
            "m3g" => stalker_scene::from_m3g(bytes),
            "mascot-character" => {
                let animation_name = asset.animation.as_deref().ok_or_else(|| {
                    DesktopError(format!("ported character {} has no action", asset.model))
                })?;
                let action = content
                    .asset(animation_name)
                    .ok_or_else(|| {
                        DesktopError(format!("character action {animation_name} is absent"))
                    })?
                    .bytes();
                stalker_scene::from_mascot(
                    bytes,
                    asset
                        .material_textures
                        .iter()
                        .flatten()
                        .next()
                        .map(String::as_str)
                        .ok_or_else(|| {
                            DesktopError(format!("ported character {} has no texture", asset.model))
                        })?,
                    [256, 256],
                    Some(action),
                )
                .and_then(stalker_scene::port_mascot_character_to_m3g)
            }
            other => {
                return Err(DesktopError(format!(
                    "model {} has unsupported format {other}",
                    asset.model
                )))
            }
        }
        .map_err(|error| DesktopError(format!("model {}: {error}", asset.model)))?;
        let texture_override_image = asset
            .texture
            .as_deref()
            .and_then(|name| decode_texture(content, &mut cache, &mut warnings, name));
        let material_texture_images = asset
            .material_textures
            .iter()
            .map(|texture| {
                texture
                    .as_deref()
                    .and_then(|name| decode_texture(content, &mut cache, &mut warnings, name))
            })
            .collect();
        assets.insert(
            (
                asset.model.clone(),
                asset.texture.clone().unwrap_or_default(),
            ),
            LevelModelAsset {
                scene: Rc::new(scene),
                texture_override_image,
                material_texture_images,
            },
        );
    }
    let mut sprite_textures = HashMap::new();
    for name in &bundle.sprite_textures {
        let image = decode_texture(content, &mut cache, &mut warnings, name).ok_or_else(|| {
            DesktopError(format!("sprite texture {name} is absent or did not decode"))
        })?;
        sprite_textures.insert(name.clone(), image);
    }
    let assembled =
        stalker_scene::compose::assemble_level_scene(&bundle.manifest, &assets, &sprite_textures)
            .map_err(|error| DesktopError(error.to_string()))?;
    Ok((assembled, warnings))
}

/// Opens one recovered level and assembles it through the shared composition:
/// session, render bundle, parsed models, decoded textures, resident scene.
pub fn load_level(
    content: &Arc<ContentDatabase>,
    level_id: &str,
) -> Result<LoadedLevel, DesktopError> {
    let level = LevelId::new(level_id.to_owned())
        .map_err(|error| DesktopError(format!("invalid level id {level_id:?}: {error}")))?;
    let session = InspectionSession::open_level(Arc::clone(content), &level)
        .map_err(|error| DesktopError(error.to_string()))?;
    let bundle = level_render_bundle(&session, LevelRuntimeProfile::M3g)
        .map_err(|error| DesktopError(error.to_string()))?;
    let (assembled, texture_warnings) = assemble_bundle(content, &bundle)?;
    Ok(LoadedLevel {
        session,
        bundle,
        assembled,
        texture_warnings,
    })
}

/// The shared camera framing an open session's active room, exactly as the
/// museum viewer starts: the room's assembled bounds and the session's
/// canonical entry pose.
pub fn initial_camera(
    scene: &Scene,
    partitions: Option<&LevelPartitions>,
    session: &InspectionSession,
) -> (Camera, Bounds) {
    let bounds = partitions
        .and_then(|partitions| partitions.section(session.section_index()))
        .map(|partition| partition.bounds)
        .unwrap_or(scene.bounds);
    let mut camera = Camera::new(bounds, up_axis_vector(scene.up_axis));
    camera.apply_inspection_pose(bounds, session.camera());
    (camera, bounds)
}

// ---------------------------------------------------------------------------
// Native play driver: the desktop equivalent of the browser play page's
// GameDriver + chrome context, shared by the windowed host and the headless
// play test so they cannot drift.
// ---------------------------------------------------------------------------

use stalker_audio::director::{
    AudioDirector, AudioDirectorEvent, AudioSink, CountingSink, HazardAudio, ScreenKind, SinkOp,
};
use stalker_engine::{AudibleHazard, GameEvent, GameSession, HostCommand, InputCommand, SaveGame};
use stalker_present::driver::{
    apply_resident_scene_policy, GamePresenter, LivePose, PrimitiveRoles,
};
use stalker_present::hud::HudState;
use stalker_present::pack::ChromePack;
use stalker_present::screens::{ChromeAction, ChromeInput, PlayChrome};
use stalker_present::surface::Surface;
use stalker_present::{GameFrame, Presentation};

fn hazard_audio(hazard: Option<AudibleHazard>) -> Option<HazardAudio> {
    hazard.map(|hazard| match hazard {
        AudibleHazard::Anomaly => HazardAudio::Anomaly,
        AudibleHazard::Radiation { class } => HazardAudio::Radiation { class },
    })
}

/// What the host must do in response to routed chrome input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayHostAction {
    /// Restore the host-persisted save, if one exists.
    RestoreSave,
    /// Persist the current session into the host's single save slot.
    PersistSave,
    /// Set the native window's borderless fullscreen presentation.
    SetFullscreen { fullscreen: bool },
    /// Erase the host-persisted save: a new campaign or the recovered ending
    /// clears the player profile that gates the main menu's load row.
    DiscardSave,
    /// Persist the profile record: the recovered sound/vibration settings
    /// plus the chosen recovered language.
    PersistSettings {
        sound: bool,
        vibration: bool,
        aim_assist: bool,
        auto_reload: bool,
        recoil: bool,
        auto_pickup: bool,
        locale: String,
    },
}

/// One live native game: the engine session, the shared pose presenter, and
/// the recovered chrome.
pub struct NativePlay {
    content: Arc<ContentDatabase>,
    level_id: String,
    /// The configuration a *new* game starts under. The recovered flow lets a
    /// player start over from the menu, and starting over must not quietly
    /// re-enable a shipped rule the host was opened without.
    new_game_config: stalker_engine::GameConfig,
    pub session: GameSession,
    pub presenter: GamePresenter,
    pack: ChromePack,
    surface: Surface,
    pub hud: HudState,
    pub flow: PlayChrome,
    /// The native game's one actual save slot. The file is only its durable
    /// representation; menus derive directly from this option.
    save_slot: Option<SaveGame>,
    level_map: Option<Arc<stalker_scene::LevelMap>>,
    /// Model-derived interaction bounds belonging to `resident`. They are
    /// renderer metadata, so a new/restored engine session must have them
    /// reinstalled instead of falling back to placement boxes.
    resident_interactive_bounds: Vec<Vec<Option<Bounds>>>,
    /// What the host's uploaded geometry is. Compared with the session's own
    /// level on every advanced frame, because the recovered `LOAD_LOCATION`
    /// arm changes one without the other.
    resident: ResidentLevel,
    /// The level the campaign moved to while the host still held the previous
    /// one. Drained with [`Self::take_level_reload`]; until the host answers
    /// it with [`Self::adopt_level`], no frame is handed out.
    pending_level_reload: Option<LevelId>,
    /// Game events of the last advanced frame, drained by the host.
    pub events: Vec<GameEvent>,
    /// The shared playback policy (recovered single channel, gates, menu
    /// music) and its honest counters.
    pub audio: AudioDirector,
    /// The platform endpoint; a counting sink until the windowed host
    /// installs an audible one, so headless runs stay device-free.
    audio_sink: Box<dyn AudioSink>,
    /// Non-audio host commands drained from the engine, kept visible for
    /// the host instead of silently dropped.
    pub host_commands: Vec<HostCommand>,
    /// Host actions the flow produced while observing engine events rather
    /// than while routing a key: the ending's profile erase. Drained with
    /// [`Self::take_host_actions`].
    pending_host_actions: Vec<PlayHostAction>,
}

/// The shared pose presenter for one assembled level. Boot and a mid-campaign
/// level arrival build it the same way, so the two cannot drift.
fn level_presenter(
    assembled: &AssembledLevelScene<TextureHandle>,
    speaker_bodies: Vec<stalker_present::SpeakerBody>,
) -> GamePresenter {
    let base_phase_offsets = assembled
        .live_primitives
        .iter()
        .map(|live| live.as_ref().map_or(0.0, |live| live.phase_offset_ms))
        .collect();
    GamePresenter::new(
        PrimitiveRoles::from(assembled),
        base_phase_offsets,
        &assembled.partitions,
        assembled.scene.primitives.len(),
        speaker_bodies,
    )
}

impl NativePlay {
    /// Whether either a pending hidden-code request or the already resident
    /// autumn scene needs the alternate chrome/scene presentation.
    pub fn letov_presentation_active(&self) -> bool {
        self.audio.letov_easter_egg_active() || self.resident.is_autumn_camp()
    }

    /// Builds the driver over an already-loaded game's assembly and its
    /// live session. `save_slot` is the one owner of the loadable campaign.
    ///
    /// `resident` names the level `assembled` was built from. It is taken
    /// from the bundle rather than from `session` on purpose: the session's
    /// level is what the campaign is playing, the bundle's is what the host
    /// uploaded, and this driver exists to notice when they part.
    pub fn new(
        content: Arc<ContentDatabase>,
        level_id: &str,
        resident: ResidentLevel,
        assembled: &AssembledLevelScene<TextureHandle>,
        mut session: GameSession,
        save_slot: Option<SaveGame>,
    ) -> Result<Self, DesktopError> {
        let pack =
            ChromePack::from_content(&content).map_err(|error| DesktopError(error.to_string()))?;
        let speaker_bodies = session
            .level_world()
            .map(stalker_present::speaker_bodies)
            .unwrap_or_default();
        let presenter = level_presenter(assembled, speaker_bodies);
        let resident_interactive_bounds = assembled.interactive_character_bounds();
        let snapshot = session.snapshot();
        apply_resident_scene_policy(&mut session, Some(&resident), &snapshot, &mut []);
        session.configure_interactive_visual_bounds(resident_interactive_bounds.clone());
        let level_map = session.level_world().map(|world| Arc::clone(world.map()));
        let mut play = Self {
            content,
            level_id: level_id.to_owned(),
            new_game_config: stalker_engine::GameConfig::default(),
            session,
            presenter,
            resident,
            pending_level_reload: None,
            pack,
            surface: Surface::new(
                stalker_present::FAITHFUL_LOGICAL_WIDTH,
                stalker_present::FAITHFUL_LOGICAL_HEIGHT,
            ),
            hud: HudState::default(),
            flow: PlayChrome::new(),
            save_slot,
            level_map,
            resident_interactive_bounds,
            events: Vec::new(),
            audio: AudioDirector::default(),
            audio_sink: Box::new(CountingSink::default()),
            host_commands: Vec::new(),
            pending_host_actions: Vec::new(),
        };
        // The languages the row offers are the content's own tree; the flow's
        // list is a derived view of it. The pack loads holding the tree's
        // baseline pack while the flow opens on the tree's default, and
        // reconciling the two here — through the very path the settings row
        // uses — is what keeps the row and the pixels from disagreeing before
        // anyone has pressed a key. Content without a language tree keeps its
        // own single language and draws no row, exactly as the original had
        // none.
        let tags = play.pack.languages().tags();
        play.flow.set_languages(tags);
        let seeded = play.pack.locale_tag().to_owned();
        play.flow.set_locale(&seeded);
        if let Some(default) = play.content.languages().default_language() {
            let tag = default.tag.clone();
            let _ = play.set_locale(&tag);
        }
        Ok(play)
    }

    /// What the installed playback endpoint does with vibration requests.
    ///
    /// The director's counters say what the recovered `vibrationEnabled` and
    /// zero-duration gates let through; this says what the machine actually
    /// did with it. `None` means the endpoint has nothing to add -- the
    /// counting sink is exactly the director's own numbers.
    pub fn vibration_report(&self) -> Option<stalker_audio::director::VibrationReport> {
        self.audio_sink.vibration_report()
    }

    /// Installs the platform playback endpoint (the windowed host's audible
    /// sink); the policy and counters stay in [`Self::audio`].
    pub fn set_audio_sink(&mut self, sink: Box<dyn AudioSink>) {
        self.audio_sink = sink;
    }

    /// The level the host's uploaded geometry is.
    pub fn resident_level(&self) -> &LevelId {
        self.resident.level()
    }

    /// The imported archive this game runs on, so the host can re-assemble a
    /// level the campaign arrived in.
    pub fn content(&self) -> &Arc<ContentDatabase> {
        &self.content
    }

    /// The level the campaign moved to while the host still held the previous
    /// one, taken once. `Some` means the host must re-assemble through
    /// [`assemble_live_level`] and hand the result back to
    /// [`Self::adopt_level`]; until it does, [`Self::advance`] yields no
    /// frame, because applying one would pose the new level's enemies and
    /// camera over the old level's rooms.
    pub fn take_level_reload(&mut self) -> Option<LevelId> {
        self.pending_level_reload.take()
    }

    /// The pose presenter of one assembled level. Taken separately from
    /// [`Self::adopt_level`] because a host builds its GPU renderer by moving
    /// the assembly apart, and the adoption must not be able to land while
    /// that upload is still failing.
    pub fn presenter_for(&self, assembled: &AssembledLevelScene<TextureHandle>) -> GamePresenter {
        let speaker_bodies = self
            .session
            .level_world()
            .map(stalker_present::speaker_bodies)
            .unwrap_or_default();
        level_presenter(assembled, speaker_bodies)
    }

    /// Adopts the scene the host just re-assembled and uploaded for the level
    /// the campaign arrived in: the identity, the pose presenter derived from
    /// the new composition, and the recovered level map the HUD's connection
    /// reticle reads. Call it only once the upload has succeeded.
    pub fn adopt_level(
        &mut self,
        resident: ResidentLevel,
        presenter: GamePresenter,
        interactive_bounds: Vec<Vec<Option<stalker_scene::Bounds>>>,
    ) {
        self.resident = resident;
        self.presenter = presenter;
        let snapshot = self.session.snapshot();
        apply_resident_scene_policy(&mut self.session, Some(&self.resident), &snapshot, &mut []);
        self.session
            .configure_interactive_visual_bounds(interactive_bounds.clone());
        self.resident_interactive_bounds = interactive_bounds;
        self.level_map = self
            .session
            .level_world()
            .map(|world| Arc::clone(world.map()));
        self.pending_level_reload = None;
    }

    /// The recovered `hideNotify`/`pauseApp` behavior: losing the window
    /// stops whatever is sounding.
    pub fn host_focus_lost(&mut self) {
        let mut ops = Vec::new();
        self.audio.stop_all(&mut ops);
        self.apply_audio_ops(&ops);
    }

    fn apply_audio_ops(&mut self, ops: &[SinkOp]) {
        for op in ops {
            self.audio_sink.apply(op);
        }
    }

    fn screen_kind(&self) -> ScreenKind {
        self.flow.screen.audio_kind()
    }

    /// Whether the engine session advances this frame. The menu freezes the
    /// world exactly as the original screen does; the narrative is a live
    /// engine mode whose clocks run.
    pub fn gameplay_active(&self) -> bool {
        self.flow.gameplay_active()
    }

    /// The active chrome screen name (for titles, tests, and hosts).
    pub fn screen_name(&self) -> &'static str {
        self.flow.screen.name()
    }

    /// Seeds the persisted sound/vibration settings: the chrome boot screen
    /// and the audio director's recovered gates. Call before the first frame.
    pub fn set_settings(
        &mut self,
        sound: bool,
        vibration: bool,
        aim_assist: bool,
        auto_reload: bool,
        recoil: bool,
        auto_pickup: bool,
    ) {
        self.flow.set_settings(
            sound,
            vibration,
            aim_assist,
            auto_reload,
            recoil,
            auto_pickup,
        );
        self.session.set_aim_assist(aim_assist);
        self.session.set_auto_reload(auto_reload);
        self.session.set_recoil_enabled(recoil);
        self.session.set_auto_pickup(auto_pickup);
        let mut ops = Vec::new();
        self.audio.apply_settings(sound, vibration, &mut ops);
        self.apply_audio_ops(&ops);
    }

    /// Loads one language into the presentation pack and records the choice on
    /// the flow, so the settings row and the pixels agree.
    ///
    /// The flow is resynced from the pack whether the load succeeded or not,
    /// so a malformed or stale tag cannot leave the row naming a language the
    /// presentation pack never loaded.
    pub fn set_locale(&mut self, tag: &str) -> Result<(), DesktopError> {
        let outcome = self
            .pack
            .set_locale_from_content(&self.content, tag)
            .map_err(|error| DesktopError(error.to_string()));
        let seeded = self.pack.locale_tag().to_owned();
        self.flow.set_locale(&seeded);
        outcome
    }

    /// The language currently drawn.
    pub fn locale(&self) -> &str {
        self.flow.locale()
    }

    /// Routes one chrome input; engine commands queue into `pending`, and
    /// host-level actions come back. A `StartNewGame` resets the campaign in
    /// place through the recovered new-game path.
    pub fn chrome_input(
        &mut self,
        input: ChromeInput,
        pending: &mut Vec<InputCommand>,
        wall_now: i64,
    ) -> Result<Vec<PlayHostAction>, DesktopError> {
        let snapshot = self.session.snapshot();
        // `Canvas.serviceRepaints()`: the device delivers `paint` and
        // `keyPressed` through one serialized event queue, so the repaint
        // `showScreen` posts at activation always runs before the next key.
        // winit hands us key events straight from the OS batch and only
        // redraws once it drains, so the owed paint runs here instead.
        self.service_repaint(&snapshot, wall_now);
        let actions = self.flow.handle_input_with_easter(
            input,
            self.save_slot.is_some(),
            self.letov_presentation_active(),
            Some(&snapshot),
            Some(&self.pack),
            &mut self.hud.dialogue,
            wall_now,
        );
        let mut host_actions = Vec::new();
        for action in actions {
            match action {
                ChromeAction::Engine(command) => pending.push(command),
                ChromeAction::StartNewGame => {
                    let was_available = self.save_slot.take().is_some();
                    self.flow.save_slot_changed(was_available, false);
                    self.reset_session()?;
                    host_actions.push(PlayHostAction::DiscardSave);
                }
                ChromeAction::RestoreSave => host_actions.push(PlayHostAction::RestoreSave),
                ChromeAction::PersistSave => {
                    let save = self.session.save();
                    let was_available = self.save_slot.replace(save).is_some();
                    self.flow.save_slot_changed(was_available, true);
                    host_actions.push(PlayHostAction::PersistSave);
                }
                ChromeAction::SetFullscreen { fullscreen } => {
                    host_actions.push(PlayHostAction::SetFullscreen { fullscreen });
                }
                // Native play does not expose these rows until it has a
                // platform file-picker contract equivalent to the browser.
                ChromeAction::UploadSave | ChromeAction::DownloadSave => {}
                ChromeAction::ApplySettings {
                    sound,
                    vibration,
                    aim_assist,
                    auto_reload,
                    recoil,
                    auto_pickup,
                } => {
                    let mut ops = Vec::new();
                    self.audio.apply_settings(sound, vibration, &mut ops);
                    self.apply_audio_ops(&ops);
                    self.session.set_aim_assist(aim_assist);
                    self.session.set_auto_reload(auto_reload);
                    self.session.set_recoil_enabled(recoil);
                    self.session.set_auto_pickup(auto_pickup);
                }
                ChromeAction::PersistSettings {
                    sound,
                    vibration,
                    aim_assist,
                    auto_reload,
                    recoil,
                    auto_pickup,
                    locale,
                } => {
                    let mut ops = Vec::new();
                    self.audio.apply_settings(sound, vibration, &mut ops);
                    self.apply_audio_ops(&ops);
                    self.session.set_aim_assist(aim_assist);
                    self.session.set_auto_reload(auto_reload);
                    self.session.set_recoil_enabled(recoil);
                    self.session.set_auto_pickup(auto_pickup);
                    host_actions.push(PlayHostAction::PersistSettings {
                        sound,
                        vibration,
                        aim_assist,
                        auto_reload,
                        recoil,
                        auto_pickup,
                        locale,
                    });
                }
                // The host owns the content tree, so it performs the swap the
                // flow asked for. A stale or malformed tag can still fail;
                // the row is then put back where the pack actually is.
                ChromeAction::SelectLocale { tag } => {
                    if let Err(error) = self.set_locale(&tag) {
                        eprintln!("warning: {error}");
                    }
                }
                // The recovered equipment toggle and attribute upgrade,
                // applied synchronously to the engine session exactly as the
                // original key handler calls into GameState.
                ChromeAction::ActivateItem { slot } => self
                    .session
                    .use_item_in_slot(slot)
                    .map_err(|error| DesktopError(error.to_string()))?,
                ChromeAction::DeactivateItem { slot } => self
                    .session
                    .deactivate_item_in_slot(slot)
                    .map_err(|error| DesktopError(error.to_string()))?,
                ChromeAction::SortInventory => self
                    .session
                    .sort_inventory()
                    .map_err(|error| DesktopError(error.to_string()))?,
                ChromeAction::UpgradeAttribute { attribute_index } => self
                    .session
                    .upgrade_attribute(attribute_index)
                    .map_err(|error| DesktopError(error.to_string()))?,
                // The recovered ending erased the player profile; the store
                // half of that is the host's save file.
                ChromeAction::DiscardSave => host_actions.push(PlayHostAction::DiscardSave),
            }
        }
        // `MainMenuScreen.activate` starts the menu track inside the key
        // handler that opened it, not on a later paint. Observing the edge
        // only from the frame loop loses the cue whenever a screen is
        // entered and left between two frames, so the edge is taken here as
        // well; the director ignores a repeated screen.
        let mut ops = Vec::new();
        let screen = self.screen_kind();
        let snapshot = self.session.snapshot();
        let hazard = matches!(
            screen,
            ScreenKind::Narrative | ScreenKind::Playing | ScreenKind::List
        )
        .then(|| hazard_audio(self.session.audible_hazard()))
        .flatten();
        self.audio
            .observe_hazard(hazard, wall_now.max(0) as u64, &mut ops);
        let audio_event = self.audio.observe_context(
            screen,
            self.resident.autumn_camp_visible(&snapshot),
            wall_now.max(0) as u64,
            &mut ops,
        );
        self.apply_audio_ops(&ops);
        if audio_event == Some(AudioDirectorEvent::DeathMusicFinished) {
            self.session.trigger_death_music_game_over();
            self.flow.show_death_music_game_over();
        }
        Ok(host_actions)
    }

    /// Routes text typed on the main menu through the shared hidden-code
    /// detector before ordinary key bindings can consume its letters.
    pub fn menu_text_input(&mut self, text: &str) -> bool {
        let was_active = self.audio.letov_easter_egg_active();
        let mut ops = Vec::new();
        let consumed = self.audio.menu_text_input(text, &mut ops);
        self.apply_audio_ops(&ops);
        if !was_active
            && self.audio.letov_easter_egg_active()
            && self.resident.level().as_str() == "levels/l1"
        {
            self.pending_level_reload = Some(self.resident.level().clone());
        }
        consumed
    }

    /// One chrome paint (`GameCanvas.paint`) into the CPU surface.
    fn paint(&mut self, snapshot: &stalker_engine::GameSnapshot, wall_now: i64) {
        let save_available = self.save_slot.is_some();
        let letov_easter_egg = self.letov_presentation_active();
        stalker_present::screens::paint_chrome(
            &mut self.flow,
            &mut self.surface,
            &self.pack,
            &mut self.hud,
            &stalker_present::screens::PlayChromeFrame {
                save_available,
                letov_easter_egg,
                snapshot,
                level_map: self.level_map.as_deref(),
                wall_now,
            },
        );
    }

    /// `Canvas.serviceRepaints()`: run the paint the last activation posted,
    /// so a key can never overtake its own screen's first render.
    fn service_repaint(&mut self, snapshot: &stalker_engine::GameSnapshot, wall_now: i64) {
        if self.flow.repaint_pending() {
            self.paint(snapshot, wall_now);
        }
    }

    /// Whether chrome consumes directional/fire input this frame instead of
    /// the host's aim mapping.
    pub fn captures_input(&mut self) -> bool {
        let mode = self.session.gameplay().map(|gameplay| gameplay.mode);
        self.flow.captures_input(mode)
    }

    pub fn has_save(&self) -> bool {
        self.save_slot.is_some()
    }

    pub fn save_slot_bytes(&self) -> Result<Vec<u8>, DesktopError> {
        self.save_slot
            .as_ref()
            .ok_or_else(|| DesktopError("no saved game".to_owned()))?
            .to_bytes()
            .map_err(|error| DesktopError(error.to_string()))
    }

    pub fn restore_slot(&mut self) -> Result<(), DesktopError> {
        let save = self
            .save_slot
            .clone()
            .ok_or_else(|| DesktopError("no saved game".to_owned()))?;
        self.restore_save(save)
    }

    pub fn discard_slot(&mut self) {
        let was_available = self.save_slot.take().is_some();
        self.flow.save_slot_changed(was_available, false);
    }

    /// Names the configuration a new game starts under; see
    /// [`NativePlay::new_game_config`].
    pub fn set_new_game_config(&mut self, config: stalker_engine::GameConfig) {
        self.new_game_config = config;
    }

    fn reset_session(&mut self) -> Result<(), DesktopError> {
        let mut fresh = GameSession::new(Arc::clone(&self.content), self.new_game_config.clone())
            .map_err(|error| DesktopError(error.to_string()))?;
        let level =
            LevelId::new(self.level_id.clone()).map_err(|error| DesktopError(error.to_string()))?;
        fresh
            .load_level(&level)
            .map_err(|error| DesktopError(error.to_string()))?;
        fresh.set_aim_assist(self.flow.aim_assist_enabled());
        fresh.set_auto_reload(self.flow.auto_reload_enabled());
        fresh.set_recoil_enabled(self.flow.recoil_enabled());
        fresh.set_auto_pickup(self.flow.auto_pickup_enabled());
        if self.resident.level() == &level {
            fresh.configure_interactive_visual_bounds(self.resident_interactive_bounds.clone());
        }
        self.level_map = fresh.level_world().map(|world| Arc::clone(world.map()));
        self.hud = HudState::default();
        self.session = fresh;
        Ok(())
    }

    /// Restores campaign state and reattaches the resident scene's derived
    /// interaction bounds when the save belongs to that scene.
    pub fn restore_save(&mut self, save: SaveGame) -> Result<(), DesktopError> {
        self.session
            .restore(save)
            .map_err(|error| DesktopError(error.to_string()))?;
        self.level_map = self
            .session
            .level_world()
            .map(|world| Arc::clone(world.map()));
        let restored_matches = self
            .session
            .level_world()
            .is_some_and(|world| world.level_id() == self.resident.level());
        if restored_matches {
            self.session
                .configure_interactive_visual_bounds(self.resident_interactive_bounds.clone());
        }
        Ok(())
    }

    /// One host frame: advance the engine when gameplay is active, fold
    /// events into the HUD latches, rasterize the recovered chrome, and
    /// return the extracted game frame (for camera and poses).
    ///
    /// Yields `None` while the campaign is in a level the host has not
    /// uploaded: the frame's section index, camera and enemy poses all belong
    /// to that level, and applying them to the resident scene would draw the
    /// previous level's room under the new level's identity. The host learns
    /// what to load from [`Self::take_level_reload`].
    pub fn advance(
        &mut self,
        now_ms: u64,
        commands: Vec<InputCommand>,
        wall_now: i64,
    ) -> Result<Option<GameFrame>, DesktopError> {
        // The previous paint's engine commands (the narrative scroll ran
        // out) join this frame's input, exactly as the original's paint
        // latch is consumed by the next update.
        let mut commands = commands;
        commands.extend(self.flow.take_engine_commands());
        let mut audio_ops = Vec::new();
        if self.gameplay_active() {
            let snapshot = self.session.snapshot();
            apply_resident_scene_policy(
                &mut self.session,
                Some(&self.resident),
                &snapshot,
                &mut [],
            );
            let mut events = self
                .session
                .advance(now_ms, commands)
                .map_err(|error| DesktopError(error.to_string()))?;
            let snapshot = self.session.snapshot();
            apply_resident_scene_policy(
                &mut self.session,
                Some(&self.resident),
                &snapshot,
                &mut events.game,
            );
            let snapshot = self.session.snapshot();
            self.hud.observe(&events.game, &snapshot, wall_now);
            // The recovered DEATH/ENDING expiries: the world reports them
            // and the flow performs `unloadGameplayAndReturnToMenu`. The
            // ending also erases the profile, which comes back as a host
            // action because the save store is the host's.
            for action in self.flow.observe_events(&events.game) {
                if action == ChromeAction::DiscardSave {
                    self.discard_slot();
                    self.pending_host_actions.push(PlayHostAction::DiscardSave);
                }
            }
            for command in events.host {
                match command {
                    HostCommand::PlayAudio { asset, volume } => {
                        self.audio.play(&asset, volume, &mut audio_ops)
                    }
                    HostCommand::StopAudio => self.audio.stop(&mut audio_ops),
                    HostCommand::Vibrate { milliseconds } => {
                        self.audio.vibrate(milliseconds, &mut audio_ops)
                    }
                    other => self.host_commands.push(other),
                }
            }
            self.events.extend(events.game);
        }
        // Screen music and optional death_music are derived after
        // the advance so a map arrival changes audio in this same frame.
        let mut snapshot = self.session.snapshot();
        let autumn_camp_visible = self.resident.autumn_camp_visible(&snapshot);
        let screen = self.screen_kind();
        let hazard = matches!(
            screen,
            ScreenKind::Narrative | ScreenKind::Playing | ScreenKind::List
        )
        .then(|| hazard_audio(self.session.audible_hazard()))
        .flatten();
        self.audio.observe_hazard(hazard, now_ms, &mut audio_ops);
        let audio_event =
            self.audio
                .observe_context(screen, autumn_camp_visible, now_ms, &mut audio_ops);
        self.apply_audio_ops(&audio_ops);
        if audio_event == Some(AudioDirectorEvent::DeathMusicFinished) {
            self.session.trigger_death_music_game_over();
            self.flow.show_death_music_game_over();
            snapshot = self.session.snapshot();
        }
        self.paint(&snapshot, wall_now);
        // The campaign may have crossed into another level inside the advance
        // above. Nothing after this point may touch the resident scene until
        // the host has re-assembled for it.
        if let Some(arrived) = self.resident.stale_against(&snapshot) {
            self.pending_level_reload = Some(arrived);
            return Ok(None);
        }
        if !self.gameplay_active() {
            return Ok(None);
        }
        Ok(Presentation::extract_game_frame(&snapshot))
    }

    /// Host actions produced outside key routing (the ending's profile
    /// erase). Call once per frame beside [`Self::advance`].
    pub fn take_host_actions(&mut self) -> Vec<PlayHostAction> {
        std::mem::take(&mut self.pending_host_actions)
    }

    /// The per-primitive poses of one extracted frame.
    pub fn frame_poses(&self, frame: &GameFrame) -> Vec<LivePose> {
        self.presenter.frame_poses(frame)
    }

    /// The rasterized 176x208 chrome of the last frame.
    pub fn chrome_rgba(&self) -> &[u8] {
        self.surface.rgba()
    }
}
